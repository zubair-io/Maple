//! One grid tile from a RAW's embedded preview, for a web decode worker.
//!
//! Built without atomics so it runs in any worker, with or without
//! cross-origin isolation.

use image::imageops::FilterType;
use image::RgbImage;
use wasm_bindgen::prelude::*;

/// A `cell` × `cell` RGBA8 tile: the embedded preview, upright, centre
/// cropped to a square (the grid's fill mode).
#[wasm_bindgen(js_name = rawTile)]
pub fn raw_tile(raw: &[u8], ext: &str, cell: u32) -> Result<Vec<u8>, JsError> {
    let (preview, orientation) = raw_core::preview::extract_embedded_preview(raw, ext)
        .map_err(|error| JsError::new(&error.to_string()))?;
    let rgb = raw_core::preview::resize_long_edge(preview, cell * 2);
    let (width, height) = rgb.dimensions();
    let (upright_width, upright_height, upright) =
        raw_core::image::apply_orientation(rgb.as_raw(), width, height, orientation);
    let upright = RgbImage::from_raw(upright_width, upright_height, upright)
        .ok_or_else(|| JsError::new("preview has the wrong size"))?;
    Ok(square_tile(&upright, cell))
}

fn square_tile(image: &RgbImage, cell: u32) -> Vec<u8> {
    let side = image.width().min(image.height()).max(1);
    let left = (image.width() - side) / 2;
    let top = (image.height() - side) / 2;
    let square = image::imageops::crop_imm(image, left, top, side, side).to_image();
    let tile = image::imageops::resize(&square, cell, cell, FilterType::Triangle);
    tile.pixels()
        .flat_map(|pixel| [pixel[0], pixel[1], pixel[2], 255])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crops_to_the_centre_square() {
        let wide = RgbImage::from_fn(30, 10, |x, _| {
            if (10..20).contains(&x) {
                image::Rgb([255, 0, 0])
            } else {
                image::Rgb([0, 0, 255])
            }
        });
        let tile = square_tile(&wide, 4);
        assert_eq!(tile.len(), 4 * 4 * 4);
        assert!(tile.chunks(4).all(|px| px[0] > 200 && px[2] < 50));
    }
}
