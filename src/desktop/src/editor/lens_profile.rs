//! The Lens group's lens picker, as the Mac's `LensCorrectionsSection`: Automatic is the
//! bundled match for the photo's own lens, and every bundled lens the body can carry is
//! offered beside it. A RAW that carries its own corrections has no picker.
use std::cell::RefCell;

use gpui::{
    anchored, deferred, div, prelude::*, px, AnchoredPositionMode, AnyElement, Context,
    MouseButton, MouseDownEvent, Role, SharedString,
};
use maple_sidecar::controls::Control;
use raw_core::{
    lens_profile::{self, Source},
    types::adjustment::AdjustmentModel,
    RawImage,
};

use super::{panel::slider_inset, Editor};
use crate::{app::Browser, icons::icon, theme, theme::space};

const LABEL_SIZE: f32 = 12.0;
const NOTE_SIZE: f32 = 11.0;
const MENU_WIDTH: f32 = 320.0;
const MENU_HEIGHT: f32 = 420.0;
const BUNDLED: &str = "lensfun1:";

#[derive(Clone, Default)]
struct Resolved {
    distortion: bool,
    chromatic_aberration: bool,
    vignetting: bool,
    lens: Option<SharedString>,
    note: SharedString,
}

struct Offer {
    current: String,
    resolved: Resolved,
    choices: Vec<(String, SharedString)>,
}

#[derive(Default)]
pub(super) struct Lenses {
    embedded: bool,
    /// A RAW without corrections of its own: one a profile can be imported for.
    open: bool,
    automatic: Option<SharedString>,
    bundled: Vec<(String, SharedString)>,
    resolved: RefCell<Option<(String, Resolved)>>,
}

/// Lensfun repeats the maker at the head of most of its own lenses' names.
fn named(maker: &str, model: &str) -> SharedString {
    if model.starts_with(maker) {
        model.to_owned().into()
    } else {
        format!("{maker} {model}").into()
    }
}

fn lens_name(source: &Source) -> Option<SharedString> {
    match source {
        Source::Lensfun { maker, model, .. } => Some(named(maker, model)),
        Source::Lcp => None,
    }
}

fn bundled(raw: &RawImage) -> Vec<(String, SharedString)> {
    let word = |lens: &serde_json::Value, key: &str| lens[key].as_str().map(str::to_owned);
    let lenses = lens_profile::compatible_lenses(raw);
    let mut named: Vec<(String, SharedString)> = lenses
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|lens| {
            let name = named(&word(lens, "maker")?, &word(lens, "model")?);
            Some((format!("{BUNDLED}{}", word(lens, "slug")?), name))
        })
        .collect();
    named.sort_by(|a, b| a.1.cmp(&b.1));
    named
}

impl Lenses {
    pub(super) fn of(raw: Option<&RawImage>) -> Self {
        let Some(raw) = raw.filter(|raw| raw.opcode_list3.is_none()) else {
            return Self {
                embedded: raw.is_some(),
                ..Self::default()
            };
        };
        Self {
            embedded: false,
            open: true,
            automatic: lens_profile::resolve_auto(raw)
                .ok()
                .flatten()
                .and_then(|found| lens_name(&found.source)),
            bundled: bundled(raw),
            resolved: RefCell::default(),
        }
    }

    pub(super) fn offered(&self, model: &AdjustmentModel) -> bool {
        !self.embedded && (self.open || !model.lens_profile.is_empty())
    }

    fn resolved(&self, raw: &RawImage, model: &AdjustmentModel) -> Resolved {
        let mut memo = self.resolved.borrow_mut();
        if let Some((_, resolved)) = memo
            .as_ref()
            .filter(|(reference, _)| *reference == model.lens_profile)
        {
            return resolved.clone();
        }
        let resolved = match lens_profile::resolve_for_model(raw, model) {
            Ok(Some(found)) => Resolved {
                distortion: found.calibration.distortion.is_some(),
                chromatic_aberration: found.calibration.ca.is_some(),
                vignetting: found.calibration.vignette.is_some(),
                lens: lens_name(&found.source),
                note: match &found.source {
                    Source::Lensfun { db_version, .. } => {
                        format!("Lensfun database {db_version} · CC BY-SA 3.0").into()
                    }
                    Source::Lcp => "Imported profile".into(),
                },
            },
            Ok(None) => Resolved {
                note: "No lens correction data".into(),
                ..Resolved::default()
            },
            Err(reason) => Resolved {
                note: reason.into(),
                ..Resolved::default()
            },
        };
        *memo = Some((model.lens_profile.clone(), resolved.clone()));
        resolved
    }

    /// Whether the chosen lens has a calibration for `control`'s family.
    pub(super) fn corrects(
        &self,
        raw: &RawImage,
        model: &AdjustmentModel,
        control: Control,
    ) -> bool {
        let resolved = self.resolved(raw, model);
        match control {
            Control::LensDistortion => resolved.distortion,
            Control::LensChromaticAberration => resolved.chromatic_aberration,
            _ => resolved.vignetting,
        }
    }

    fn automatic(&self) -> SharedString {
        let lens = self.automatic.as_ref().map_or("no match", |lens| lens);
        format!("Automatic ({lens})").into()
    }

    fn choices(&self, current: &str, resolved: &Resolved) -> Vec<(String, SharedString)> {
        let listed = current.is_empty() || self.bundled.iter().any(|(it, _)| it == current);
        let unlisted = (!listed).then(|| {
            let name = match current.strip_prefix(BUNDLED) {
                Some(slug) => resolved
                    .lens
                    .clone()
                    .unwrap_or_else(|| slug.to_owned().into()),
                None => "Imported profile".into(),
            };
            (current.to_owned(), name)
        });
        [(String::new(), self.automatic())]
            .into_iter()
            .chain(self.bundled.iter().cloned())
            .chain(unlisted)
            .collect()
    }
}

impl Editor {
    /// One undo step, like any other choice in the panel.
    pub fn set_lens_profile(&mut self, lens_profile: String) {
        let model = self.session().map(|session| AdjustmentModel {
            lens_profile,
            ..session.document.model.clone()
        });
        if let Some(model) = model {
            self.replace_model(model);
        }
    }

    fn lens_offer(&self) -> Option<Offer> {
        let session = self.session()?;
        let raw = session.source.raw.as_ref()?;
        let model = &session.document.model;
        if !session.lenses.offered(model) {
            return None;
        }
        let resolved = session.lenses.resolved(raw, model);
        let choices = session.lenses.choices(&model.lens_profile, &resolved);
        Some(Offer {
            current: model.lens_profile.clone(),
            resolved,
            choices,
        })
    }
}

impl Browser {
    pub(super) fn lens_profile_row(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Offer {
            current,
            resolved,
            choices,
        } = self.editor.as_ref()?.lens_offer()?;
        let theme = &self.theme;
        let name = choices
            .into_iter()
            .find_map(|(reference, name)| (reference == current).then_some(name))?;
        let picker = div()
            .id("editor-lens-profile")
            .role(Role::Button)
            .aria_label("Lens profile")
            .px(px(space(1)))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(space(0) + 4.0))
            .rounded(px(theme::radius("control")))
            .text_size(px(LABEL_SIZE))
            .cursor_pointer()
            .hover(|style| style.bg(theme.line))
            .child(div().min_w_0().truncate().child(name))
            .child(icon("expand_more", 14.0, theme.ink_muted))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    if let Some(editor) = this.editor.as_mut() {
                        editor.picker.lens_import = None;
                        editor.picker.lens_menu = Some(event.position);
                        cx.notify();
                    }
                }),
            );
        let quiet = |text: SharedString, size: f32| {
            div()
                .text_size(px(size))
                .text_color(theme.ink_muted)
                .child(text)
        };
        Some(
            div()
                .px(px(slider_inset()))
                .pb(px(space(1)))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(quiet("Lens".into(), LABEL_SIZE))
                        .child(
                            div()
                                .id("editor-lens-import")
                                .role(Role::Button)
                                .aria_label("Import a lens profile")
                                .px(px(space(1)))
                                .rounded(px(theme::radius("control")))
                                .text_size(px(NOTE_SIZE))
                                .text_color(theme.ink_muted)
                                .hover(|style| style.bg(theme.line))
                                .cursor_pointer()
                                .child("Import Profile\u{2026}")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.import_lens_profile(window, cx)
                                })),
                        ),
                )
                .child(picker)
                .child(quiet(resolved.note, NOTE_SIZE))
                .children(self.lens_import_note())
                .into_any_element(),
        )
    }

    pub(super) fn lens_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.editor.as_ref()?;
        let position = editor.picker.lens_menu?;
        let Offer {
            current, choices, ..
        } = editor.lens_offer()?;
        let theme = &self.theme;
        let line = theme.line;
        let items = choices
            .into_iter()
            .enumerate()
            .map(|(index, (reference, name))| {
                let ink = if reference == current {
                    theme.active
                } else {
                    theme.ink
                };
                div()
                    .id(("editor-lens-choice", index))
                    .role(Role::MenuItem)
                    .aria_label(name.clone())
                    .px(px(space(2)))
                    .py(px(space(1)))
                    .rounded(px(theme::radius("control")))
                    .text_color(ink)
                    .hover(move |style| style.bg(line))
                    .cursor_pointer()
                    .child(name)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = this.editor.as_mut() {
                            editor.picker.lens_menu = None;
                            editor.set_lens_profile(reference.clone());
                        }
                        cx.notify();
                    }))
            });
        let list = div()
            .id("editor-lens-menu")
            .role(Role::Menu)
            .aria_label("Lens profile")
            .w(px(MENU_WIDTH))
            .max_h(px(MENU_HEIGHT))
            .overflow_y_scroll()
            .p(px(space(1)))
            .bg(theme.raised)
            .border_1()
            .border_color(theme.line)
            .rounded(px(theme::radius("control")))
            .text_size(px(LABEL_SIZE))
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if let Some(editor) = this.editor.as_mut() {
                    editor.picker.lens_menu = None;
                }
                cx.notify();
            }))
            .children(items);
        Some(
            deferred(
                anchored()
                    .position_mode(AnchoredPositionMode::Window)
                    .position(position)
                    .snap_to_window()
                    .child(list),
            )
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lenses() -> Lenses {
        Lenses {
            open: true,
            automatic: Some("Canon EF 50mm f/1.8 STM".into()),
            bundled: vec![
                ("lensfun1:canon/a@canon-ef".into(), "Canon A".into()),
                ("lensfun1:canon/b@canon-ef".into(), "Canon B".into()),
            ],
            ..Lenses::default()
        }
    }

    #[test]
    fn automatic_leads_and_names_its_match() {
        let choices = lenses().choices("", &Resolved::default());
        let names: Vec<&str> = choices.iter().map(|(_, name)| name.as_ref()).collect();
        assert_eq!(
            names,
            ["Automatic (Canon EF 50mm f/1.8 STM)", "Canon A", "Canon B"]
        );
        assert_eq!(Lenses::default().automatic(), "Automatic (no match)");
        assert_eq!(named("Canon", "Canon EF 135mm f/2L"), "Canon EF 135mm f/2L");
        assert_eq!(
            named("Sigma", "35mm f/1.4 DG HSM"),
            "Sigma 35mm f/1.4 DG HSM"
        );
    }

    #[test]
    fn a_reference_the_body_does_not_list_is_still_shown() {
        let unlisted = |reference: &str| {
            let choices = lenses().choices(reference, &Resolved::default());
            assert_eq!(choices.len(), 4);
            choices.last().unwrap().1.to_string()
        };
        assert_eq!(unlisted("lensfun1:sigma/c@canon-ef"), "sigma/c@canon-ef");
        assert_eq!(
            unlisted(&format!("lcp1:{}", "a".repeat(64))),
            "Imported profile"
        );
        assert_eq!(
            lenses()
                .choices("lensfun1:canon/b@canon-ef", &Resolved::default())
                .len(),
            3
        );
    }

    #[test]
    fn a_raster_has_no_picker_unless_its_sidecar_names_a_lens() {
        let model = AdjustmentModel::default();
        assert!(!Lenses::of(None).offered(&model));
        assert!(lenses().offered(&model));
        let chosen = AdjustmentModel {
            lens_profile: "lensfun1:canon/a@canon-ef".into(),
            ..model
        };
        assert!(Lenses::default().offered(&chosen));
    }

    #[test]
    fn choosing_a_lens_is_one_undo_step() {
        let folder = tempfile::tempdir().unwrap();
        let mut editor = super::super::curve::tests::editor(&folder);
        editor.set_lens_profile("lensfun1:canon/a@canon-ef".into());
        editor.set_lens_profile("lensfun1:canon/a@canon-ef".into());
        assert!(editor.undo());
        assert!(!editor.can_undo());
        assert!(editor
            .session()
            .unwrap()
            .document
            .model
            .lens_profile
            .is_empty());
    }
}
