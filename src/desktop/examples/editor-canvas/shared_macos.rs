//! Zero-copy canvas on macOS (#6518), through the editor's surfaces (#6533).
use maple_desktop::editor::surface;
use raw_gpu::{GpuContext, LiveSession, PresentGeometry};

pub use surface::Surface as Frame;

pub fn paint(window: &mut gpui::Window, bounds: gpui::Bounds<gpui::Pixels>, frame: Frame) {
    frame.paint(window, bounds);
}

pub struct SharedTarget(surface::SharedTarget);

impl SharedTarget {
    pub fn new(ctx: &GpuContext, dims: (u32, u32)) -> Result<Self, String> {
        surface::SharedTarget::new(ctx, dims).map(Self)
    }

    pub fn present(
        &mut self,
        ctx: &GpuContext,
        session: &LiveSession,
        final_idx: usize,
        geometry: PresentGeometry,
    ) -> Result<Option<Frame>, String> {
        self.0
            .present(ctx, |target| {
                target.present(ctx, session, final_idx, geometry)
            })
            .map(Some)
    }
}
