use super::*;
use maple_pano::{
    camera::focal_px_for_hfov,
    prng::SplitMix64,
    render::{build_camera_set, render_frame, CameraSetOptions, Pattern},
    source::EquirectSource,
};

#[allow(dead_code)]
#[path = "../../../raw-pipeline/maple-pano/src/bin/pano-gen-fixture/dng.rs"]
mod dng;

const AMPLE: u64 = 16_000_000_000;
const MOST: usize = 256_000_000;
const FRAME: (u32, u32) = (800, 600);
const FOV_DEG: f64 = 60.0;

fn never() -> bool {
    false
}

fn defaults() -> Choices {
    Choices::new(false, true, 0).unwrap()
}

/// Value noise at three sizes, so no patch of the scene looks like another.
fn scene(width: u32) -> EquirectSource {
    let hash = |x: u32, y: u32, salt: u32| {
        let mixed = (u64::from(x) << 40 | u64::from(y) << 16 | u64::from(salt))
            .wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mixed = (mixed ^ (mixed >> 31)).wrapping_mul(0xFF51_AFD7_ED55_8CCD);
        ((mixed >> 48) & 0xFFFF) as f32 / 65_535.0
    };
    let level = |x: u32, y: u32, cell: u32, salt: u32| {
        let (column, row) = (x / cell, y / cell);
        let (across, down) = (
            (x % cell) as f32 / cell as f32,
            (y % cell) as f32 / cell as f32,
        );
        let along =
            |row| hash(column, row, salt) * (1.0 - across) + hash(column + 1, row, salt) * across;
        along(row) * (1.0 - down) + along(row + 1) * down
    };
    let height = width / 2;
    let pixels = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| {
            [0, 1, 2].map(|channel| {
                0.5 * level(x, y, 40, channel)
                    + 0.25 * level(x, y, 10, 10 + channel)
                    + 0.125 * level(x, y, 3, 20 + channel)
            })
        })
        .collect();
    EquirectSource {
        width,
        height,
        pixels,
    }
}

/// Three frames of one scene, each turned half a frame from the last.
fn sweep(folder: &Path) -> Vec<PathBuf> {
    let source = scene(4096);
    let options = CameraSetOptions {
        count: 3,
        pattern: Pattern::Ring { full: false },
        fov_deg: FOV_DEG,
        overlap: 0.5,
        pitch_deg: 0.0,
        jitter_deg: 0.0,
        k1: 0.0,
        k2: 0.0,
        width: FRAME.0,
        height: FRAME.1,
    };
    let diagonal = f64::from(FRAME.0).hypot(f64::from(FRAME.1));
    let focal = (focal_px_for_hfov(FOV_DEG, FRAME.0) * 43.266_615 / diagonal) as u16;
    build_camera_set(&options, &mut SplitMix64::new(7))
        .unwrap()
        .iter()
        .enumerate()
        .map(|(index, camera)| {
            let path = folder.join(format!("{index}.dng"));
            let frame = render_frame(&source, &camera.to_camera(), 1).unwrap();
            dng::write_linearraw_dng(&path, FRAME.0, FRAME.1, &frame, u32::from(focal), 1, focal)
                .unwrap();
            path
        })
        .collect()
}

#[test]
fn a_sweep_previews_and_merges_into_one_wide_png() {
    let folder = tempfile::tempdir().unwrap();
    let panorama = Panorama::new(sweep(folder.path()));
    let preview = panorama.preview(defaults(), AMPLE, &never).unwrap();
    assert!(
        preview.size.0 > preview.size.1,
        "a preview of {:?}",
        preview.size
    );
    assert_eq!(
        preview.rgb.len(),
        (preview.size.0 * preview.size.1 * 3) as usize
    );
    assert!(panorama.solved().is_some());

    let merged = folder.path().join("merged.png");
    panorama.merge(defaults(), AMPLE, &merged, &never).unwrap();
    let (width, height) = image::image_dimensions(&merged).unwrap();
    assert!(
        width > FRAME.0 * 3 / 2,
        "merged {width} by {height} from frames {FRAME:?}"
    );
    assert!(width.abs_diff(preview.full.0) * 10 < width);
    assert_eq!(panorama.reached() >> 32, 5);
}

#[test]
fn a_cancelled_merge_says_so_and_leaves_no_panorama() {
    let folder = tempfile::tempdir().unwrap();
    let panorama = Panorama::new(sweep(folder.path()));
    let merged = folder.path().join("merged.png");
    let stopped = panorama.merge(defaults(), AMPLE, &merged, &|| true);
    assert_eq!(stopped.unwrap_err(), "Cancelled");
    assert!(!merged.exists());
}

fn load(frame_count: u64, largest_frame_px: u64) -> PanoStitchLoad {
    PanoStitchLoad {
        frame_count,
        largest_frame_px,
        proxy_long_edge: 1600,
        threads: 8,
        ml_matcher: false,
        profile: PanoMemoryProfile::Server,
    }
}

#[test]
fn a_tight_limit_shrinks_the_panorama_and_a_tighter_one_refuses_it() {
    let drone = load(21, 20_000_000);
    assert_eq!(canvas_within(&drone, MOST, AMPLE), Ok(MOST));
    let tight = drone.composite_bytes(60_000_000, 1);
    assert_eq!(canvas_within(&drone, MOST, tight), Ok(60_000_000));
    let refused = canvas_within(&drone, MOST, 1_000_000_000).unwrap_err();
    assert!(refused.contains("1.0 GB is free"), "{refused}");
}

#[test]
fn an_unreadable_frame_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let frames = ["a.dng", "b.dng"].map(|name| {
        let path = folder.path().join(name);
        std::fs::write(&path, b"frame").unwrap();
        path
    });
    let panorama = Panorama::new(frames.to_vec());
    assert!(panorama.preview(defaults(), AMPLE, &never).is_err());
}

#[test]
fn only_the_three_strategies_are_known() {
    assert!(Choices::new(true, false, 2).is_ok());
    assert!(Choices::new(true, false, 3).is_err());
}
