//! The point-list rules the tone curve plot edits by, as the Mac's ToneCurveEditing: a
//! list stays sorted by input, inside the `[0, 1]` square, never two points at one
//! input, and the identity is the empty list, so an untouched curve leaves the sidecar
//! clean. The two end points move only up and down.
use raw_core::types::adjustment::ToneCurvePoint;

/// Closest two points may sit along the input axis.
pub const MIN_X_GAP: f32 = 1.0 / 256.0;

/// How near, in curve units, a press must land to grab a point: the Mac's pointer radius.
pub const HIT_RADIUS: f32 = 0.05;

/// The Mac's smallest gap between two split points, in region-axis units.
const MIN_SPLIT_GAP: f32 = 5.0;

/// The list to edit against: the identity shows as its two corner points, so a first
/// press adds a point to a curve with ends rather than a lone point, which the render
/// would read as one flat tone.
pub fn materialize(points: &[ToneCurvePoint]) -> Vec<ToneCurvePoint> {
    if points.is_empty() {
        vec![(0.0, 0.0), (1.0, 1.0)]
    } else {
        let mut sorted = points.to_vec();
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
        sorted
    }
}

/// The list as stored: the bare corners are the identity, written as empty.
pub fn stored(points: Vec<ToneCurvePoint>) -> Vec<ToneCurvePoint> {
    if is_bare_identity(&points) {
        Vec::new()
    } else {
        points
    }
}

pub fn is_bare_identity(points: &[ToneCurvePoint]) -> bool {
    points == [(0.0, 0.0), (1.0, 1.0)]
}

/// Draws as the straight diagonal: the empty identity, or the bare corners Lightroom
/// writes for every curve it leaves alone.
pub fn is_straight(points: &[ToneCurvePoint]) -> bool {
    points.is_empty() || is_bare_identity(points)
}

/// Whether two lists draw the same curve once both are read as the plot reads them.
pub fn same_curve(a: &[ToneCurvePoint], b: &[ToneCurvePoint]) -> bool {
    stored(materialize(a)) == stored(materialize(b))
}

/// `value` held to `[low, high]`; bounds that cross, as near-duplicate or unparseable
/// neighbours give, collapse to their midpoint rather than panic as `f32::clamp` does.
pub fn bounded(value: f32, low: f32, high: f32) -> f32 {
    if low <= high {
        value.clamp(low, high)
    } else {
        (low + high) / 2.0
    }
}

/// Adds a point; a point closer than `MIN_X_GAP` to another's input leaves the list as is.
pub fn insert(points: &[ToneCurvePoint], x: f32, y: f32) -> Vec<ToneCurvePoint> {
    let list = materialize(points);
    let x = x.clamp(0.0, 1.0);
    if list.iter().any(|point| (point.0 - x).abs() < MIN_X_GAP) {
        return list;
    }
    let at = list.partition_point(|point| point.0 < x);
    list[..at]
        .iter()
        .copied()
        .chain(std::iter::once((x, y.clamp(0.0, 1.0))))
        .chain(list[at..].iter().copied())
        .collect()
}

/// Moves point `index`: the end points keep their input of 0 and 1, and a point between
/// stays strictly between its neighbours, so no part of the input range is left undrawn.
pub fn move_point(points: &[ToneCurvePoint], index: usize, x: f32, y: f32) -> Vec<ToneCurvePoint> {
    let list = materialize(points);
    let Some(last) = list.len().checked_sub(1).filter(|last| index <= *last) else {
        return list;
    };
    let x = match index {
        0 => 0.0,
        _ if index == last => 1.0,
        _ => bounded(
            x.clamp(0.0, 1.0),
            list[index - 1].0 + MIN_X_GAP,
            list[index + 1].0 - MIN_X_GAP,
        ),
    };
    list.iter()
        .enumerate()
        .map(|(at, point)| {
            if at == index {
                (x, y.clamp(0.0, 1.0))
            } else {
                *point
            }
        })
        .collect()
}

/// Deletes point `index`; the end points stay. Deleting back to the bare corners gives
/// the empty identity.
pub fn remove(points: &[ToneCurvePoint], index: usize) -> Vec<ToneCurvePoint> {
    let list = materialize(points);
    if index == 0 || index + 1 >= list.len() {
        return list;
    }
    stored(
        list.iter()
            .enumerate()
            .filter(|(at, _)| *at != index)
            .map(|(_, point)| *point)
            .collect(),
    )
}

pub fn is_endpoint(points: &[ToneCurvePoint], index: usize) -> bool {
    index == 0 || index + 1 >= materialize(points).len()
}

/// The nearest point within `radius` of `(x, y)`.
pub fn hit_test(points: &[ToneCurvePoint], x: f32, y: f32, radius: f32) -> Option<usize> {
    materialize(points)
        .iter()
        .map(|point| (point.0 - x).hypot(point.1 - y))
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, distance)| *distance <= radius)
        .map(|(index, _)| index)
}

/// What a press at `(x, y)` holds: the point it grabbed, else a point it added there,
/// with the list that point now sits in. `None` when a new point would share an input.
pub fn press(points: &[ToneCurvePoint], x: f32, y: f32) -> Option<(Vec<ToneCurvePoint>, usize)> {
    if let Some(index) = hit_test(points, x, y, HIT_RADIUS) {
        return Some((materialize(points), index));
    }
    let x = x.clamp(0.0, 1.0);
    let inserted = insert(points, x, y);
    (inserted.len() > materialize(points).len())
        .then(|| inserted.iter().position(|point| point.0 == x))
        .flatten()
        .map(|index| (inserted, index))
}

/// Where a split handle may go, as the Mac bounds them: never within `MIN_SPLIT_GAP` of
/// its neighbour, and shadow in 10–70, midtone in 20–80, highlight in 30–90.
pub fn clamp_split(handle: usize, proposed: f32, [shadow, midtone, highlight]: [f32; 3]) -> f32 {
    let (low, high) = match handle {
        0 => (10.0, (midtone - MIN_SPLIT_GAP).clamp(10.0, 70.0)),
        1 => (
            (shadow + MIN_SPLIT_GAP).clamp(20.0, 80.0),
            (highlight - MIN_SPLIT_GAP).min(80.0),
        ),
        _ => ((midtone + MIN_SPLIT_GAP).clamp(30.0, 90.0), 90.0),
    };
    bounded(proposed, low, high.max(low)).round()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CURVE: [ToneCurvePoint; 3] = [(0.0, 0.0), (0.5, 0.6), (1.0, 1.0)];

    #[test]
    fn the_identity_edits_as_its_corners() {
        assert_eq!(materialize(&[]), vec![(0.0, 0.0), (1.0, 1.0)]);
        assert_eq!(materialize(&[(1.0, 1.0), (0.0, 0.0)])[0], (0.0, 0.0));
        assert!(stored(materialize(&[])).is_empty());
    }

    #[test]
    fn an_insert_too_near_another_point_is_refused() {
        assert_eq!(insert(&CURVE, 0.5 + MIN_X_GAP / 2.0, 0.2), CURVE.to_vec());
        let added = insert(&CURVE, 0.25, 0.1);
        assert_eq!(added[1], (0.25, 0.1));
        assert_eq!(added.len(), 4);
        assert_eq!(
            insert(&[], 0.5, 2.0),
            vec![(0.0, 0.0), (0.5, 1.0), (1.0, 1.0)]
        );
    }

    #[test]
    fn end_points_move_only_up_and_down() {
        assert_eq!(move_point(&CURVE, 0, 0.4, 0.2)[0], (0.0, 0.2));
        assert_eq!(move_point(&CURVE, 2, 0.1, 0.8)[2], (1.0, 0.8));
        assert_eq!(move_point(&[], 0, 0.3, 0.1), vec![(0.0, 0.1), (1.0, 1.0)]);
    }

    #[test]
    fn a_point_between_stays_between_its_neighbours() {
        assert_eq!(move_point(&CURVE, 1, -2.0, 0.5)[1].0, MIN_X_GAP);
        assert_eq!(move_point(&CURVE, 1, 3.0, 0.5)[1].0, 1.0 - MIN_X_GAP);
        assert_eq!(move_point(&CURVE, 1, 0.4, -1.0)[1], (0.4, 0.0));
        assert_eq!(move_point(&CURVE, 9, 0.4, 0.4), CURVE.to_vec());
    }

    #[test]
    fn a_point_between_near_duplicate_neighbours_moves_without_panicking() {
        let crowded = [
            (0.0, 0.0),
            (0.5, 0.4),
            (0.501, 0.5),
            (0.502, 0.6),
            (1.0, 1.0),
        ];
        let (x, y) = move_point(&crowded, 2, 0.9, 0.55)[2];
        assert!(
            (x - 0.501).abs() < 1e-6 && y == 0.55,
            "held between its neighbours"
        );
        let doubled = [(0.0, 0.0), (0.5, 0.4), (0.5, 0.5), (0.5, 0.6), (1.0, 1.0)];
        assert_eq!(move_point(&doubled, 2, 0.1, 0.45)[2], (0.5, 0.45));
        assert!(bounded(3.0, f32::NAN, 1.0).is_nan());
        assert!(clamp_split(1, 50.0, [f32::NAN; 3]).is_nan());
    }

    #[test]
    fn lightrooms_straight_curve_reads_as_the_identity() {
        assert!(is_straight(&[]) && is_straight(&[(0.0, 0.0), (1.0, 1.0)]));
        assert!(!is_straight(&CURVE));
        assert!(same_curve(&[(0.0, 0.0), (1.0, 1.0)], &[]));
        assert!(!same_curve(&CURVE, &[]));
    }

    #[test]
    fn deleting_back_to_the_corners_is_the_empty_identity() {
        assert!(remove(&CURVE, 1).is_empty());
        assert_eq!(remove(&CURVE, 0), CURVE.to_vec());
        assert_eq!(remove(&CURVE, 2), CURVE.to_vec());
        let bent = [(0.0, 0.1), (0.5, 0.6), (1.0, 1.0)];
        assert_eq!(remove(&bent, 1), vec![(0.0, 0.1), (1.0, 1.0)]);
        assert!(is_endpoint(&CURVE, 2) && !is_endpoint(&CURVE, 1));
    }

    #[test]
    fn a_press_grabs_the_nearest_point_or_adds_one() {
        assert_eq!(hit_test(&CURVE, 0.52, 0.58, HIT_RADIUS), Some(1));
        assert_eq!(hit_test(&CURVE, 0.3, 0.9, HIT_RADIUS), None);
        assert_eq!(hit_test(&[], 0.99, 0.98, HIT_RADIUS), Some(1));
        assert_eq!(press(&CURVE, 0.51, 0.6), Some((CURVE.to_vec(), 1)));
        let (list, index) = press(&CURVE, 0.75, 0.2).unwrap();
        assert_eq!((list[index], index), ((0.75, 0.2), 2));
    }

    #[test]
    fn split_handles_keep_their_order_and_bounds() {
        let splits = [25.0, 50.0, 75.0];
        assert_eq!(clamp_split(0, 60.0, splits), 45.0);
        assert_eq!(clamp_split(0, 0.0, splits), 10.0);
        assert_eq!(clamp_split(1, 10.0, splits), 30.0);
        assert_eq!(clamp_split(1, 99.0, splits), 70.0);
        assert_eq!(clamp_split(2, 99.0, splits), 90.0);
        assert_eq!(clamp_split(2, 40.4, splits), 55.0);
    }
}
