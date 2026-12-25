use super::{features::Gray, zoom};

fn scene(u: f64, v: f64) -> f64 {
    0.5 + 0.12 * (41. * u + 17. * v).sin()
        + 0.1 * (23. * v - 37. * u).cos()
        + 0.08 * (71. * u * v).sin()
}

fn grid(value: impl Fn(f64, f64) -> f64) -> Gray {
    let at = |i: usize| ((i % 256) as f64 + 0.5) / 256.;
    Gray {
        width: 256,
        height: 256,
        pixels: (0..256 * 256).map(|i| value(at(i), at(i / 256))).collect(),
    }
}

fn zoomed(scale: f64) -> Gray {
    let map = move |u: f64| 0.5 + (u - 0.5) * scale;
    grid(|u, v| 0.6 * scene(map(u), map(v)).powi(2) + 0.1)
}

#[test]
fn centred_zooms_beyond_the_registration_are_measured_through_a_tone_curve() {
    for scale in [0.97, 0.9, 0.82] {
        let found = zoom::estimate(&grid(scene), &zoomed(scale)).expect("a zoomed view");
        assert!((found - scale).abs() <= 0.0015, "{scale}: {found}");
    }
}

#[test]
fn frames_the_registration_carries_are_left_alone() {
    for scale in [1.02, 1., 0.99, 0.98] {
        assert_eq!(
            zoom::estimate(&grid(scene), &zoomed(scale)),
            None,
            "{scale}"
        );
    }
}

#[test]
fn unrelated_and_flat_previews_have_no_zoom() {
    let other = grid(|u, v| 0.5 + 0.2 * (61. * v + 5. * u * u).sin() * (13. * u).cos());
    assert_eq!(zoom::estimate(&grid(scene), &other), None);
    assert_eq!(zoom::estimate(&grid(scene), &grid(|_, _| 0.4)), None);
}
