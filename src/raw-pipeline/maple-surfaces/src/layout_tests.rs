use super::*;

#[test]
fn columns_match_the_mac_adaptive_grid() {
    let layout = Layout::new(1440.0 - 220.0, 900.0);
    assert_eq!(layout.columns, 6);
    assert_eq!(Layout::new(100.0, 100.0).columns, 1);
}

#[test]
fn visible_rows_cover_the_viewport() {
    let layout = Layout::new(800.0, 600.0);
    let rows = layout.visible_rows(0.0, 1_000);
    assert_eq!(rows.start, 0);
    assert!(rows.end as f32 * layout.pitch() + PADDING >= 600.0);
}

#[test]
fn hit_skips_gaps_and_padding() {
    let layout = Layout::new(800.0, 600.0);
    assert_eq!(layout.hit(PADDING + 1.0, PADDING + 1.0, 10), Some(0));
    assert_eq!(
        layout.hit(PADDING + layout.tile + 1.0, PADDING + 1.0, 10),
        None
    );
    assert_eq!(layout.hit(1.0, 1.0, 10), None);
    let (x, y) = layout.origin(layout.columns, 10);
    assert_eq!(layout.hit(x + 1.0, y + 1.0, 10), Some(layout.columns));
    assert_eq!(layout.hit(x + 1.0, y + 1.0, layout.columns), None);
}

#[test]
fn folders_sit_in_short_rows_above_the_photos() {
    let layout = Layout::new(800.0, 600.0).with_folders(5);
    let count = 5 + 10;
    let columns = layout.columns;
    assert_eq!(layout.origin(0, count), (PADDING, PADDING));
    assert_eq!(layout.size(0, count), (FOLDER_WIDTH, FOLDER_HEIGHT));
    assert_eq!(layout.origin(1, count).0, PADDING + FOLDER_WIDTH + GAP);
    let folder_rows = 5_u32.div_ceil(columns);
    let photo_top = PADDING + folder_rows as f32 * (FOLDER_HEIGHT + GAP) - GAP + FOLDER_SECTION_GAP;
    assert_eq!(layout.origin(5, count), (PADDING, photo_top));
    assert_eq!(layout.size(5, count), (layout.tile, layout.tile));
    assert_eq!(
        layout.hit(PADDING + 1.0, PADDING + FOLDER_HEIGHT + 1.0, count),
        None
    );
    assert_eq!(layout.hit(PADDING + 1.0, photo_top + 1.0, count), Some(5));
    assert_eq!(layout.items_in_rows(0..folder_rows, count), 0..5);
    assert_eq!(
        layout.items_in_rows(folder_rows..folder_rows + 1, count),
        5..5 + columns
    );
}

#[test]
fn moving_down_from_folders_reaches_the_photos() {
    let layout = Layout::new(800.0, 600.0).with_folders(2);
    let count = 2 + 20;
    assert_eq!(layout.step(1, 0, 1, count), 3);
    assert_eq!(layout.step(2 + layout.columns - 1, 0, -1, count), 1);
    assert_eq!(layout.step(1, 1, 0, count), 2);
}

#[test]
fn bottom_inset_lets_the_last_row_scroll_clear() {
    let plain = Layout::new(800.0, 600.0);
    let inset = plain.clone().with_bottom_inset(80.0);
    assert_eq!(inset.max_scroll(100), plain.max_scroll(100) + 80.0);
}

#[test]
fn folder_pixels_keep_the_tile_shape() {
    assert_eq!(folder_pixels(320), (320, 114));
}

#[test]
fn fixed_columns_fill_the_width_with_hairline_gaps() {
    let phone = Spacing {
        columns: Some(3),
        gap: 2.0,
        padding: 2.0,
        radius: 0.0,
    };
    let layout = Layout::with_spacing(390.0, 844.0, phone).with_folders(3);
    assert_eq!(layout.columns, 3);
    assert_eq!(layout.folder_columns, 2);
    let count = 3 + 9;
    let (x, _) = layout.origin(3 + 2, count);
    assert!((x + layout.tile - (390.0 - 2.0)).abs() < 0.01);
    assert_eq!(
        layout.origin(2, count),
        (2.0, 2.0 + FOLDER_HEIGHT + FOLDER_GAP)
    );
    assert_eq!(layout.step(0, 0, 1, count), 2);
}

#[test]
fn whole_photos_fill_the_width_one_to_a_row() {
    let layout = Layout::whole(400.0, 800.0, Spacing::ADAPTIVE, &[2.0, 0.5, 1.0]);
    assert_eq!(layout.rows(3), 3);
    assert_eq!(layout.origin(0, 3), (0.0, PADDING));
    assert_eq!(layout.size(0, 3), (400.0, 200.0));
    assert_eq!(layout.origin(1, 3), (0.0, PADDING + 204.0));
    assert_eq!(layout.size(1, 3), (400.0, 800.0));
    assert_eq!(layout.hit(1.0, PADDING + 205.0, 3), Some(1));
    assert_eq!(layout.visible_rows(0.0, 3), 0..2);
    assert_eq!(layout.visible_rows(500.0, 3), 1..3);
    assert_eq!(layout.nearest_photo(399.0, 10_000.0, 3), Some(2));
}

#[test]
fn learning_a_shape_moves_the_photos_after_it() {
    let mut layout = Layout::whole(300.0, 600.0, Spacing::ADAPTIVE, &[1.5; 4]);
    assert_eq!(layout.set_aspect(1, 1.0), 100.0);
    assert_eq!(layout.size(1, 4), (300.0, 300.0));
    assert_eq!(layout.origin(2, 4).1, PADDING + 204.0 + 304.0);
    assert_eq!(layout.size(3, 4), (300.0, 200.0));
}

#[test]
fn skipped_places_start_the_first_row_part_way_in() {
    let phone = Spacing {
        columns: Some(3),
        gap: 0.0,
        padding: 0.0,
        radius: 0.0,
    };
    let layout = Layout::with_spacing(300.0, 600.0, phone)
        .with_folders(1)
        .with_skip(2);
    let count = 1 + 5;
    let folder_rows = 1;
    assert_eq!(layout.origin(1, count).0, 200.0);
    assert_eq!(layout.origin(2, count).0, 0.0);
    assert_eq!(layout.rows(count), folder_rows + 3);
    assert_eq!(layout.items_in_rows(1..2, count), 1..2);
    assert_eq!(layout.items_in_rows(2..3, count), 2..5);
    assert_eq!(layout.step(4, 0, -1, count), 1);
    let top = layout.origin(1, count).1;
    assert_eq!(layout.hit(10.0, top + 1.0, count), None);
    assert_eq!(layout.nearest_photo(10.0, top + 1.0, count), Some(0));
}
