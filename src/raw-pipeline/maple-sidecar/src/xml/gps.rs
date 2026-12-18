//! The capture position as every Maple writer spells it: `exif:GPSLatitude` and
//! `exif:GPSLongitude` as `degrees,minutes.mmmmH`, and the altitude as thousandths of a
//! metre over 1000 beside a `0` (above sea level) or `1` (below) reference.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    Latitude,
    Longitude,
}

impl Axis {
    pub(crate) fn limit(self) -> f64 {
        match self {
            Axis::Latitude => 90.0,
            Axis::Longitude => 180.0,
        }
    }

    fn hemispheres(self) -> (char, char) {
        match self {
            Axis::Latitude => ('N', 'S'),
            Axis::Longitude => ('E', 'W'),
        }
    }
}

/// A typed number, shown without the zeros nobody typed.
pub(crate) fn shown(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" {
        "0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// The minutes are rounded before the degrees are split off, so a value a rounding away
/// from a whole degree carries into it instead of reading `60.0000` minutes.
pub(crate) fn encoded(degrees: f64, axis: Axis) -> String {
    let minutes = (degrees.abs() * 60.0 * 1e4).round() / 1e4;
    let whole = (minutes / 60.0).floor();
    let (positive, negative) = axis.hemispheres();
    let hemisphere = if degrees >= 0.0 || minutes == 0.0 {
        positive
    } else {
        negative
    };
    format!("{whole:.0},{:.4}{hemisphere}", minutes - whole * 60.0)
}

/// Reads the minutes form above and the `degrees,minutes,secondsH` form XMP also allows.
pub(crate) fn decoded(text: &str, axis: Axis) -> Option<f64> {
    let text = text.trim();
    let hemisphere = text.chars().last()?;
    let (positive, negative) = axis.hemispheres();
    let sign = match hemisphere {
        it if it == positive => 1.0,
        it if it == negative => -1.0,
        _ => return None,
    };
    let parts: Vec<f64> = text[..text.len() - 1]
        .split(',')
        .map(|part| part.trim().parse::<f64>().ok().filter(|it| *it >= 0.0))
        .collect::<Option<_>>()?;
    let degrees = match parts[..] {
        [degrees, minutes] => degrees + minutes / 60.0,
        [degrees, minutes, seconds] => degrees + minutes / 60.0 + seconds / 3600.0,
        _ => return None,
    };
    (degrees <= axis.limit()).then_some(if degrees == 0.0 { 0.0 } else { sign * degrees })
}

pub(crate) fn encoded_altitude(metres: f64) -> (String, &'static str) {
    let reference = if metres < 0.0 { "1" } else { "0" };
    (
        format!("{:.0}/1000", (metres.abs() * 1000.0).round()),
        reference,
    )
}

pub(crate) fn decoded_altitude(value: &str, reference: Option<&str>) -> Option<f64> {
    let (above, below) = value.trim().split_once('/')?;
    let above = above.trim().parse::<f64>().ok()?;
    let below = below.trim().parse::<f64>().ok().filter(|it| *it > 0.0)?;
    let metres = above / below;
    Some(if reference.map(str::trim) == Some("1") && metres != 0.0 {
        -metres
    } else {
        metres
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_is_spelled_in_degrees_and_minutes_with_its_hemisphere() {
        assert_eq!(encoded(48.8566, Axis::Latitude), "48,51.3960N");
        assert_eq!(encoded(-122.4194, Axis::Longitude), "122,25.1640W");
        assert_eq!(encoded(-0.000_000_1, Axis::Latitude), "0,0.0000N");
        assert_eq!(encoded(89.999_999_9, Axis::Latitude), "90,0.0000N");
        let read = |text, axis| decoded(text, axis).map(|degrees| shown(degrees, 6));
        assert_eq!(read("48,51.3960N", Axis::Latitude), Some("48.8566".into()));
        assert_eq!(
            read("122,25.164W", Axis::Longitude),
            Some("-122.4194".into())
        );
        assert_eq!(read("48,51,30N", Axis::Latitude), Some("48.858333".into()));
        assert_eq!(decoded("48,51.3960E", Axis::Latitude), None);
        assert_eq!(decoded("91,0.0N", Axis::Latitude), None);
        assert_eq!(decoded("north", Axis::Latitude), None);
    }

    #[test]
    fn an_altitude_keeps_its_side_of_the_sea_in_the_reference() {
        assert_eq!(encoded_altitude(35.25), ("35250/1000".into(), "0"));
        assert_eq!(encoded_altitude(-12.0), ("12000/1000".into(), "1"));
        assert_eq!(decoded_altitude("35250/1000", Some("0")), Some(35.25));
        assert_eq!(decoded_altitude("12000/1000", Some("1")), Some(-12.0));
        assert_eq!(decoded_altitude("5/1", None), Some(5.0));
        assert_eq!(decoded_altitude("5/0", None), None);
        assert_eq!(shown(-12.0, 3), "-12");
        assert_eq!(shown(-0.0, 3), "0");
    }
}
