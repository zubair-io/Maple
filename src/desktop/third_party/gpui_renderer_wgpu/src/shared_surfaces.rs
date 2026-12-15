//! Draws images that another Vulkan device in this process shares with this
//! one (Maple patch, zubair-io/Maple#6520). The producer exports a linear
//! RGBA8 image's memory as an opaque fd and finishes its GPU work on a frame
//! before handing it over. This side imports the memory into its own
//! `VkImage`, wraps it as a wgpu texture, samples it with the polychrome
//! sprite pipeline, and reports each drawn frame back once the draw has
//! completed on the GPU, so the producer knows when it may reuse the image.

use std::{
    collections::HashMap,
    os::fd::{AsRawFd, BorrowedFd, IntoRawFd},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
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
/// How long the release thread blocks on the GPU before it checks for shutdown.
const RELEASE_WAIT: Duration = Duration::from_millis(100);

struct Imported {
    bind_group: wgpu::BindGroup,
    size: Size<DevicePixels>,
    last_frame: u64,
}

#[derive(Default)]
pub(crate) struct SharedSurfaces {
    imported: HashMap<u64, Imported>,
    frame: u64,
    /// One instance per scene surface, in scene order, reused across frames.
    sprites: Vec<PolychromeSprite>,
    /// The texture to sample for each instance; `None` when importing failed.
    bind_groups: Vec<Option<wgpu::BindGroup>>,
    /// Frames drawn this frame, handed to the release thread after submit.
    releases: Vec<(Arc<AtomicU64>, u64)>,
    failed_ids: Vec<u64>,
    reporter: Option<Reporter>,
}

/// Drawn frames waiting for their submission to finish on the GPU.
#[derive(Default)]
struct Pending {
    releases: Vec<(wgpu::SubmissionIndex, Arc<AtomicU64>, u64)>,
    stopped: bool,
}

/// A thread that waits on the GPU for each submission that drew a shared
/// frame and then reports it. A thread rather than `on_submitted_work_done`,
/// because native callbacks only fire when someone polls the device, and the
/// window may go idle while the producer waits for a free image. The pending
/// list keeps its capacity, so steady-state frames do not allocate.
struct Reporter {
    pending: Arc<(Mutex<Pending>, Condvar)>,
}

impl Reporter {
    fn start(device: wgpu::Device) -> Result<Self> {
        let pending = Arc::new((Mutex::new(Pending::default()), Condvar::new()));
        let shared = Arc::clone(&pending);
        std::thread::Builder::new()
            .name("gpui-shared-surface-release".to_owned())
            .spawn(move || report_releases(&device, &shared))
            .context("starting the shared surface release thread")?;
        Ok(Self { pending })
    }

    fn push(&self, index: &wgpu::SubmissionIndex, releases: &mut Vec<(Arc<AtomicU64>, u64)>) {
        let (lock, ready) = &*self.pending;
        let Ok(mut pending) = lock.lock() else {
            return;
        };
        pending.releases.extend(
            releases
                .drain(..)
                .map(|(released, value)| (index.clone(), released, value)),
        );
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
    }
}

fn release_now(releases: &mut Vec<(Arc<AtomicU64>, u64)>) {
    for (released, value) in releases.drain(..) {
        released.fetch_max(value, Ordering::Release);
    }
}

fn report_releases(device: &wgpu::Device, pending: &(Mutex<Pending>, Condvar)) {
    let (lock, ready) = pending;
    loop {
        let (count, newest) = {
            let Ok(mut guard) = lock.lock() else {
                return;
            };
            while guard.releases.is_empty() && !guard.stopped {
                guard = match ready.wait(guard) {
                    Ok(guard) => guard,
                    Err(_) => return,
                };
            }
            let Some((newest, _, _)) = guard.releases.last() else {
                return;
            };
            (guard.releases.len(), newest.clone())
        };
        let finished = device.poll(wgpu::PollType::Wait {
            submission_index: Some(newest),
            timeout: Some(RELEASE_WAIT),
        });
        if matches!(finished, Err(wgpu::PollError::Timeout)) {
            continue;
        }
        // A lost device never finishes; releasing lets the producer move on.
        let Ok(mut guard) = lock.lock() else {
            return;
        };
        for (_, released, value) in guard.releases.drain(..count) {
            released.fetch_max(value, Ordering::Release);
        }
    }
}

impl SharedSurfaces {
    /// Imports what `surfaces` name and returns the sprite instances to upload.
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
                        log::error!("importing shared texture {}: {error:#}", frame.id);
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
        if !self.imported.contains_key(&frame.id) {
            let texture = import(device, frame)?;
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
            self.imported.insert(
                frame.id,
                Imported {
                    bind_group,
                    size: Size {
                        width: DevicePixels(frame.width as i32),
                        height: DevicePixels(frame.height as i32),
                    },
                    last_frame: self.frame,
                },
            );
        }
        let imported = self
            .imported
            .get_mut(&frame.id)
            .context("imported texture cache entry missing")?;
        imported.last_frame = self.frame;
        self.releases.push((frame.released.clone(), frame.value));
        Ok((Some(imported.bind_group.clone()), imported.size))
    }

    /// The bind group for the scene surface at `index` this frame, if it imported.
    pub(crate) fn bind_group(&self, index: usize) -> Option<&wgpu::BindGroup> {
        self.bind_groups.get(index)?.as_ref()
    }

    /// Hands this frame's drawn values to the release thread, which reports
    /// them once `submission` has finished on the GPU, then drops images no
    /// recent frame has named. Runs for every rendered frame, with or without
    /// surfaces, so unused images age out.
    pub(crate) fn finish_frame(
        &mut self,
        device: &wgpu::Device,
        submission: Option<&wgpu::SubmissionIndex>,
    ) {
        if !self.releases.is_empty() {
            if self.reporter.is_none() {
                match Reporter::start(device.clone()) {
                    Ok(reporter) => self.reporter = Some(reporter),
                    Err(error) => log::error!("{error:#}"),
                }
            }
            match (&self.reporter, submission) {
                (Some(reporter), Some(submission)) => reporter.push(submission, &mut self.releases),
                (None, Some(submission)) => {
                    let _ = device.poll(wgpu::PollType::Wait {
                        submission_index: Some(submission.clone()),
                        timeout: None,
                    });
                    release_now(&mut self.releases);
                }
                // Nothing was submitted, so nothing reads the images.
                (_, None) => release_now(&mut self.releases),
            }
        }
        self.bind_groups.clear();
        let frame = self.frame;
        self.imported
            .retain(|_, imported| frame - imported.last_frame < EVICT_AFTER_FRAMES);
        self.frame += 1;
    }
}

const FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;
const HANDLE_TYPE: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD;

/// Creates a `VkImage` with exactly the producer's parameters, binds the
/// imported memory to it and hands both to wgpu, which then owns them.
fn import(device: &wgpu::Device, frame: &SharedTextureFrame) -> Result<wgpu::Texture> {
    let hal_texture = {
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
        unsafe {
            hal_device.texture_from_raw(
                image,
                &descriptor,
                None,
                wgpu::hal::vulkan::TextureMemory::Dedicated(memory),
            )
        }
    };
    // Linear tiling keeps the producer's last layout readable as is, so the
    // texture starts out as a render target that holds defined contents.
    Ok(unsafe {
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
            wgpu::TextureUses::COLOR_TARGET,
            true,
        )
    })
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
