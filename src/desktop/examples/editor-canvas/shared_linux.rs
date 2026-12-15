//! Zero-copy canvas on Linux (#6520): the live chain presents into linear RGBA8 Vulkan images
//! whose memory GPUI's renderer imports by opaque fd and draws in the scene.
//!
//! raw-gpu runs on wgpu 23 and GPUI on wgpu 31, so they hold two Vulkan devices on one GPU. The
//! chain's device is opened here with `VK_KHR_external_memory_fd`, which wgpu 23 does not enable
//! by itself. Each frame's GPU work finishes and the image is released to
//! `VK_QUEUE_FAMILY_EXTERNAL` before the frame is handed out. GPUI's renderer acquires the image,
//! draws it, and returns it once a newer frame replaces it; a slot is reused only after that
//! return, and is acquired back from the external family first.
use std::{
    ffi::CStr,
    os::fd::{FromRawFd, OwnedFd},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

use ash::vk;
use gpui::SharedTextureFrame;
use raw_gpu::{GpuContext, LiveSession, PresentGeometry, PresentTexture};
use wgpu::hal::api::Vulkan;

/// One frame for [`paint`].
pub type Frame = SharedTextureFrame;

pub fn paint(window: &mut gpui::Window, bounds: gpui::Bounds<gpui::Pixels>, frame: Frame) {
    window.paint_shared_texture(bounds, frame);
}

/// Three slots: GPUI may still be drawing one while the newest waits to be drawn.
const SLOTS: usize = 3;
const FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;
const HANDLE_TYPE: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD;

fn vk_error(context: &str) -> impl Fn(vk::Result) -> String + '_ {
    move |error| format!("{context}: {error}")
}

/// Opens the chain's GPU like `GpuContext::new_blocking`, on Vulkan and with external memory.
/// GPUI asks wgpu for the high-performance adapter, so the chain asks for the same one.
pub fn open_context() -> Result<GpuContext, String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .ok_or("no Vulkan adapter")?;
    let descriptor = GpuContext::device_descriptor(&adapter);
    let open = unsafe {
        adapter.as_hal::<Vulkan, _, _>(|adapter| {
            let adapter = adapter.ok_or("the adapter is not Vulkan")?;
            let instance = adapter.shared_instance().raw_instance();
            let physical = adapter.raw_physical_device();
            let available = instance
                .enumerate_device_extension_properties(physical)
                .map_err(vk_error("vkEnumerateDeviceExtensionProperties"))?;
            let has = |name: &CStr| {
                available
                    .iter()
                    .any(|extension| extension.extension_name_as_c_str() == Ok(name))
            };
            if !has(ash::khr::external_memory_fd::NAME) {
                return Err("the GPU has no VK_KHR_external_memory_fd".to_string());
            }
            let mut extensions = adapter.required_device_extensions(descriptor.required_features);
            extensions.push(ash::khr::external_memory_fd::NAME);
            let mut features =
                adapter.physical_device_features(&extensions, descriptor.required_features);
            let names: Vec<_> = extensions.iter().map(|name| name.as_ptr()).collect();
            let priorities = [1.0];
            let queues = [vk::DeviceQueueCreateInfo::default()
                .queue_family_index(0)
                .queue_priorities(&priorities)];
            let info = features.add_to_device_create(
                vk::DeviceCreateInfo::default()
                    .queue_create_infos(&queues)
                    .enabled_extension_names(&names),
            );
            let raw = instance
                .create_device(physical, &info, None)
                .map_err(vk_error("vkCreateDevice"))?;
            adapter
                .device_from_raw(
                    raw,
                    None,
                    &extensions,
                    descriptor.required_features,
                    &descriptor.memory_hints,
                    0,
                    0,
                )
                .map_err(|error| format!("wrapping the Vulkan device: {error}"))
        })
    }?;
    let (device, queue) = unsafe { adapter.create_device_from_hal(open, &descriptor, None) }
        .map_err(|error| format!("opening the Vulkan device: {error}"))?;
    Ok(GpuContext::from_device(instance, adapter, device, queue))
}

struct Slot {
    target: PresentTexture,
    id: u64,
    memory_fd: OwnedFd,
    allocation_size: u64,
    memory_type_index: u32,
    /// The last frame handed out in this slot; 0 before the first.
    value: u64,
    /// The newest `value` GPUI has returned this slot's image for.
    returned: Arc<AtomicU64>,
    acquire: vk::CommandBuffer,
    release: vk::CommandBuffer,
}

pub struct SharedTarget {
    slots: Vec<Slot>,
    transfers: Transfers,
    dims: (u32, u32),
    device_uuid: [u8; 16],
    value: u64,
}

/// The raw Vulkan objects the ownership transfers run with, on the chain's own queue and from
/// the thread that presents.
struct Transfers {
    raw: ash::Device,
    queue: vk::Queue,
    family: u32,
    pool: vk::CommandPool,
    released: vk::Fence,
}

impl Transfers {
    fn new(device: &wgpu::hal::vulkan::Device) -> Result<Self, String> {
        let raw = device.raw_device().clone();
        let family = device.queue_family_index();
        let pool = unsafe {
            raw.create_command_pool(
                &vk::CommandPoolCreateInfo::default().queue_family_index(family),
                None,
            )
        }
        .map_err(vk_error("vkCreateCommandPool"))?;
        let released = match unsafe { raw.create_fence(&vk::FenceCreateInfo::default(), None) } {
            Ok(fence) => fence,
            Err(error) => {
                unsafe { raw.destroy_command_pool(pool, None) };
                return Err(format!("vkCreateFence: {error}"));
            }
        };
        Ok(Self {
            queue: device.raw_queue(),
            raw,
            family,
            pool,
            released,
        })
    }

    /// Records a reusable command buffer that moves `image` between the chain's queue family and
    /// the external one. GPUI's side names the same layouts: the chain renders to the image and
    /// GPUI samples it.
    fn record(&self, image: vk::Image, acquire: bool) -> Result<vk::CommandBuffer, String> {
        let allocate = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let buffer = unsafe { self.raw.allocate_command_buffers(&allocate) }
            .map_err(vk_error("vkAllocateCommandBuffers"))?[0];
        let (source, target, old, new, written_before, written_after) = if acquire {
            (
                vk::QUEUE_FAMILY_EXTERNAL,
                self.family,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                vk::AccessFlags::empty(),
                vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
            )
        } else {
            (
                self.family,
                vk::QUEUE_FAMILY_EXTERNAL,
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
                vk::AccessFlags::empty(),
            )
        };
        let barrier = vk::ImageMemoryBarrier::default()
            .src_access_mask(written_before)
            .dst_access_mask(written_after)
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
                .map_err(vk_error("vkBeginCommandBuffer"))?;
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
                .map_err(vk_error("vkEndCommandBuffer"))?;
        }
        Ok(buffer)
    }

    fn submit(&self, buffer: vk::CommandBuffer, fence: vk::Fence) -> Result<(), String> {
        let buffers = [buffer];
        let submit = [vk::SubmitInfo::default().command_buffers(&buffers)];
        unsafe { self.raw.queue_submit(self.queue, &submit, fence) }
            .map_err(vk_error("vkQueueSubmit"))
    }

    /// Releases the image to the external family and waits until the GPU has done so, which
    /// also covers the frame rendered into it just before.
    fn release_and_wait(&self, buffer: vk::CommandBuffer) -> Result<(), String> {
        unsafe { self.raw.reset_fences(&[self.released]) }.map_err(vk_error("vkResetFences"))?;
        self.submit(buffer, self.released)?;
        unsafe { self.raw.wait_for_fences(&[self.released], true, u64::MAX) }
            .map_err(vk_error("vkWaitForFences"))
    }
}

impl Drop for Transfers {
    fn drop(&mut self) {
        unsafe {
            let _ = self.raw.device_wait_idle();
            self.raw.destroy_fence(self.released, None);
            self.raw.destroy_command_pool(self.pool, None);
        }
    }
}

fn image_info(dims: (u32, u32)) -> vk::ImageCreateInfo<'static> {
    vk::ImageCreateInfo::default()
        .flags(vk::ImageCreateFlags::MUTABLE_FORMAT)
        .image_type(vk::ImageType::TYPE_2D)
        .format(FORMAT)
        .extent(vk::Extent3D {
            width: dims.0,
            height: dims.1,
            depth: 1,
        })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        // Linear tiling gives both devices the same memory layout for the image.
        .tiling(vk::ImageTiling::LINEAR)
        .usage(
            vk::ImageUsageFlags::COLOR_ATTACHMENT
                | vk::ImageUsageFlags::SAMPLED
                | vk::ImageUsageFlags::TRANSFER_SRC,
        )
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
}

struct Exported {
    image: vk::Image,
    memory: vk::DeviceMemory,
    fd: OwnedFd,
    allocation_size: u64,
    memory_type_index: u32,
}

fn export_image(device: &wgpu::hal::vulkan::Device, dims: (u32, u32)) -> Result<Exported, String> {
    let raw = device.raw_device();
    let instance = device.shared_instance().raw_instance();
    let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(HANDLE_TYPE);
    let image = unsafe { raw.create_image(&image_info(dims).push_next(&mut external), None) }
        .map_err(vk_error("vkCreateImage"))?;
    let destroy_image = || unsafe { raw.destroy_image(image, None) };
    let requirements = unsafe { raw.get_image_memory_requirements(image) };
    let types =
        unsafe { instance.get_physical_device_memory_properties(device.raw_physical_device()) };
    let fits = |index: u32, flags: vk::MemoryPropertyFlags| {
        requirements.memory_type_bits & (1 << index) != 0
            && types.memory_types[index as usize]
                .property_flags
                .contains(flags)
    };
    let Some(memory_type_index) = (0..types.memory_type_count)
        .find(|&index| fits(index, vk::MemoryPropertyFlags::DEVICE_LOCAL))
        .or_else(|| {
            (0..types.memory_type_count)
                .find(|&index| fits(index, vk::MemoryPropertyFlags::empty()))
        })
    else {
        destroy_image();
        return Err("no memory type fits the shared image".into());
    };
    let mut export = vk::ExportMemoryAllocateInfo::default().handle_types(HANDLE_TYPE);
    let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
    let allocate = vk::MemoryAllocateInfo::default()
        .allocation_size(requirements.size)
        .memory_type_index(memory_type_index)
        .push_next(&mut export)
        .push_next(&mut dedicated);
    let memory = match unsafe { raw.allocate_memory(&allocate, None) } {
        Ok(memory) => memory,
        Err(error) => {
            destroy_image();
            return Err(format!("vkAllocateMemory: {error}"));
        }
    };
    let release = || unsafe {
        raw.free_memory(memory, None);
        raw.destroy_image(image, None);
    };
    if let Err(error) = unsafe { raw.bind_image_memory(image, memory, 0) } {
        release();
        return Err(format!("vkBindImageMemory: {error}"));
    }
    let fd_fn = ash::khr::external_memory_fd::Device::new(instance, raw);
    let get = vk::MemoryGetFdInfoKHR::default()
        .memory(memory)
        .handle_type(HANDLE_TYPE);
    let fd = match unsafe { fd_fn.get_memory_fd(&get) } {
        Ok(fd) => unsafe { OwnedFd::from_raw_fd(fd) },
        Err(error) => {
            release();
            return Err(format!("vkGetMemoryFdKHR: {error}"));
        }
    };
    Ok(Exported {
        image,
        memory,
        fd,
        allocation_size: requirements.size,
        memory_type_index,
    })
}

fn device_uuid(device: &wgpu::hal::vulkan::Device) -> [u8; 16] {
    let mut ids = vk::PhysicalDeviceIDProperties::default();
    let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut ids);
    unsafe {
        device
            .shared_instance()
            .raw_instance()
            .get_physical_device_properties2(device.raw_physical_device(), &mut properties)
    };
    ids.device_uuid
}

fn supports_linear_targets(device: &wgpu::hal::vulkan::Device) -> bool {
    let properties = unsafe {
        device
            .shared_instance()
            .raw_instance()
            .get_physical_device_format_properties(device.raw_physical_device(), FORMAT)
    };
    properties
        .linear_tiling_features
        .contains(vk::FormatFeatureFlags::COLOR_ATTACHMENT | vk::FormatFeatureFlags::SAMPLED_IMAGE)
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn shared_slot(ctx: &GpuContext, transfers: &Transfers, dims: (u32, u32)) -> Result<Slot, String> {
    let exported = unsafe {
        ctx.device
            .as_hal::<Vulkan, _, _>(|device| export_image(device.ok_or("not Vulkan")?, dims))
    }
    .ok_or("the live chain's device is gone")??;
    let size = wgpu::Extent3d {
        width: dims.0,
        height: dims.1,
        depth_or_array_layers: 1,
    };
    let raw = unsafe {
        ctx.device
            .as_hal::<Vulkan, _, _>(|device| device.map(|device| device.raw_device().clone()))
    }
    .flatten()
    .ok_or("the live chain's device is gone")?;
    let (image, memory) = (exported.image, exported.memory);
    let hal_texture = unsafe {
        wgpu::hal::vulkan::Device::texture_from_raw(
            image,
            &wgpu::hal::TextureDescriptor {
                label: Some("editor-canvas-shared"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::hal::TextureUses::COLOR_TARGET | wgpu::hal::TextureUses::RESOURCE,
                memory_flags: wgpu::hal::MemoryFlags::empty(),
                view_formats: vec![wgpu::TextureFormat::Rgba8UnormSrgb],
            },
            Some(Box::new(move || {
                raw.destroy_image(image, None);
                raw.free_memory(memory, None);
            })),
        )
    };
    let texture = unsafe {
        ctx.device.create_texture_from_hal::<Vulkan>(
            hal_texture,
            &wgpu::TextureDescriptor {
                label: Some("editor-canvas-shared"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[wgpu::TextureFormat::Rgba8UnormSrgb],
            },
        )
    };
    Ok(Slot {
        target: PresentTexture::from_texture(ctx, texture)?,
        id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
        memory_fd: exported.fd,
        allocation_size: exported.allocation_size,
        memory_type_index: exported.memory_type_index,
        value: 0,
        returned: Arc::new(AtomicU64::new(0)),
        acquire: transfers.record(image, true)?,
        release: transfers.record(image, false)?,
    })
}

impl SharedTarget {
    pub fn new(ctx: &GpuContext, dims: (u32, u32)) -> Result<Self, String> {
        let opened = unsafe {
            ctx.device.as_hal::<Vulkan, _, _>(|device| {
                device.map(|device| {
                    (
                        device_uuid(device),
                        supports_linear_targets(device),
                        Transfers::new(device),
                    )
                })
            })
        }
        .flatten()
        .ok_or("the live chain is not running on Vulkan")?;
        let (uuid, linear, transfers) = opened;
        let transfers = transfers?;
        if !linear {
            return Err("the GPU cannot render to linear RGBA8 images".into());
        }
        let slots = (0..SLOTS)
            .map(|_| shared_slot(ctx, &transfers, dims))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            slots,
            transfers,
            dims,
            device_uuid: uuid,
            value: 0,
        })
    }

    /// A slot the chain holds: never handed out, or returned by GPUI after its last frame. `None`
    /// means GPUI holds every slot, which happens only while the window is not drawing; the
    /// caller keeps its model and tries again.
    fn free_slot(&self) -> Option<usize> {
        self.slots
            .iter()
            .position(|slot| slot.value <= slot.returned.load(Ordering::Acquire))
    }

    /// Presents the session's output into a free slot, releases the image for GPUI once the GPU
    /// has finished it, and returns the frame for `Window::paint_shared_texture`. GPUI must
    /// paint every frame it is given: it takes the image over when it first draws the frame.
    pub fn present(
        &mut self,
        ctx: &GpuContext,
        session: &LiveSession,
        final_idx: usize,
        geometry: PresentGeometry,
    ) -> Result<Option<SharedTextureFrame>, String> {
        let Some(index) = self.free_slot() else {
            return Ok(None);
        };
        let slot = &mut self.slots[index];
        if slot.value != 0 {
            // Runs before the present below, which the queue executes in submission order.
            self.transfers.submit(slot.acquire, vk::Fence::null())?;
        }
        slot.target.present(ctx, session, final_idx, geometry)?;
        self.transfers.release_and_wait(slot.release)?;
        let _ = ctx.device.poll(wgpu::Maintain::Poll);
        self.value += 1;
        slot.value = self.value;
        Ok(Some(SharedTextureFrame {
            id: slot.id,
            memory_fd: std::os::fd::AsRawFd::as_raw_fd(&slot.memory_fd),
            allocation_size: slot.allocation_size,
            memory_type_index: slot.memory_type_index,
            width: self.dims.0,
            height: self.dims.1,
            device_uuid: self.device_uuid,
            value: self.value,
            released: slot.returned.clone(),
        }))
    }
}
