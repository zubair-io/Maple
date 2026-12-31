//! Scope readback for [`LiveSession`] (#3272, #3251): the histogram buffer,
//! the RGB8 snapshot buffer, a pair of `MAP_READ` staging buffers each
//! holding both, and native readback APIs. [`LiveSession::poll_scope_stats`]
//! never waits for a submission; the legacy previous-tick API may wait.
//! Sibling file so `live_session.rs`
//! stays under the 600-line budget.
//!
//! ## Why one tick late
//!
//! `map_async` doesn't resolve inside the same tick it's requested — the
//! device needs to actually finish the copy first, and `LiveSession` never
//! blocks a render on that (the whole point of the live path is a bounded
//! per-tick cost). So each render REQUESTS a map for the sample it just
//! produced, and [`LiveSession::take_scope_stats`] reads the PREVIOUS tick's
//! map, waiting for its submission if necessary. Two staging slots, alternating,
//! is what lets tick N's request and tick N-1's map coexist without either
//! blocking the other: while slot A is still mapping (or waiting to be
//! read), slot B is free to receive tick N's copy.

use super::LiveSession;
use crate::context::GpuContext;
use crate::scope::{
    encode_snapshot, snapshot_dims, unpack_scope, ScopeStats, SCOPE_HIST_BYTE_LEN,
    SCOPE_SNAPSHOT_BYTE_LEN, SCOPE_STAGING_BYTE_LEN,
};
use futures_channel::oneshot;
use std::cell::{Cell, RefCell};

/// Session-owned scope state. `Cell`/`RefCell` because every render method
/// takes `&self` (the session is single-threaded around the GPU, like every
/// other `LiveSession` buffer).
pub(super) struct ScopeBuffers {
    hist: wgpu::Buffer,
    /// The packed-RGB8 snapshot (#3251), `snapshot_dims` cells of it used.
    snap: wgpu::Buffer,
    /// Fixed for the session: `snapshot_dims(image dims)`.
    snapshot_dims: (u32, u32),
    /// Bytes of each staging slot actually written per tick — the histogram
    /// words plus the used snapshot words — so the map covers no more.
    used_len: u64,
    staging: [wgpu::Buffer; 2],
    /// Which staging slot the NEXT tick's copy lands in.
    slot: Cell<usize>,
    /// Per slot: the frame number tagging the pending `map_async`, the
    /// submission that produced it, and its receiver. `None` = nothing
    /// pending in that slot.
    pending: RefCell<[Option<PendingMap>; 2]>,
    frame: Cell<u64>,
}

/// One in-flight staging map: the frame it tags, the submission whose
/// completion makes it readable, and the `map_async` receiver.
type PendingMap = (
    u64,
    wgpu::SubmissionIndex,
    oneshot::Receiver<Result<(), wgpu::BufferAsyncError>>,
);

impl ScopeBuffers {
    pub(super) fn release(&self) {
        *self.pending.borrow_mut() = [None, None];
        for buffer in [&self.hist, &self.snap].into_iter().chain(&self.staging) {
            buffer.destroy();
        }
    }

    pub(super) fn new(ctx: &GpuContext, dims: (u32, u32)) -> Self {
        let hist = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("live-scope-hist"),
            size: SCOPE_HIST_BYTE_LEN,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let snap = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("live-scope-snapshot"),
            size: SCOPE_SNAPSHOT_BYTE_LEN,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let staging = [0, 1].map(|i| {
            ctx.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(if i == 0 {
                    "live-scope-staging-a"
                } else {
                    "live-scope-staging-b"
                }),
                size: SCOPE_STAGING_BYTE_LEN,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        });
        let snapshot_dims = snapshot_dims(dims.0, dims.1);
        let used_len =
            SCOPE_HIST_BYTE_LEN + (snapshot_dims.0 as u64) * (snapshot_dims.1 as u64) * 4;
        Self {
            hist,
            snap,
            snapshot_dims,
            used_len,
            staging,
            slot: Cell::new(0),
            pending: RefCell::new([None, None]),
            frame: Cell::new(0),
        }
    }
}

impl LiveSession {
    /// Poll either completed scope slot without waiting for GPU work (#3885).
    /// Unlike the legacy previous-tick API, this can deliver the final edit's
    /// sample without submitting another render just to advance the slots.
    /// The host serializes access and drops frames older than its last sample.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn poll_scope_stats(&self, ctx: &GpuContext) -> Option<ScopeStats> {
        ctx.device.poll(wgpu::Maintain::Poll);
        let s = &self.scope;
        let mut pending = s.pending.borrow_mut();
        let newest = 1 - s.slot.get();
        let mut result = None;
        for slot in [newest, 1 - newest] {
            let Some((frame, submission, mut rx)) = pending[slot].take() else {
                continue;
            };
            match rx.try_recv() {
                Ok(Some(Ok(()))) => {
                    let buffer = &s.staging[slot];
                    if result.is_none() {
                        let words: Vec<u32> =
                            bytemuck::cast_slice(&buffer.slice(..s.used_len).get_mapped_range())
                                .to_vec();
                        result = Some(unpack_scope(&words, frame, s.snapshot_dims));
                    }
                    buffer.unmap();
                }
                Ok(None) => pending[slot] = Some((frame, submission, rx)),
                _ => s.staging[slot].unmap(),
            }
        }
        result
    }

    /// Called by the chain encoders AFTER the chain passes are encoded and
    /// BEFORE submit: histogram `chain_buf`, downsample it into the snapshot
    /// (#3251), copy both into this tick's staging slot. The map is
    /// requested right after the caller's submit, via
    /// [`Self::scope_after_submit`].
    pub(super) fn encode_scope(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        chain_buf: &wgpu::Buffer,
        use_alpha: bool,
    ) {
        let dims = self.image.dims();
        let s = &self.scope;
        crate::scope::encode_vectorscope(
            ctx,
            encoder,
            chain_buf,
            &s.hist,
            dims.0 * dims.1,
            use_alpha,
        );
        let (dw, dh) = encode_snapshot(ctx, encoder, chain_buf, &s.snap, dims);
        let slot = s.slot.get();
        // Drop any unread map from two ticks ago BEFORE recording the copy into
        // this slot (#4732) — waiting until `scope_after_submit` leaves the
        // buffer mapped or pending-map during `queue.submit`, which triggers a
        // wgpu "buffer still mapped" validation error after 3+ unpolled renders.
        if s.pending.borrow_mut()[slot].take().is_some() {
            s.staging[slot].unmap();
        }
        let staging = &s.staging[slot];
        encoder.copy_buffer_to_buffer(&s.hist, 0, staging, 0, SCOPE_HIST_BYTE_LEN);
        let snap_len = (dw as u64) * (dh as u64) * 4;
        if snap_len > 0 {
            encoder.copy_buffer_to_buffer(&s.snap, 0, staging, SCOPE_HIST_BYTE_LEN, snap_len);
        }
    }

    /// Request the async map of this tick's staging slot and advance the slot.
    /// A slot whose previous map was never taken is dropped in [`Self::encode_scope`]
    /// before the copy is recorded (#4732) and guarded again here.
    pub(super) fn scope_after_submit(&self, submission: wgpu::SubmissionIndex) {
        let s = &self.scope;
        let slot = s.slot.get();
        let frame = s.frame.get() + 1;
        s.frame.set(frame);
        let mut pending = s.pending.borrow_mut();
        if pending[slot].take().is_some() {
            s.staging[slot].unmap();
        }
        let (tx, rx) = oneshot::channel();
        s.staging[slot]
            .slice(..s.used_len)
            .map_async(wgpu::MapMode::Read, move |res| {
                let _ = tx.send(res);
            });
        pending[slot] = Some((frame, submission, rx));
        s.slot.set(1 - slot);
    }

    /// Legacy previous-tick readback: waits for that slot's GPU submission,
    /// then checks its map receiver. Use `poll_scope_stats` for nonblocking
    /// native polling, including delivery after the final edit.
    /// Returns `None` when the previous slot has no pending sample.
    ///
    /// Reads slot `s.slot.get()` — NOT the slot the most recent
    /// [`Self::scope_after_submit`] call just wrote to (that one is `1 -
    /// s.slot.get()`, since that call flips the slot after writing). The
    /// point of alternating slots is to give a request a WHOLE tick's worth
    /// of wall-clock time before anything checks it — reading the
    /// just-written slot instead would check a map that was requested
    /// moments ago and is essentially never done yet, making this always
    /// return `None` under realistic timing.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn take_scope_stats(&self, ctx: &GpuContext) -> Option<ScopeStats> {
        let s = &self.scope;
        let prev = s.slot.get();
        let mut pending = s.pending.borrow_mut();
        let (frame, submission, mut rx) = pending[prev].take()?;
        // Wait for the submission that PRODUCED this map — the previous
        // tick's, a whole present ago — not for everything in flight. On the
        // present path nothing else ever waits on the device (the readback
        // path does, which is why the race only showed up on screen, #3387):
        // a non-blocking poll here saw the map "still in flight" every single
        // tick, and the slot reuse below then dropped it, so no sample ever
        // reached the HUD after the open sequence's own blocking readbacks
        // stopped flushing callbacks for it. Bounded by that one submission's
        // remaining work, which is normally already zero.
        ctx.device
            .poll(wgpu::Maintain::wait_for(submission.clone()));
        match rx.try_recv() {
            Ok(Some(Ok(()))) => {
                let buf = &s.staging[prev];
                let words: Vec<u32> =
                    bytemuck::cast_slice(&buf.slice(..s.used_len).get_mapped_range()).to_vec();
                buf.unmap();
                Some(unpack_scope(&words, frame, s.snapshot_dims))
            }
            Ok(None) => {
                // Still in flight — put it back so the next call can retry.
                pending[prev] = Some((frame, submission, rx));
                None
            }
            _ => None, // channel dropped, or the map itself errored: skip this sample
        }
    }
}
