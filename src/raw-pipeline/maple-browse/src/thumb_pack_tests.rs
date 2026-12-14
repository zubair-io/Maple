use std::fs;
use std::fs::OpenOptions;
use std::io::Write;

use crate::thumb_pack::PackError;
use crate::thumb_pack::PackLimits;
use crate::thumb_pack::ThumbKey;
use crate::thumb_pack::ThumbPack;

const SMALL: PackLimits = PackLimits {
    segment_bytes: 64 * 1024,
    max_segments: 3,
};

fn payload(seed: u8, len: usize) -> Vec<u8> {
    (0..len).map(|i| seed.wrapping_add(i as u8)).collect()
}

fn segment_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files: Vec<std::path::PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "pack"))
        .collect();
    files.sort();
    files
}

#[test]
fn round_trips_and_replaces() {
    let dir = tempfile::tempdir().unwrap();
    let mut pack = ThumbPack::open(dir.path(), SMALL).unwrap();
    pack.put("a", &payload(1, 500)).unwrap();
    pack.put("b", &payload(2, 700)).unwrap();
    pack.put("a", &payload(3, 300)).unwrap();
    assert_eq!(pack.get("a"), Some(payload(3, 300)));
    assert_eq!(pack.get("b"), Some(payload(2, 700)));
    assert_eq!(pack.get("missing"), None);
    assert_eq!(pack.len(), 2);
}

#[test]
fn reopens_from_the_index() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut pack = ThumbPack::open(dir.path(), SMALL).unwrap();
        pack.put("a", &payload(1, 100)).unwrap();
        pack.save_index().unwrap();
    }
    let mut pack = ThumbPack::open(dir.path(), SMALL).unwrap();
    assert_eq!(pack.get("a"), Some(payload(1, 100)));
}

#[test]
fn recovers_records_written_after_the_last_index() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut pack = ThumbPack::open(dir.path(), SMALL).unwrap();
        pack.put("early", &payload(1, 100)).unwrap();
        pack.save_index().unwrap();
        pack.put("late", &payload(2, 100)).unwrap();
        std::mem::forget(pack);
    }
    let mut pack = ThumbPack::open(dir.path(), SMALL).unwrap();
    assert_eq!(pack.get("early"), Some(payload(1, 100)));
    assert_eq!(pack.get("late"), Some(payload(2, 100)));
}

#[test]
fn rebuilds_without_an_index_and_truncates_a_torn_tail() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut pack = ThumbPack::open(dir.path(), SMALL).unwrap();
        pack.put("a", &payload(1, 100)).unwrap();
        pack.put("b", &payload(2, 100)).unwrap();
        std::mem::forget(pack);
    }
    let segment = segment_files(dir.path()).pop().unwrap();
    let whole = fs::metadata(&segment).unwrap().len();
    OpenOptions::new()
        .append(true)
        .open(&segment)
        .unwrap()
        .write_all(&[0x4d, 0x54, 0x50, 0x31, 9, 9])
        .unwrap();
    let mut pack = ThumbPack::open(dir.path(), SMALL).unwrap();
    assert_eq!(pack.get("a"), Some(payload(1, 100)));
    assert_eq!(pack.get("b"), Some(payload(2, 100)));
    assert_eq!(fs::metadata(&segment).unwrap().len(), whole);
    pack.put("c", &payload(3, 100)).unwrap();
    assert_eq!(pack.get("c"), Some(payload(3, 100)));
}

#[test]
fn a_corrupt_record_is_a_miss() {
    let dir = tempfile::tempdir().unwrap();
    let mut pack = ThumbPack::open(dir.path(), SMALL).unwrap();
    pack.put("a", &payload(1, 100)).unwrap();
    let segment = segment_files(dir.path()).pop().unwrap();
    let mut bytes = fs::read(&segment).unwrap();
    bytes[40] ^= 0xff;
    fs::write(&segment, bytes).unwrap();
    assert_eq!(pack.get("a"), None);
    assert!(pack.is_empty());
}

#[test]
fn a_corrupt_index_falls_back_to_scanning() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut pack = ThumbPack::open(dir.path(), SMALL).unwrap();
        pack.put("a", &payload(1, 100)).unwrap();
    }
    let index = dir.path().join("index");
    let mut bytes = fs::read(&index).unwrap();
    bytes[12] ^= 0xff;
    fs::write(&index, bytes).unwrap();
    let mut pack = ThumbPack::open(dir.path(), SMALL).unwrap();
    assert_eq!(pack.get("a"), Some(payload(1, 100)));
}

#[test]
fn stays_within_its_segment_limit_and_keeps_what_was_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut pack = ThumbPack::open(dir.path(), SMALL).unwrap();
    pack.put("hot", &payload(7, 8_000)).unwrap();
    for index in 0..60 {
        pack.put(&format!("cold-{index}"), &payload(index as u8, 8_000))
            .unwrap();
        pack.get("hot");
    }
    assert!(pack.segment_count() <= SMALL.max_segments);
    assert!(segment_files(dir.path()).len() <= SMALL.max_segments);
    assert!(pack.disk_bytes() <= SMALL.segment_bytes * SMALL.max_segments as u64);
    assert_eq!(pack.get("hot"), Some(payload(7, 8_000)));
    assert_eq!(pack.get("cold-0"), None);
    assert_eq!(pack.get("cold-59"), Some(payload(59, 8_000)));
}

#[test]
fn rejects_oversized_input() {
    let dir = tempfile::tempdir().unwrap();
    let mut pack = ThumbPack::open(dir.path(), SMALL).unwrap();
    assert_eq!(
        pack.put("big", &payload(0, 20 * 1024)),
        Err(PackError::PayloadTooLarge)
    );
    assert_eq!(
        pack.put(&"k".repeat(70_000), &payload(0, 10)),
        Err(PackError::KeyTooLong)
    );
    assert_eq!(
        pack.put(&"k".repeat(65_530), &payload(0, 10)),
        Err(PackError::PayloadTooLarge)
    );
}

#[test]
fn a_removal_after_an_index_save_survives_reopening() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut pack = ThumbPack::open(dir.path(), SMALL).unwrap();
        pack.put("a", &payload(1, 100)).unwrap();
        pack.save_index().unwrap();
        pack.remove("a").unwrap();
    }
    let mut pack = ThumbPack::open(dir.path(), SMALL).unwrap();
    assert_eq!(pack.get("a"), None);
}

#[test]
fn thumb_key_changes_with_every_freshness_input() {
    let base = ThumbKey {
        path: "/photos/a.dng",
        modified_ns: 1,
        size: 2,
        sidecar_modified_ns: None,
        variant: "grid-512",
    };
    let keys = [
        base.to_string(),
        ThumbKey {
            modified_ns: 9,
            ..base.clone()
        }
        .to_string(),
        ThumbKey {
            size: 9,
            ..base.clone()
        }
        .to_string(),
        ThumbKey {
            sidecar_modified_ns: Some(1),
            ..base.clone()
        }
        .to_string(),
        ThumbKey {
            variant: "grid-256",
            ..base.clone()
        }
        .to_string(),
        ThumbKey {
            path: "/photos/b.dng",
            ..base.clone()
        }
        .to_string(),
    ];
    let unique: std::collections::HashSet<&String> = keys.iter().collect();
    assert_eq!(unique.len(), keys.len());
}

#[test]
fn copied_entries_never_push_a_segment_past_its_limit() {
    let limits = PackLimits {
        segment_bytes: 64 * 1024,
        max_segments: 2,
    };
    let dir = tempfile::tempdir().unwrap();
    let mut pack = ThumbPack::open(dir.path(), limits).unwrap();
    for seed in 0..13u8 {
        pack.put(&format!("k{seed}"), &payload(seed, 16_000))
            .unwrap();
        if seed >= 4 {
            for read in 0..4u8 {
                let _ = pack.get(&format!("k{read}"));
            }
        }
    }
    assert!(
        pack.disk_bytes() <= 2 * 64 * 1024,
        "{} bytes",
        pack.disk_bytes()
    );
    for file in segment_files(dir.path()) {
        assert!(fs::metadata(&file).unwrap().len() <= 64 * 1024, "{file:?}");
    }
}
