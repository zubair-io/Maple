//! The Paste Settings sheet: the groups, the white balance choice, what the first photo
//! would change, and the photos a paste could not reach.
use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, FontWeight, SharedString, Window,
};
use raw_core::types::adjustment::schema::AdjustmentGroup;

use super::{title, Pasting, Preview};
use crate::{
    app::Browser,
    icons::icon,
    overlays::{self, Dialog},
    theme,
};

const RELATIVE_LABEL: &str = "Same correction from each camera\u{2019}s As Shot";
const LIST_HEIGHT: f32 = 220.0;

impl Browser {
    pub(crate) fn pasting_sheet(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let pasting = self.grid_menu.settings.pasting.as_ref()?;
        let theme = &self.theme;
        let muted = theme.ink_muted;
        let sync = pasting.sync;
        if pasting.interrupted {
            return Some(self.interrupted_paste_sheet(pasting, window, cx));
        }
        if let Some(failures) = pasting.failures.as_ref() {
            return Some(self.pasting_failures(failures, pasting.targets.len(), window, cx));
        }
        let busy = pasting.applying.is_some();
        let heading = |text: SharedString| div().text_size(px(12.0)).text_color(muted).child(text);
        let toggle = |change: fn(&mut Pasting)| {
            cx.listener(move |this, _, _, cx| {
                let free = this
                    .grid_menu
                    .settings
                    .pasting
                    .as_mut()
                    .filter(|pasting| pasting.applying.is_none());
                if let Some(pasting) = free {
                    change(pasting);
                    this.preview_pasting(cx);
                }
            })
        };
        let groups = AdjustmentGroup::ALL.iter().map(|&group| {
            let on = pasting.groups.contains(group.id());
            overlays::chip(group.label(), on, theme)
                .role(Role::CheckBox)
                .aria_selected(on)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let free = this
                        .grid_menu
                        .settings
                        .pasting
                        .as_mut()
                        .filter(|pasting| pasting.applying.is_none());
                    if let Some(pasting) = free {
                        if !pasting.groups.remove(group.id()) {
                            pasting.groups.insert(group.id());
                        }
                        this.preview_pasting(cx);
                    }
                }))
        });
        let white_balance = pasting
            .groups
            .contains(AdjustmentGroup::WhiteBalance.id())
            .then(|| {
                let caption = if pasting.relative {
                    "Each photo keeps its own camera starting point. The copied temperature and tint correction is added to that point."
                } else {
                    "Each photo receives the copied temperature and tint values."
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(heading("White balance".into()))
                    .child(
                        div().flex().child(
                            overlays::chip(RELATIVE_LABEL, pasting.relative, theme)
                                .role(Role::CheckBox)
                                .aria_selected(pasting.relative)
                                .on_click(toggle(|pasting| pasting.relative = !pasting.relative)),
                        ),
                    )
                    .child(div().text_size(px(12.0)).text_color(muted).child(caption))
            });
        let previewed = pasting
            .targets
            .get(pasting.previewing)
            .map(|photo| photo.name.clone())
            .unwrap_or_default();
        let another =
            |id: &'static str, glyph: &'static str, label: &'static str, forward: bool| {
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(label)
                    .cursor_pointer()
                    .p(px(2.0))
                    .child(icon(glyph, 16.0, muted))
                    .on_click(cx.listener(move |this, _, _, cx| this.preview_another(forward, cx)))
            };
        let stepper = (pasting.targets.len() > 1 && !busy).then(|| {
            [
                another(
                    "paste-preview-previous",
                    "chevron_left",
                    "Previous photo",
                    false,
                ),
                another("paste-preview-next", "chevron_right", "Next photo", true),
            ]
        });
        let line = |text: SharedString, ink| div().text_size(px(13.0)).text_color(ink).child(text);
        let changes: Vec<gpui::Div> =
            match &pasting.preview {
                Preview::Reading => vec![line("Reading photo settings\u{2026}".into(), muted)],
                Preview::Failed(error) => vec![line(error.clone().into(), theme.error_text)],
                Preview::Ready(_, listed) => listed
                    .iter()
                    .flat_map(|(group, fields)| {
                        let name =
                            line(group.label().into(), theme.ink).font_weight(FontWeight::SEMIBOLD);
                        let none = fields.is_empty().then(|| line("No change".into(), muted));
                        let rows =
                            fields.iter().map(|field| {
                                div()
                                    .flex()
                                    .gap(px(theme::space(1)))
                                    .text_size(px(12.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_color(muted)
                                            .child(field.label.clone()),
                                    )
                                    .child(div().flex_1().min_w_0().truncate().child(format!(
                                        "{} \u{2192} {}",
                                        field.before, field.after
                                    )))
                            });
                        std::iter::once(name)
                            .chain(none)
                            .chain(rows)
                            .collect::<Vec<_>>()
                    })
                    .collect(),
            };
        let photos = pasting.targets.len();
        let form = div()
            .flex()
            .flex_col()
            .gap(px(theme::space(2)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(heading(
                        format!("From {}", pasting.source.photo.name).into(),
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(theme::space(1)))
                            .children(groups),
                    ),
            )
            .children(white_balance)
            .child(div().h(px(0.5)).bg(theme.line))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        heading(format!("Before \u{2192} After: {previewed}").into())
                            .flex_1()
                            .min_w_0()
                            .truncate(),
                    )
                    .children(stepper.into_iter().flatten()),
            )
            .child(
                div()
                    .id("paste-settings-preview")
                    .role(Role::List)
                    .aria_label("What changes")
                    .max_h(px(LIST_HEIGHT))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .children(changes),
            )
            .children(busy.then(|| {
                div()
                    .id("paste-settings-progress")
                    .role(Role::Status)
                    .text_size(px(13.0))
                    .child(format!(
                        "Writing {} of {photos}\u{2026}",
                        (pasting.pasted + 1).min(photos)
                    ))
            }))
            .into_any_element();
        let ready = matches!(pasting.preview, Preview::Ready(..)) && !pasting.groups.is_empty();
        let asked = Dialog {
            title: title(sync, photos).into(),
            message: SharedString::default(),
            field: Some(form),
            action: if sync { "Sync" } else { "Paste" }.into(),
            destructive: false,
            enabled: ready && !busy,
        };
        let browser = cx.entity().downgrade();
        let cancel = {
            let browser = browser.clone();
            move |window: &mut Window, cx: &mut gpui::App| {
                let _ = browser.update(cx, |this, cx| {
                    this.stop_pasting(window, cx);
                });
            }
        };
        Some(
            overlays::dialog(asked, theme, window, cancel, move |window, cx| {
                let _ = browser.update(cx, |this, cx| this.apply_pasting(window, cx));
            })
            .into_any_element(),
        )
    }

    fn pasting_failures(
        &self,
        failures: &[(String, String)],
        photos: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let rows = failures.iter().map(|(photo, error)| {
            div()
                .flex()
                .items_start()
                .gap(px(theme::space(1)))
                .text_size(px(13.0))
                .child(icon("close", 14.0, theme.error_text))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(theme.ink_muted)
                        .child(photo.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(theme.error_text)
                        .child(error.clone()),
                )
        });
        let list = div()
            .id("paste-settings-failures")
            .role(Role::List)
            .aria_label("Photos that were not changed")
            .max_h(px(LIST_HEIGHT))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .children(rows)
            .into_any_element();
        let done: overlays::Chosen = Box::new(cx.listener(|this, _, window, cx| {
            this.stop_pasting(window, cx);
        }));
        overlays::sheet(
            "Some Photos Were Not Changed".into(),
            format!(
                "{} of {photos} photos received the settings.",
                photos - failures.len()
            )
            .into(),
            vec![list, overlays::sheet_button("Done", theme, done)],
            theme,
            window,
        )
        .into_any_element()
    }
}
