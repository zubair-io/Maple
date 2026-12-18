//! How the seam regions look in the merge sheet: the preview they are drawn on, and
//! the rows that choose a frame and list what was drawn.
use gpui::{
    accesskit::Role, canvas, div, img, prelude::*, px, AnyElement, Context, ImageSource,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point,
};
use maple_pano::seam::SeamRegionKind;

use super::{described, frame_line, refusal};
use crate::{
    app::Browser,
    icons::icon,
    overlays,
    panorama_sheet::{fitted, outlook, Merging},
    theme,
};

impl Browser {
    /// The preview with its regions over it; a drag on it draws another.
    pub(in crate::panorama_sheet) fn seam_preview(
        &self,
        merging: &Merging,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let Some(shown) = merging.preview.as_ref() else {
            return div().into_any_element();
        };
        let (width, height) = fitted(shown.size);
        let seams = &merging.seams;
        let free = !merging.busy() && refusal(Some(shown), merging.choices).is_none();
        let boxed = |left: f32, top: f32, wide: f32, tall: f32, excluding: bool| {
            div()
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(wide))
                .h(px(tall))
                .border(px(1.5))
                .border_color(if excluding {
                    theme.error_text
                } else {
                    theme.ink
                })
        };
        let kept = seams.regions.iter().enumerate().map(|(index, region)| {
            let across = width / seams.canvas.0.max(1) as f32;
            let down = height / seams.canvas.1.max(1) as f32;
            let excluding = region.kind == SeamRegionKind::Exclude;
            boxed(
                region.x as f32 * across,
                region.y as f32 * down,
                region.width as f32 * across,
                region.height as f32 * down,
                excluding,
            )
            .child(
                div()
                    .px(px(2.0))
                    .text_size(px(10.0))
                    .text_color(gpui::white())
                    .child(format!(
                        "{} {}",
                        index + 1,
                        if excluding { "\u{2212}" } else { "+" }
                    )),
            )
        });
        let place = *seams.place.borrow();
        let rubber = seams.drawing.zip(place).map(|((from, to), bounds)| {
            let across = |point: Point<Pixels>| f32::from(point.x - bounds.origin.x);
            let down = |point: Point<Pixels>| f32::from(point.y - bounds.origin.y);
            boxed(
                across(from).min(across(to)).clamp(0.0, width),
                down(from).min(down(to)).clamp(0.0, height),
                (across(from) - across(to)).abs().min(width),
                (down(from) - down(to)).abs().min(height),
                seams.excluding,
            )
        });
        let places = seams.place.clone();
        let picture = div()
            .id("panorama-preview")
            .relative()
            .w(px(width))
            .h(px(height))
            .overflow_hidden()
            .rounded(px(theme::radius("control")))
            .child(
                img(ImageSource::Render(shown.image.clone()))
                    .role(Role::Image)
                    .aria_label("Panorama preview")
                    .w(px(width))
                    .h(px(height)),
            )
            .child(
                canvas(
                    move |bounds, _, _| *places.borrow_mut() = Some(bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .children(kept)
            .children(rubber)
            .when(free, |picture| {
                picture
                    .cursor_crosshair()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            this.begin_seam(event, cx);
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                        this.stretch_seam(event, cx);
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.end_seam(cx)),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.end_seam(cx)),
                    )
            });
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .child(picture)
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.ink_muted)
                    .child(outlook(shown, merging.choices, seams.regions())),
            )
            .into_any_element()
    }

    /// Which frame and which way the next drag counts, and the regions drawn so far.
    pub(in crate::panorama_sheet) fn seam_section(
        &self,
        merging: &Merging,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let muted = theme.ink_muted;
        let seams = &merging.seams;
        let small = |text: String| div().text_size(px(12.0)).text_color(muted).child(text);
        let heading = small("Seam regions".to_owned());
        let closed = refusal(merging.preview.as_ref(), merging.choices);
        if let Some(reason) = closed.filter(|_| seams.regions.is_empty()) {
            return div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(heading)
                .children(seams.note.map(|note| small(note.to_owned())))
                .child(small(reason.to_owned()))
                .into_any_element();
        }
        let kinds = [(false, "Include"), (true, "Exclude")].map(|(excluding, label)| {
            overlays::chip(label, seams.excluding == excluding, theme)
                .aria_selected(seams.excluding == excluding)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change_seams(|seams, _| seams.excluding = excluding, cx);
                }))
        });
        let another = |id: &'static str, glyph: &'static str, label: &'static str, by: usize| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label)
                .cursor_pointer()
                .p(px(2.0))
                .child(icon(glyph, 16.0, muted))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change_seams(
                        |seams, frames| seams.frame = (seams.frame + by) % frames.max(1),
                        cx,
                    );
                }))
        };
        let back = merging.frames.len().saturating_sub(1);
        let chooser = div()
            .flex()
            .items_center()
            .gap(px(theme::space(1)))
            .children(kinds)
            .child(another(
                "seam-frame-previous",
                "chevron_left",
                "Previous frame",
                back,
            ))
            .child(another("seam-frame-next", "chevron_right", "Next frame", 1))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.0))
                    .child(frame_line(&merging.frames, seams.frame)),
            );
        let rows = seams.regions.iter().enumerate().map(|(index, region)| {
            div()
                .flex()
                .items_center()
                .gap(px(theme::space(1)))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(12.0))
                        .child(described(index, region)),
                )
                .child(
                    div()
                        .id(("seam-remove", index))
                        .role(Role::Button)
                        .aria_label(format!("Remove seam region {}", index + 1))
                        .cursor_pointer()
                        .p(px(2.0))
                        .child(icon("close", 14.0, muted))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.change_seams(
                                |seams, _| {
                                    if index < seams.regions.len() {
                                        seams.regions.remove(index);
                                    }
                                },
                                cx,
                            );
                        })),
                )
        });
        let clear = (!seams.regions.is_empty()).then(|| {
            div()
                .flex()
                .child(overlays::chip("Clear Regions", false, theme).on_click(
                    cx.listener(|this, _, _, cx| this.change_seams(|seams, _| seams.clear(), cx)),
                ))
        });
        let entry = seams
            .typed
            .as_ref()
            .filter(|_| closed.is_none())
            .map(|fields| {
                let boxes = fields
                    .iter()
                    .map(|field| div().w(px(64.0)).child(field.clone()));
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::space(1)))
                    .children(boxes)
                    .child(
                        overlays::chip("Add Region", false, theme)
                            .on_click(cx.listener(|this, _, _, cx| this.add_typed_seam(cx))),
                    )
            });
        let guide = if seams.excluding {
            "Drag on the preview, or type a rectangle, where this frame must not be used."
        } else {
            "Drag on the preview, or type a rectangle, where this frame must be used."
        };
        div()
            .id("seam-regions")
            .role(Role::Group)
            .aria_label("Seam regions")
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(heading)
            .children(seams.note.map(|note| small(note.to_owned())))
            .children(closed.map(|reason| small(reason.to_owned())))
            .child(chooser)
            .child(small(guide.to_owned()))
            .children(entry)
            .children(rows)
            .children(clear)
            .into_any_element()
    }
}
