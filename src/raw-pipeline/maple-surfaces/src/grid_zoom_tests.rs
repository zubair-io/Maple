use crate::atlas::AtlasShape;
use crate::grid::*;
use crate::layout::Spacing;

const WIDTH: f32 = 390.0;
const HEIGHT: f32 = 844.0;
const PHONE: Spacing = Spacing {
    columns: Some(3),
    gap: 2.0,
    padding: 2.0,
    radius: 4.0,
};

fn phone(folders: u32, photos: u32) -> GridModel {
    let mut grid = GridModel::new(AtlasShape {
        cell: 320,
        cells_per_side: 12,
        layers: 3,
    });
    grid.set_viewport(WIDTH, HEIGHT, 3.0);
    grid.set_spacing(PHONE);
    grid.set_items(folders, photos);
    grid
}

fn tiles(grid: &GridModel) -> Vec<TileInstance> {
    let mut tiles = Vec::new();
    grid.fill_instances(&mut tiles);
    tiles
}

/// The pinched photo is drawn last, on top of everything.
fn leader(grid: &GridModel) -> [f32; 4] {
    tiles(grid).last().unwrap().rect.map(|value| value / 3.0)
}

fn settle(grid: &mut GridModel) {
    for _ in 0..400 {
        if !grid.advance(1.0 / 120.0) {
            return;
        }
    }
    panic!("still zooming after {} frames", 400);
}

/// Spreads or closes the fingers slowly around a still middle, then lets go.
fn pinch(grid: &mut GridModel, at: (f32, f32), scale: f32) {
    assert!(grid.pinch_begin(at.0, at.1));
    for step in 1..=20 {
        let part = scale.powf(step as f32 / 20.0);
        grid.pinch_move(at.0, at.1, part, f64::from(step) / 60.0);
        grid.advance(1.0 / 60.0);
    }
    grid.pinch_end(10.0);
}

fn is_near(a: [f32; 4], b: [f32; 4], within: f32) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < within)
}

#[test]
fn starting_a_pinch_moves_nothing() {
    let mut grid = phone(0, 900);
    grid.set_scroll(5_000.0);
    let mut before = tiles(&grid);
    grid.pinch_begin(200.0, 400.0);
    let during = tiles(&grid);
    before.retain(|tile| tile.rect[1] < HEIGHT * 3.0 && tile.rect[1] + tile.rect[3] > 0.0);
    for tile in &before {
        assert!(
            during
                .iter()
                .any(|other| is_near(other.rect, tile.rect, 0.2) && other.opacity > 0.99),
            "{:?} has gone",
            tile.rect
        );
    }
    let extra = during.iter().filter(|tile| {
        tile.opacity > 0.01 && !before.iter().any(|old| is_near(old.rect, tile.rect, 0.2))
    });
    assert_eq!(extra.count(), 0);
}

#[test]
fn the_photo_stays_under_the_fingers() {
    let mut grid = phone(0, 900);
    grid.set_scroll(5_000.0);
    let (x, y) = (200.0, 400.0);
    grid.pinch_begin(x, y);
    let start = leader(&grid);
    let (across, down) = ((x - start[0]) / start[2], (y - start[1]) / start[3]);
    for (step, scale) in [0.9, 0.7, 0.5, 0.4, 0.8, 1.0].into_iter().enumerate() {
        let (x, y) = (x + 10.0 * step as f32, y - 8.0 * step as f32);
        grid.pinch_move(x, y, scale, step as f64 / 60.0);
        let now = leader(&grid);
        assert!((now[0] + across * now[2] - x).abs() < 0.05);
        assert!((now[1] + down * now[3] - y).abs() < 0.05);
        assert!((now[2] / start[2] - scale).abs() < 0.01);
    }
}

#[test]
fn settling_ends_exactly_where_the_grid_rests() {
    for scale in [0.6, 0.35, 0.2, 1.0, 1.9, 3.5] {
        let mut grid = phone(0, 900);
        grid.set_scroll(5_000.0);
        pinch(&mut grid, (200.0, 400.0), scale);
        assert!(grid.take_moved());
        while grid.advance(1.0 / 120.0) {}
        assert!(!grid.is_zooming());
        let rest = tiles(&grid);
        grid.pinch_begin(200.0, 400.0);
        let led = leader(&grid);
        assert!(
            rest.iter()
                .any(|tile| is_near(tile.rect.map(|value| value / 3.0), led, 0.1)),
            "scale {scale}"
        );
    }
}

#[test]
fn the_photo_never_jumps_while_it_settles() {
    let mut grid = phone(0, 900);
    grid.set_scroll(5_000.0);
    grid.pinch_begin(300.0, 300.0);
    for step in 1..=10 {
        grid.pinch_move(
            300.0,
            300.0,
            1.0 - 0.05 * step as f32,
            f64::from(step) / 60.0,
        );
    }
    let let_go = leader(&grid);
    grid.pinch_end(10.0 / 60.0);
    assert!(is_near(leader(&grid), let_go, 0.1));
    let mut last = let_go;
    while grid.advance(1.0 / 120.0) {
        let now = leader(&grid);
        assert!(is_near(now, last, 12.0), "{last:?} to {now:?}");
        last = now;
    }
}

#[test]
fn a_pinch_can_be_caught_again_while_it_settles() {
    let mut grid = phone(0, 900);
    grid.set_scroll(5_000.0);
    pinch(&mut grid, (200.0, 400.0), 0.5);
    for _ in 0..8 {
        grid.advance(1.0 / 120.0);
    }
    let before = leader(&grid);
    assert!(grid.pinch_begin(120.0, 500.0));
    assert!(is_near(leader(&grid), before, 0.1));
}

#[test]
fn the_largest_zoom_shows_every_photo_whole_at_full_width() {
    let mut grid = phone(0, 90);
    for id in 0..90 {
        grid.set_aspect(id, [1.5, 0.75, 1.0][id as usize % 3]);
    }
    grid.set_scroll(1_000.0);
    pinch(&mut grid, (200.0, 400.0), 4.0);
    settle(&mut grid);
    assert_eq!(grid.zoom(), 0.0);
    assert_eq!(grid.columns(), 1);
    for (id, tile) in grid.shown_items().zip(tiles(&grid)) {
        let height = WIDTH / [1.5, 0.75, 1.0][id as usize % 3];
        assert_eq!((tile.rect[0], tile.rect[2]), (0.0, WIDTH * 3.0));
        assert!((tile.rect[3] / 3.0 - height).abs() < 0.01);
    }
}

#[test]
fn the_photo_lands_in_the_column_under_the_fingers() {
    let mut grid = phone(0, 900);
    grid.set_scroll(5_000.0);
    pinch(&mut grid, (330.0, 400.0), 0.55);
    settle(&mut grid);
    assert_eq!(grid.columns(), 5);
    let id = grid.click(330.0, 400.0).unwrap();
    grid.pinch_begin(330.0, 400.0);
    grid.pinch_end(0.0);
    assert_eq!(grid.click(330.0, 400.0), Some(id));
}

#[test]
fn the_first_row_on_screen_starts_at_the_left() {
    let mut grid = phone(0, 900);
    pinch(&mut grid, (330.0, 200.0), 0.55);
    settle(&mut grid);
    assert_eq!(grid.scroll(), 0.0);
    assert_eq!(grid.click(10.0, 10.0), Some(0));
}

#[test]
fn folders_stay_above_the_first_photos() {
    let mut grid = phone(3, 900);
    let folder = tiles(&grid)[0];
    grid.pinch_begin(200.0, 400.0);
    assert!((grid.visual_scroll() - grid.scroll()).abs() < 0.01);
    assert!(tiles(&grid)
        .iter()
        .any(|tile| is_near(tile.rect, folder.rect, 0.2)));
    grid.pinch_move(200.0, 400.0, 1.3, 0.1);
    assert!(grid.visual_scroll() > 10.0, "pushed up by the growing rows");
}

#[test]
fn a_fading_level_covers_the_one_before_it() {
    let mut grid = phone(0, 900);
    grid.set_scroll(5_000.0);
    grid.pinch_begin(200.0, 400.0);
    grid.pinch_move(200.0, 400.0, 0.6, 0.1);
    for _ in 0..5 {
        grid.advance(1.0 / 60.0);
    }
    let over: Vec<TileInstance> = tiles(&grid)
        .into_iter()
        .filter(|tile| tile.alpha < 1.0)
        .collect();
    assert!(!over.is_empty());
    for (x, y) in (0..390)
        .step_by(3)
        .flat_map(|x| (0..844).step_by(7).map(move |y| (x, y)))
    {
        let (x, y) = (x as f32 * 3.0 + 1.5, y as f32 * 3.0 + 1.5);
        let layers = over.iter().filter(|tile| {
            let [left, top, width, height] = tile.rect;
            (left..left + width + tile.margin).contains(&x)
                && (top..top + height + tile.margin).contains(&y)
        });
        let count = layers.count();
        let lead = leader(&grid).map(|value| value * 3.0);
        let is_under_the_photo = (lead[0]..lead[0] + lead[2]).contains(&x)
            && (lead[1]..lead[1] + lead[3] + 6.0).contains(&y);
        assert!(is_under_the_photo || count == 1, "{count} at {x}, {y}");
    }
}

#[test]
fn a_pinch_loads_the_photos_around_it_first() {
    let mut grid = phone(0, 9_000);
    grid.set_scroll(5_000.0);
    let under = grid.click(200.0, 400.0).unwrap();
    grid.pinch_begin(200.0, 400.0);
    grid.pinch_move(200.0, 400.0, 0.7, 0.1);
    while grid.next_dropped().is_some() {}
    assert_eq!(grid.next_request(), Some(under));
    assert_eq!(grid.next_request(), Some(under + 1));
    assert_eq!(grid.next_request(), Some(under - 1));
}

#[test]
fn whole_photos_load_only_for_the_largest_zoom() {
    let mut grid = phone(0, 900);
    grid.set_scroll(5_000.0);
    let under = grid.click(200.0, 400.0).unwrap();
    assert_eq!(grid.next_whole_request(), None);
    grid.pinch_begin(200.0, 400.0);
    grid.pinch_move(200.0, 400.0, 0.7, 0.1);
    assert_eq!(grid.next_whole_request(), None);
    grid.pinch_move(200.0, 400.0, 1.5, 0.2);
    assert_eq!(grid.next_whole_request(), Some(under));
    assert!(grid.deliver_whole(under, 1280, 853, true).is_some());
    assert_eq!(tiles(&grid).last().unwrap().kind, KIND_WHOLE);
    grid.pinch_move(200.0, 400.0, 1.0, 0.3);
    grid.pinch_end(1.0);
    settle(&mut grid);
    assert_eq!(grid.next_whole_request(), None);
}

#[test]
fn learning_shapes_keeps_the_photos_on_screen_still() {
    let mut grid = phone(0, 90);
    grid.set_scroll(2_000.0);
    pinch(&mut grid, (200.0, 400.0), 4.0);
    settle(&mut grid);
    grid.take_moved();
    let first = grid.shown_items().start;
    let before = tiles(&grid)[0].rect;
    grid.set_aspect(first - 1, 0.75);
    assert!(grid.take_moved());
    assert_eq!(grid.shown_items().start, first);
    assert!(is_near(tiles(&grid)[0].rect, before, 0.5));
}

#[test]
fn the_level_is_kept_through_a_new_folder_and_a_resize() {
    let mut grid = phone(0, 900);
    pinch(&mut grid, (200.0, 400.0), 0.55);
    settle(&mut grid);
    let zoom = grid.zoom();
    grid.set_items(0, 50);
    assert_eq!((grid.zoom(), grid.columns()), (zoom, 5));
    grid.set_viewport(844.0, 390.0, 3.0);
    assert_eq!(
        grid.columns(),
        5,
        "the host fixes the columns, not their size"
    );
    let mut other = phone(0, 900);
    other.set_zoom(zoom);
    assert_eq!(other.columns(), 5);
    other.set_zoom(0.0);
    assert_eq!(other.columns(), 1);
    other.set_zoom(-1.0);
    assert_eq!(other.columns(), 3);
}

#[test]
fn adaptive_tiles_stay_about_as_large_through_a_resize() {
    let mut grid = phone(0, 900);
    grid.set_spacing(Spacing::ADAPTIVE);
    grid.set_viewport(1200.0, 800.0, 2.0);
    let own = grid.columns();
    grid.zoom_step(1);
    settle(&mut grid);
    let (tile, columns) = (grid.zoom(), grid.columns());
    assert!(columns > own);
    assert!((60.0..180.0).contains(&tile));
    grid.set_viewport(2000.0, 800.0, 2.0);
    assert!(grid.columns() > columns);
}

#[test]
fn a_header_in_view_is_still_there_after_a_small_pinch() {
    let mut grid = phone(0, 900);
    grid.set_top_inset(120.0);
    grid.set_overscroll(-120.0);
    pinch(&mut grid, (200.0, 400.0), 1.05);
    assert_eq!(grid.columns(), 3);
    settle(&mut grid);
    assert!(
        (-120.0..-90.0).contains(&grid.offset()),
        "{}",
        grid.offset()
    );
    assert!((grid.visual_scroll() - grid.offset()).abs() < 0.01);
    pinch(&mut grid, (200.0, 400.0), 2.5);
    settle(&mut grid);
    assert!(grid.offset() > 0.0);
}

#[test]
fn a_new_listing_mid_pinch_keeps_the_photo_under_the_fingers() {
    let mut grid = phone(0, 900);
    grid.set_scroll(5_000.0);
    grid.pinch_begin(200.0, 400.0);
    grid.pinch_move(200.0, 400.0, 0.8, 0.1);
    let before = leader(&grid);
    let previous: Vec<i32> = (-1..900).collect();
    grid.keep_items(0, 901, &previous);
    assert!(grid.is_zooming());
    assert!(is_near(leader(&grid), before, 0.1));
}

#[test]
fn an_empty_grid_does_not_zoom() {
    let mut grid = phone(4, 0);
    assert!(!grid.pinch_begin(200.0, 400.0));
    grid.pinch_move(200.0, 400.0, 2.0, 0.1);
    grid.pinch_end(0.2);
    assert!(!grid.is_zooming());
}

#[test]
fn a_step_goes_one_level_and_stops_at_the_ends() {
    let mut grid = phone(0, 900);
    grid.set_scroll(5_000.0);
    for columns in [5, 9, 13, 13] {
        grid.zoom_step(1);
        settle(&mut grid);
        assert_eq!(grid.columns(), columns);
    }
    for _ in 0..6 {
        grid.zoom_step(-1);
        settle(&mut grid);
    }
    assert_eq!(grid.zoom(), 0.0);
}

#[test]
fn a_broken_touch_is_ignored() {
    let mut grid = phone(0, 900);
    grid.pinch_begin(200.0, 400.0);
    let before = leader(&grid);
    grid.pinch_move(f32::NAN, 400.0, 1.2, 0.1);
    grid.pinch_move(200.0, 400.0, 0.0, 0.1);
    assert!(is_near(leader(&grid), before, 0.01));
}

#[test]
fn a_larger_stand_in_replaces_a_smaller_one_until_the_sharp_photo_arrives() {
    let mut grid = phone(0, 900);
    let under = grid.click(200.0, 400.0).unwrap();
    grid.pinch_begin(200.0, 400.0);
    grid.pinch_move(200.0, 400.0, 1.5, 0.2);
    assert_eq!(grid.next_whole_request(), Some(under));
    assert!(grid.deliver_whole(under, 512, 341, false).is_some());
    assert!(grid.deliver_whole(under, 960, 640, false).is_some());
    assert!(grid.deliver_whole(under, 512, 341, false).is_none());
    assert!(grid.deliver_whole(under, 960, 640, true).is_some());
    assert!(grid.deliver_whole(under, 1280, 853, false).is_none());
}
