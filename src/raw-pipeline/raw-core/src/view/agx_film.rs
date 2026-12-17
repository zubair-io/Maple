use super::{agx_pixel, apply, ColorSpace, Image};
use rayon::prelude::*;

/// Apply the stock before tone mapping and mix the two view results in
/// display-linear Rec.2020, before any downstream display grading.
pub fn apply_with_film(
    img: &mut Image,
    model: &crate::types::adjustment::AdjustmentModel,
    footprint: Option<crate::portra400::Footprint>,
) {
    let Some(stock) = crate::portra400::Settings::from_model(model) else {
        apply(img, model.contrast, model.whites);
        return;
    };
    img.assert_space(ColorSpace::SceneLinearRec2020);
    let whites = if model.whites > 0.0 {
        let anchor = img
            .whites_anchor_ev
            .unwrap_or_else(|| crate::view::whites_anchor::measure(img.pixels.len(), |i| img.pixels[i]));
        crate::view::whites_anchor::resolve(model.whites, anchor)
    } else {
        model.whites
    };
    let slope = 1.0 + (model.contrast / 100.0) * 0.5;
    let width = img.width;
    let footprint =
        footprint.unwrap_or_else(|| crate::portra400::Footprint::full_frame(width, img.height));
    let gain = stock.gain();
    let table = crate::portra400::stocks::table(stock.code);
    img.pixels.par_iter_mut().enumerate().for_each(|(i, p)| {
        let x = (i % width as usize) as u32;
        let y = (i / width as usize) as u32;
        let transformed = match table {
            Some(t) => crate::portra400::stocks::render(t, *p, x, y, footprint, gain),
            None => crate::portra400::scene_pixel(*p, x, y, footprint, gain),
        };
        let simulated = agx_pixel(transformed, slope, whites);
        *p = if stock.strength == 1.0 {
            simulated
        } else {
            let baseline = agx_pixel(*p, slope, whites);
            std::array::from_fn(|c| baseline[c] + stock.strength * (simulated[c] - baseline[c]))
        };
    });
    img.space = ColorSpace::DisplayLinearRec2020;
}
