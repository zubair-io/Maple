//! The editor's zero-copy canvas on macOS (#6533): the develop chain presents into
//! IOSurface-backed BGRA8 Metal textures, and GPUI's Metal renderer draws the same
//! IOSurfaces as window surfaces, with no readback and no image upload.
//!
//! raw-gpu (wgpu 23, metal-rs) and GPUI (objc2-metal) each hold their own `MTLDevice` handle on the
//! one GPU; an IOSurface is shared memory, so both can use it without a copy. Metal does not order
//! work across command queues, so a frame is handed out only once the chain's GPU work on it has
//! completed: the render worker waits for that, the UI thread never does. GPUI raises the frame's
//! release counter once a command buffer that drew it has completed, and a slot is reused only after
//! a newer frame has been released.
use std::{
    ptr::NonNull,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

use gpui::SurfaceRelease;
use metal::foreign_types::ForeignType;
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained, CFString, CFType};
use objc2_core_video::{
    kCVPixelBufferIOSurfacePropertiesKey, kCVPixelBufferMetalCompatibilityKey,
    kCVPixelFormatType_32BGRA, kCVReturnSuccess, CVPixelBuffer, CVPixelBufferCreate,
    CVPixelBufferGetIOSurface,
};
use objc2_metal::{
    MTLDevice, MTLPixelFormat, MTLStorageMode, MTLTextureDescriptor, MTLTextureUsage,
};
use raw_gpu::{GpuContext, PresentTexture};
use wgpu::hal::api::Metal;

/// Three slots: GPUI may still be drawing one while the newest waits to be drawn.
const SLOTS: usize = 3;

/// One frame for [`Surface::paint`]: the IOSurface's pixel buffer and when GPUI is done with it.
#[derive(Clone, Debug)]
pub struct Surface {
    buffer: CFRetained<CVPixelBuffer>,
    release: SurfaceRelease,
}

impl Surface {
    /// Fills its parent with the `dims`-sized frame, fitted as `ObjectFit::Contain`.
    pub fn element(self, dims: (u32, u32)) -> gpui::AnyElement {
        use gpui::{IntoElement, Styled};
        gpui::canvas(
            |_, _, _| {},
            move |bounds, _, window, _| self.paint(window, contain(bounds, dims)),
        )
        .size_full()
        .into_any_element()
    }

    pub fn paint(&self, window: &mut gpui::Window, bounds: gpui::Bounds<gpui::Pixels>) {
        window.paint_shared_surface(bounds, self.buffer.clone(), self.release.clone());
    }
}

/// `ObjectFit::Contain` for a `dims`-sized frame painted outside `img`.
fn contain(bounds: gpui::Bounds<gpui::Pixels>, dims: (u32, u32)) -> gpui::Bounds<gpui::Pixels> {
    let scale =
        (bounds.size.width / dims.0.max(1) as f32).min(bounds.size.height / dims.1.max(1) as f32);
    let fitted = gpui::size(dims.0 as f32 * scale, dims.1 as f32 * scale);
    gpui::Bounds {
        origin: gpui::point(
            bounds.origin.x + (bounds.size.width - fitted.width) / 2.0,
            bounds.origin.y + (bounds.size.height - fitted.height) / 2.0,
        ),
        size: fitted,
    }
}

struct Slot {
    // Declared before `buffer` so the texture over the IOSurface drops first.
    target: PresentTexture,
    buffer: CFRetained<CVPixelBuffer>,
    value: u64,
}

pub struct SharedTarget {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    slots: Vec<Slot>,
    released: Arc<AtomicU64>,
    value: u64,
}

/// An IOSurface-backed, Metal-compatible BGRA pixel buffer.
fn pixel_buffer(dims: (u32, u32)) -> Result<CFRetained<CVPixelBuffer>, String> {
    // SAFETY: The keys are CoreVideo's constant strings.
    let (iosurface_key, metal_key) = unsafe {
        (
            kCVPixelBufferIOSurfacePropertiesKey,
            kCVPixelBufferMetalCompatibilityKey,
        )
    };
    let empty = CFDictionary::<CFString, CFType>::from_slices(&[], &[]);
    let attributes = CFDictionary::<CFString, CFType>::from_slices(
        &[iosurface_key, metal_key],
        &[empty.as_ref(), CFBoolean::new(true).as_ref()],
    );
    let mut buffer: *mut CVPixelBuffer = std::ptr::null_mut();
    // SAFETY: The attributes dictionary is live and the output pointer is writable.
    let status = unsafe {
        CVPixelBufferCreate(
            None,
            dims.0 as usize,
            dims.1 as usize,
            kCVPixelFormatType_32BGRA,
            Some(attributes.as_opaque()),
            NonNull::from(&mut buffer),
        )
    };
    if status != kCVReturnSuccess {
        return Err(format!("CVPixelBufferCreate: status {status}"));
    }
    let buffer = NonNull::new(buffer).ok_or("CVPixelBufferCreate returned nothing")?;
    // SAFETY: A successful create hands over a +1 reference.
    Ok(unsafe { CFRetained::from_raw(buffer) })
}

/// The chain's `MTLDevice`, as objc2 sees it.
fn chain_device(ctx: &GpuContext) -> Result<Retained<ProtocolObject<dyn MTLDevice>>, String> {
    unsafe {
        ctx.device.as_hal::<Metal, _, _>(|device| {
            let device = device.ok_or("the live chain is not running on Metal")?;
            let raw = device.raw_device().lock();
            let pointer = raw.as_ptr().cast::<ProtocolObject<dyn MTLDevice>>();
            Retained::retain(pointer).ok_or_else(|| "the chain's MTLDevice is null".to_string())
        })
    }
    .ok_or_else(|| "the live chain's device is gone".to_string())?
}

fn shared_slot(
    ctx: &GpuContext,
    device: &ProtocolObject<dyn MTLDevice>,
    dims: (u32, u32),
) -> Result<Slot, String> {
    let buffer = pixel_buffer(dims)?;
    let surface =
        CVPixelBufferGetIOSurface(Some(&buffer)).ok_or("the pixel buffer has no IOSurface")?;
    // SAFETY: Plain property setters on a fresh descriptor.
    let descriptor = unsafe {
        let descriptor =
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                MTLPixelFormat::BGRA8Unorm,
                dims.0 as usize,
                dims.1 as usize,
                false,
            );
        descriptor.setUsage(
            MTLTextureUsage::RenderTarget
                | MTLTextureUsage::ShaderRead
                | MTLTextureUsage::PixelFormatView,
        );
        descriptor.setStorageMode(MTLStorageMode::Shared);
        descriptor
    };
    let texture = device
        .newTextureWithDescriptor_iosurface_plane(&descriptor, &surface, 0)
        .ok_or("newTextureWithDescriptor:iosurface:plane: failed")?;
    // SAFETY: The +1 reference moves from objc2's `Retained` into metal-rs's owned `Texture`.
    let raw = unsafe {
        metal::Texture::from_ptr(Retained::into_raw(texture).cast::<metal::MTLTexture>())
    };
    let size = wgpu::Extent3d {
        width: dims.0,
        height: dims.1,
        depth_or_array_layers: 1,
    };
    let hal_texture = unsafe {
        wgpu::hal::metal::Device::texture_from_raw(
            raw,
            wgpu::TextureFormat::Bgra8Unorm,
            metal::MTLTextureType::D2,
            1,
            1,
            wgpu::hal::CopyExtent {
                width: dims.0,
                height: dims.1,
                depth: 1,
            },
        )
    };
    let texture = unsafe {
        ctx.device.create_texture_from_hal::<Metal>(
            hal_texture,
            &wgpu::TextureDescriptor {
                label: Some("editor-iosurface"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Bgra8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[wgpu::TextureFormat::Bgra8UnormSrgb],
            },
        )
    };
    Ok(Slot {
        target: PresentTexture::from_texture(ctx, texture)?,
        buffer,
        value: 0,
    })
}

impl SharedTarget {
    pub fn new(ctx: &GpuContext, dims: (u32, u32)) -> Result<Self, String> {
        let device = chain_device(ctx)?;
        let slots = (0..SLOTS)
            .map(|_| shared_slot(ctx, &device, dims))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            device,
            slots,
            released: Arc::new(AtomicU64::new(0)),
            value: 0,
        })
    }

    /// A slot GPUI is done with: unused, or holding a frame older than one GPUI has finished
    /// drawing. The window only ever moves to newer frames, so it will not draw that slot again.
    /// Strictly older: the window may still redraw the frame it last drew.
    fn free_slot(&self) -> Option<usize> {
        let drawn = self.released.load(Ordering::Acquire);
        (0..self.slots.len())
            .find(|&index| self.slots[index].value == 0 || self.slots[index].value < drawn)
    }

    /// A slot to present into. When none is free, the oldest gets a new pixel buffer:
    /// a frame handed out but never drawn (the editor took a newer one first) never
    /// releases its slot, so waiting for one could pin every slot for good. The old
    /// buffer lives on as long as anything still holds its frame.
    fn slot(&mut self, ctx: &GpuContext) -> Result<usize, String> {
        if let Some(index) = self.free_slot() {
            return Ok(index);
        }
        let oldest = (0..self.slots.len())
            .min_by_key(|&index| self.slots[index].value)
            .expect("a target has slots");
        self.slots[oldest] = shared_slot(ctx, &self.device, self.dims())?;
        Ok(oldest)
    }

    pub fn dims(&self) -> (u32, u32) {
        self.slots[0].target.dims()
    }

    /// `present` draws into a free slot's texture, then this waits for the chain's GPU work.
    pub fn present(
        &mut self,
        ctx: &GpuContext,
        present: impl FnOnce(&PresentTexture) -> Result<(), String>,
    ) -> Result<Surface, String> {
        let index = self.slot(ctx)?;
        present(&self.slots[index].target)?;
        // GPUI samples on its own queue, which Metal does not order after the chain's.
        let _ = ctx.device.poll(wgpu::Maintain::Wait);
        self.value += 1;
        self.slots[index].value = self.value;
        Ok(Surface {
            buffer: self.slots[index].buffer.clone(),
            release: SurfaceRelease {
                value: self.value,
                released: self.released.clone(),
            },
        })
    }
}

// The pixel buffers are immutable handles; their pixels are only written by the chain's GPU work
// on frames GPUI has released.
unsafe impl Send for SharedTarget {}
unsafe impl Send for Surface {}
