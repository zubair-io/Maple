use super::LiveSession;
use crate::context::GpuContext;

/// Explicit release, for hosts whose GPU buffers otherwise wait for a garbage
/// collector (#6933): in a browser, dropping a buffer only drops its JS
/// wrapper. Work already submitted still completes.
impl LiveSession {
    /// Destroy the buffers pooled for this session's stages, most of what it
    /// holds. The session stays usable: its next render pools them again.
    pub fn release_working_buffers(&self, ctx: &GpuContext) {
        self.haze.release(ctx);
        ctx.frame_pool.borrow_mut().release_owner(&self.pool_owner);
    }

    /// Destroy every buffer this session holds. Call it only right before
    /// dropping the session: a later render fails.
    pub fn release(&self, ctx: &GpuContext) {
        self.release_working_buffers(ctx);
        self.cut.release();
        self.scope.release();
        let own = [
            &self.image.buffer,
            &self.dither_out,
            &self.readback,
            &self.airlight_staging,
        ];
        own.into_iter()
            .chain(&self.ping_pong)
            .for_each(wgpu::Buffer::destroy);
    }
}
