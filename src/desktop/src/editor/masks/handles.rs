//! Where a gradient's or an ellipse's handles sit and what dragging one does, in the
//! mask's own normalized space: the inverse of raw-core's `radial_weight` rotation, as
//! the Windows overlay's math.
use raw_core::types::{Mask, Point2};

const ROTATE_REACH: f32 = 1.3;
const MIN_RADIUS: f32 = 0.005;
const OUTLINE_STEPS: usize = 72;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    LinearStart,
    LinearEnd,
    LinearBody,
    RadialCenter,
    RadialRadiusX,
    RadialRadiusY,
    RadialRotate,
}

impl Handle {
    pub fn name(self) -> &'static str {
        match self {
            Self::LinearStart => "Gradient start",
            Self::LinearEnd => "Gradient end",
            Self::LinearBody => "Move gradient",
            Self::RadialCenter => "Move ellipse",
            Self::RadialRadiusX => "Ellipse width",
            Self::RadialRadiusY => "Ellipse height",
            Self::RadialRotate => "Rotate ellipse",
        }
    }
}

fn offset(from: Point2, (across, down): (f32, f32), angle: f32) -> Point2 {
    let (sin, cos) = angle.sin_cos();
    Point2::new(
        from.x + cos * across - sin * down,
        from.y + sin * across + cos * down,
    )
}

fn midpoint(a: Point2, b: Point2) -> Point2 {
    Point2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
}

/// The handles of a gradient or an ellipse, the ones drawn on top last.
pub fn positions(mask: &Mask) -> Vec<(Handle, Point2)> {
    match *mask {
        Mask::Linear { start, end, .. } => vec![
            (Handle::LinearBody, midpoint(start, end)),
            (Handle::LinearStart, start),
            (Handle::LinearEnd, end),
        ],
        Mask::Radial {
            center,
            radii,
            angle,
            ..
        } => vec![
            (Handle::RadialCenter, center),
            (Handle::RadialRadiusX, offset(center, (radii.x, 0.0), angle)),
            (Handle::RadialRadiusY, offset(center, (0.0, radii.y), angle)),
            (
                Handle::RadialRotate,
                offset(center, (radii.x * ROTATE_REACH, 0.0), angle),
            ),
        ],
        _ => Vec::new(),
    }
}

/// The lines that show the shape: a gradient's axis, or an ellipse with its rotation arm.
pub fn outline(mask: &Mask) -> Vec<Vec<Point2>> {
    match *mask {
        Mask::Linear { start, end, .. } => vec![vec![start, end]],
        Mask::Radial {
            center,
            radii,
            angle,
            ..
        } => {
            let ellipse = (0..=OUTLINE_STEPS)
                .map(|step| {
                    let turn = step as f32 / OUTLINE_STEPS as f32 * std::f32::consts::TAU;
                    offset(center, (radii.x * turn.cos(), radii.y * turn.sin()), angle)
                })
                .collect();
            let arm = vec![
                offset(center, (radii.x, 0.0), angle),
                offset(center, (radii.x * ROTATE_REACH, 0.0), angle),
            ];
            vec![ellipse, arm]
        }
        _ => Vec::new(),
    }
}

/// `mask` after `handle` is dragged to `to`.
pub fn dragged(mask: &Mask, handle: Handle, to: Point2) -> Mask {
    let mut next = mask.clone();
    match (&mut next, handle) {
        (Mask::Linear { start, .. }, Handle::LinearStart) => *start = to,
        (Mask::Linear { end, .. }, Handle::LinearEnd) => *end = to,
        (Mask::Linear { start, end, .. }, Handle::LinearBody) => {
            let middle = midpoint(*start, *end);
            let (across, down) = (to.x - middle.x, to.y - middle.y);
            *start = Point2::new(start.x + across, start.y + down);
            *end = Point2::new(end.x + across, end.y + down);
        }
        (Mask::Radial { center, .. }, Handle::RadialCenter) => *center = to,
        (
            Mask::Radial {
                center,
                radii,
                angle,
                ..
            },
            Handle::RadialRadiusX | Handle::RadialRadiusY,
        ) => {
            let (across, down) = (to.x - center.x, to.y - center.y);
            let (sin, cos) = angle.sin_cos();
            if handle == Handle::RadialRadiusX {
                radii.x = (cos * across + sin * down).abs().max(MIN_RADIUS);
            } else {
                radii.y = (cos * down - sin * across).abs().max(MIN_RADIUS);
            }
        }
        (Mask::Radial { center, angle, .. }, Handle::RadialRotate) => {
            *angle = (to.y - center.y).atan2(to.x - center.x);
        }
        _ => {}
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ellipse(angle: f32) -> Mask {
        Mask::Radial {
            center: Point2::new(0.5, 0.5),
            radii: Point2::new(0.2, 0.1),
            angle,
            feather: 0.5,
            invert: false,
        }
    }

    fn close(a: Point2, b: Point2) -> bool {
        (a.x - b.x).abs() < 1e-5 && (a.y - b.y).abs() < 1e-5
    }

    #[test]
    fn a_handle_dragged_to_where_it_sits_changes_nothing() {
        let gradient = Mask::Linear {
            start: Point2::new(0.3, 0.4),
            end: Point2::new(0.7, 0.6),
            feather: 0.5,
        };
        for mask in [gradient, ellipse(0.0), ellipse(0.6)] {
            for (handle, at) in positions(&mask) {
                let moved = positions(&dragged(&mask, handle, at));
                let same = positions(&mask)
                    .iter()
                    .zip(&moved)
                    .all(|(before, after)| close(before.1, after.1));
                assert!(same, "{handle:?}");
            }
        }
    }

    #[test]
    fn the_radius_handles_read_the_pointer_along_the_turned_axes() {
        let quarter = std::f32::consts::FRAC_PI_2;
        let Mask::Radial { radii, .. } = dragged(
            &ellipse(quarter),
            Handle::RadialRadiusX,
            Point2::new(0.5, 0.8),
        ) else {
            panic!("not an ellipse");
        };
        assert!((radii.x - 0.3).abs() < 1e-5 && radii.y == 0.1);
        let Mask::Radial { radii, angle, .. } =
            dragged(&ellipse(0.0), Handle::RadialRadiusY, Point2::new(0.5, 0.5))
        else {
            panic!("not an ellipse");
        };
        assert_eq!((radii.y, angle), (MIN_RADIUS, 0.0));
        let Mask::Radial { angle, .. } =
            dragged(&ellipse(0.0), Handle::RadialRotate, Point2::new(0.5, 0.9))
        else {
            panic!("not an ellipse");
        };
        assert!((angle - quarter).abs() < 1e-5);
    }

    #[test]
    fn the_body_handle_moves_both_ends_and_other_masks_have_no_handles() {
        let gradient = Mask::Linear {
            start: Point2::new(0.25, 0.5),
            end: Point2::new(0.75, 0.5),
            feather: 0.5,
        };
        let Mask::Linear { start, end, .. } =
            dragged(&gradient, Handle::LinearBody, Point2::new(0.5, 0.75))
        else {
            panic!("not a gradient");
        };
        assert!(close(start, Point2::new(0.25, 0.75)) && close(end, Point2::new(0.75, 0.75)));
        assert!(positions(&Mask::Everywhere).is_empty() && outline(&Mask::Everywhere).is_empty());
        assert_eq!(outline(&ellipse(0.3))[0].len(), OUTLINE_STEPS + 1);
    }
}
