// Recover the developed frame at the upload's sampling density. Row norms
// remove straightening rotation. Grain is sampled at pixel centres.
// A `window` states the frame outright (the cropped web live session).
pub(super) fn transform(
    (w, h): (u32, u32),
    [a, b, c, d, tx, ty]: [f32; 6],
    window: Option<crate::FrameWindow>,
) -> (f32, [f32; 4], [f32; 4]) {
    if let Some(crate::FrameWindow { origin, frame }) = window {
        return (
            frame.0.max(frame.1) as f32,
            [1., 0., origin.0 as f32, 0.],
            [0., 1., origin.1 as f32, 0.],
        );
    }
    let (w, h) = (w.max(1) as f32, h.max(1) as f32);
    let (x, y) = ((a / w).hypot(c / h).recip(), (b / w).hypot(d / h).recip());
    if ![x, y, tx, ty].iter().all(|v| v.is_finite()) || x < 1. || y < 1. {
        return (w.max(h), [1., 0., 0., 0.], [0., 1., 0., 0.]);
    }
    let (x, y) = (x.round(), y.round());
    if b == 0. && c == 0. && a > 0. && d > 0. {
        return (
            x.max(y),
            [1., 0., (tx * x).round(), 0.],
            [0., 1., (ty * y).round(), 0.],
        );
    }
    (
        x.max(y),
        [a * x / w, c * x / h, tx * x, 0.],
        [b * y / w, d * y / h, ty * y, 0.],
    )
}

#[test]
fn rotated_crop_preserves_sensor_scale_and_origin() {
    let (edge, x, y) = transform((64, 128), [0., 0.5, -0.5, 0., 0.75, 0.25], None);
    assert_eq!(edge, 256.);
    assert_eq!(x, [0., -1., 192., 0.]);
    assert_eq!(y, [1., 0., 32., 0.]);
}
