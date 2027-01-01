use super::*;

fn phone() -> Vec<Rest> {
    [(1, 390.0), (3, 128.7), (5, 76.4), (9, 42.4), (13, 29.1)]
        .map(|(columns, tile)| Rest {
            columns,
            tile,
            gap: 2.0,
            radius: 0.0,
        })
        .to_vec()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01 * b.abs().max(1.0)
}

#[test]
fn a_phone_goes_from_three_across_to_what_the_atlas_holds() {
    let base = Spacing {
        columns: Some(3),
        gap: 2.0,
        padding: 2.0,
        radius: 0.0,
    };
    let columns = |most| -> Vec<u32> {
        levels(390.0, base, 3, most)
            .iter()
            .map(|level| level.columns.unwrap())
            .collect()
    };
    assert_eq!(columns(15), [1, 3, 5, 9, 15]);
    assert_eq!(columns(13), [1, 3, 5, 9, 13]);
    assert_eq!(columns(9), [1, 3, 5, 9]);
}

#[test]
fn a_wide_screen_keeps_the_hosts_own_level_and_opens_in_steps() {
    let levels = levels(1440.0, Spacing::ADAPTIVE, 7, 24);
    assert_eq!(levels[1].columns, Some(3));
    assert_eq!(levels[2], Spacing::ADAPTIVE);
    assert_eq!(levels[3].columns, Some(12));
    assert!(levels[3].gap <= levels[1].gap);
}

#[test]
fn place_and_scale_undo_each_other() {
    let rests = phone();
    for aspect in [0.5, 1.0, 1.5, 12.0] {
        let sizes = Sizes {
            rests: &rests,
            aspect,
            own: None,
        };
        for place in [-0.2, 0.0, 0.4, 1.0, 2.6, 4.0, 4.3] {
            assert!(close(sizes.place(sizes.log_at(place)) + 5.0, place + 5.0));
        }
    }
}

#[test]
fn the_photo_opens_from_a_square_to_its_whole_shape() {
    let rests = phone();
    let sizes = Sizes {
        rests: &rests,
        aspect: 1.5,
        own: None,
    };
    let (width, height) = sizes.shape(1.0);
    assert!(close(width, 128.7) && close(height, 128.7));
    let (width, height) = sizes.shape(0.0);
    assert!(close(width, 390.0) && close(height, 260.0));
    let (width, height) = sizes.shape(0.5);
    assert!(width / height > 1.1 && width / height < 1.4);
}

#[test]
fn a_pinch_changes_level_at_the_commit_point() {
    let rests = phone();
    let sizes = Sizes {
        rests: &rests,
        aspect: 1.5,
        own: None,
    };
    let landing = |place, from, shown| sizes.landing(place, from, shown, Feel::DEFAULT.commit);
    assert_eq!(landing(2.35, 2.0, 2), 2);
    assert_eq!(landing(2.45, 2.0, 2), 3);
    assert_eq!(landing(1.55, 2.0, 2), 1);
    assert_eq!(landing(1.65, 2.0, 2), 2);
    assert_eq!(landing(2.02, 2.0, 2), 2, "too small to be a pinch");
    assert_eq!(landing(2.01, 2.0, 3), 2, "went and came back");
    assert_eq!(landing(-0.3, 1.0, 1), 0);
    assert_eq!(landing(4.4, 3.0, 3), 4);
}

#[test]
fn past_the_ends_a_pinch_gives_less_and_less() {
    let rests = phone();
    let sizes = Sizes {
        rests: &rests,
        aspect: 1.0,
        own: None,
    };
    let top = sizes.log_at(0.0);
    let pulled = |over: f32| sizes.resisted(top + over, 0.3) - top;
    assert!(pulled(0.1) > 0.05 && pulled(0.1) < 0.1);
    assert!(pulled(5.0) < 0.3);
    assert_eq!(sizes.resisted(top - 0.1, 0.3), top - 0.1);
}

#[test]
fn rows_around_the_photo_match_the_grid_at_rest() {
    let strips = SquareStrips {
        anchor: Anchor {
            photo: 4,
            rect: Rect {
                x: 102.0,
                y: 202.0,
                width: 100.0,
                height: 100.0,
            },
            tile: 100.0,
            gap: 2.0,
        },
        columns: 3,
    };
    assert_eq!(strips.top(-1), 100.0);
    assert_eq!(strips.top(1), 304.0);
    assert_eq!(strips.left(0, 1), 204.0);
    assert_eq!(strips.left(1, -1), 0.0);
    assert_eq!(strips.photo(1, -1), 6);
    assert_eq!(strips.first_across(1), -2, "the gap at the edge is covered");
}

#[test]
fn the_spring_overshoots_a_little_and_comes_to_rest() {
    let feel = Feel::DEFAULT;
    let frames: Vec<Spring> = (0..120)
        .scan(
            Spring {
                offset: 1.0,
                speed: 0.0,
            },
            |spring, _| {
                *spring = spring.after(1.0 / 120.0, feel.settle, feel.bounce);
                Some(*spring)
            },
        )
        .collect();
    let lowest = frames.iter().map(|s| s.offset).fold(0.0, f32::min);
    assert!(lowest < 0.0 && lowest > -0.05, "{lowest}");
    assert!(frames.last().unwrap().offset.abs() < 0.001);
}
