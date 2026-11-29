use super::super::preview::{extract_preview, extract_preview_from_bytes};
use super::*;
use crate::test_support::synth_dng_preview::{dng_with_preview_sub_ifd, PreviewStrip};

/// Trailing bytes make each test's source a distinct key, so parallel tests
/// never read each other's verdicts.
fn distinct(mut bytes: Vec<u8>, tag: &str) -> Vec<u8> {
    bytes.extend_from_slice(tag.as_bytes());
    bytes
}

fn with_preview(tag: &str) -> Vec<u8> {
    distinct(dng_with_preview_sub_ifd(PreviewStrip::Jpeg, 8, 4), tag)
}

fn without_preview(tag: &str) -> Vec<u8> {
    distinct(dng_with_preview_sub_ifd(PreviewStrip::Jpeg, 0, 4), tag)
}

/// The capacity test pushes every other entry out, so the tests here that
/// read the store take turns.
fn serial() -> std::sync::MutexGuard<'static, ()> {
    super::super::cache::test_lock()
}

#[test]
fn bytes_answer_matches_extraction_for_both_verdicts() {
    let _serial = serial();
    for bytes in [with_preview("match-yes"), without_preview("match-no")] {
        let extracted = extract_preview_from_bytes(&bytes, "dng").is_some();
        assert_eq!(has_preview_from_bytes(&bytes, "dng"), extracted);
        assert_eq!(lookup(&bytes_key(&bytes)), Some(extracted));
    }
}

#[test]
fn a_bytes_check_records_its_verdict() {
    let _serial = serial();
    let bytes = with_preview("check-records");
    assert_eq!(lookup(&bytes_key(&bytes)), None);

    assert!(has_preview_from_bytes(&bytes, "dng"));

    assert_eq!(lookup(&bytes_key(&bytes)), Some(true));
}

#[test]
fn a_recorded_verdict_answers_without_extracting() {
    let _serial = serial();
    let bytes = with_preview("recorded-answers");
    record(bytes_key(&bytes), false);

    assert!(
        !has_preview_from_bytes(&bytes, "dng"),
        "the check must answer from the record, not decode the preview again"
    );
}

#[test]
fn a_path_check_answers_from_the_fits_own_extraction() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("frame.dng");
    std::fs::write(&path, with_preview("path-fit")).unwrap();

    assert!(extract_preview(&path).is_some());
    let key = path_key(&path).unwrap();
    assert_eq!(lookup(&key), Some(true));
    record(key, false);

    assert!(!has_preview(&path), "served from the extraction's record");
}

#[test]
fn a_rewritten_file_is_checked_afresh() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("frame.dng");
    std::fs::write(&path, with_preview("rewrite")).unwrap();
    record(path_key(&path).unwrap(), false);

    std::fs::write(&path, with_preview("rewrite, now longer")).unwrap();

    assert!(
        has_preview(&path),
        "the old file's verdict must not answer for the new one"
    );
}

#[test]
fn a_missing_file_has_no_preview_and_records_nothing() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gone.dng");

    assert!(!has_preview(&path));
    assert_eq!(path_key(&path), None);
}

#[test]
fn the_oldest_verdict_is_dropped_at_capacity() {
    let _serial = serial();
    let first = bytes_key(b"capacity-first");
    record(first.clone(), true);
    for i in 0..CAPACITY {
        record(bytes_key(format!("capacity-filler-{i}").as_bytes()), false);
    }

    assert_eq!(lookup(&first), None);
}
