//! Offline Portra 400 study (#6529). See docs/strategy/milestones/portra-400.md.
mod footprint;
mod model;
use clap::Parser;
use raw_core::portra400::scanner;
use raw_core::{
    decode, film,
    image::{apply_orientation, ExifOrientation},
    pipeline::{develop_scene_linear_sized_from_raw_with_quality, RenderQuality},
    stages::{film_look, grain},
    types::adjustment::{AutoExposureMode, Profile},
    view::{agx, encode},
    xmp::AdjustmentModel,
    Image,
};
use std::{fs, path::PathBuf};

#[derive(Parser)]
#[command(
    about = "Render Portra 400 study arms A–E (Neutral, daylight curves, experimental scanner)"
)]
struct Args {
    raw: PathBuf,
    /// Use a separately decoded 16-bit linear sRGB TIFF as the study input.
    #[arg(long)]
    linear_srgb_tiff: Option<PathBuf>,
    /// New directory, created after successful rendering
    output: PathBuf,
    #[arg(long,default_value_t=1024,value_parser=clap::value_parser!(u32).range(1..=12000))]
    edge: u32,
    /// Effective sites per dye cell at the 2048-pixel reference edge. Set from the flat-field experiment.
    #[arg(long,value_parser=clap::value_parser!(u32).range(1..=65536))]
    sites: u32,
    /// Dye cloud Gaussian sigma in micrometres on the 36 mm gate
    #[arg(long, default_value_t = 0.)]
    cloud_um: f64,
    /// Independent dye cells per scanner pixel
    #[arg(long,default_value_t=4,value_parser=clap::value_parser!(u32).range(1..=256))]
    subcells: u32,
    #[arg(long, default_value_t = 0)]
    seed: u32,
    /// Amount for Maple's procedural grain control (arm E)
    #[arg(long,value_parser=clap::value_parser!(u32).range(0..=100))]
    grain: u32,
    #[arg(long,default_value_t=0,allow_hyphen_values=true,value_parser=clap::value_parser!(i32).range(-3..=4))]
    ev: i32,
    /// Develop the RAW once for the entire -3 through +4 EV study.
    #[arg(long, conflicts_with = "ev")]
    bracket: bool,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    if args.output.exists() {
        return Err("use a new output directory".into());
    }
    if !(0.0..=50.0).contains(&args.cloud_um) {
        return Err("cloud-um must be 0 to 50".into());
    }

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
    let stock = model::Model {
        cloud_um: args.cloud_um,
        sites: args.sites,
        seed: args.seed,
        subcells: args.subcells,
    };

    let lut = film::decode_mlut(&fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../resources/film-luts/color_negative_kodak_portra_400.mlut"),
    )?)
    .map_err(|e| format!("Portra LUT: {e:?}"))?;
    let exposures = if args.bracket {
        -3..=4
    } else {
        args.ev..=args.ev
    };
    let staging = tempfile::tempdir_in(
        args.output
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| std::path::Path::new(".")),
    )?;
    let (width, height) = if orientation.swaps_wh() {
        (scene.height, scene.width)
    } else {
        (scene.width, scene.height)
    };
    for ev in exposures {
        let scans = stock.scan(&scene.pixels, scene.width, ev.into());
        let output = if args.bracket {
            staging.path().join(format!("EV{ev}"))
        } else {
            staging.path().to_owned()
        };
        if args.bracket {
            fs::create_dir(&output)?;
        }
        for arm in ["A", "B", "C", "D", "E"] {
            let mut frame: Image = scene.clone();
            for (pixel, scan) in frame.pixels.iter_mut().zip(&scans) {
                *pixel = match arm {
                    "A" => pixel.map(|v| v * 2f32.powi(ev)),
                    "B" => scan.mean_density,
                    "C" => scan.grains,
                    "D" | "E" => scan.mean_scan,
                    _ => unreachable!(),
                };
            }
            agx::apply(&mut frame, edits.contrast, edits.whites);
            if arm == "A" {
                film_look::apply(&mut frame, &lut, 100.);
            }
            if arm == "E" {
                grain::apply(
                    &mut frame,
                    args.grain as f32,
                    edits.grain_size,
                    edits.grain_roughness,
                );
            }
            encode::rec2020_to_srgb(&mut frame);
            let rgb = encode::quantize_u8(&mut frame);
            let (_, _, rgb) = apply_orientation(&rgb, frame.width, frame.height, orientation);
            let png = raw_core::png::encode(width, height, &rgb)?;
            fs::write(output.join(format!("{arm}.png")), png)?;
        }
        let recipe = serde_json::json!({
            "experiment":"portra400-daylight-v4",
            "ev":ev,
            "cloud_um":args.cloud_um,
            "grain_chroma":scanner::GRAIN_CHROMA,
            "sites":args.sites,
            "subcells":args.subcells,
            "seed":args.seed,
            "grain":args.grain,
            "width":width,
            "height":height,
            "profile":"Neutral",
            "raw":args.raw,
            "linear_srgb_tiff":args.linear_srgb_tiff
        });
        fs::write(
            output.join("recipe.json"),
            serde_json::to_vec_pretty(&recipe)?,
        )?;
    }
    fs::rename(staging.path(), &args.output)?;
    Ok(())
}
