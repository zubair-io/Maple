use crate::atlas::AtlasShape;
use crate::grid::*;

fn small_shape() -> AtlasShape {
    AtlasShape::squares(4, 8, 1)
}

fn instances(grid: &GridModel) -> Vec<TileInstance> {
    let mut tiles = Vec::new();
    grid.fill_instances(&mut tiles);
    tiles
}

fn grid(count: u32) -> GridModel {
    let mut grid = GridModel::new(small_shape());
    grid.set_viewport(800.0, 600.0, 2.0);
    grid.set_items(0, count);
    grid
}

#[test]
fn requests_start_with_the_screen() {
    let mut grid = grid(1_000);
    let shown = grid.shown_items();
    let first: Vec<u32> = std::iter::from_fn(|| grid.next_request())
        .take(shown.len())
        .collect();
    assert_eq!(first, shown.collect::<Vec<_>>());
}

#[test]
fn passing_tiles_are_never_requested() {
    let mut grid = grid(10_000);
    grid.set_scroll(50_000.0);
    let next = grid.next_request().expect("a tile is wanted");
    assert!(grid.shown_items().contains(&next));
}

#[test]
fn delivered_tiles_draw_and_are_not_requested_again() {
    let mut grid = grid(100);
    let id = grid.next_request().unwrap();
    assert!(grid.deliver(id).is_some());
    assert_eq!(instances(&grid)[id as usize].kind, KIND_IMAGE);
    assert!(std::iter::from_fn(|| grid.next_request()).all(|other| other != id));
}

#[test]
fn full_atlas_evicts_tiles_far_from_view() {
    let mut grid = grid(5_000);
    let capacity = small_shape().capacity();
    let mut loaded = 0;
    while let Some(id) = grid.next_request() {
        if grid.deliver(id).is_some() {
            loaded += 1;
        }
    }
    assert!(loaded <= capacity);
    grid.set_scroll(20_000.0);
    let id = grid.next_request().unwrap();
    assert!(grid.deliver(id).is_some(), "an off-screen tile made room");
}

#[test]
fn failed_tiles_show_as_failed() {
    let mut grid = grid(10);
    let id = grid.next_request().unwrap();
    grid.fail(id);
    assert_eq!(instances(&grid)[id as usize].kind, KIND_FAILED);
}

#[test]
fn arrow_keys_scroll_the_selection_into_view() {
    let mut grid = grid(1_000);
    grid.move_selection(0, 0);
    grid.move_selection(0, 40);
    let selected = grid.selection().unwrap();
    assert!(grid.shown_items().contains(&selected));
    assert!(grid.scroll() > 0.0);
}

#[test]
fn selecting_a_far_tile_scrolls_it_into_view() {
    let mut grid = grid(1_000);
    assert_eq!(grid.select(700), Some(700));
    assert_eq!(grid.selection(), Some(700));
    assert!(grid.shown_items().contains(&700));
    assert_eq!(grid.select(1_000), None);
    assert_eq!(grid.selection(), Some(700));
}

#[test]
fn a_screen_larger_than_the_atlas_stops_asking() {
    let mut grid = GridModel::new(small_shape());
    grid.set_viewport(3_840.0, 4_000.0, 1.0);
    grid.set_items(0, 10_000);
    let mut requested = std::collections::HashSet::new();
    for _ in 0..1_000 {
        let Some(id) = grid.next_request() else { break };
        assert!(requested.insert(id), "tile {id} was requested twice");
        assert!(grid.deliver(id).is_some(), "tile {id} found no slot");
    }
    assert!(requested.len() <= small_shape().capacity() as usize);
}

#[test]
fn an_atlas_sized_for_the_screen_loads_every_visible_tile() {
    let (width, height) = (5_120.0, 2_880.0);
    let cells_per_layer = 64;
    let layers = slots_needed(width, height).div_ceil(cells_per_layer);
    let shape = AtlasShape::squares(4, 8, layers);
    let mut grid = GridModel::new(shape);
    grid.set_viewport(width, height, 1.0);
    grid.set_items(0, 100_000);
    while let Some(id) = grid.next_request() {
        grid.deliver(id);
    }
    let mut tiles = Vec::new();
    grid.fill_instances(&mut tiles);
    assert!(tiles.iter().all(|tile| tile.kind == KIND_IMAGE));
}

#[test]
fn the_wanted_list_is_one_run_of_items() {
    let mut grid = grid(10_000);
    for scroll in [0.0, 333.0, 9_000.0, 1e9] {
        grid.set_scroll(scroll);
        let mut sorted = grid.wanted.clone();
        sorted.sort_unstable();
        let span: Vec<u32> = grid.keep.clone().collect();
        assert_eq!(sorted, span, "scroll {scroll}");
    }
}

#[test]
fn scrolling_reuses_the_wanted_lists() {
    let mut grid = grid(10_000);
    grid.set_scroll(1_000.0);
    grid.set_scroll(2_000.0);
    let buffers = (grid.wanted.as_ptr(), grid.next_wanted.as_ptr());
    for step in 3..50 {
        grid.set_scroll(step as f32 * 1_000.0);
    }
    let after = (grid.wanted.as_ptr(), grid.next_wanted.as_ptr());
    assert!(after == buffers || after == (buffers.1, buffers.0));
}

#[test]
fn folder_tiles_sample_only_the_top_of_their_cell() {
    let mut grid = GridModel::new(small_shape());
    grid.set_viewport(800.0, 600.0, 1.0);
    grid.set_items(1, 5);
    let folder = grid.next_request().unwrap();
    let photo = grid.next_request().unwrap();
    assert_eq!((folder, photo), (0, 1));
    grid.deliver(folder);
    grid.deliver(photo);
    let tiles = instances(&grid);
    let [_, top, _, bottom] = tiles[0].uv;
    let [_, photo_top, _, photo_bottom] = tiles[1].uv;
    assert!((bottom - top) < (photo_bottom - photo_top) * 0.5);
    assert_eq!(tiles[0].rect[3], crate::layout::FOLDER_HEIGHT);
}

#[test]
fn atlas_holds_a_screen_of_folders() {
    let layout = crate::layout::Layout::new(1200.0, 800.0);
    assert!(slots_needed(1200.0, 800.0) >= layout.max_visible_with_folders() + SPARE_SLOTS);
}

#[test]
fn fixed_columns_stop_at_what_the_atlas_holds() {
    let mut grid = GridModel::new(small_shape());
    grid.set_viewport(390.0, 844.0, 3.0);
    grid.set_spacing(crate::layout::Spacing {
        columns: Some(7),
        gap: 2.0,
        padding: 2.0,
        radius: 0.0,
    });
    grid.set_items(0, 500);
    let layout_columns = instances(&grid)
        .iter()
        .filter(|tile| tile.rect[1] == instances(&grid)[0].rect[1])
        .count();
    assert!(layout_columns < 7);
    assert!(grid.shown_items().len() as u32 <= small_shape().capacity() - SPARE_SLOTS);
}

#[test]
fn cancelled_loads_are_asked_for_again_and_loaded_tiles_are_kept() {
    let mut grid = grid(1_000);
    let first = grid.next_request().expect("a tile is wanted");
    assert!(grid.deliver(first).is_some());
    let started: Vec<u32> = std::iter::from_fn(|| grid.next_request()).collect();
    assert!(grid.next_request().is_none(), "every decoder is busy");

    grid.cancel_requests();

    let again: Vec<u32> = std::iter::from_fn(|| grid.next_request()).collect();
    assert_eq!(again.first(), started.first());
    assert!(!again.contains(&first));
    assert_eq!(grid.stats().loaded, 1);
    assert_eq!(instances(&grid)[first as usize].kind, KIND_IMAGE);
}

#[test]
fn a_reloaded_tile_is_asked_for_again_and_keeps_its_picture() {
    let mut grid = grid(1_000);
    let first = grid.next_request().expect("a tile is wanted");
    assert!(grid.deliver(first).is_some());
    while grid.next_request().is_some() {}
    grid.cancel_requests();
    while let Some(id) = grid.next_request() {
        grid.deliver(id);
    }

    grid.reload(first);

    assert_eq!(grid.next_request(), Some(first));
    assert_eq!(instances(&grid)[first as usize].kind, KIND_IMAGE);
    assert!(grid.deliver(first).is_some());
    assert_eq!(grid.next_request(), None);
}

#[test]
fn rechecked_tiles_show_their_picture_until_the_new_one_arrives() {
    let mut grid = grid(1_000);
    let first = grid.next_request().expect("a tile is wanted");
    assert!(grid.deliver(first).is_some());
    while let Some(id) = grid.next_request() {
        grid.deliver(id);
    }

    grid.recheck();

    assert_eq!(grid.next_request(), Some(first));
    assert_eq!(instances(&grid)[first as usize].kind, KIND_IMAGE);
    assert!(grid.deliver(first).is_some());
    assert_ne!(grid.next_request(), Some(first));
}

#[test]
fn overscroll_moves_the_drawn_tiles_but_not_the_loading() {
    let mut grid = grid(1_000);
    let resting = instances(&grid);
    let wanted = grid.shown_items();
    grid.set_overscroll(-40.0);
    let pulled = instances(&grid);
    assert_eq!(grid.scroll(), 0.0);
    assert_eq!(grid.shown_items(), wanted);
    for (rest, pull) in resting.iter().zip(&pulled) {
        assert_eq!(pull.rect[1] - rest.rect[1], 40.0 * grid.scale());
    }
}

#[test]
fn a_bad_overscroll_draws_at_rest() {
    let mut grid = grid(10);
    grid.set_overscroll(f32::NAN);
    assert_eq!(grid.overscroll(), 0.0);
}

#[test]
fn a_click_during_a_bounce_picks_the_tile_drawn_there() {
    let mut grid = grid(1_000);
    grid.set_overscroll(-40.0);
    let first = instances(&grid)[0].rect;
    let (x, y) = (
        (first[0] + first[2] / 2.0) / grid.scale(),
        (first[1] + first[3]) / grid.scale() - 5.0,
    );
    assert_eq!(grid.click(x, y), Some(0));
}

#[test]
fn the_first_shown_item_is_the_top_row_below_the_folders() {
    let mut grid = grid(0);
    assert_eq!(grid.shown_items().next(), None);
    grid.set_items(100, 300);
    let layout = crate::layout::Layout::new(800.0, 600.0).with_folders(100);
    let photo = 100 + 30 * layout.columns;
    grid.set_scroll(layout.origin(photo, 400).1 + 1.0);
    assert_eq!(grid.shown_items().next(), Some(photo));
}

fn fill_requests(grid: &mut GridModel) -> Vec<u32> {
    std::iter::from_fn(|| grid.next_request()).collect()
}

#[test]
fn a_waiting_load_leaves_its_place_and_is_not_asked_for_twice() {
    let mut grid = grid(1_000);
    let stuck = fill_requests(&mut grid);
    assert_eq!(grid.next_request(), None, "every place is taken");
    stuck.iter().for_each(|id| grid.wait(*id));
    let next = fill_requests(&mut grid);
    assert!(!next.is_empty());
    assert!(next.iter().all(|id| !stuck.contains(id)));
    assert!(
        grid.deliver(stuck[0]).is_some(),
        "a waiting load can still end"
    );
}

#[test]
fn loads_scrolled_away_from_are_dropped_and_asked_for_again_later() {
    let mut grid = grid(10_000);
    let started = fill_requests(&mut grid);
    grid.wait(started[0]);
    grid.fail(started[1]);
    assert_eq!(grid.next_dropped(), None);
    grid.set_scroll(50_000.0);
    let mut dropped: Vec<u32> = std::iter::from_fn(|| grid.next_dropped()).collect();
    dropped.sort_unstable();
    assert_eq!(dropped, started);
    assert!(grid.shown_items().contains(&grid.next_request().unwrap()));
    grid.set_scroll(0.0);
    while grid.next_dropped().is_some() {}
    assert_eq!(fill_requests(&mut grid), started, "failed tiles too");
}

#[test]
fn a_stand_in_is_drawn_until_the_sharp_tile_takes_its_slot() {
    let mut grid = grid(100);
    let id = grid.next_request().unwrap();
    let quick = grid.deliver_preview(id).expect("a slot");
    assert_eq!(instances(&grid)[id as usize].kind, KIND_IMAGE);
    assert_eq!(grid.stats().in_flight, 1, "the load goes on");
    assert_eq!(grid.deliver(id), Some(quick));
    assert_eq!(grid.stats().loaded, 1);
    assert_eq!(grid.deliver_preview(id), None, "never back to the stand-in");
    assert_eq!(grid.deliver(id), None);
}

#[test]
fn a_failed_tile_keeps_its_stand_in_and_a_later_tile_replaces_it() {
    let mut grid = grid(100);
    let (seeded, bare) = (grid.next_request().unwrap(), grid.next_request().unwrap());
    grid.deliver_preview(seeded);
    grid.fail(seeded);
    grid.fail(bare);
    assert_eq!(instances(&grid)[seeded as usize].kind, KIND_IMAGE);
    assert_eq!(instances(&grid)[bare as usize].kind, KIND_FAILED);
    assert!(grid.deliver(seeded).is_some());
    assert!(grid.deliver(bare).is_some());
    assert_eq!(instances(&grid)[bare as usize].kind, KIND_IMAGE);
    assert_eq!(grid.stats().failed, 0);
}

#[test]
fn an_evicted_stand_in_is_loaded_again() {
    let mut grid = grid(5_000);
    let id = grid.next_request().unwrap();
    grid.deliver_preview(id);
    grid.set_scroll(20_000.0);
    while grid.next_dropped().is_some() {}
    while let Some(next) = grid.next_request() {
        grid.deliver(next);
    }
    grid.set_scroll(0.0);
    while grid.next_dropped().is_some() {}
    assert!(fill_requests(&mut grid).contains(&id));
}

#[test]
fn a_new_listing_keeps_the_tiles_and_loads_of_items_that_stay() {
    let mut grid = grid(1_000);
    grid.set_scroll(300.0);
    let started = fill_requests(&mut grid);
    let (loaded, removed, loading) = (started[0], started[1], started[2]);
    let slot = grid.deliver(loaded);
    grid.deliver(removed);
    grid.select(loaded);
    let scroll = grid.scroll();
    // One item is gone and a new one is first.
    let previous: Vec<i32> = std::iter::once(-1)
        .chain((0..1_000).filter(|id| *id != removed as i32))
        .collect();
    let moved = |id: u32| previous.iter().position(|old| *old == id as i32).unwrap() as u32;
    grid.keep_items(0, 1_000, &previous);
    assert_eq!(grid.scroll(), scroll);
    assert_eq!(grid.selection(), Some(moved(loaded)));
    assert_eq!(
        grid.stats().loaded,
        1,
        "the removed item gave its slot back"
    );
    assert_eq!(grid.stats().in_flight, started.len() - 2);
    assert!(!fill_requests(&mut grid).contains(&moved(loading)));
    assert_eq!(
        grid.deliver(moved(loaded)),
        None,
        "still loaded in {slot:?}"
    );
    assert!(grid.deliver(moved(loading)).is_some());
}

#[test]
fn a_short_list_of_previous_items_starts_the_rest_new() {
    let mut grid = grid(10);
    let id = grid.next_request().unwrap();
    grid.deliver(id);
    grid.keep_items(0, 10, &[id as i32]);
    assert_eq!(grid.stats().loaded, 1);
    assert_eq!(fill_requests(&mut grid).len(), 9);
}

#[test]
fn a_new_listing_stays_below_the_header_it_was_drawn_under() {
    let mut grid = grid(10);
    grid.set_overscroll(-40.0);
    let resting = instances(&grid)[0].rect;
    let same: Vec<i32> = (0..10).collect();
    grid.keep_items(0, 10, &same);
    assert_eq!(instances(&grid)[0].rect, resting);
}
