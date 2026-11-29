//! Whether a RAW carries an embedded preview the Auto fit can use, remembered
//! per source for the life of the process (#6271).
//!
//! Hosts ask "will Auto fit?" before a develop, to pick the auto-exposure
//! mode the fitted curve was authored against. Answering means extracting the
//! whole embedded preview, and on bodies with a full-size preview that is a
//! JPEG decode of tens to hundreds of milliseconds, asked two or three times
//! per cold open. The extractions the fit and the check share
//! ([`super::preview::extract_preview`], its fit wrappers, and
//! [`super::preview::extract_preview_from_bytes`]) record their verdict here,
//! and [`has_preview`] / [`has_preview_from_bytes`] answer from it, so once a
//! source has been extracted the check never decodes it again while the
//! verdict is held. Two checks that miss at the same moment both extract.
//!
//! The verdict is the extraction's own result, so it always matches what the
//! render's fit attempt finds. Only definitive verdicts are kept: a file that
//! could not be opened, or an exiftool run that failed for a reason that may
//! pass, records nothing. Keys are the fit cache's source identities
//! (canonical path, mtime and length, or the prefix/suffix/length byte hash);
//! a rewritten file is a new key. Presence does not depend on develop quality
//! or fit origin, so every key is filed under one fixed quality.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use super::cache::CacheKey;
use crate::pipeline::RenderQuality;

/// One entry is a path or hash plus a flag, so this costs tens of kilobytes;
/// it is sized well above the fit LRUs so a verdict outlives the fits it
/// answers for.
const CAPACITY: usize = 256;

const KEY_QUALITY: RenderQuality = RenderQuality::Full;

#[derive(Default)]
struct Verdicts {
    map: HashMap<CacheKey, bool>,
    order: VecDeque<CacheKey>,
}

fn verdicts() -> &'static Mutex<Verdicts> {
    static CELL: OnceLock<Mutex<Verdicts>> = OnceLock::new();
    CELL.get_or_init(Mutex::default)
}

pub(super) fn path_key(path: &Path) -> Option<CacheKey> {
    CacheKey::from_path(path, KEY_QUALITY)
}

pub(super) fn bytes_key(bytes: &[u8]) -> CacheKey {
    CacheKey::from_bytes(bytes, KEY_QUALITY)
}

fn bump(order: &mut VecDeque<CacheKey>, key: &CacheKey) {
    if let Some(bumped) = order
        .iter()
        .position(|k| k == key)
        .and_then(|pos| order.remove(pos))
    {
        order.push_back(bumped);
    }
}

pub(super) fn lookup(key: &CacheKey) -> Option<bool> {
    let mut guard = verdicts().lock().ok()?;
    let present = *guard.map.get(key)?;
    bump(&mut guard.order, key);
    Some(present)
}

pub(super) fn record(key: CacheKey, present: bool) {
    let Ok(mut guard) = verdicts().lock() else {
        return;
    };
    if guard.map.insert(key.clone(), present).is_some() {
        bump(&mut guard.order, &key);
        return;
    }
    if guard.order.len() >= CAPACITY {
        if let Some(oldest) = guard.order.pop_front() {
            guard.map.remove(&oldest);
        }
    }
    guard.order.push_back(key);
}

/// Whether the RAW at `path` has an embedded preview the Auto fit can use:
/// the same answer as [`super::preview::extract_preview`]`(path).is_some()`.
pub fn has_preview(path: &Path) -> bool {
    path_key(path)
        .and_then(|key| lookup(&key))
        .unwrap_or_else(|| super::preview::extract_preview(path).is_some())
}

/// Bytes mirror of [`has_preview`]: the same answer as
/// [`super::preview::extract_preview_from_bytes`]`(bytes, ext).is_some()`.
pub fn has_preview_from_bytes(bytes: &[u8], ext: &str) -> bool {
    lookup(&bytes_key(bytes))
        .unwrap_or_else(|| super::preview::extract_preview_from_bytes(bytes, ext).is_some())
}

#[cfg(test)]
#[path = "preview_presence_tests.rs"]
mod tests;
