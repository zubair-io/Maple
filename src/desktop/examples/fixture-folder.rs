//! Builds a benchmark folder of N camera-like DNGs: a few distinct 24 MP lossless-compressed RAWs, each with a camera preview, hard-linked under N names.
//!
//! Usage: fixture-folder <out-dir> [count, default 2000] [distinct, default 12]
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

use rawler::dng::convert::{convert_raw_file, ConvertParams};

const WIDTH: u32 = 6000;
const HEIGHT: u32 = 4000;
const STRIP_OFFSET: usize = 518;
const ENTRY_SIZE: usize = 12;
const IMAGE_WIDTH: u16 = 256;
const IMAGE_LENGTH: u16 = 257;
const ROWS_PER_STRIP: u16 = 278;
const STRIP_BYTE_COUNTS: u16 = 279;

fn template() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../apple/MapleUITests/Fixtures/synthetic/grey-l018-rggb.dng")
}

fn set_long(header: &mut [u8], tag: u16, value: u32) -> Result<(), String> {
    let count = usize::from(u16::from_le_bytes([header[8], header[9]]));
    let entry = (0..count)
        .map(|index| 10 + index * ENTRY_SIZE)
        .find(|&entry| u16::from_le_bytes([header[entry], header[entry + 1]]) == tag)
        .ok_or_else(|| format!("the template DNG has no tag {tag}"))?;
    header[entry + 2..entry + 4].copy_from_slice(&4_u16.to_le_bytes());
    header[entry + 8..entry + 12].copy_from_slice(&value.to_le_bytes());
    Ok(())
}

/// A tinted diagonal gradient with sensor-like noise, different for each `seed`.
fn sample(x: u32, y: u32, seed: u32, noise: u64) -> u16 {
    let channel = (y & 1) * 2 + (x & 1);
    let tint = [seed * 37 % 7, seed * 11 % 5, seed * 53 % 7, seed * 29 % 9][channel as usize];
    let ramp = u64::from((x + y * (1 + seed % 3)) % WIDTH) * 24_000 / u64::from(WIDTH);
    let value = 2_000 + ramp + u64::from(tint) * 1_400 + noise % 700;
    u16::try_from(value.min(u64::from(u16::MAX))).unwrap_or(u16::MAX)
}

fn write_uncompressed(path: &Path, seed: u32) -> Result<(), String> {
    let template = std::fs::read(template()).map_err(|error| error.to_string())?;
    let mut header = template[..STRIP_OFFSET].to_vec();
    set_long(&mut header, IMAGE_WIDTH, WIDTH)?;
    set_long(&mut header, IMAGE_LENGTH, HEIGHT)?;
    set_long(&mut header, ROWS_PER_STRIP, HEIGHT)?;
    set_long(&mut header, STRIP_BYTE_COUNTS, WIDTH * HEIGHT * 2)?;
    let file = File::create(path).map_err(|error| error.to_string())?;
    let mut out = BufWriter::with_capacity(1 << 20, file);
    out.write_all(&header).map_err(|error| error.to_string())?;
    let mut state = 0x9E37_79B9_7F4A_7C15_u64 ^ u64::from(seed);
    let mut row = Vec::with_capacity(WIDTH as usize * 2);
    for y in 0..HEIGHT {
        row.clear();
        for x in 0..WIDTH {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            row.extend_from_slice(&sample(x, y, seed, state).to_le_bytes());
        }
        out.write_all(&row).map_err(|error| error.to_string())?;
    }
    out.flush().map_err(|error| error.to_string())
}

fn camera_like(out: &Path, seed: u32) -> Result<PathBuf, String> {
    let scratch = out.join(format!(".source-{seed}.dng"));
    write_uncompressed(&scratch, seed)?;
    let target = out.join(format!(".distinct-{seed:02}.dng"));
    let mut file = BufWriter::new(File::create(&target).map_err(|error| error.to_string())?);
    let params = ConvertParams {
        embedded: false,
        ..ConvertParams::default()
    };
    convert_raw_file(&scratch, &mut file, &params).map_err(|error| error.to_string())?;
    file.flush().map_err(|error| error.to_string())?;
    std::fs::remove_file(&scratch).map_err(|error| error.to_string())?;
    Ok(target)
}

fn main() -> Result<(), String> {
    let mut arguments = std::env::args().skip(1);
    let out = PathBuf::from(
        arguments
            .next()
            .ok_or("usage: fixture-folder <out-dir> [count] [distinct]")?,
    );
    let count: usize = arguments
        .next()
        .map_or(Ok(2000), |value| value.parse())
        .map_err(|_| "count")?;
    let distinct: u32 = arguments
        .next()
        .map_or(Ok(12), |value| value.parse())
        .map_err(|_| "distinct")?;
    std::fs::create_dir_all(&out).map_err(|error| error.to_string())?;
    let sources: Vec<PathBuf> = (0..distinct.max(1))
        .map(|seed| camera_like(&out, seed))
        .collect::<Result<_, _>>()?;
    for index in 0..count {
        let link = out.join(format!("IMG_{index:05}.dng"));
        let _ = std::fs::remove_file(&link);
        std::fs::hard_link(&sources[index % sources.len()], &link)
            .map_err(|error| error.to_string())?;
    }
    let bytes = std::fs::metadata(&sources[0])
        .map_err(|error| error.to_string())?
        .len();
    println!(
        "{count} photos in {} ({} distinct DNGs of {:.1} MB, hard-linked)",
        out.display(),
        sources.len(),
        bytes as f64 / 1e6
    );
    Ok(())
}
