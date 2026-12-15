//! Draws images that another Vulkan device in this process shares with this
//! one (Maple patch, zubair-io/Maple#6520). The producer exports a linear
//! RGBA8 image's memory as an opaque fd, finishes its GPU work on a frame and
//! releases the image to `VK_QUEUE_FAMILY_EXTERNAL` before handing it over.
//! This side imports the memory into its own `VkImage`, acquires the image
//! from the external family, samples it with the polychrome sprite pipeline,
//! and returns it to the external family once a frame no longer draws it. The
//! producer learns of the return through the frame's `released` counter.

use std::{
    collections::{HashMap, VecDeque},
    os::fd::{AsRawFd, BorrowedFd, IntoRawFd},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::JoinHandle,
};

use anyhow::{Context, Result, bail};
use ash::vk;
use gpui::{
    AtlasTextureId, AtlasTextureKind, AtlasTile, Bounds, DevicePixels, PaintSurface,
    PolychromeSprite, SharedTextureFrame, Size, TileId, point,
};
use wgpu::hal::api::Vulkan;

/// Imported images not named by any frame for this many frames are released.
const EVICT_AFTER_FRAMES: u64 = 120;
/// How long the release thread blocks on a fence before it checks for shutdown.
const RELEASE_WAIT_NANOS: u64 = 100_000_000;

struct Imported {
    bind_group: wgpu::BindGroup,
    size: Size<DevicePixels>,
    last_frame: u64,
    /// The frame value this device holds the image for, between its acquire
    /// from the external queue family and its return to it.
    owned: Option<u64>,
    released: Arc<AtomicU64>,
    /// Set while the return transfer is still running on the GPU.
    returning: Arc<AtomicBool>,
    acquire: vk::CommandBuffer,
    give_back: vk::CommandBuffer,
    returned: vk::Fence,
}

/// The raw Vulkan objects the ownership transfers are recorded and submitted
/// with. They run on the renderer's own queue, from the thread that renders.
struct Transfers {
    raw: ash::Device,
    queue: vk::Queue,
    family: u32,
    pool: vk::CommandPool,
}

impl Transfers {
    fn new(device: &wgpu::Device) -> Result<Self> {
        let hal_device = unsafe { device.as_hal::<Vulkan>() }
            .context("the window does not render with Vulkan")?;
        let raw = hal_device.raw_device().clone();
        let family = hal_device.queue_family_index();
        let queue = hal_device.raw_queue();
        let pool = unsafe {
            raw.create_command_pool(
                &vk::CommandPoolCreateInfo::default().queue_family_index(family),
                None,
            )
        }
        .context("vkCreateCommandPool")?;
        Ok(Self {
            raw,
            queue,
            family,
            pool,
        })
    }

    /// Records a reusable command buffer that moves `image` between this
    /// device's queue family and the external one. Both sides of a transfer
    /// name the same layouts: the producer leaves the image as a colour
    /// attachment, and this device only ever samples it.
    fn record(&self, image: vk::Image, acquire: bool) -> Result<vk::CommandBuffer> {
        let allocate = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let buffer = unsafe { self.raw.allocate_command_buffers(&allocate) }
            .context("vkAllocateCommandBuffers")?[0];
        let (source, target, old, new, read_before, read_after) = if acquire {
            (
                vk::QUEUE_FAMILY_EXTERNAL,
                self.family,
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::AccessFlags::empty(),
                vk::AccessFlags::SHADER_READ,
            )
        } else {
            (
                self.family,
                vk::QUEUE_FAMILY_EXTERNAL,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                vk::AccessFlags::SHADER_READ,
                vk::AccessFlags::empty(),
            )
        };
        let barrier = vk::ImageMemoryBarrier::default()
            .src_access_mask(read_before)
            .dst_access_mask(read_after)
            .old_layout(old)
            .new_layout(new)
            .src_queue_family_index(source)
            .dst_queue_family_index(target)
            .image(image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            });
        unsafe {
            self.raw
                .begin_command_buffer(buffer, &vk::CommandBufferBeginInfo::default())
                .context("vkBeginCommandBuffer")?;
            self.raw.cmd_pipeline_barrier(
                buffer,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[barrier],
            );
            self.raw
                .end_command_buffer(buffer)
                .context("vkEndCommandBuffer")?;
        }
        Ok(buffer)
    }

    fn submit(&self, buffer: vk::CommandBuffer, fence: vk::Fence) -> Result<()> {
        let buffers = [buffer];
        let submit = [vk::SubmitInfo::default().command_buffers(&buffers)];
        unsafe { self.raw.queue_submit(self.queue, &submit, fence) }.context("vkQueueSubmit")
    }

    fn destroy(&self, imported: &Imported) {
        unsafe {
            self.raw.destroy_fence(imported.returned, None);
            self.raw
                .free_command_buffers(self.pool, &[imported.acquire, imported.give_back]);
        }
    }
}

#[derive(Default)]
pub(crate) struct SharedSurfaces {
    imported: HashMap<u64, Imported>,
    frame: u64,
    /// One instance per scene surface, in scene order, reused across frames.
    sprites: Vec<PolychromeSprite>,
    /// The texture to sample for each instance; `None` when importing failed.
    bind_groups: Vec<Option<wgpu::BindGroup>>,
    failed_ids: Vec<u64>,
    transfers: Option<Transfers>,
    reporter: Option<Reporter>,
}

/// An image on its way back to the producer.
struct Return {
    fence: vk::Fence,
    released: Arc<AtomicU64>,
    value: u64,
    returning: Arc<AtomicBool>,
}

impl Return {
    fn report(&self) {
        self.returning.store(false, Ordering::Release);
        self.released.fetch_max(self.value, Ordering::Release);
    }
}

#[derive(Default)]
struct Pending {
    returns: VecDeque<Return>,
    stopped: bool,
}

/// A thread that waits for each return transfer to finish on the GPU and then
/// tells the producer. A thread rather than a completion callback, because
/// the window may go idle while the producer waits for a free image. The
/// queue keeps its capacity, so steady-state frames do not allocate.
struct Reporter {
    pending: Arc<(Mutex<Pending>, Condvar)>,
    thread: Option<JoinHandle<()>>,
}

impl Reporter {
    fn start(device: wgpu::Device, raw: ash::Device) -> Result<Self> {
        let pending = Arc::new((Mutex::new(Pending::default()), Condvar::new()));
        let shared = Arc::clone(&pending);
        let thread = std::thread::Builder::new()
            .name("gpui-shared-surface-release".to_owned())
            .spawn(move || {
                report_returns(&raw, &shared);
                // The wgpu device keeps `raw` alive for as long as this thread waits on it.
                drop(device);
            })
            .context("starting the shared surface release thread")?;
        Ok(Self {
            pending,
            thread: Some(thread),
        })
    }

    fn push(&self, returned: Return) {
        let (lock, ready) = &*self.pending;
        match lock.lock() {
            Ok(mut pending) => pending.returns.push_back(returned),
            Err(_) => returned.report(),
        }
        ready.notify_one();
    }
}

impl Drop for Reporter {
    fn drop(&mut self) {
        let (lock, ready) = &*self.pending;
        if let Ok(mut pending) = lock.lock() {
            pending.stopped = true;
        }
        ready.notify_one();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn report_returns(raw: &ash::Device, pending: &(Mutex<Pending>, Condvar)) {
    let (lock, ready) = pending;
    loop {
        let fence = {
            let Ok(mut guard) = lock.lock() else {
                return;
            };
            while guard.returns.is_empty() && !guard.stopped {
                guard = match ready.wait(guard) {
                    Ok(guard) => guard,
                    Err(_) => return,
                };
            }
            if guard.stopped {
                return;
            }
            let Some(oldest) = guard.returns.front() else {
                return;
            };
            oldest.fence
        };
        let finished = unsafe { raw.wait_for_fences(&[fence], true, RELEASE_WAIT_NANOS) };
        if matches!(finished, Err(vk::Result::TIMEOUT)) {
            continue;
        }
        // A lost device never finishes; reporting lets the producer move on.
        let Ok(mut guard) = lock.lock() else {
            return;
        };
        if let Some(returned) = guard.returns.pop_front() {
            returned.report();
        }
    }
}

impl SharedSurfaces {
    /// Imports and acquires what `surfaces` name and returns the sprite instances to upload.
    pub(crate) fn prepare(
        &mut self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        surfaces: &[PaintSurface],
    ) -> &[PolychromeSprite] {
        self.sprites.clear();
        self.bind_groups.clear();
        for surface in surfaces {
            let frame = &surface.shared_texture;
            let (bind_group, size) = match self.open(device, layout, sampler, frame) {
                Ok(opened) => opened,
                Err(error) => {
                    if !self.failed_ids.contains(&frame.id) {
                        self.failed_ids.push(frame.id);
                        log::error!("drawing shared texture {}: {error:#}", frame.id);
                    }
                    (None, Size::default())
                }
            };
            self.bind_groups.push(bind_group);
            self.sprites.push(PolychromeSprite {
                order: surface.order,
                pad: 0,
                tile: AtlasTile {
                    texture_id: AtlasTextureId {
                        index: 0,
                        kind: AtlasTextureKind::Polychrome,
                    },
                    tile_id: TileId(0),
                    padding: 0,
                    bounds: Bounds {
                        origin: point(DevicePixels(0), DevicePixels(0)),
                        size,
                    },
                },
                grayscale: false.into(),
                opacity: 1.0,
                bounds: surface.bounds,
                content_mask: surface.content_mask.clone(),
                corner_radii: Default::default(),
            });
        }
        &self.sprites
    }

    fn open(
        &mut self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        frame: &SharedTextureFrame,
    ) -> Result<(Option<wgpu::BindGroup>, Size<DevicePixels>)> {
        if self.transfers.is_none() {
            self.transfers = Some(Transfers::new(device)?);
        }
        let transfers = self.transfers.as_ref().context("no transfer queue")?;
        if !self.imported.contains_key(&frame.id) {
            let (texture, image) = import(device, frame)?;
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("shared_surface_bind_group"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    },
                ],
            });
            let acquire = transfers.record(image, true)?;
            let give_back = transfers.record(image, false)?;
            let returned = unsafe {
                transfers
                    .raw
                    .create_fence(&vk::FenceCreateInfo::default(), None)
            }
            .context("vkCreateFence")?;
            self.imported.insert(
                frame.id,
                Imported {
                    bind_group,
                    size: Size {
                        width: DevicePixels(frame.width as i32),
                        height: DevicePixels(frame.height as i32),
                    },
                    last_frame: self.frame,
                    owned: None,
                    released: frame.released.clone(),
                    returning: Arc::new(AtomicBool::new(false)),
                    acquire,
                    give_back,
                    returned,
                },
            );
        }
        let imported = self
            .imported
            .get_mut(&frame.id)
            .context("imported texture cache entry missing")?;
        if imported.owned != Some(frame.value) {
            if imported.owned.is_some() || imported.returning.load(Ordering::Acquire) {
                bail!("the producer reused an image this device still holds");
            }
            // Submitted before this frame's draws, which the queue runs in order.
            transfers.submit(imported.acquire, vk::Fence::null())?;
            imported.owned = Some(frame.value);
        }
        imported.last_frame = self.frame;
        Ok((Some(imported.bind_group.clone()), imported.size))
    }

    /// The bind group for the scene surface at `index` this frame, if it imported.
    pub(crate) fn bind_group(&self, index: usize) -> Option<&wgpu::BindGroup> {
        self.bind_groups.get(index)?.as_ref()
    }

    /// Returns every held image this frame did not draw to the producer, then
    /// drops images no recent frame has named. Call it after the frame's
    /// submit, for every rendered frame, with or without surfaces, so that
    /// replaced images go back and unused ones age out.
    pub(crate) fn finish_frame(&mut self, device: &wgpu::Device) {
        self.bind_groups.clear();
        let frame = self.frame;
        self.frame += 1;
        let Some(transfers) = &self.transfers else {
            return;
        };
        for imported in self.imported.values_mut() {
            let Some(value) = imported.owned.filter(|_| imported.last_frame != frame) else {
                continue;
            };
            if let Err(error) = unsafe { transfers.raw.reset_fences(&[imported.returned]) }
                .context("vkResetFences")
                .and_then(|()| transfers.submit(imported.give_back, imported.returned))
            {
                log::error!("returning a shared texture: {error:#}");
                continue;
            }
            imported.owned = None;
            imported.returning.store(true, Ordering::Release);
            let returned = Return {
                fence: imported.returned,
                released: imported.released.clone(),
                value,
                returning: imported.returning.clone(),
            };
            if self.reporter.is_none() {
                match Reporter::start(device.clone(), transfers.raw.clone()) {
                    Ok(reporter) => self.reporter = Some(reporter),
                    Err(error) => log::error!("{error:#}"),
                }
            }
            match &self.reporter {
                Some(reporter) => reporter.push(returned),
                None => {
                    let _ = unsafe {
                        transfers
                            .raw
                            .wait_for_fences(&[returned.fence], true, u64::MAX)
                    };
                    returned.report();
                }
            }
        }
        self.imported.retain(|_, imported| {
            let keep = imported.owned.is_some()
                || imported.returning.load(Ordering::Acquire)
                || frame - imported.last_frame < EVICT_AFTER_FRAMES;
            if !keep {
                transfers.destroy(imported);
            }
            keep
        });
    }
}

impl Drop for SharedSurfaces {
    fn drop(&mut self) {
        // Stops the thread first: it waits on the fences destroyed below.
        self.reporter = None;
        let Some(transfers) = self.transfers.take() else {
            return;
        };
        unsafe {
            let _ = transfers.raw.device_wait_idle();
            for imported in self.imported.values() {
                transfers.destroy(imported);
            }
            transfers.raw.destroy_command_pool(transfers.pool, None);
        }
    }
}

const FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;
const HANDLE_TYPE: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD;

/// Creates a `VkImage` with exactly the producer's parameters, binds the
/// imported memory to it and hands both to wgpu, which then owns them.
fn import(device: &wgpu::Device, frame: &SharedTextureFrame) -> Result<(wgpu::Texture, vk::Image)> {
    let (hal_texture, image) = {
        let hal_device = unsafe { device.as_hal::<Vulkan>() }
            .context("the window does not render with Vulkan")?;
        if !hal_device
            .enabled_device_extensions()
            .contains(&ash::khr::external_memory_fd::NAME)
        {
            bail!("the window's Vulkan device has no VK_KHR_external_memory_fd");
        }
        let instance = hal_device.shared_instance().raw_instance();
        let mut ids = vk::PhysicalDeviceIDProperties::default();
        let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut ids);
        unsafe {
            instance
                .get_physical_device_properties2(hal_device.raw_physical_device(), &mut properties)
        };
        if ids.device_uuid != frame.device_uuid {
            bail!("the frame comes from another GPU than the window's");
        }
        let raw = hal_device.raw_device();
        let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(HANDLE_TYPE);
        let image_info = vk::ImageCreateInfo::default()
            .push_next(&mut external)
            .flags(vk::ImageCreateFlags::MUTABLE_FORMAT)
            .image_type(vk::ImageType::TYPE_2D)
            .format(FORMAT)
            .extent(vk::Extent3D {
                width: frame.width,
                height: frame.height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::LINEAR)
            .usage(
                vk::ImageUsageFlags::COLOR_ATTACHMENT
                    | vk::ImageUsageFlags::SAMPLED
                    | vk::ImageUsageFlags::TRANSFER_SRC,
            )
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        let image = unsafe { raw.create_image(&image_info, None) }.context("vkCreateImage")?;
        let memory = match import_memory(raw, image, frame) {
            Ok(memory) => memory,
            Err(error) => {
                unsafe { raw.destroy_image(image, None) };
                return Err(error);
            }
        };
        let descriptor = wgpu::hal::TextureDescriptor {
            label: Some("shared_surface"),
            size: extent(frame),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUses::RESOURCE,
            memory_flags: wgpu::hal::MemoryFlags::empty(),
            texture_binding_view_dimension: None,
            view_formats: Vec::new(),
        };
        let texture = unsafe {
            hal_device.texture_from_raw(
                image,
                &descriptor,
                None,
                wgpu::hal::vulkan::TextureMemory::Dedicated(memory),
            )
        };
        (texture, image)
    };
    // The acquire transfer leaves the image in the sampled layout, which is
    // the state wgpu is told it starts in and the only one it is used in.
    let texture = unsafe {
        device.create_texture_from_hal::<Vulkan>(
            hal_texture,
            &wgpu::TextureDescriptor {
                label: Some("shared_surface"),
                size: extent(frame),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::TextureUses::RESOURCE,
            true,
        )
    };
    Ok((texture, image))
}

fn extent(frame: &SharedTextureFrame) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: frame.width,
        height: frame.height,
        depth_or_array_layers: 1,
    }
}

fn import_memory(
    raw: &ash::Device,
    image: vk::Image,
    frame: &SharedTextureFrame,
) -> Result<vk::DeviceMemory> {
    let fd = unsafe { BorrowedFd::borrow_raw(frame.memory_fd) }
        .try_clone_to_owned()
        .context("duplicating the shared memory fd")?;
    let mut import = vk::ImportMemoryFdInfoKHR::default()
        .handle_type(HANDLE_TYPE)
        .fd(fd.as_raw_fd());
    let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
    let allocate = vk::MemoryAllocateInfo::default()
        .allocation_size(frame.allocation_size)
        .memory_type_index(frame.memory_type_index)
        .push_next(&mut import)
        .push_next(&mut dedicated);
    let memory = unsafe { raw.allocate_memory(&allocate, None) }.context("importing memory")?;
    // A successful import owns the fd.
    let _ = fd.into_raw_fd();
    if let Err(error) = unsafe { raw.bind_image_memory(image, memory, 0) } {
        unsafe { raw.free_memory(memory, None) };
        bail!("vkBindImageMemory: {error}");
    }
    Ok(memory)
}
