use std::time::Duration;

use image::Rgb;

use super::*;
use crate::{hot_tier, library, relocate};

struct Folder(tempfile::TempDir);

impl Folder {
    fn with_jpeg(name: &str) -> (Self, Photo) {
        let folder = Self(tempfile::tempdir().unwrap());
        RgbImage::from_pixel(64, 48, Rgb([20, 40, 200]))
            .save(folder.0.path().join(name))
            .unwrap();
        let photo = folder.photo(name);
        (folder, photo)
    }

    fn photo(&self, name: &str) -> Photo {
        library::scan(self.0.path())
            .unwrap()
            .into_iter()
            .find(|photo| photo.name == name)
            .unwrap()
    }

    fn entry(&self, name: &str) -> PathBuf {
        self.0
            .path()
            .join(".maple")
            .join("thumbs")
            .join(format!("{name}.avif"))
    }
}

fn tile() -> RgbImage {
    RgbImage::from_pixel(512, 384, Rgb([200, 30, 30]))
}

fn touch(path: &Path, when: SystemTime) {
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(when)
        .unwrap();
}

fn an_hour_from_now() -> SystemTime {
    SystemTime::now() + Duration::from_secs(3600)
}

#[test]
fn a_published_thumbnail_is_read_back_under_the_shared_name() {
    let (folder, photo) = Folder::with_jpeg("IMG_1.JPG");
    let inputs = Inputs::of(&photo);
    publish(&photo, inputs, &tile());
    assert!(folder.entry("IMG_1.JPG").is_file());
    let read = read_fresh(&photo, inputs).unwrap();
    assert_eq!((read.width(), read.height()), (512, 384));
    let names: Vec<_> = fs::read_dir(folder.entry("IMG_1.JPG").parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["IMG_1.JPG.avif"]);
}

#[test]
fn a_changed_original_makes_the_entry_stale() {
    let (_folder, photo) = Folder::with_jpeg("IMG_1.JPG");
    publish(&photo, Inputs::of(&photo), &tile());
    touch(&photo.path, an_hour_from_now());
    assert!(read_fresh(&photo, Inputs::of(&photo)).is_none());
}

#[test]
fn a_newer_sidecar_makes_the_entry_stale() {
    let (_folder, photo) = Folder::with_jpeg("IMG_1.JPG");
    publish(&photo, Inputs::of(&photo), &tile());
    let sidecar = photo.sidecar_target().unwrap();
    fs::write(&sidecar, "edits").unwrap();
    touch(&sidecar, an_hour_from_now());
    assert!(read_fresh(&photo, Inputs::of(&photo)).is_none());
}

#[test]
fn an_entry_that_is_not_a_picture_is_not_read() {
    let (folder, photo) = Folder::with_jpeg("IMG_1.JPG");
    publish(&photo, Inputs::of(&photo), &tile());
    fs::write(folder.entry("IMG_1.JPG"), "not a picture").unwrap();
    assert!(read_fresh(&photo, Inputs::of(&photo)).is_none());
}

#[test]
fn a_tile_built_before_an_edit_was_saved_is_not_published() {
    let (folder, photo) = Folder::with_jpeg("IMG_1.JPG");
    let before = Inputs::of(&photo);
    fs::write(photo.sidecar_target().unwrap(), "edits").unwrap();
    publish(&photo, before, &tile());
    assert!(!folder.entry("IMG_1.JPG").exists());
}

#[cfg(unix)]
#[test]
fn a_symlinked_cache_folder_is_never_written_through() {
    let (folder, photo) = Folder::with_jpeg("IMG_1.JPG");
    let elsewhere = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), folder.0.path().join(".maple")).unwrap();
    publish(&photo, Inputs::of(&photo), &tile());
    assert_eq!(fs::read_dir(elsewhere.path()).unwrap().count(), 0);
}

#[test]
fn a_grid_tile_publishes_its_thumbnail_and_the_next_visit_reads_it() {
    let (folder, photo) = Folder::with_jpeg("IMG_1.JPG");
    let rendered = hot_tier::thumbnail(&photo, None).unwrap();
    assert_eq!((rendered.width, rendered.height), (64, 48));
    assert!(folder.entry("IMG_1.JPG").is_file());

    fs::remove_file(folder.entry("IMG_1.JPG")).unwrap();
    publish(&photo, Inputs::of(&photo), &tile());
    let read = hot_tier::thumbnail(&photo, None).unwrap();
    assert_eq!((read.width, read.height), (512, 384));
}

#[test]
fn a_moved_photo_leaves_no_thumbnail_under_its_old_name() {
    let (folder, photo) = Folder::with_jpeg("IMG_1.JPG");
    publish(&photo, Inputs::of(&photo), &tile());
    fs::create_dir_all(folder.entry("IMG_2.JPG").parent().unwrap()).unwrap();
    fs::write(
        folder.entry("IMG_2.JPG"),
        "left by a photo deleted elsewhere",
    )
    .unwrap();

    relocate::relocate(
        &photo.path,
        folder.0.path(),
        Some("IMG_2.JPG"),
        Transfer::Move,
        relocate::Collision::Fail,
    )
    .unwrap();
    assert!(!folder.entry("IMG_1.JPG").exists());
    assert!(!folder.entry("IMG_2.JPG").exists());
}

#[test]
fn a_raster_with_a_colour_profile_is_published_in_srgb() {
    let folder = Folder(tempfile::tempdir().unwrap());
    let wide = RgbImage::from_pixel(64, 48, Rgb([200, 100, 50]));
    let mut bytes = Vec::new();
    let mut encoder = image::codecs::png::PngEncoder::new(&mut bytes);
    image::ImageEncoder::set_icc_profile(
        &mut encoder,
        raw_core::icc::profile_for(raw_core::view::encode::TargetPrimaries::P3),
    )
    .unwrap();
    image::ImageEncoder::write_image(
        encoder,
        wide.as_raw(),
        64,
        48,
        image::ColorType::Rgb8.into(),
    )
    .unwrap();
    fs::write(folder.0.path().join("WIDE.png"), bytes).unwrap();
    let photo = folder.photo("WIDE.png");

    hot_tier::thumbnail(&photo, None).unwrap();
    let published = read_fresh(&photo, Inputs::of(&photo)).unwrap();
    let Rgb([red, green, blue]) = *published.get_pixel(32, 24);
    assert!(red > 205 && green < 98 && blue < 45, "{red} {green} {blue}");
}
