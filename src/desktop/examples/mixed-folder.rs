//! Builds a folder like a real one gone wrong: a good DNG and bitmaps beside a file of every RAW
//! format that is empty, cut short, or only starts like its format. Maple must open it and stay open.
//!
//! Usage: mixed-folder <out-dir>
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{ImageFormat, RgbImage};

const TIFF_BASED: &[&str] = &[
    "dng", "cr2", "nef", "arw", "pef", "srw", "3fr", "mef", "erf", "fff", "raw",
];
const SIGNED: &[(&str, &[u8])] = &[
    ("cr3", b"\0\0\0\x18ftypcrx \0\0\0\x01crx isom"),
    ("raf", b"FUJIFILMCCD-RAW 0201FF383501"),
    ("orf", b"IIRO\x08\0\0\0"),
    ("rw2", b"IIU\0\x18\0\0\0"),
    ("mrw", b"\0MRM\0\0\0\x08"),
];

/// Rawler takes this for a Sigma X3F with no images: a header and an empty directory.
fn empty_x3f() -> Vec<u8> {
    [
        b"FOVb\x03\0\x02\0".as_slice(),
        &[0; 32],
        b"SECd\0\0\x02\0\0\0\0\0\x28\0\0\0",
    ]
    .concat()
}

fn bitmap(format: ImageFormat) -> Result<Vec<u8>, String> {
    let picture = RgbImage::from_fn(640, 480, |x, y| {
        image::Rgb([(x / 3) as u8, (y / 2) as u8, 90])
    });
    let mut bytes = Cursor::new(Vec::new());
    picture
        .write_to(&mut bytes, format)
        .map_err(|error| error.to_string())?;
    Ok(bytes.into_inner())
}

fn files() -> Result<Vec<(String, Vec<u8>)>, String> {
    let template = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../apple/MapleUITests/Fixtures/synthetic/grey-l018-rggb.dng");
    let dng = fs::read(template).map_err(|error| error.to_string())?;
    let tiff_based = TIFF_BASED.iter().flat_map(|extension| {
        [
            (format!("half.{extension}"), dng[..dng.len() / 2].to_vec()),
            (format!("header.{extension}"), dng[..200].to_vec()),
            (format!("nothing.{extension}"), Vec::new()),
        ]
    });
    let signed = SIGNED.iter().flat_map(|(extension, signature)| {
        [
            (format!("signature.{extension}"), signature.to_vec()),
            (
                format!("zeros.{extension}"),
                [*signature, &[0; 4096]].concat(),
            ),
        ]
    });
    let whole = [
        ("good.dng".to_owned(), dng.clone()),
        ("empty.x3f".to_owned(), empty_x3f()),
        ("good.jpg".to_owned(), bitmap(ImageFormat::Jpeg)?),
        ("good.png".to_owned(), bitmap(ImageFormat::Png)?),
        ("good.tif".to_owned(), bitmap(ImageFormat::Tiff)?),
    ];
    Ok(whole.into_iter().chain(tiff_based).chain(signed).collect())
}

fn main() -> Result<(), String> {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("usage: mixed-folder <out-dir>")?,
    );
    fs::create_dir_all(&out).map_err(|error| error.to_string())?;
    let files = files()?;
    for (name, bytes) in &files {
        fs::write(out.join(name), bytes).map_err(|error| error.to_string())?;
    }
    println!("{} files in {}", files.len(), out.display());
    Ok(())
}
