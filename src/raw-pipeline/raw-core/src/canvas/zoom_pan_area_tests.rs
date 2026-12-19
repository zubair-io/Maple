//! The pan area (#6616): a photo fitted beneath floating chrome can be panned
//! clear of it and rest below fit.

use crate::canvas::{CanvasZoomContext, CanvasZoomModel, Insets, Point, Size};

/// A 400×800pt phone @3× over a 3000×4000 portrait photo, fitted in
/// Preview's frame (8pt sides, a 48pt filmstrip band): fit is width-limited,
/// a 384×512pt frame, home (0, −24). The editor's header (60pt) and controls
/// (260pt) leave a 480pt-tall pan area, which the photo overflows by 32pt.
fn phone() -> CanvasZoomContext {
    CanvasZoomContext::new(Size::new(400.0, 800.0), Size::new(3000.0, 4000.0), 3.0)
        .with_insets(Insets::new(0.0, 8.0, 48.0, 8.0))
}

fn phone_with_pan_area() -> CanvasZoomContext {
    phone().with_pan_insets(Insets::new(60.0, 0.0, 260.0, 0.0))
}

fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-6,
        "expected {expected}, got {actual}"
    );
}

fn dragged(context: &CanvasZoomContext, translation: Size) -> (CanvasZoomModel, bool) {
    let (moved, handled) = CanvasZoomModel::default()
        .reset_to_fit(context)
        .drag_changed(translation, context);
    let (ended, _) = moved.drag_ended();
    (ended, handled)
}

#[test]
fn photo_at_fit_pans_up_until_its_bottom_clears_the_controls() {
    let context = phone_with_pan_area();
    let (model, handled) = dragged(&context, Size::new(0.0, -500.0));

    assert!(handled);
    // Centre 400 − 116 = 284, so the bottom edge (284 + 256) meets the
    // controls' top at 540.
    assert_close(model.pan_offset.height, -116.0);
    assert_close(model.base_pan.height, -116.0);
    assert_close(
        context.effective_scale(model.pixel_scale),
        context.fit_scale(),
    );
}

#[test]
fn photo_at_fit_pans_back_no_further_than_its_fitted_home() {
    let context = phone_with_pan_area();
    let (model, _) = dragged(&context, Size::new(0.0, 500.0));

    assert_close(model.pan_offset.height, context.home_pan().height);
}

#[test]
fn without_a_pan_area_a_drag_at_fit_belongs_to_the_editing_surface() {
    let context = phone();
    let (model, handled) = dragged(&context, Size::new(0.0, -500.0));

    assert!(!handled);
    assert_close(model.pixel_scale, 0.0);
    assert_close(model.pan_offset.height, context.home_pan().height);
}

fn pinched_to(magnification: f64, context: &CanvasZoomContext) -> CanvasZoomModel {
    let centre = Point::new(200.0, 376.0);
    CanvasZoomModel::default()
        .reset_to_fit(context)
        .pinch_changed(1.0, centre, context)
        .pinch_changed(magnification, centre, context)
        .pinch_ended(magnification, context)
}

#[test]
fn pinch_released_below_fit_rests_there_with_a_pan_area() {
    let context = phone_with_pan_area();
    let model = pinched_to(0.7, &context);

    assert_close(model.pixel_scale, context.fit_scale() * 0.7);
    assert!(model.pinch_start_scale.is_none());
}

#[test]
fn pinch_released_below_fit_rests_centred_without_a_pan_area() {
    let context = phone();
    let model = pinched_to(0.7, &context);

    assert_close(model.pixel_scale, context.fit_scale() * 0.7);
    assert_close(model.pan_offset.width, context.home_pan().width);
    assert_close(model.pan_offset.height, context.home_pan().height);
}

#[test]
fn a_photo_smaller_than_the_pan_area_rests_anywhere_inside_it() {
    let context = phone_with_pan_area();
    let scale = context.fit_scale() * 0.5;
    // A 192×256pt frame in a 400×480pt area centred at (0, −100).
    let top = context.clamped_pan(Size::new(0.0, -900.0), scale);
    let left = context.clamped_pan(Size::new(-900.0, 0.0), scale);

    assert_close(top.height, -100.0 - 112.0);
    assert_close(left.width, -104.0);
}

#[test]
fn the_pan_area_leaves_fit_fill_and_home_to_the_fit_area() {
    let with = phone_with_pan_area();
    let without = phone();

    assert_close(with.fit_scale(), without.fit_scale());
    assert_close(with.fill_scale(), without.fill_scale());
    assert_eq!(with.home_pan(), without.home_pan());
}
