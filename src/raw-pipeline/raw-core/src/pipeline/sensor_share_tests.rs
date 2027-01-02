use super::*;
use crate::pipeline::{
    develop_scene_linear_sized_from_raw_with_quality, render_capture_sized_sensor_framed_f32,
};
use crate::test_support::synth_dng::SyntheticGreyDng;

fn textured_sensor() -> RawImage {
    let bytes = SyntheticGreyDng {
        width: 96,
        height: 64,
        ..Default::default()
    }
    .write_to_bytes();
    let mut raw = crate::decode::decode_bytes(&bytes, "dng").expect("synthetic decode");
    let white = raw.white_level;
    raw.raw_data = (0..raw.raw_data.len() as u32)
        .map(|i| {
            let hashed = i.wrapping_mul(2_654_435_761) >> 7;
            // Every eleventh sample clips, so highlight recovery has work.
            if i % 11 == 0 {
                white as u16
            } else {
                (hashed % white) as u16
            }
        })
        .collect();
    raw
}

fn scene(raw: &RawImage, model: &AdjustmentModel, edge: u32) -> Vec<[f32; 3]> {
    develop_scene_linear_sized_from_raw_with_quality(raw, model, RenderQuality::Amaze, edge)
        .expect("develop")
        .pixels
}

fn capture(raw: &RawImage, model: &AdjustmentModel, edge: u32) -> Vec<f32> {
    render_capture_sized_sensor_framed_f32(
        raw,
        model,
        RenderQuality::Amaze,
        edge,
        crate::CancelToken::never(),
    )
    .expect("capture")
    .rgba
}

fn kept() -> bool {
    slot().as_ref().is_some_and(|s| s.decoded.is_some())
}

/// The slot is global, so tests that hold a guard take turns.
static GUARDED: Mutex<()> = Mutex::new(());

fn take_turn() -> std::sync::MutexGuard<'static, ()> {
    GUARDED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn preview(raw: &RawImage, model: &AdjustmentModel, edge: u32) -> Vec<[f32; 3]> {
    develop_scene_linear_sized_from_raw_with_quality(raw, model, RenderQuality::Preview, edge)
        .expect("develop")
        .pixels
}

fn camera_buffer(raw: &RawImage, model: &AdjustmentModel) -> Vec<[f32; 3]> {
    let cancel = crate::CancelToken::never();
    crate::pipeline::develop_sized::develop_sized_camera(
        raw,
        model,
        RenderQuality::Preview,
        24,
        cancel,
    )
    .expect("camera buffer")
    .camera_rgb
    .pixels
}

#[test]
fn no_late_edit_reaches_the_camera_buffer() {
    let raw = textured_sensor();
    let opened = AdjustmentModel::default();
    let edited = camera_key::with_every_late_edit(opened.clone());
    assert!(camera_buffer(&raw, &edited) == camera_buffer(&raw, &opened));
}

#[test]
fn edits_start_from_the_kept_camera_buffer_and_match_a_fresh_develop() {
    let _turn = take_turn();
    let raw = textured_sensor();
    let opened = AdjustmentModel::default();
    let exposed = AdjustmentModel {
        exposure: 0.7,
        ..AdjustmentModel::default()
    };
    let recovery_off = AdjustmentModel {
        highlight_recovery: HighlightRecoveryMode::Off,
        ..AdjustmentModel::default()
    };
    let steps = [
        (&opened, 24, false),
        (&exposed, 24, true),
        (&recovery_off, 24, false),
        (&exposed, 24, true),
        (&exposed, 16, false),
        (&opened, 24, true),
        (&recovery_off, 24, false),
    ];
    let alone = steps.map(|(model, edge, _)| preview(&raw, model, edge));
    let share = SensorShare::for_edits(&raw);
    for (step, (model, edge, kept)) in steps.into_iter().enumerate() {
        let before = CAMERA_HITS.load(Ordering::Relaxed);
        assert!(preview(&raw, model, edge) == alone[step], "step {step}");
        let hit = CAMERA_HITS.load(Ordering::Relaxed) > before;
        assert_eq!(hit, kept, "step {step}");
    }
    drop(share);
    assert!(slot().is_none(), "dropping the guard frees the buffers");
}

#[test]
fn a_guard_that_keeps_no_camera_buffer_leaves_develops_alone() {
    let _turn = take_turn();
    let (raw, other) = (textured_sensor(), textured_sensor());
    let opened = AdjustmentModel::default();
    let alone = preview(&raw, &opened, 24);
    let hits = CAMERA_HITS.load(Ordering::Relaxed);
    let opening = SensorShare::begin(&raw);
    assert!(preview(&raw, &opened, 24) == alone);
    assert!(preview(&raw, &opened, 24) == alone);
    drop(opening);
    let _other = SensorShare::for_edits(&other);
    assert!(preview(&raw, &opened, 24) == alone);
    assert!(preview(&raw, &opened, 24) == alone);
    assert_eq!(CAMERA_HITS.load(Ordering::Relaxed), hits);
}

#[test]
fn a_decode_outside_the_share_leaves_the_slot_free() {
    let _turn = take_turn();
    let (raw, other) = (textured_sensor(), textured_sensor());
    let _share = SensorShare::begin(&other);
    decoded(&raw, &AdjustmentModel::default(), true, || {
        assert!(SHARED.try_lock().is_ok(), "a develop holds the slot");
        Ok(Image::new(
            1,
            1,
            crate::image::ColorSpace::SceneLinearRec2020,
        ))
    })
    .expect("decodes");
}

#[test]
fn shared_develops_match_unshared_ones_byte_for_byte() {
    let _turn = take_turn();
    let raw = textured_sensor();
    let user = AdjustmentModel {
        exposure: 0.7,
        ..AdjustmentModel::default()
    };
    let recovery_off = AdjustmentModel {
        highlight_recovery: HighlightRecoveryMode::Off,
        ..AdjustmentModel::default()
    };
    assert_ne!(
        recovery_off.highlight_recovery,
        AdjustmentModel::default().highlight_recovery
    );
    let alone = (
        capture(&raw, &user, 40),
        scene(&raw, &AdjustmentModel::default(), 40),
        scene(&raw, &user, 24),
        scene(&raw, &recovery_off, 40),
        scene(&raw, &user, 64),
    );
    let other = textured_sensor();
    let other_alone = scene(&other, &user, 40);
    assert!(!kept(), "nothing is kept without a guard");

    let share = SensorShare::begin(&raw);
    let hits = || HITS.load(Ordering::Relaxed);
    let before = hits();
    let first = capture(&raw, &user, 40);
    assert!(kept(), "a half-resolution decode is kept under the guard");
    let default_40 = scene(&raw, &AdjustmentModel::default(), 40);
    let user_24 = scene(&raw, &user, 24);
    assert_eq!(
        hits() - before,
        2,
        "same sensor settings start from the copy"
    );
    let shared = (
        first,
        default_40,
        user_24,
        scene(&raw, &recovery_off, 40),
        scene(&raw, &user, 64),
    );
    assert_eq!(
        hits() - before,
        2,
        "other settings and full-size develops decode"
    );
    assert!(shared == alone, "shared develops differ from unshared ones");

    assert!(
        scene(&other, &user, 40) == other_alone,
        "another RAW never takes the guarded one's decode"
    );
    drop(share);
    assert!(!kept(), "dropping the guard frees the decode");
}

#[test]
fn only_a_half_resolution_develop_shares() {
    let raw = textured_sensor();
    assert!(demosaics_half(&raw, RenderQuality::Amaze, 48));
    assert!(!demosaics_half(&raw, RenderQuality::Amaze, 49));
    assert!(!demosaics_half(&raw, RenderQuality::Preview, 24));
}
