//! Zero-copy canvas on Windows (#6519): the live chain presents into D3D12 textures that GPUI's
//! D3D11 renderer opens by NT handle and draws in the scene, synchronised by two shared fences.
//!
//! The chain's device and GPUI's must sit on the same adapter. GPUI uses the first DXGI adapter
//! that creates a D3D11 device, so [`SharedTarget::new`] refuses any other adapter and the caller
//! keeps the copy-back path.
use std::sync::atomic::{AtomicU64, Ordering};

use gpui::{SharedHandle, SharedTextureFrame};
use raw_gpu::{GpuContext, LiveSession, PresentGeometry, PresentTexture};
use wgpu::hal::api::Dx12;
use windows::Win32::{
    Foundation::{CloseHandle, GENERIC_ALL, HANDLE, LUID},
    Graphics::{
        Direct3D12::{
            ID3D12Device, ID3D12Fence, ID3D12Resource, D3D12_FENCE_FLAG_SHARED,
            D3D12_HEAP_FLAG_SHARED, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_DESC, D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS,
            D3D12_RESOURCE_STATE_COMMON, D3D12_TEXTURE_LAYOUT_UNKNOWN,
        },
        Dxgi::{
            Common::{DXGI_FORMAT_R8G8B8A8_TYPELESS, DXGI_SAMPLE_DESC},
            CreateDXGIFactory1, IDXGIFactory1,
        },
    },
};

/// One frame for [`paint`].
pub type Frame = SharedTextureFrame;

pub fn paint(window: &mut gpui::Window, bounds: gpui::Bounds<gpui::Pixels>, frame: Frame) {
    window.paint_shared_texture(bounds, frame);
}

/// Three slots: GPUI may still be drawing one while the newest waits to be drawn.
const SLOTS: usize = 3;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// An NT handle this process owns, closed on drop.
struct OwnedHandle {
    id: u64,
    handle: HANDLE,
}

impl OwnedHandle {
    fn shared(&self) -> SharedHandle {
        SharedHandle {
            id: self.id,
            handle: self.handle.0 as usize,
        }
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

struct Slot {
    target: PresentTexture,
    handle: OwnedHandle,
    value: u64,
}

pub struct SharedTarget {
    slots: Vec<Slot>,
    ready: ID3D12Fence,
    ready_handle: OwnedHandle,
    released: ID3D12Fence,
    released_handle: OwnedHandle,
    value: u64,
}

fn error(context: &str, error: windows::core::Error) -> String {
    format!("{context}: {error}")
}

/// GPUI's adapter: the first one DXGI lists that can run D3D11, which is adapter 0 on every
/// machine that can open a GPUI window at all.
fn gpui_adapter_luid() -> Result<LUID, String> {
    let factory: IDXGIFactory1 =
        unsafe { CreateDXGIFactory1() }.map_err(|e| error("CreateDXGIFactory1", e))?;
    let adapter = unsafe { factory.EnumAdapters1(0) }.map_err(|e| error("EnumAdapters1", e))?;
    let desc = unsafe { adapter.GetDesc1() }.map_err(|e| error("GetDesc1", e))?;
    Ok(desc.AdapterLuid)
}

fn with_device<R>(
    ctx: &GpuContext,
    run: impl FnOnce(&wgpu::hal::dx12::Device) -> Result<R, String>,
) -> Result<R, String> {
    unsafe {
        ctx.device.as_hal::<Dx12, _, _>(|device| {
            run(device.ok_or("the live chain is not running on D3D12")?)
        })
    }
    .ok_or_else(|| "the live chain's device is gone".to_string())?
}

fn chain_adapter_luid(ctx: &GpuContext) -> Result<LUID, String> {
    unsafe {
        ctx.adapter.as_hal::<Dx12, _, _>(|adapter| {
            let adapter = adapter.ok_or("the live chain is not running on D3D12")?;
            let desc = adapter
                .raw_adapter()
                .GetDesc1()
                .map_err(|e| error("GetDesc1", e))?;
            Ok(desc.AdapterLuid)
        })
    }
}

fn shared_fence(device: &ID3D12Device) -> Result<(ID3D12Fence, OwnedHandle), String> {
    let fence: ID3D12Fence = unsafe { device.CreateFence(0, D3D12_FENCE_FLAG_SHARED) }
        .map_err(|e| error("CreateFence", e))?;
    let handle = unsafe { device.CreateSharedHandle(&fence, None, GENERIC_ALL.0, None) }
        .map_err(|e| error("CreateSharedHandle(fence)", e))?;
    Ok((
        fence,
        OwnedHandle {
            id: next_id(),
            handle,
        },
    ))
}

fn shared_slot(ctx: &GpuContext, dims: (u32, u32)) -> Result<Slot, String> {
    let (resource, handle) = with_device(ctx, |device| {
        let raw = device.raw_device();
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: u64::from(dims.0),
            Height: dims.1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            // Typeless so the chain can also take the sRGB view PresentTexture keeps.
            Format: DXGI_FORMAT_R8G8B8A8_TYPELESS,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            // Simultaneous access decays the texture to COMMON after each submit, which is the
            // state D3D11 needs to sample it.
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
                | D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS,
        };
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        };
        let mut resource: Option<ID3D12Resource> = None;
        unsafe {
            raw.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_SHARED,
                &desc,
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut resource,
            )
        }
        .map_err(|e| error("CreateCommittedResource", e))?;
        let resource = resource.ok_or("CreateCommittedResource returned nothing")?;
        let handle = unsafe { raw.CreateSharedHandle(&resource, None, GENERIC_ALL.0, None) }
            .map_err(|e| error("CreateSharedHandle(texture)", e))?;
        Ok((resource, handle))
    })?;
    let handle = OwnedHandle {
        id: next_id(),
        handle,
    };
    let size = wgpu::Extent3d {
        width: dims.0,
        height: dims.1,
        depth_or_array_layers: 1,
    };
    let hal_texture = unsafe {
        wgpu::hal::dx12::Device::texture_from_raw(
            resource,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureDimension::D2,
            size,
            1,
            1,
        )
    };
    let texture = unsafe {
        ctx.device.create_texture_from_hal::<Dx12>(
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
        handle,
        value: 0,
    })
}

impl SharedTarget {
    pub fn new(ctx: &GpuContext, dims: (u32, u32)) -> Result<Self, String> {
        let (chain, gpui) = (chain_adapter_luid(ctx)?, gpui_adapter_luid()?);
        if (chain.HighPart, chain.LowPart) != (gpui.HighPart, gpui.LowPart) {
            return Err("the live chain and GPUI run on different adapters".into());
        }
        let ((ready, ready_handle), (released, released_handle)) = with_device(ctx, |device| {
            let raw = device.raw_device();
            Ok((shared_fence(raw)?, shared_fence(raw)?))
        })?;
        let slots = (0..SLOTS)
            .map(|_| shared_slot(ctx, dims))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            slots,
            ready,
            ready_handle,
            released,
            released_handle,
            value: 0,
        })
    }

    /// A slot GPUI is done with: unused, or holding a frame older than one GPUI has finished
    /// drawing. GPUI's draws complete in order and the window only ever moves to newer frames, so
    /// it will not sample that slot again. `None` means every slot is still in use, which happens
    /// only while the window is not drawing; the caller keeps its model and tries again.
    fn free_slot(&self) -> Option<usize> {
        let drawn = unsafe { self.released.GetCompletedValue() };
        (0..self.slots.len())
            .find(|&index| self.slots[index].value == 0 || self.slots[index].value < drawn)
    }

    /// Presents the session's output into a free slot and returns the frame for
    /// `Window::paint_shared_texture`. GPUI waits on the GPU for the chain, so nothing here blocks.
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
        self.slots[index]
            .target
            .present(ctx, session, final_idx, geometry)?;
        self.value += 1;
        let value = self.value;
        with_device(ctx, |device| {
            unsafe { device.raw_queue().Signal(&self.ready, value) }
                .map_err(|e| error("ID3D12CommandQueue::Signal", e))
        })?;
        self.slots[index].value = value;
        Ok(Some(SharedTextureFrame {
            texture: self.slots[index].handle.shared(),
            ready: self.ready_handle.shared(),
            released: self.released_handle.shared(),
            value,
        }))
    }
}

// The fences are only touched through D3D12's thread-safe interfaces.
unsafe impl Send for SharedTarget {}
