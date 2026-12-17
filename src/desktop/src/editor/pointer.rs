//! A gesture keeps following the pointer over the floating panels. A div's mouse-move
//! and mouse-up listeners fire only while it is hovered, and the panels occlude what
//! lies under them, so a slider or a pan dragged across a panel would hear only its press.
use gpui::{
    canvas, prelude::*, Context, DispatchPhase, MouseButton, MouseMoveEvent, MouseUpEvent,
    WeakEntity, Window,
};

pub fn pointer_layer<V: 'static>(
    view: WeakEntity<V>,
    on_move: fn(&mut V, &MouseMoveEvent, &mut Window, &mut Context<V>),
    on_release: fn(&mut V, &mut Window, &mut Context<V>),
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            let released = view.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    view.update(cx, |this, cx| on_move(this, event, window, cx))
                        .ok();
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                    released
                        .update(cx, |this, cx| on_release(this, window, cx))
                        .ok();
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::pointer_layer;
    use gpui::{div, point, prelude::*, px, Context, MouseButton, MouseMoveEvent, TestApp, Window};

    #[derive(Default)]
    struct Probe {
        hovered_moves: usize,
        moves: usize,
        releases: usize,
    }

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("editor")
                .relative()
                .size_full()
                .on_mouse_move(
                    cx.listener(|this, _: &MouseMoveEvent, _, _| this.hovered_moves += 1),
                )
                .child(div().id("panel").absolute().size_full().occlude())
                .child(pointer_layer(
                    cx.weak_entity(),
                    |this, _, _, _| this.moves += 1,
                    |this, _, _| this.releases += 1,
                ))
        }
    }

    #[test]
    fn a_drag_over_an_occluding_panel_still_reaches_the_view() {
        let mut app = TestApp::new();
        let mut window = app.open_window(|_, _| Probe::default());
        window.draw();
        let over_panel = point(px(40.0), px(40.0));
        window.simulate_mouse_down(over_panel, MouseButton::Left);
        window.simulate_event(MouseMoveEvent {
            position: point(px(60.0), px(40.0)),
            modifiers: Default::default(),
            pressed_button: Some(MouseButton::Left),
        });
        window.simulate_mouse_up(point(px(60.0), px(40.0)), MouseButton::Right);
        window.simulate_mouse_up(point(px(60.0), px(40.0)), MouseButton::Left);
        let (hovered_moves, moves, releases) =
            window.read(|probe, _| (probe.hovered_moves, probe.moves, probe.releases));
        assert_eq!(
            hovered_moves, 0,
            "the panel hides the area from its own listener"
        );
        assert_eq!((moves, releases), (1, 1));
    }
}
