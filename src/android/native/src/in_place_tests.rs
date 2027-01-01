use super::*;
use raw_core::test_support::{
    synth_dng::SyntheticGreyDng, synth_dng_preview::dng_with_jpeg_preview,
};
use std::{ffi::CString, os::fd::AsRawFd};

const EDITED: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Exposure2012="0.5" /></rdf:RDF></x:xmpmeta>"#;

struct Folder(std::path::PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("maple-in-place-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, bytes).unwrap();
        path.to_str().unwrap().to_owned()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn dng_with_preview(width: u32, height: u32) -> Vec<u8> {
    let rgb = image::RgbImage::from_fn(width, height, |x, y| {
        image::Rgb([(x % 256) as u8, (y % 256) as u8, 90])
    });
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90)
        .encode_image(&rgb)
        .unwrap();
    dng_with_jpeg_preview(&jpeg, width, height)
}

#[test]
fn only_an_unedited_raw_with_a_preview_skips_the_develop() {
    let folder = Folder::new("eligible");
    let preview = |name: &str, bytes: &[u8], xml: &str| {
        let extension = name.rsplit_once('.').unwrap().1;
        let original = Original::open(&folder.write(name, bytes)).unwrap();
        embedded_preview(&original, extension, xml, 512).unwrap()
    };
    let dng = dng_with_preview(1600, 1200);
    assert_eq!(preview("a.dng", &dng, "").unwrap().dimensions(), (512, 384));
    assert!(preview("a.dng", &dng, EDITED).is_none());
    assert!(preview("a.jpg", &dng, "").is_none());
    let bare = SyntheticGreyDng::default().write_to_bytes();
    assert!(preview("bare.dng", &bare, "").is_none());
}

#[test]
fn the_descriptor_route_saves_the_same_derivative_as_the_path_route() {
    let folder = Folder::new("same");
    let source = folder.write("a.dng", &dng_with_preview(1600, 1200));
    for preview in [false, true] {
        let by_path = folder.0.join("path.avif");
        transfer::shared_derivative(&source, by_path.to_str().unwrap(), "", preview).unwrap();

        let file = std::fs::File::open(&source).unwrap();
        let (extension, xml) = (CString::new("dng").unwrap(), CString::default());
        let by_descriptor = folder.0.join("descriptor.avif");
        let destination = CString::new(by_descriptor.to_str().unwrap()).unwrap();
        // SAFETY: the file and every string outlive the calls, and the view is freed once.
        unsafe {
            let edge = if preview { 1280 } else { 512 };
            let view = maple_android_embedded_preview(
                file.as_raw_fd(),
                extension.as_ptr(),
                xml.as_ptr(),
                edge,
            );
            let (width, height) = ((*view).width, (*view).height);
            let stride = width as usize * 4 + 12;
            let mut rgba = vec![0; stride * height as usize];
            let rgb =
                std::slice::from_raw_parts((*view).pixels, width as usize * height as usize * 3);
            for (to, from) in rgba
                .chunks_exact_mut(stride)
                .zip(rgb.chunks_exact(width as usize * 3))
            {
                for (pixel, sample) in to.chunks_exact_mut(4).zip(from.chunks_exact(3)) {
                    pixel[..3].copy_from_slice(sample);
                }
            }
            let encoded = maple_android_encode_derivative(
                rgba.as_ptr(),
                width,
                height,
                stride,
                destination.as_ptr(),
                preview,
            );
            crate::native_detail::maple_android_detail_patch_free(view);
            assert_eq!(encoded, 0);
        }
        assert_eq!(
            std::fs::read(by_descriptor).unwrap(),
            std::fs::read(by_path).unwrap()
        );
    }
}

#[test]
fn a_photo_without_a_preview_is_not_an_error_but_a_pipe_is() {
    let folder = Folder::new("errors");
    let source = folder.write("a.dng", &SyntheticGreyDng::default().write_to_bytes());
    let (extension, xml) = (CString::new("dng").unwrap(), CString::default());
    let message = |fd: i32| {
        // SAFETY: the descriptor and the strings outlive the call.
        unsafe {
            let view = maple_android_embedded_preview(fd, extension.as_ptr(), xml.as_ptr(), 512);
            assert!(view.is_null());
            std::ffi::CStr::from_ptr(crate::maple_android_error())
                .to_str()
                .unwrap()
                .to_owned()
        }
    };
    let (pipe, _writer) = std::io::pipe().unwrap();
    assert!(message(pipe.as_raw_fd()).contains("in place"));
    let file = std::fs::File::open(source).unwrap();
    assert_eq!(message(file.as_raw_fd()), "");
}

#[test]
fn dimensions_match_the_path_route_for_raw_and_raster() {
    let folder = Folder::new("dimensions");
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../test-fixtures");
    let portrait = std::fs::read(fixtures.join("android/portrait.dng")).unwrap();
    let source = folder.write("a.dng", &portrait);
    assert_eq!(
        dimensions(&Original::open(&source).unwrap(), "dng").unwrap(),
        raw_dimensions::from_file(std::path::Path::new(&source)).unwrap()
    );
    let png = folder.0.join("a.png");
    image::RgbImage::new(30, 20).save(&png).unwrap();
    let original = Original::open(png.to_str().unwrap()).unwrap();
    assert_eq!(dimensions(&original, "png").unwrap(), [30, 20]);
}
