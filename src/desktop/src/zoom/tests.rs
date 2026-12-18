use super::*;

#[test]
fn the_badge_reads_whole_percentages() {
    assert_eq!(percent_label(0.184), "18%");
    assert_eq!(percent_label(1.0), "100%");
}

#[cfg(not(target_os = "macos"))]
#[test]
fn off_the_mac_ctrl_or_a_notched_wheel_zooms_and_a_touchpad_pans() {
    use gpui::{px, Modifiers};

    let scroll = |delta, modifiers| ScrollEvent {
        delta,
        modifiers,
        ..ScrollEvent::default()
    };
    let smooth = || ScrollDelta::Pixels(gpui::point(px(0.0), px(12.0)));
    assert!(wheel_zooms(&scroll(
        ScrollDelta::Lines(gpui::point(0.0, 3.0)),
        Modifiers::default()
    )));
    assert!(wheel_zooms(&scroll(smooth(), Modifiers::control())));
    assert!(!wheel_zooms(&scroll(smooth(), Modifiers::default())));
    assert!(!wheel_zooms(&scroll(smooth(), Modifiers::command())));
}
