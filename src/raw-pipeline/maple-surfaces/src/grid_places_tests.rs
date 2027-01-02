use crate::atlas::AtlasShape;
use crate::grid::*;
use crate::layout::Spacing;
use crate::marks::Mark;
use crate::marks::TileLook;
use crate::places::Places;
use crate::zoom::Rect;

const WIDTH: f32 = 390.0;
const HEIGHT: f32 = 844.0;
const GAP: f32 = 4.0;
const HEADING: f32 = 48.0;
const HEAD: f32 = 120.0;

/// Lines of a landscape and a portrait photo, with a heading before every
/// fifth line.
fn places(photos: u32, line_height: f32) -> Places {
    let wide = (WIDTH - GAP) * 0.7;
    let top = |line: u32| HEADING * (line / 5 + 1) as f32 + line as f32 * (line_height + GAP);
    let rects = (0..photos)
        .map(|photo| {
            let is_first = photo % 2 == 0;
            Rect {
                x: if is_first { 0.0 } else { wide + GAP },
                y: top(photo / 2),
                width: if is_first { wide } else { WIDTH - GAP - wide },
                height: line_height,
            }
        })
        .collect();
    Places::new(rects, top(photos.div_ceil(2))).unwrap()
}

fn phone(photos: u32) -> GridModel {
    let mut grid = GridModel::new(AtlasShape::photos(300, 4096, 256));
    grid.set_viewport(WIDTH, HEIGHT, 3.0);
    grid.set_spacing(Spacing {
        columns: None,
        gap: GAP,
        padding: 0.0,
        radius: 0.0,
    });
    grid.set_head(HEAD);
    grid.arrange(places(photos, 180.0), &[]);
    grid
}

fn tiles(grid: &GridModel) -> Vec<TileInstance> {
    let mut tiles = Vec::new();
    grid.fill_instances(&mut tiles);
    tiles
}

fn settle(grid: &mut GridModel) {
    while grid.advance(1.0 / 120.0) {}
}

fn pinch(grid: &mut GridModel, scale: f32) {
    assert!(grid.pinch_begin(200.0, 400.0));
    for step in 1..=20 {
        let part = scale.powf(step as f32 / 20.0);
        grid.pinch_move(200.0, 400.0, part, f64::from(step) / 60.0);
        grid.advance(1.0 / 60.0);
    }
    grid.pinch_end(10.0);
}

fn screen_top(grid: &GridModel, id: u32) -> f32 {
    grid.rect(id).unwrap().y - grid.scroll()
}

#[test]
fn photos_rest_where_the_host_put_them_below_the_head() {
    let grid = phone(400);
    assert!(grid.is_placed());
    let first = tiles(&grid)[0].rect.map(|value| value / 3.0);
    assert_eq!(first[1], HEAD + HEADING);
    assert!((first[2] - (WIDTH - GAP) * 0.7).abs() < 0.01);
    assert_eq!(grid.content_height(), HEAD + places(400, 180.0).height());
    let rect = grid.rect(11).unwrap();
    assert_eq!(rect.y, HEAD + HEADING * 2.0 + 5.0 * 184.0);
}

#[test]
fn refuses_places_that_cannot_be_drawn() {
    let rect = |x, y, width| Rect {
        x,
        y,
        width,
        height: 10.0,
    };
    assert!(Places::new(vec![rect(0.0, 0.0, 0.0)], 10.0).is_none());
    assert!(Places::new(vec![rect(f32::NAN, 0.0, 9.0)], 10.0).is_none());
    assert!(Places::new(vec![rect(0.0, 5.0, 9.0), rect(0.0, 0.0, 9.0)], 10.0).is_none());
    assert!(Places::new(Vec::new(), f32::INFINITY).is_none());
    assert_eq!(Places::new(Vec::new(), 30.0).unwrap().height(), 30.0);
}

#[test]
fn a_point_finds_its_photo_and_a_heading_finds_none() {
    let mut grid = phone(400);
    assert_eq!(grid.hit(10.0, HEAD + 10.0), None, "a heading");
    assert_eq!(grid.hit(10.0, HEAD + HEADING + 10.0), Some(0));
    assert_eq!(grid.hit(380.0, HEAD + HEADING + 10.0), Some(1));
    grid.set_scroll(HEAD + HEADING * 2.0 + 5.0 * 184.0);
    assert_eq!(grid.hit(10.0, 5.0), Some(10));
}

#[test]
fn empty_folders_keep_the_head() {
    let mut grid = phone(400);
    grid.arrange(Places::new(Vec::new(), 0.0).unwrap(), &[]);
    assert_eq!(grid.content_height(), HEAD);
    assert!(tiles(&grid).is_empty());
    assert_eq!(grid.hit(5.0, 5.0), None);
}

#[test]
fn photos_arriving_above_leave_the_screen_still_and_keep_their_tiles() {
    let mut grid = phone(400);
    grid.set_scroll(5_000.0);
    let seen = grid.shown_items().start + 2;
    let top = screen_top(&grid, seen);
    while let Some(id) = grid.next_request() {
        grid.deliver_photo(id, 480, 320, true);
    }
    let previous: Vec<i32> = (0..410)
        .map(|new| if new < 10 { -1 } else { new - 10 })
        .collect();
    grid.arrange(places(410, 180.0), &previous);
    assert!(grid.take_moved());
    assert!((screen_top(&grid, seen + 10) - top).abs() < 0.5);
    assert!(tiles(&grid).iter().all(|tile| tile.kind == KIND_IMAGE));
}

#[test]
fn photos_arriving_at_the_top_of_the_list_show_there() {
    let mut grid = phone(400);
    let previous: Vec<i32> = (0..402).map(|new| new - 2).collect();
    grid.arrange(places(402, 180.0), &previous);
    assert_eq!(grid.scroll(), 0.0);
}

#[test]
fn another_folder_starts_at_the_top() {
    let mut grid = phone(400);
    grid.set_scroll(5_000.0);
    grid.arrange(places(300, 180.0), &[]);
    assert_eq!((grid.scroll(), grid.count()), (0.0, 300));
}

#[test]
fn a_taller_head_and_other_places_keep_the_photo_on_screen() {
    let mut grid = phone(400);
    grid.set_scroll(5_000.0);
    let seen = grid.shown_items().start + 2;
    let top = screen_top(&grid, seen);
    grid.set_head(HEAD + 90.0);
    assert!((screen_top(&grid, seen) - top).abs() < 0.5);
    let first = grid.shown_items().start;
    let first_top = screen_top(&grid, first);
    grid.set_places(places(400, 120.0));
    let moved = screen_top(&grid, first) - first_top;
    assert!(moved.abs() < 0.5 || first_top + 180.0 <= 0.0, "{moved}");
}

#[test]
fn turning_the_device_keeps_the_photo_on_screen_at_every_zoom() {
    for zoom in [0.0, -1.0, 5.0, 9.0] {
        let mut grid = phone(400);
        grid.set_zoom(zoom);
        let top = grid.rect(90).unwrap();
        grid.set_scroll(top.y + top.height / 2.0);
        let upright = grid.zoom();

        grid.set_viewport(HEIGHT, WIDTH, 3.0);
        grid.set_places(places(400, 240.0));
        grid.set_head(HEAD / 2.0);

        assert!(grid.take_moved());
        let turned = grid.rect(90).unwrap();
        let middle = turned.y + turned.height / 2.0 - grid.scroll();
        // Squares share a row with others, which the photo may trade places with.
        let slack = if zoom > 0.0 { turned.height + GAP } else { 1.0 };
        assert!(middle.abs() < slack, "{middle} at zoom {upright}");
    }
}

#[test]
fn turning_the_device_and_back_again_and_again_moves_nothing() {
    for zoom in [0.0, -1.0, 3.0, 5.0, 7.0, 9.0] {
        let mut grid = phone(400);
        grid.set_zoom(zoom);
        let seen = grid.rect(93).unwrap();
        grid.set_scroll(seen.y + seen.height / 3.0);
        let start = grid.scroll();
        for _ in 0..4 {
            grid.set_viewport(HEIGHT, WIDTH, 3.0);
            grid.set_places(places(400, 240.0));
            grid.set_viewport(WIDTH, HEIGHT, 3.0);
            grid.set_places(places(400, 180.0));
            let moved = grid.scroll() - start;
            assert!(moved.abs() < 0.5, "{moved} at zoom {zoom}");
        }
    }
}

#[test]
fn turning_the_device_and_back_keeps_the_columns_a_pinch_landed_in() {
    let mut skipped = 0;
    for (scale, scroll) in [
        (0.5, 5_000.0),
        (0.5, 7_300.0),
        (0.2, 5_000.0),
        (0.2, 7_300.0),
    ] {
        for previous in [Vec::new(), (0..400).collect()] {
            let mut grid = phone(400);
            grid.set_scroll(scroll);
            pinch(&mut grid, scale);
            settle(&mut grid);
            skipped += grid.layout.skip;
            let seen = |grid: &GridModel| {
                let rect = grid.rect(93).unwrap();
                (rect.x, rect.y - grid.scroll())
            };
            let round = |grid: &mut GridModel| grid.set_scroll(grid.scroll().round());
            let turn = |grid: &mut GridModel, width, height, line| {
                grid.set_viewport(width, height, 3.0);
                if previous.is_empty() {
                    grid.set_places(places(400, line));
                } else {
                    grid.arrange(places(400, line), &previous);
                }
                round(grid);
            };
            round(&mut grid);
            let start = seen(&grid);
            for _ in 0..3 {
                turn(&mut grid, HEIGHT, WIDTH, 240.0);
                turn(&mut grid, WIDTH, HEIGHT, 180.0);
                let back = seen(&grid);
                let is_still = (back.0 - start.0).abs() < 0.5 && (back.1 - start.1).abs() < 1.0;
                assert!(is_still, "{start:?} became {back:?} at {scale}, {scroll}");
            }
        }
    }
    assert!(skipped > 0, "no pinch left a place empty");
}

#[test]
fn a_photo_is_held_only_until_the_reader_moves_on() {
    let mut grid = phone(400);
    grid.set_scroll(5_000.0);
    grid.set_places(places(400, 180.0));
    grid.set_scroll(0.0);
    grid.set_places(places(400, 120.0));
    assert_eq!(grid.scroll(), 0.0);
}

#[test]
fn starting_and_ending_a_pinch_in_place_moves_nothing() {
    let mut grid = phone(400);
    grid.set_scroll(5_000.0);
    let before = tiles(&grid);
    grid.pinch_begin(200.0, 400.0);
    let during = tiles(&grid);
    for tile in &before {
        let is_near = |other: &TileInstance| {
            let pairs = tile.rect.iter().zip(other.rect);
            pairs.into_iter().all(|(a, b)| (a - b).abs() < 0.5)
        };
        let is_on_screen = tile.rect[1] < HEIGHT * 3.0 && tile.rect[1] + tile.rect[3] > 0.0;
        assert!(
            !is_on_screen || during.iter().any(is_near),
            "{:?}",
            tile.rect
        );
    }
    grid.pinch_end(1.0);
    settle(&mut grid);
    assert!((grid.scroll() - 5_000.0).abs() < 0.5);
    assert!(grid.is_placed());
}

#[test]
fn a_pinch_goes_from_whole_photos_through_the_hosts_places_to_squares() {
    let mut grid = phone(400);
    grid.set_scroll(5_000.0);
    assert_eq!(grid.zoom(), -1.0);
    pinch(&mut grid, 0.5);
    settle(&mut grid);
    assert!(grid.zoom() > 0.0 && !grid.is_placed());
    let squares = tiles(&grid);
    assert!((squares[0].rect[2] - squares[0].rect[3]).abs() < 0.01);
    pinch(&mut grid, 2.0);
    settle(&mut grid);
    assert!(grid.is_placed());
    assert_eq!(grid.zoom(), -1.0);
    pinch(&mut grid, 3.0);
    settle(&mut grid);
    assert_eq!(grid.zoom(), 0.0);
    assert!((tiles(&grid)[0].rect[2] / 3.0 - WIDTH).abs() < 0.01);
}

#[test]
fn every_pixel_row_is_covered_while_the_hosts_places_fade() {
    let mut grid = phone(400);
    grid.set_scroll(5_000.0);
    grid.pinch_begin(200.0, 400.0);
    for (step, scale) in [0.9, 0.8, 0.7, 0.6].into_iter().enumerate() {
        grid.pinch_move(200.0, 400.0, scale, step as f64 / 60.0);
        grid.advance(1.0 / 30.0);
    }
    let all = tiles(&grid);
    let fading: Vec<_> = all.iter().filter(|tile| tile.alpha < 1.0).collect();
    assert!(!fading.is_empty());
    let drawn = || fading.iter().copied().chain(all.last());
    for (x, y) in (0..39).flat_map(|x| (0..84).map(move |y| (x as f32 * 30.0, y as f32 * 30.0))) {
        let covers = |tile: &TileInstance| {
            let [left, top, width, height] = tile.rect;
            let margin = tile.margin.max(0.0) + 0.6;
            x >= left - 0.6
                && x < left + width + margin
                && y >= top - 0.6
                && y < top + height + margin
        };
        assert!(drawn().any(covers), "nothing at {x}, {y}");
    }
}

#[test]
fn a_portrait_lies_on_its_side_and_squares_take_its_middle() {
    let mut grid = phone(400);
    assert_eq!(grid.next_request(), Some(0));
    assert_eq!(grid.next_request(), Some(1));
    assert!(grid.deliver_photo(0, 480, 321, true).is_none(), "too large");
    let wide = grid.deliver_photo(0, 480, 320, false).unwrap();
    let tall = grid.deliver_photo(1, 213, 320, true).unwrap();
    assert!(!wide.is_turned() && tall.is_turned());
    let drawn = tiles(&grid);
    assert_eq!((drawn[0].turned, drawn[1].turned), (0, 1));
    let side = grid.shape().size().0 as f32;
    let [left, top, right, bottom] = drawn[1].uv.map(|at| at * side);
    assert!(right - left > bottom - top, "{:?}", drawn[1].uv);
    grid.set_zoom(5.0);
    let square = tiles(&grid)[0];
    let [left, top, right, bottom] = square.uv.map(|at| at * side);
    assert!(((right - left) - (bottom - top)).abs() < 0.01);
    assert!((left + right - 480.0).abs() < 0.01);
}

#[test]
fn only_very_large_photos_ask_for_more_pixels_than_a_cell_has() {
    let mut grid = phone(400);
    assert_eq!(grid.next_whole_request(), None);
    grid.set_places(places(400, 270.0));
    assert!(grid.next_whole_request().is_none());
    let one = |photo: u32| Rect {
        x: 0.0,
        y: photo as f32 * 264.0,
        width: WIDTH,
        height: 260.0,
    };
    grid.set_places(Places::new((0..400).map(one).collect(), 400.0 * 264.0).unwrap());
    assert_eq!(grid.next_whole_request(), Some(0));
}

#[test]
fn looks_follow_their_photo_and_show_in_its_corners() {
    let mut grid = phone(400);
    let size = Mark {
        width: 90,
        height: 60,
    };
    assert!(grid.set_mark(1, size) && !grid.set_mark(0, size) && !grid.set_mark(61, size));
    let look = TileLook {
        marks: [1, 0, 0, 1],
        opacity: 0.4,
        is_framed: true,
    };
    grid.set_look(3, look);
    let of = |grid: &GridModel, kind| {
        let all = tiles(grid);
        all.into_iter()
            .filter(|tile| tile.kind == kind)
            .collect::<Vec<_>>()
    };
    let rest = grid.rect(3).unwrap();
    let frame = of(&grid, KIND_FRAME);
    assert_eq!(frame.len(), 1);
    assert_eq!(
        frame[0].rect,
        [rest.x, rest.y, rest.width, rest.height].map(|at| at * 3.0)
    );
    let marks = of(&grid, KIND_MARK);
    assert_eq!(marks[0].rect, [rest.x * 3.0, rest.y * 3.0, 90.0, 60.0]);
    assert_eq!(marks[1].rect[0], (rest.x + rest.width) * 3.0 - 90.0);
    assert!(marks.iter().all(|mark| mark.opacity == 1.0));
    assert!(tiles(&grid).iter().any(|tile| tile.opacity == 0.4));
    let previous: Vec<i32> = (1..400).collect();
    grid.arrange(places(399, 180.0), &previous);
    assert_eq!(of(&grid, KIND_FRAME)[0].rect[0], 0.0, "now the third photo");
    grid.set_look(2, TileLook::PLAIN);
    assert!(of(&grid, KIND_MARK).is_empty());
}

#[test]
fn arrow_keys_step_over_lines_and_headings() {
    let mut grid = phone(400);
    grid.select(1);
    assert_eq!(grid.move_selection(0, 1), Some(3));
    assert_eq!(grid.move_selection(0, 5), Some(13));
    assert_eq!(grid.move_selection(-1, 0), Some(12));
}

/// Two by three photos in rows as a phone lays them out in seven columns.
fn narrow_photos() -> GridModel {
    let (width, height, gap) = (28.0, 42.0, 3.0);
    let rects = (0..600)
        .map(|photo| Rect {
            x: (photo % 12) as f32 * (width + gap),
            y: (photo / 12) as f32 * (height + gap),
            width,
            height,
        })
        .collect();
    let mut grid = GridModel::new(AtlasShape::photos(160, 2880, 256));
    grid.set_viewport(390.0, 700.0, 3.0);
    grid.arrange(Places::new(rects, 50.0 * (height + gap)).unwrap(), &[]);
    grid
}

fn load_all(grid: &mut GridModel) {
    while let Some(id) = grid.next_request() {
        assert!(grid.deliver_photo(id, 212, 320, true).is_some());
    }
}

#[test]
fn a_screen_of_more_photos_than_the_atlas_holds_makes_it_grow() {
    let mut grid = narrow_photos();
    load_all(&mut grid);
    let loaded: Vec<TileInstance> = tiles(&grid)[..100].to_vec();
    assert!(grid.missing() > 0, "the atlas is large enough as it is");

    let shape = grid.grow(256).unwrap();
    assert!(shape.capacity() >= grid.shown_items().len() as u32 + SPARE_SLOTS);
    load_all(&mut grid);
    assert_eq!(grid.missing(), 0);
    assert_eq!(tiles(&grid)[..100], loaded, "a loaded tile moved");
    assert_eq!(grid.grow(256), None);

    for scroll in [500.0, 1000.0, 0.0] {
        grid.set_scroll(scroll);
        load_all(&mut grid);
        assert_eq!(grid.missing(), 0, "at {scroll}");
    }
}

#[test]
fn the_atlas_grows_no_further_than_the_device_allows() {
    let layers = AtlasShape::photos(160, 2880, 256).layers;
    assert_eq!(narrow_photos().grow(layers), None);
}

#[test]
fn a_fling_after_a_small_pinch_keeps_the_photos_between_the_headings() {
    let mut grid = phone(400);
    grid.set_scroll(3000.0);
    pinch(&mut grid, 1.05);
    let mut placed = 0;
    for _ in 0..90 {
        grid.set_scroll(grid.scroll() + 40.0);
        grid.advance(1.0 / 60.0);
        if grid.is_placed() {
            placed += 1;
            let first = grid.shown_items().start;
            let drawn = tiles(&grid)[0].rect[1] / 3.0;
            assert!((drawn - screen_top(&grid, first)).abs() < 0.01);
        }
    }
    assert!(placed > 0);
}
