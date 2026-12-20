use super::*;

#[test]
fn a_drag_is_undecided_until_it_has_travelled_far_enough_to_read() {
    let route = PreviewDragRoute::default();
    assert_eq!(
        route.classify(Size::new(6.0, 8.0), true),
        PreviewDragRoute::Undecided
    );
    assert_eq!(
        route.classify(Size::new(3.0, 14.0), true),
        PreviewDragRoute::Pull
    );
    assert_eq!(
        route.classify(Size::new(-14.0, 3.0), true),
        PreviewDragRoute::Page
    );
}

#[test]
fn a_pull_must_go_down_at_least_as_steeply_as_it_goes_sideways() {
    assert!(begins_pull(Size::new(10.0, 10.0)));
    assert!(begins_pull(Size::new(-10.0, 12.0)));
    assert!(!begins_pull(Size::new(11.0, 10.0)));
    assert!(!begins_pull(Size::new(0.0, -20.0)));
}

#[test]
fn a_decided_route_holds_for_the_rest_of_the_drag() {
    let pull = PreviewDragRoute::Undecided.classify(Size::new(0.0, 20.0), true);
    assert_eq!(
        pull.classify(Size::new(200.0, 0.0), true),
        PreviewDragRoute::Pull
    );
    assert_eq!(
        PreviewDragRoute::Undecided.classify(Size::new(0.0, 1.0), false),
        PreviewDragRoute::Page
    );
}

#[test]
fn half_a_page_turns_and_less_springs_back() {
    assert_eq!(
        PreviewPageTurn::decide(-501.0, 0.0, 1000.0, true),
        PreviewPageTurn::Next
    );
    assert_eq!(
        PreviewPageTurn::decide(501.0, 0.0, 1000.0, true),
        PreviewPageTurn::Previous
    );
    assert_eq!(
        PreviewPageTurn::decide(-300.0, 0.0, 1000.0, true),
        PreviewPageTurn::Stay
    );
}

#[test]
fn a_flick_turns_but_jitter_and_a_flick_back_do_not() {
    // 100 pt carried by 1,000 pt/s lands near 600: past half the page.
    assert_eq!(
        PreviewPageTurn::decide(-100.0, -1000.0, 1000.0, true),
        PreviewPageTurn::Next
    );
    assert_eq!(
        PreviewPageTurn::decide(-4.0, -5000.0, 1000.0, true),
        PreviewPageTurn::Stay
    );
    assert_eq!(
        PreviewPageTurn::decide(-100.0, 3000.0, 1000.0, true),
        PreviewPageTurn::Stay
    );
}

#[test]
fn a_page_that_cannot_turn_always_stays() {
    assert_eq!(
        PreviewPageTurn::decide(-900.0, -3000.0, 1000.0, false),
        PreviewPageTurn::Stay
    );
    assert_eq!(
        PreviewPageTurn::decide(-900.0, 0.0, 0.0, true),
        PreviewPageTurn::Stay
    );
    assert_eq!(
        PreviewPageTurn::decide(f64::NAN, 0.0, 1000.0, true),
        PreviewPageTurn::Stay
    );
}

#[test]
fn a_pull_dismisses_past_its_travel_or_when_flicked_down() {
    assert!(should_commit_pull(121.0, 0.0));
    assert!(!should_commit_pull(119.0, 0.0));
    assert!(should_commit_pull(20.0, 701.0));
    assert!(!should_commit_pull(-20.0, 2000.0));
}

#[test]
fn the_photo_shrinks_and_the_chrome_fades_as_the_pull_travels() {
    assert_eq!(pull_scale(0.0), 1.0);
    assert!((pull_scale(160.0) - 0.8).abs() < 1e-12);
    assert!((pull_scale(1000.0) - 0.6).abs() < 1e-12);
    assert_eq!(pull_scale(-50.0), 1.0);
    assert_eq!(pull_chrome_opacity(0.0), 1.0);
    assert!((pull_chrome_opacity(40.0) - 0.5).abs() < 1e-12);
    assert_eq!(pull_chrome_opacity(200.0), 0.0);
    assert_eq!(pull_scale(f64::NAN), 1.0);
}

#[test]
fn past_the_last_photo_the_page_stretches_less_the_further_it_goes() {
    let small = rubber_band(10.0, 1000.0);
    assert!((small - 5.47).abs() < 0.05);
    let far = rubber_band(4000.0, 1000.0);
    assert!(far < 1000.0 && far > 600.0);
    assert!(rubber_band(400.0, 1000.0) - rubber_band(200.0, 1000.0) < rubber_band(200.0, 1000.0));
    assert_eq!(rubber_band(-10.0, 1000.0), -small);
    assert_eq!(rubber_band(10.0, 0.0), 0.0);
}
