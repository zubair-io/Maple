use super::*;
use crate::atlas::AtlasShape;
use crate::layout::Spacing;
use crate::places::Places;

const HEAD: f32 = 100.0;
const SCALE: f32 = 2.5;

fn label(key: u64, x: f32, y: f32) -> Label {
    Label {
        key,
        rect: Rect {
            x,
            y,
            width: 80.0,
            height: 40.0,
        },
    }
}

/// Lines of four photos right of a gutter; a day starts at every third line
/// and a folder is above them all.
fn grid() -> GridModel {
    let mut grid = GridModel::new(AtlasShape::photos(300, 4096, 256));
    grid.set_viewport(500.0, 800.0, SCALE);
    grid.set_spacing(Spacing {
        columns: None,
        gap: 4.0,
        padding: 0.0,
        radius: 0.0,
    });
    grid.set_head(HEAD);
    let rects = (0..400)
        .map(|photo| Rect {
            x: 100.0 + (photo % 4) as f32 * 100.0,
            y: (photo / 4) as f32 * 100.3,
            width: 96.0,
            height: 96.0,
        })
        .collect();
    grid.arrange(Places::new(rects, 10_030.0).unwrap(), &[]);
    let days = (0..34).map(|day| label(day + 1, 0.0, HEAD + day as f32 * 300.9));
    assert!(grid.set_labels(std::iter::once(label(99, 8.0, 10.0)).chain(days).collect()));
    draw_labels(&mut grid);
    grid
}

fn draw_labels(grid: &mut GridModel) {
    while let Some(id) = grid.next_label(true) {
        grid.deliver_label(id, 200, 100).unwrap();
    }
}

fn labels(grid: &GridModel) -> Vec<TileInstance> {
    let mut tiles = Vec::new();
    grid.fill_instances(&mut tiles);
    tiles.retain(|tile| tile.kind == KIND_LABEL);
    tiles
}

#[test]
fn a_label_is_drawn_with_the_photos_beside_it_on_whole_pixels() {
    let mut grid = grid();
    for _ in 0..40 {
        grid.set_scroll(grid.scroll() + 61.7);
        draw_labels(&mut grid);
        let scroll = grid.scroll();
        let mut tiles = Vec::new();
        grid.fill_instances(&mut tiles);
        let names = labels(&grid);
        assert!(names.len() >= 2, "{scroll}");
        for name in names {
            assert_eq!(name.rect.map(f32::fract), [0.0; 4]);
            let is_beside = |tile: &&TileInstance| {
                tile.kind != KIND_LABEL && (tile.rect[1] - name.rect[1]).abs() <= 0.51
            };
            let top = name.rect[1] / SCALE;
            assert!(top < 0.0 || tiles.iter().find(is_beside).is_some());
        }
    }
}

#[test]
fn folders_stay_when_the_photos_leave_their_days() {
    let mut grid = grid();
    assert_eq!(labels(&grid).len(), 4);
    grid.set_zoom(5.0);
    assert!(!grid.is_placed());
    let left = labels(&grid);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].rect[1], 10.0 * SCALE);
}

#[test]
fn days_grow_and_fade_with_their_photos_in_a_pinch() {
    let mut grid = grid();
    grid.set_scroll(1000.0);
    draw_labels(&mut grid);
    let (rest, resting) = (labels(&grid)[0], grid.scroll());
    assert!(grid.pinch_begin(300.0, 400.0));
    let mut before = 1.0;
    for step in 1..=12 {
        grid.pinch_move(
            300.0,
            400.0,
            1.0 + step as f32 * 0.02,
            f64::from(step) / 60.0,
        );
        grid.advance(1.0 / 60.0);
        let Some(name) = labels(&grid).first().copied() else {
            break;
        };
        assert!(name.rect[2] > rest.rect[2]);
        assert!(name.opacity <= before);
        before = name.opacity;
    }
    assert!(before < 1.0);
    grid.pinch_move(300.0, 400.0, 1.0, 0.3);
    grid.pinch_end(1.0);
    while grid.advance(1.0 / 60.0) {}
    assert!(grid.is_placed() && (grid.scroll() - resting).abs() < 0.5);
    assert_eq!(labels(&grid)[0].opacity, 1.0);
}

#[test]
fn pictures_are_kept_by_key_and_make_room_for_those_on_screen() {
    let mut grid = grid();
    let picture = |grid: &GridModel, key| grid.labels.picture(key);
    let first = picture(&grid, 1).unwrap();
    let list: Vec<Label> = (0..34)
        .map(|day| label(day + 1, 0.0, HEAD + day as f32 * 320.0))
        .collect();
    grid.set_labels(list);
    assert_eq!(picture(&grid, 1), Some(first));
    assert_eq!(grid.next_label(true), None);
    assert_eq!(grid.next_label(false), Some(3));

    let many: Vec<Label> = (0..3000)
        .map(|day| label(day + 1, 0.0, HEAD + day as f32 * 41.0))
        .collect();
    grid.set_labels(many);
    for step in 0..100 {
        grid.set_scroll(step as f32 * 90.0);
        draw_labels(&mut grid);
        while let Some(id) = grid.next_label(false) {
            if grid.deliver_label(id, 200, 100).is_none() {
                break;
            }
        }
        assert_eq!(grid.next_label(true), None);
    }
    assert!(grid.deliver_label(0, 9999, 1).is_none());
}

#[test]
fn a_tall_screen_full_of_folders_shows_them_all() {
    let mut grid = grid();
    let folders = (0..144).map(|at| label(at + 1, 0.0, (at / 6) as f32 * 41.0));
    let mut day = label(1000, 0.0, 24.0 * 41.0);
    day.rect.width = 480.0;
    grid.set_head(day.rect.y);
    grid.set_viewport(500.0, 300.0, SCALE);
    assert!(grid.set_labels(folders.chain([day]).collect()));
    draw_labels(&mut grid);
    grid.set_viewport(500.0, 984.0, SCALE);
    draw_labels(&mut grid);
    assert_eq!(labels(&grid).len(), 144);
}

#[test]
fn labels_out_of_order_are_refused() {
    let mut grid = grid();
    assert!(!grid.set_labels(vec![label(1, 0.0, 50.0), label(2, 0.0, 10.0)]));
    assert!(!grid.set_labels(vec![label(1, f32::NAN, 50.0)]));
}
