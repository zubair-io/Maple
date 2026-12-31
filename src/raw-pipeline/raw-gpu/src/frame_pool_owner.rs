//! Buckets that belong to a live session: claimed by its frames, dropped once
//! the session is gone, or released by it (#6933).

use super::{Bucket, FramePool};
use std::sync::{Arc, Weak};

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
}
