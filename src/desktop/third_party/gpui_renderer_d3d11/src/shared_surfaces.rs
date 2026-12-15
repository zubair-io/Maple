//! Draws textures that another D3D device shares with this one (Maple patch,
//! zubair-io/Maple#6519). The producer renders into a shared texture and
//! signals a shared fence; this side waits on that fence on the GPU, samples
//! the texture with the polychrome sprite shaders, and signals a second shared
//! fence once the draw is queued, so the producer knows when it may reuse the
//! texture. Nothing is copied and the CPU never waits.

use std::collections::HashMap;

use anyhow::{Context, Result};
use gpui::{
    AtlasTextureId, AtlasTextureKind, AtlasTile, Bounds, DevicePixels, PaintSurface,
    PolychromeSprite, SharedHandle, Size, TileId, point,
};
use windows::{
    Win32::{
        Foundation::HANDLE,
        Graphics::Direct3D::D3D11_SRV_DIMENSION_TEXTURE2D,
        Graphics::Direct3D11::{
            D3D11_SHADER_RESOURCE_VIEW_DESC, D3D11_SHADER_RESOURCE_VIEW_DESC_0, D3D11_TEX2D_SRV,
            D3D11_TEXTURE2D_DESC, ID3D11Device, ID3D11Device1, ID3D11Device5, ID3D11DeviceContext,
            ID3D11DeviceContext4, ID3D11Fence, ID3D11ShaderResourceView, ID3D11Texture2D,
        },
        Graphics::Dxgi::Common::{
            DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_B8G8R8A8_UNORM,
            DXGI_FORMAT_R8G8B8A8_TYPELESS, DXGI_FORMAT_R8G8B8A8_UNORM,
        },
    },
    core::Interface,
};

/// Opened objects not named by any frame for this many frames are released.
const EVICT_AFTER_FRAMES: u64 = 120;

struct OpenedTexture {
    view: ID3D11ShaderResourceView,
    size: Size<DevicePixels>,
    last_frame: u64,
}

struct OpenedFence {
    fence: ID3D11Fence,
    last_frame: u64,
}

/// Producers that also want sRGB views create typeless textures; the frame
/// holds display-encoded values, so they are sampled as plain UNORM.
fn sampled_format(format: DXGI_FORMAT) -> DXGI_FORMAT {
    match format {
        DXGI_FORMAT_R8G8B8A8_TYPELESS => DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_B8G8R8A8_TYPELESS => DXGI_FORMAT_B8G8R8A8_UNORM,
        other => other,
    }
}

#[derive(Default)]
pub(crate) struct SharedSurfaces {
    textures: HashMap<u64, OpenedTexture>,
    fences: HashMap<u64, OpenedFence>,
    frame: u64,
    /// One instance per scene surface, in scene order, reused across frames.
    sprites: Vec<PolychromeSprite>,
    /// The view to sample for each instance; `None` when opening failed.
    views: Vec<Option<ID3D11ShaderResourceView>>,
    /// `(released fence id, value)` to signal after this frame's draws.
    releases: Vec<(u64, u64)>,
    failed_ids: Vec<u64>,
}

impl SharedSurfaces {
    /// Opens what `surfaces` name, queues a GPU wait for each frame's ready
    /// fence, and returns the sprite instances to upload.
    pub(crate) fn prepare(
        &mut self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        surfaces: &[PaintSurface],
    ) -> &[PolychromeSprite] {
        self.releases.clear();
        self.sprites.clear();
        self.views.clear();
        for surface in surfaces {
            let frame = surface.shared_texture;
            let opened = self
                .open(
                    device,
                    context,
                    frame.texture,
                    frame.ready,
                    frame.released,
                    frame.value,
                )
                .with_context(|| format!("opening shared texture {}", frame.texture.id));
            let (view, size) = match opened {
                Ok(opened) => opened,
                Err(error) => {
                    if !self.failed_ids.contains(&frame.texture.id) {
                        self.failed_ids.push(frame.texture.id);
                        log::error!("{error:#}");
                    }
                    (None, Size::default())
                }
            };
            self.views.push(view);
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

    /// The view for the scene surface at `index` this frame, if it opened.
    pub(crate) fn view(&self, index: usize) -> Option<ID3D11ShaderResourceView> {
        self.views.get(index).cloned().flatten()
    }

    fn open(
        &mut self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        texture: SharedHandle,
        ready: SharedHandle,
        released: SharedHandle,
        value: u64,
    ) -> Result<(Option<ID3D11ShaderResourceView>, Size<DevicePixels>)> {
        let frame = self.frame;
        if !self.textures.contains_key(&texture.id) {
            let device1: ID3D11Device1 = device.cast()?;
            let shared: ID3D11Texture2D =
                unsafe { device1.OpenSharedResource1(HANDLE(texture.handle as _)) }?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            unsafe { shared.GetDesc(&mut desc) };
            let view_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
                Format: sampled_format(desc.Format),
                ViewDimension: D3D11_SRV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_SRV {
                        MostDetailedMip: 0,
                        MipLevels: 1,
                    },
                },
            };
            let mut view = None;
            unsafe { device.CreateShaderResourceView(&shared, Some(&view_desc), Some(&mut view)) }?;
            self.textures.insert(
                texture.id,
                OpenedTexture {
                    view: view.context("shared texture has no shader view")?,
                    size: Size {
                        width: DevicePixels(desc.Width as i32),
                        height: DevicePixels(desc.Height as i32),
                    },
                    last_frame: frame,
                },
            );
        }
        for fence in [ready, released] {
            if !self.fences.contains_key(&fence.id) {
                let device5: ID3D11Device5 = device.cast()?;
                let mut opened: Option<ID3D11Fence> = None;
                unsafe { device5.OpenSharedFence(HANDLE(fence.handle as _), &mut opened) }?;
                self.fences.insert(
                    fence.id,
                    OpenedFence {
                        fence: opened.context("shared fence did not open")?,
                        last_frame: frame,
                    },
                );
            }
            if let Some(opened) = self.fences.get_mut(&fence.id) {
                opened.last_frame = frame;
            }
        }
        let context4: ID3D11DeviceContext4 = context.cast()?;
        unsafe { context4.Wait(&self.fences[&ready.id].fence, value) }?;
        self.releases.push((released.id, value));
        let opened = self
            .textures
            .get_mut(&texture.id)
            .context("shared texture cache entry missing")?;
        opened.last_frame = frame;
        Ok((Some(opened.view.clone()), opened.size))
    }

    /// Signals every drawn frame's released fence, after the frame's draw
    /// commands, then drops objects no recent frame has named. Runs for every
    /// rendered frame, with or without surfaces, so unused objects age out.
    pub(crate) fn finish_frame(&mut self, context: &ID3D11DeviceContext) -> Result<()> {
        if !self.releases.is_empty() {
            let context4: ID3D11DeviceContext4 = context.cast()?;
            for (fence_id, value) in self.releases.drain(..) {
                if let Some(opened) = self.fences.get(&fence_id) {
                    unsafe { context4.Signal(&opened.fence, value) }?;
                }
            }
        }
        self.views.clear();
        let frame = self.frame;
        self.textures
            .retain(|_, opened| frame - opened.last_frame < EVICT_AFTER_FRAMES);
        self.fences
            .retain(|_, opened| frame - opened.last_frame < EVICT_AFTER_FRAMES);
        self.frame += 1;
        Ok(())
    }

    /// Everything opened belongs to the old device.
    pub(crate) fn clear(&mut self) {
        self.textures.clear();
        self.fences.clear();
        self.releases.clear();
        self.views.clear();
    }
}
