use super::*;
use raw_core::test_support::synth_dng::SyntheticGreyDng;
use raw_core::test_support::synth_dng_preview::{dng_with_sub_ifds, SubIfd};
use raw_core::test_support::synth_jpeg::jpeg;
use raw_core::test_support::synth_unknown_body::unknown_body_3fr;
use std::ffi::CString;
use std::path::Path;

const GENERAL_INT8: u64 = 2;
const GENERAL_INT16: u64 = 4;
const GENERAL_FLOAT: u64 = 5;

fn probe(path: &Path) -> (i32, u64, u64) {
    let c_path = CString::new(path.to_str().unwrap()).unwrap();
    let mut values = [7_u64; 2];
    let rc = unsafe { maple_embedded_preview_probe(c_path.as_ptr(), values.as_mut_ptr()) };
    (rc, values[0], values[1])
}

fn written(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn the_size_and_the_decode_path_come_back_in_that_order() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        (SubIfd::rgb(400, 300, 8), 120_000, GENERAL_INT8),
        (SubIfd::rgb(500, 300, 16), 150_000, GENERAL_INT16),
        (SubIfd::float_rgb(600, 300), 180_000, GENERAL_FLOAT),
    ];
    for (n, (image, pixels, path)) in cases.into_iter().enumerate() {
        let file = written(&dir, &format!("{n}.dng"), &dng_with_sub_ifds(&[image]));
        assert_eq!(probe(&file), (0, pixels, path));
    }
}

#[test]
fn the_answer_follows_the_headers_not_the_file_name() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = dng_with_sub_ifds(&[SubIfd::rgb(400, 300, 8)]);
    for name in ["a.dng", "a.nef", "a.cr2", "a.pef"] {
        assert_eq!(
            probe(&written(&dir, name, &bytes)),
            (0, 120_000, GENERAL_INT8)
        );
    }
}

#[test]
fn a_dng_with_no_reduced_preview_cannot_be_told() {
    let dir = tempfile::tempdir().unwrap();
    let bare = SyntheticGreyDng::default().write_to_bytes();
    assert_eq!(probe(&written(&dir, "d.dng", &bare)), (CANNOT_TELL, 0, 0));
}

#[test]
fn an_unknown_body_and_garbage_cannot_be_told() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        probe(&written(&dir, "e.3fr", &unknown_body_3fr())),
        (CANNOT_TELL, 0, 0)
    );
    assert_eq!(
        probe(&written(&dir, "f.dng", b"not a raw file")),
        (CANNOT_TELL, 0, 0)
    );
}

#[test]
fn containers_read_whole_are_not_probed() {
    let dir = tempfile::tempdir().unwrap();
    let file = written(&dir, "g.jpg", &jpeg(64, 48, true, 3));
    assert_eq!(probe(&file), (CANNOT_TELL, 0, 0));
}

#[test]
fn a_large_file_is_probed_from_a_few_pieces_without_loading_it_whole() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = dng_with_sub_ifds(&[SubIfd::rgb(400, 300, 8)]);
    bytes.resize(40 << 20, 0);
    let file = written(&dir, "h.dng", &bytes);
    assert_eq!(probe(&file), (0, 120_000, GENERAL_INT8));
}

#[test]
fn a_missing_file_and_a_null_argument_are_errors() {
    assert_eq!(probe(Path::new("/no/such/file.dng")).0, READ_ERROR);
    let mut values = [0_u64; 2];
    unsafe {
        assert_eq!(
            maple_embedded_preview_probe(std::ptr::null(), values.as_mut_ptr()),
            1
        );
    }
}
