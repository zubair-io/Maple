use super::*;

fn frame(scale: f64, x: f64) -> SettleFrame {
    SettleFrame {
        scale,
        pan: Size::new(x, 0.0),
    }
}

#[test]
fn a_settle_starts_on_the_shown_frame_and_ends_on_the_target() {
    let (from, to) = (frame(0.25, 0.0), frame(1.0, 40.0));
    assert_eq!(settle_frame(from, to, 0.0), Some(from));
    assert_eq!(settle_frame(from, to, SETTLE_SECONDS), None);
    assert_eq!(settle_frame(from, to, f64::NAN), None);
}

#[test]
fn the_scale_eases_geometrically_and_never_overshoots() {
    let (from, to) = (frame(0.25, 0.0), frame(1.0, 40.0));
    let frames: Vec<SettleFrame> = (1..35)
        .filter_map(|step| settle_frame(from, to, f64::from(step) * 0.01))
        .collect();
    assert!(frames.windows(2).all(|pair| pair[0].scale < pair[1].scale));
    assert!(frames
        .iter()
        .all(|shown| shown.scale < 1.0 && shown.pan.width < 40.0));
    let halfway = frames
        .iter()
        .find(|shown| shown.pan.width >= 20.0)
        .expect("the pan passes its midpoint");
    assert!((halfway.scale - 0.5).abs() < 0.05);
}

#[test]
fn the_settle_eases_in_and_out() {
    let (from, to) = (frame(1.0, 0.0), frame(1.0, 100.0));
    let at = |s: f64| settle_frame(from, to, s).map_or(100.0, |f| f.pan.width);
    let first = at(0.01) - at(0.0);
    let middle = at(0.06) - at(0.05);
    let last = at(0.34) - at(0.33);
    assert!(first < middle && last < middle, "{first} {middle} {last}");
}

#[test]
fn matching_or_undrawable_frames_do_not_animate() {
    assert!(!settle_moves(frame(1.0, 10.0), frame(1.00001, 10.1)));
    assert!(!settle_moves(frame(0.0, 0.0), frame(1.0, 0.0)));
    assert!(!settle_moves(frame(1.0, f64::NAN), frame(1.0, 0.0)));
    assert!(settle_moves(frame(0.9, 0.0), frame(1.0, 0.0)));
}

#[test]
fn a_flicked_spring_carries_on_at_its_speed() {
    let early = critically_damped(0.0, 100.0, 1000.0, 20.0, 0.001);
    assert!((early - 1.0).abs() < 0.1, "{early}");
    assert!((critically_damped(0.0, 100.0, 0.0, 20.0, 5.0) - 100.0).abs() < 1e-9);
}
