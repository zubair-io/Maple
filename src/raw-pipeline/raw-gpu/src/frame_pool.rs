//! `FramePool` — the dims/signature-keyed GPU-resource pool behind the live
//! render loop's zero-allocation invariant (epic #925, P4b-core / #1027).
//!
//! CLAUDE.md: "If a new feature adds allocation inside the render loop, it does
//! not ship." A second render at the same dims must allocate **zero** new GPU
//! buffers / bind groups. The pool makes that reachable: every per-dispatch
//! resource (the params uniform, the bind group, and a pass's scratch planes)
//! is created on the FIRST render of a given chain shape and **reused** on every
//! subsequent render of that shape.
//!
//! ## The signature key (the correctness landmine)
//!
//! A cached bind group references specific buffers and is built for one
//! pipeline's layout. Keying the cache by dispatch-sequence-index ALONE is
//! latently wrong: the instant a slider crosses a gating threshold (dehaze 0→0.5
//! — the whole point of the C1 gate), the pass set changes, dispatch *i* is now a
//! different kernel, and `cache[i]` would bind the wrong buffers / wrong layout.
//!
//! So the cache is keyed by the chain **signature** — the SESSION identity + the
//! active-stage set + dims + anything that changes the dispatch COUNT
//! (capture-sharpening's iterations). Within a fixed signature the dispatch
//! sequence and its bindings are identical, so sequence-indexed reuse is valid;
//! a signature change lands in a fresh bucket (allocating once for the new
//! shape, zero thereafter). Param *values* don't change the signature — only
//! the uniform CONTENTS — so a normal slider drag (same active set) stays
//! bounded: unchanged uniform bytes skip `queue.write_buffer` and its backend
//! staging allocation. Changed bytes upload into the existing buffer while
//! every bind group referencing that buffer is reused. The signature is computed by
//! [`crate::live_chain::chain_signature`], single-sourced with the gating
//! predicates so it can't drift from which passes `build_live_chain` pushes.
//!
//! The session-identity component (#1929) exists because [`GpuContext`] — and
//! therefore this pool — can be shared PROCESS-WIDE across more than one live
//! session (Apple's `GpuShared` static). Without it, two sessions with the same
//! dims/active-mask would collide in the SAME bucket and could end up bound to
//! each other's ping-pong buffers; see `chain_signature`'s doc for the full
//! scenario.
//!
//! ## Arc, not Clone
//!
//! `wgpu::Buffer` / `BindGroup` are not `Clone` in wgpu 23 (the Arc-wrapping that
//! made them Clone landed in wgpu 24, and the 23 pin is load-bearing for the
//! `downlevel_defaults` ≤4-storage constraints). So the pool owns
//! [`std::sync::Arc`]`<wgpu::Buffer>` / `Arc<wgpu::BindGroup>` and hands out Arc
//! clones (a refcount bump, NOT a GPU allocation). `Arc` (not `Rc`) keeps
//! [`GpuContext`] `Send`, so the FFI's process-wide `Mutex<GpuShared>` slot
//! (#1769) holds it without an `unsafe impl Send` (#1772 review); the context
//! stays `!Sync` (this pool sits in a `RefCell`), preserving the
//! single-render-in-flight, single-threaded-around-the-GPU design. The atomic
//! refcount bump is noise next to a `create_buffer`, and the hot path (a cache
//! hit) is one clone per dispatch.
//!
//! ## Allocation accounting
//!
//! The only honest hook is the pool boundary: [`FramePool::alloc_count`] bumps a
//! counter when the pool actually calls `create_buffer` / `create_bind_group` (a
//! MISS), never on reuse. The zero-alloc test asserts the delta across a same-
//! signature re-render is 0 AND the first render's count was > 0 (non-vacuous).

use crate::context::GpuContext;
use std::cell::Cell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Weak};

/// One cached dispatch's resources: the bind group + the params uniform it
/// references (so a slider drag can `write_buffer` fresh params into the same
/// buffer object), plus the storage buffers the bind group binds (held alive so
/// the cached bind group's internal references never dangle). Per-image data
/// buffers (curve / LUT / grid / AgX-LUT) ride `storage` — session-constant, so
/// caching them here both reuses and keeps them resident across ticks.
struct DispatchEntry {
    bind_group: Arc<wgpu::BindGroup>,
    uniform: Arc<wgpu::Buffer>,
    /// Last submitted bytes. Allocated on a cache miss, updated in place only
    /// when values change; queue.write_buffer allocates Metal staging storage.
    params: Vec<u8>,
    /// Identity of the pipeline this bind group was built for — `&ComputePipeline`
    /// pointer (the context owns each pipeline in a `OnceCell`, so its address is
    /// stable for the cache's lifetime, and distinct pipelines occupy distinct
    /// fields ⇒ distinct addresses). The bind group is built from the pipeline's
    /// AUTO layout (`get_bind_group_layout(0)`), which wgpu treats as EXCLUSIVE to
    /// that pipeline: binding it under a different pipeline is a validation error.
    /// So a cache hit at a cursor whose entry was built for a different pipeline
    /// must NOT be reused — see [`pool_dispatch`]'s identity guard.
    pipeline_id: usize,
    /// Actual backend resource identities, not wrapper addresses. A data lease
    /// can grow within one signature and replace its pooled storage buffer.
    storage_id: u64,
    /// Storage buffers the bind group references (src/dst are NOT here — they're
    /// the session's persistent ping-pong pair, passed fresh each call but with
    /// stable identity per signature; the per-image DATA buffers ARE here, so
    /// they aren't re-uploaded on a cache hit).
    _data: Vec<Arc<wgpu::Buffer>>,
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// The per-signature cache bucket: dispatch entries indexed by their order within
/// the render, plus a pool of scratch planes (also order-indexed) the spatial
/// stages draw from. A monotonic cursor over each is rewound at frame start.
#[derive(Default)]
struct Bucket {
    owner: Option<Weak<()>>,
    dispatches: Vec<DispatchEntry>,
    scratch: Vec<ScratchEntry>,
}

struct ScratchEntry {
    buffer: Arc<wgpu::Buffer>,
    // Some only for a read-only data lease; writable scratch invalidates it.
    contents: Option<Vec<u8>>,
}

/// The frame state [`FramePool::enter_detached`] saves.
pub(crate) struct DetachedFrame {
    sig: u64,
    cursors: (usize, usize),
    digest: u64,
}

/// The dims/signature-keyed pool. Lives on [`GpuContext`] behind a `RefCell`
/// (interior mutability — `Pass::encode` only sees `&GpuContext`). Single render
/// in flight per context (ctx is `!Sync`), so the cursors are unambiguous.
#[derive(Default)]
pub struct FramePool {
    /// Buckets of stages pooled outside the frame's own (see
    /// [`FramePool::enter_detached`]), and whether one is active.
    detached: HashMap<u64, Bucket>,
    in_detached: bool,
    /// Per-signature buckets. The key is the chain signature
    /// ([`crate::live_chain::chain_signature`]). Four shapes retain neutral and
    /// active edits for both fast and refined sessions. Further shapes evict
    /// the least recently used bucket, keeping retained GPU resources bounded.
    buckets: HashMap<u64, Bucket>,
    recent: [u64; 4],
    /// The active signature for the in-flight render (set by [`FramePool::begin_frame`]).
    current_sig: u64,
    /// Whether a frame is in flight (guards against a stray pooled alloc outside
    /// a `begin_frame` … render window — those fall back to a plain allocation).
    frame_active: bool,
    /// Monotonic dispatch cursor within the current frame (rewound at frame start).
    dispatch_cursor: usize,
    /// Monotonic scratch cursor within the current frame (rewound at frame start).
    scratch_cursor: usize,
    /// Count of ACTUAL `create_buffer` / `create_bind_group` calls (misses) — the
    /// allocation accounting hook. Never bumped on reuse.
    alloc_count: Cell<u64>,
    /// FNV-1a digest of every pipeline, parameter block and data lease handed
    /// to the pool so far this frame, rewound at frame start. Two frames whose
    /// digests agree at the same point in the chain ran the same kernels on
    /// the same inputs up to it — how dehaze knows its prefix is unchanged
    /// and its resident haze map still holds (#3287).
    frame_digest: u64,
    #[cfg(test)]
    uniform_upload_count: Cell<u64>,
    #[cfg(test)]
    data_upload_count: Cell<u64>,
}

impl FramePool {
    /// Reclaim retired images while preserving every live session's warm bucket.
    pub(crate) fn retire_sessions(&mut self) {
        let used = self.buckets.len();
        let previous = self.recent;
        let live = |bucket: &Bucket| {
            bucket
                .owner
                .as_ref()
                .is_none_or(|owner| owner.strong_count() > 0)
        };
        self.buckets.retain(|_, bucket| live(bucket));
        self.detached.retain(|_, bucket| live(bucket));
        self.recent = [0; 4];
        let mut position = 0;
        for key in previous.into_iter().take(used) {
            if self.buckets.contains_key(&key) {
                self.recent[position] = key;
                position += 1;
            }
        }
    }

    /// Destroy every buffer pooled for `owner` and forget its buckets.
    pub(crate) fn release_owner(&mut self, owner: &Arc<()>) {
        let owned = |bucket: &Bucket| {
            let holder = bucket.owner.as_ref();
            holder.is_some_and(|holder| std::ptr::eq(holder.as_ptr(), Arc::as_ptr(owner)))
        };
        let destroy = |bucket: &mut Bucket| {
            bucket
                .scratch
                .iter()
                .for_each(|entry| entry.buffer.destroy());
            bucket
                .dispatches
                .iter()
                .for_each(|entry| entry.uniform.destroy());
            bucket.owner = Some(Weak::new());
        };
        let buckets = self.buckets.values_mut().chain(self.detached.values_mut());
        buckets.filter(|bucket| owned(bucket)).for_each(destroy);
        self.retire_sessions();
    }

    pub(crate) fn begin_session_frame(&mut self, sig: u64, owner: &Arc<()>) {
        self.retire_sessions();
        self.begin_frame(sig);
        self.buckets.get_mut(&sig).unwrap().owner = Some(Arc::downgrade(owner));
    }

    /// Begin a render for chain signature `sig`: select that signature's bucket
    /// and rewind the dispatch + scratch cursors so this render reuses the same
    /// resources the last render of `sig` created. Must be paired with
    /// [`FramePool::end_frame`].
    pub fn begin_frame(&mut self, sig: u64) {
        let used = self.buckets.len();
        let position = self.recent[..used].iter().position(|key| *key == sig);
        let shift = position.unwrap_or_else(|| {
            if used == self.recent.len() {
                self.buckets.remove(&self.recent[used - 1]);
            }
            used.min(self.recent.len() - 1)
        });
        self.recent.copy_within(0..shift, 1);
        self.recent[0] = sig;
        self.current_sig = sig;
        self.frame_active = true;
        self.dispatch_cursor = 0;
        self.scratch_cursor = 0;
        self.frame_digest = FNV_OFFSET;
        self.buckets.entry(sig).or_default();
    }

    /// The digest of everything pooled so far this frame (see `frame_digest`).
    pub(crate) fn frame_digest(&self) -> u64 {
        self.frame_digest
    }

    /// Pool the next dispatches in the detached bucket `key` instead of the
    /// frame's own, with their own cursors and digest, until
    /// [`FramePool::leave_detached`]. A stage that runs only on some frames of
    /// one signature (the haze map, #3287) measures here, so skipping it never
    /// shifts a later stage's cached slots, and its resources survive a change
    /// of chain signature.
    /// The bucket lives while `owner` does, like a session's own buckets.
    pub(crate) fn enter_detached(&mut self, key: u64, owner: &Arc<()>) -> DetachedFrame {
        let saved = DetachedFrame {
            sig: self.current_sig,
            cursors: (self.dispatch_cursor, self.scratch_cursor),
            digest: self.frame_digest,
        };
        self.detached.entry(key).or_default().owner = Some(Arc::downgrade(owner));
        self.in_detached = true;
        self.current_sig = key;
        self.dispatch_cursor = 0;
        self.scratch_cursor = 0;
        saved
    }

    /// Pool a one-off frame (the capture refine, #5381) in its own detached
    /// bucket: the live sessions' LRU is untouched, and
    /// [`FramePool::end_transient_frame`] releases every buffer it pooled.
    pub(crate) fn begin_transient_frame(&mut self, key: u64) {
        self.detached.insert(key, Bucket::default());
        self.in_detached = true;
        self.current_sig = key;
        self.frame_active = true;
        self.dispatch_cursor = 0;
        self.scratch_cursor = 0;
        self.frame_digest = FNV_OFFSET;
    }

    /// End a transient frame and drop its bucket. The GPU keeps any buffer
    /// still referenced by submitted work alive until that work completes.
    pub(crate) fn end_transient_frame(&mut self, key: u64) {
        self.detached.remove(&key);
        self.in_detached = false;
        self.frame_active = false;
    }

    /// Bytes pooled in a transient frame's bucket so far.
    pub(crate) fn transient_bytes(&self, key: u64) -> u64 {
        self.detached.get(&key).map_or(0, |bucket| {
            let scratch = bucket.scratch.iter().map(|entry| entry.buffer.size());
            scratch
                .chain(bucket.dispatches.iter().map(|entry| entry.uniform.size()))
                .sum()
        })
    }

    /// Return to the frame's own bucket, cursors and digest.
    pub(crate) fn leave_detached(&mut self, saved: DetachedFrame) {
        self.in_detached = false;
        self.current_sig = saved.sig;
        (self.dispatch_cursor, self.scratch_cursor) = saved.cursors;
        self.frame_digest = saved.digest;
    }

    fn active_bucket(&mut self, sig: u64) -> &mut Bucket {
        let buckets = if self.in_detached {
            &mut self.detached
        } else {
            &mut self.buckets
        };
        buckets
            .get_mut(&sig)
            .expect("bucket created when its frame began")
    }

    fn digest(&mut self, bytes: &[u8]) {
        self.frame_digest = bytes.iter().fold(self.frame_digest, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(FNV_PRIME)
        });
    }

    /// End the in-flight render. (Cursors stay where they are until the next
    /// `begin_frame` rewinds them; this just clears the active flag so a stray
    /// out-of-frame alloc falls back to a plain create.)
    pub fn end_frame(&mut self) {
        self.frame_active = false;
    }

    /// Explicitly release all cached resources. New sessions retain the bounded
    /// LRU: their unique signature salt prevents reuse of another image's bindings.
    pub fn reset(&mut self) {
        self.buckets.clear();
        self.detached.clear();
        self.frame_active = false;
        self.dispatch_cursor = 0;
        self.scratch_cursor = 0;
        // `alloc_count` is intentionally NOT reset — it's a cumulative diagnostic
        // the zero-alloc test snapshots a delta across, so it must survive resets.
    }

    /// Total pool allocations (misses) so far — the honest zero-alloc hook. A
    /// same-signature re-render leaves this UNCHANGED.
    pub fn alloc_count(&self) -> u64 {
        self.alloc_count.get()
    }

    /// Pooled data-buffer uploads so far: unchanged data costs none.
    #[cfg(test)]
    pub(crate) fn data_upload_count(&self) -> u64 {
        self.data_upload_count.get()
    }

    /// Bytes of every pooled buffer, which stay resident between renders.
    #[cfg(test)]
    pub(crate) fn retained_bytes(&self) -> u64 {
        self.buckets
            .values()
            .flat_map(|bucket| {
                let scratch = bucket.scratch.iter().map(|entry| entry.buffer.size());
                scratch.chain(bucket.dispatches.iter().map(|entry| entry.uniform.size()))
            })
            .sum()
    }
}

/// Get-or-create the next pooled scratch plane of `byte_len` bytes for the
/// current frame's signature, advancing the scratch cursor. On the first render
/// of a signature the plane is created (an allocation); on subsequent same-
/// signature renders the same `Arc<Buffer>` is returned (zero allocation).
///
/// `make` builds the buffer on a miss; it is called ONLY on a miss, so a cache
/// hit does no `create_buffer`. The returned `Arc` is cheap to clone and outlives
/// the `RefCell` borrow (the caller holds it for the encoder's lifetime).
pub(crate) fn pool_scratch(
    ctx: &GpuContext,
    byte_len: u64,
    make: impl FnOnce(&wgpu::Device) -> wgpu::Buffer,
) -> Arc<wgpu::Buffer> {
    pool_buffer(ctx, byte_len, None, make)
}

/// Read-only lattice/curve storage. Identical bytes retain the existing GPU
/// contents; a changed lattice uploads once and updates the snapshot in place.
pub(crate) fn pool_data(
    ctx: &GpuContext,
    contents: &[u8],
    make: impl FnOnce(&wgpu::Device) -> wgpu::Buffer,
) -> Arc<wgpu::Buffer> {
    pool_buffer(ctx, contents.len() as u64, Some(contents), make)
}

fn pool_buffer(
    ctx: &GpuContext,
    byte_len: u64,
    contents: Option<&[u8]>,
    make: impl FnOnce(&wgpu::Device) -> wgpu::Buffer,
) -> Arc<wgpu::Buffer> {
    let mut pool = ctx.frame_pool.borrow_mut();
    if let Some(contents) = contents {
        pool.digest(contents);
    }
    if !pool.frame_active {
        pool.alloc_count.set(pool.alloc_count.get() + 1);
        let buffer = Arc::new(make(&ctx.device));
        if let Some(contents) = contents {
            ctx.queue.write_buffer(&buffer, 0, contents);
            #[cfg(test)]
            pool.data_upload_count.set(pool.data_upload_count.get() + 1);
        }
        return buffer;
    }
    let sig = pool.current_sig;
    let cursor = pool.scratch_cursor;
    pool.scratch_cursor += 1;
    let bucket = pool.active_bucket(sig);
    if let Some(entry) = bucket.scratch.get_mut(cursor) {
        // Data snapshots are allocated on misses only. A size or lease-kind
        // change is a miss; writable scratch must invalidate any cached bytes.
        let matching_data = contents.is_none()
            || entry
                .contents
                .as_ref()
                .is_some_and(|bytes| bytes.len() as u64 == byte_len);
        if entry.buffer.size() >= byte_len && matching_data {
            if let Some(contents) = contents {
                let cached = entry.contents.as_mut().expect("matching data lease");
                let changed = cached != contents;
                if changed {
                    ctx.queue.write_buffer(&entry.buffer, 0, contents);
                    cached.copy_from_slice(contents);
                }
                let result = Arc::clone(&entry.buffer);
                #[cfg(test)]
                if changed {
                    pool.data_upload_count.set(pool.data_upload_count.get() + 1);
                }
                return result;
            }
            entry.contents = None;
            return Arc::clone(&entry.buffer);
        }
    }
    let buffer = Arc::new(make(&ctx.device));
    pool.alloc_count.set(pool.alloc_count.get() + 1);
    if let Some(contents) = contents {
        ctx.queue.write_buffer(&buffer, 0, contents);
        #[cfg(test)]
        pool.data_upload_count.set(pool.data_upload_count.get() + 1);
    }
    let entry = ScratchEntry {
        buffer: Arc::clone(&buffer),
        contents: contents.map(<[u8]>::to_vec),
    };
    let bucket = pool.active_bucket(sig);
    if cursor < bucket.scratch.len() {
        bucket.scratch[cursor] = entry;
    } else {
        bucket.scratch.push(entry);
    }
    buffer
}

/// One cached dispatch with its current uniform already uploaded. Unchanged
/// parameters skip upload; changed bytes update the existing buffer in place.
pub(crate) struct PooledDispatch {
    pub bind_group: Arc<wgpu::BindGroup>,
}

/// What a dispatch's `miss` closure produces: the freshly-created uniform, bind
/// group, and the per-image data buffers the bind group references (held alive).
pub(crate) struct DispatchResources {
    pub bind_group: wgpu::BindGroup,
    pub uniform: wgpu::Buffer,
    pub data: Vec<Arc<wgpu::Buffer>>,
}

/// Get-or-create the next pooled dispatch (bind group + uniform) for the current
/// frame's signature, advancing the dispatch cursor. `make` is called ONLY on a
/// miss — it builds the uniform + bind group + any per-image data buffers. On a
/// hit, the cached entry is returned and `make` never runs (zero allocation; the
/// data buffers stay resident via the cached entry).
///
/// Upload changed parameters before returning. The retained byte snapshot is
/// allocated only on a cache miss; cache hits compare/update it in place. This
/// avoids backend staging allocations for unchanged NLM shift uniforms.
pub(crate) fn pool_dispatch(
    ctx: &GpuContext,
    pipeline: &wgpu::ComputePipeline,
    params: &[u8],
    buffers: &[&wgpu::Buffer],
    make: impl FnOnce(&wgpu::Device) -> DispatchResources,
) -> PooledDispatch {
    // Identity of the pipeline this dispatch will bind under — used to reject a
    // cache hit whose entry was built for a DIFFERENT pipeline (see below).
    let pipeline_id = std::ptr::from_ref(pipeline) as usize;
    let mut storage_hasher = std::collections::hash_map::DefaultHasher::new();
    buffers.hash(&mut storage_hasher);
    let storage_id = storage_hasher.finish();
    let mut pool = ctx.frame_pool.borrow_mut();
    pool.digest(&(pipeline_id as u64).to_le_bytes());
    pool.digest(params);
    if !pool.frame_active {
        // Outside a pooled window: plain alloc (no caching).
        let res = make(&ctx.device);
        pool.alloc_count.set(pool.alloc_count.get() + 2); // uniform + bind group
        ctx.queue.write_buffer(&res.uniform, 0, params);
        #[cfg(test)]
        pool.uniform_upload_count
            .set(pool.uniform_upload_count.get() + 1);
        return PooledDispatch {
            bind_group: Arc::new(res.bind_group),
        };
    }
    let sig = pool.current_sig;
    let cursor = pool.dispatch_cursor;
    pool.dispatch_cursor += 1;
    {
        let bucket = pool.active_bucket(sig);
        if let Some(entry) = bucket.dispatches.get_mut(cursor) {
            // Reuse ONLY when the cached entry was built for THIS pipeline. A bind
            // group derived from a pipeline's auto layout is EXCLUSIVE to that
            // pipeline, so if the dispatch sequence ever shifts under a stable
            // signature (a signature-completeness gap) and this cursor now binds a
            // different pipeline, returning the cached bind group is a wgpu
            // validation error that freezes the live canvas (#1667). On a
            // mismatch, fall through and rebuild for the correct pipeline — a
            // bounded extra allocation, never a hard failure.
            if entry.pipeline_id == pipeline_id
                && entry.storage_id == storage_id
                && entry.params.len() == params.len()
            {
                let changed = entry.params != params;
                if changed {
                    ctx.queue.write_buffer(&entry.uniform, 0, params);
                    entry.params.copy_from_slice(params);
                }
                let result = PooledDispatch {
                    bind_group: Arc::clone(&entry.bind_group),
                };
                #[cfg(test)]
                if changed {
                    pool.uniform_upload_count
                        .set(pool.uniform_upload_count.get() + 1);
                }
                return result;
            }
        }
    }
    // Miss (or pipeline mismatch): build everything, count the two creates, cache it.
    let res = make(&ctx.device);
    ctx.queue.write_buffer(&res.uniform, 0, params);
    #[cfg(test)]
    pool.uniform_upload_count
        .set(pool.uniform_upload_count.get() + 1);
    pool.alloc_count.set(pool.alloc_count.get() + 2);
    let bind_group = Arc::new(res.bind_group);
    let uniform = Arc::new(res.uniform);
    let entry = DispatchEntry {
        bind_group: Arc::clone(&bind_group),
        uniform: Arc::clone(&uniform),
        params: params.to_vec(),
        pipeline_id,
        storage_id,
        _data: res.data,
    };
    let bucket = pool.active_bucket(sig);
    // A fresh cursor appends (the first render fills the Vec in dispatch order); a
    // pipeline-mismatch rebuild REPLACES the stale entry at an existing cursor.
    // Either way the Vec stays dispatch-indexed.
    debug_assert!(
        cursor <= bucket.dispatches.len(),
        "dispatch cursor past the append point"
    );
    if cursor < bucket.dispatches.len() {
        bucket.dispatches[cursor] = entry;
    } else {
        bucket.dispatches.push(entry);
    }
    PooledDispatch { bind_group }
}

#[path = "frame_pool_resume.rs"]
mod resume;
pub(crate) use resume::FramePosition;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "frame_pool_tests.rs"]
mod frame_pool_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "frame_pool_data_tests.rs"]
mod frame_pool_data_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "frame_pool_lifetime_tests.rs"]
mod lifetime_tests;
