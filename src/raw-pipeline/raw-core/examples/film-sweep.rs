//! Compare production film views with grain off and at default for a RAW
//! or an explicitly supplied 16-bit linear sRGB study TIFF. CSV on stdout.
use clap::Parser;
use raw_core::{
    decode,
    image::{apply_orientation, ExifOrientation},
    pipeline::{develop_scene_linear_sized_from_raw_with_quality, RenderQuality},
    portra400::stocks::IDS,
    types::adjustment::{AutoExposureMode, Profile},
    view::{agx, encode},
    xmp::AdjustmentModel,
    Image,
};
use std::{error::Error, fs, path::PathBuf};

#[derive(Parser)]
struct Args {
    raw: PathBuf,
    output: PathBuf,
    #[arg(long)]
    linear_srgb_tiff: Option<PathBuf>,
    #[arg(long,default_value_t=512,value_parser=clap::value_parser!(u32).range(1..=12000))]
    edge: u32,
}

fn main() -> Result<(), Box<dyn Error>> {
    let args = Args::parse();
    let edits = AdjustmentModel {
        auto_exposure: AutoExposureMode::Off,
        profile: Profile::Neutral,
        ..Default::default()
    };
    let (scene, orientation) = if let Some(path) = &args.linear_srgb_tiff {
        let image::DynamicImage::ImageRgb16(input) = image::open(path)? else {
            return Err("expected 16-bit RGB".into());
        };
        let mut scene = Image::new(
            input.width(),
            input.height(),
            raw_core::ColorSpace::SceneLinearRec2020,
        );
        for (pixel, sample) in scene.pixels.iter_mut().zip(input.pixels()) {
            let linear = sample.0.map(|value| f32::from(value) / 65535.);
            *pixel = raw_core::color::matrices::M_SRGB_TO_REC2020.mul_vec(linear);
        }
        raw_core::pipeline::downsample_image_area(&mut scene, args.edge);
        (scene, ExifOrientation::Normal)
    } else {
        let raw = decode::decode(&args.raw)?;
        let scene = develop_scene_linear_sized_from_raw_with_quality(
            &raw,
            &edits,
            RenderQuality::Full,
            args.edge,
        )?;
        (scene, raw.orientation)
    };
    if scene.pixels.iter().flatten().any(|v| !v.is_finite()) {
        return Err("nonfinite scene".into());
    }
    fs::create_dir(&args.output)?;
    for id in IDS {
        let mut previous = -1.;
        for ev in -3..=4 {
            let mut frame = scene.clone();
            for pixel in &mut frame.pixels {
                *pixel = pixel.map(|v| v * 2f32.powi(ev));
            }
            let render = |mut f: Image, film_grain| -> Result<Vec<u8>, Box<dyn Error>> {
                let model = AdjustmentModel {
                    film_look: id.into(),
                    film_strength: 100.,
                    film_grain,
                    ..edits.clone()
                };
                agx::apply_with_film(&mut f, &model, None);
                if f.pixels.iter().flatten().any(|v| !v.is_finite()) {
                    return Err(format!("nonfinite view {id} EV {ev}").into());
                }
                encode::rec2020_to_srgb(&mut f);
                Ok(encode::quantize_u8(&mut f))
            };
            let smooth = render(frame.clone(), 0.)?;
            let grain = render(frame, edits.film_grain)?;
            let y = |rgb: &[u8]| {
                0.2126 * rgb[0] as f64 + 0.7152 * rgb[1] as f64 + 0.0722 * rgb[2] as f64
            };
            let n = scene.pixels.len() as f64;
            let mean = smooth.chunks_exact(3).map(y).sum::<f64>() / n;
            let rms = (smooth
                .chunks_exact(3)
                .zip(grain.chunks_exact(3))
                .map(|(a, b)| (y(a) - y(b)).powi(2))
                .sum::<f64>()
                / n)
                .sqrt();
            println!("{id},{ev},{mean:.6},{rms:.6}");
            if mean + 0.01 < previous {
                return Err(format!("reversed wedge {id} EV {ev}").into());
            }
            previous = mean;
            if ev == 0 {
                let (w, h, rgb) = apply_orientation(&grain, scene.width, scene.height, orientation);
                fs::write(
                    args.output.join(format!("{id}.png")),
                    raw_core::png::encode(w, h, &rgb)?,
                )?;
            }
        }
    }
    Ok(())
}
