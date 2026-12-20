//! The crop toolbar, as the Mac's MuiCropToolbar in place of the sliders while the crop
//! tool is open: the aspect presets, the straighten slider with its readout, and Reset
//! and Done. The presets wrap onto a second line rather than scroll sideways, and the
//! slider has a row of its own so its track is as long as the other sliders'.
use std::sync::{Arc, LazyLock};

use gpui::{
    accesskit::Role, canvas, div, prelude::*, px, relative, AnyElement, Context, FontFeatures,
    FontWeight, MouseButton, MouseDownEvent, SharedString,
};
use maple_sidecar::controls::Group;
use raw_core::{canvas::CROP_ASPECT_PRESETS, transit_tokens::TRANSIT_TARGET};

use super::{
    crop::{angle_fraction, angle_label, STRAIGHTEN_LIMIT},
    crop_view::track_angle,
};
use crate::{
    app::Browser,
    chrome::hairline,
    icons::icon,
    theme::{editor, radius, space},
};

const TRACK_HEIGHT: f32 = 20.0;
const THUMB: f32 = 12.0;
/// The Mac's readout column, wide enough for "-45.0°".
const READOUT: f32 = 44.0;

/// Digits of one width, so the readout holds still while the angle changes.
static TABULAR_DIGITS: LazyLock<FontFeatures> =
    LazyLock::new(|| FontFeatures(Arc::new(vec![("tnum".into(), 1)])));

impl Browser {
    pub(super) fn open_crop_tool(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut() {
            editor.close_masks();
            editor.close_heal();
            editor.open_crop();
            cx.notify();
        }
    }

    /// Done, as the Mac's: the crop tool is put away and the Light group comes back.
    fn done_cropping(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut() {
            editor.close_crop();
            editor.group = Group::Light;
            editor.keyed = None;
            cx.notify();
        }
    }

    fn press_straighten_at(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        if let Some(track) = editor
            .crop
            .as_ref()
            .and_then(|tool| tool.places.borrow().track)
        {
            editor.press_straighten(track_angle(event.position.x, track));
        }
        cx.notify();
    }

    pub(super) fn crop_toolbar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = &self.theme;
        let editor_state = self.editor.as_ref()?;
        let tool = editor_state.crop.as_ref()?;
        let angle = editor_state.crop_edges()?.angle;
        let selected_index = tool.aspect;
        let chips = CROP_ASPECT_PRESETS
            .iter()
            .enumerate()
            .map(|(index, preset)| {
                let selected = index == selected_index;
                hairline(div().id(SharedString::from(format!(
                    "editor-crop-aspect-{}",
                    preset.id
                ))))
                .role(Role::Button)
                .aria_label(SharedString::from(format!("Aspect {}", preset.label)))
                .aria_selected(selected)
                .px(px(space(2)))
                .py(px(space(1) - 2.0))
                .rounded(px(radius("control")))
                .cursor_pointer()
                .text_size(px(12.0))
                .bg(if selected {
                    theme.active.opacity(0.15)
                } else {
                    theme.float
                })
                .border_color(if selected { theme.active } else { theme.line })
                .text_color(if selected { theme.active } else { theme.ink })
                .when(selected, |chip| chip.font_weight(FontWeight::SEMIBOLD))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(editor) = this.editor.as_mut() {
                        editor.select_aspect(index);
                        cx.notify();
                    }
                }))
                .child(preset.label)
            });
        let places = tool.places.clone();
        let at = angle_fraction(angle) as f32;
        let track = div()
            .relative()
            .flex_1()
            .h(px(TRACK_HEIGHT))
            .child(
                canvas(
                    move |bounds, _, _| places.borrow_mut().track = Some(bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .top(px(TRACK_HEIGHT / 2.0 - 1.0))
                    .left_0()
                    .right_0()
                    .h(px(2.0))
                    .rounded_full()
                    .bg(theme.line),
            )
            .child(
                div()
                    .absolute()
                    .top(px(TRACK_HEIGHT / 2.0 - 1.0))
                    .left(relative(at.min(0.5)))
                    .w(relative((at - 0.5).abs()))
                    .h(px(2.0))
                    .bg(theme.marker),
            )
            .child(
                div()
                    .absolute()
                    .top(px((TRACK_HEIGHT - THUMB) / 2.0))
                    .left(relative(at))
                    .ml(px(-THUMB / 2.0))
                    .size(px(THUMB))
                    .rounded_full()
                    .bg(theme.ink),
            );
        let readout = angle_label(angle);
        let straighten = div()
            .id("editor-crop-straighten")
            .role(Role::Slider)
            .aria_label("Straighten")
            .aria_value(SharedString::from(readout.clone()))
            .aria_numeric_value(angle)
            .aria_min_numeric_value(-STRAIGHTEN_LIMIT)
            .aria_max_numeric_value(STRAIGHTEN_LIMIT)
            .aria_numeric_value_step(0.1)
            .flex()
            .items_center()
            .gap(px(space(1)))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.press_straighten_at(event, cx)
                }),
            )
            .child(icon("straighten", editor("dock_icon"), theme.ink_muted))
            .child(track)
            .child(
                div()
                    .w(px(READOUT))
                    .flex()
                    .justify_end()
                    .text_size(px(11.0))
                    .text_color(theme.ink_muted)
                    .font_features(TABULAR_DIGITS.clone())
                    .child(readout),
            );
        let can_reset = editor_state.can_reset_crop();
        let target = px(f32::from(TRANSIT_TARGET));
        let reset = div()
            .id("editor-crop-reset")
            .role(Role::Button)
            .aria_label("Reset crop")
            .min_h(target)
            .flex()
            .items_center()
            .text_size(px(12.0))
            .text_color(if can_reset {
                theme.ink
            } else {
                theme.ink_muted
            })
            .when(can_reset, |reset| {
                reset
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(editor) = this.editor.as_mut() {
                            editor.reset_crop();
                            cx.notify();
                        }
                    }))
            })
            .child("Reset");
        let done = div()
            .id("editor-crop-done")
            .role(Role::Button)
            .aria_label("Done cropping")
            .min_h(target)
            .flex()
            .items_center()
            .cursor_pointer()
            .text_size(px(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.active)
            .on_click(cx.listener(|this, _, _, cx| this.done_cropping(cx)))
            .child("Done");
        Some(
            div()
                .id("editor-crop-toolbar")
                .role(Role::Toolbar)
                .aria_label("Crop")
                .px(px(editor("panel_row_inset")))
                .py(px(space(1)))
                .flex()
                .flex_col()
                .gap(px(space(1)))
                .child(
                    div()
                        .id("editor-crop-aspect-row")
                        .role(Role::Group)
                        .aria_label("Aspect ratio")
                        .flex()
                        .flex_wrap()
                        .gap(px(space(1) - 2.0))
                        .children(chips),
                )
                .child(straighten)
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(space(2)))
                        .child(reset)
                        .child(done),
                )
                .into_any_element(),
        )
    }
}
