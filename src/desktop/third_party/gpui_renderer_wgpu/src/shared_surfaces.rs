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
        Arc,
        atomic::{AtomicU64, Ordering},
    },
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
    /// Frames drawn this frame, reported once the GPU has finished drawing.
    releases: Vec<(Arc<AtomicU64>, u64)>,
    failed_ids: Vec<u64>,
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

    /// Reports this frame's drawn values once the queue has finished the work
    /// submitted so far, then drops images no recent frame has named. Runs for
    /// every rendered frame, with or without surfaces, so unused images age out.
    pub(crate) fn finish_frame(&mut self, queue: &wgpu::Queue) {
        if !self.releases.is_empty() {
            let releases = std::mem::take(&mut self.releases);
            queue.on_submitted_work_done(move || {
                for (released, value) in releases {
                    released.fetch_max(value, Ordering::Release);
                }
            });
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
            instance.get_physical_device_properties2(
                hal_device.raw_physical_device(),
                &mut properties,
            )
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
