//! The Metadata sheet for the checked photos: their title, creator, caption and
//! copyright, the keywords they carry, which to take off, and what to add. Nothing is
//! written until Apply.
use std::collections::BTreeSet;

use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString,
    Subscription, Task, Window,
};

use crate::{
    app::{Browser, Mode},
    chrome::hairline,
    keywords::{read, tally, typed, write, Tally},
    library::Photo,
    overlays::{self, Dialog},
    text_field::{Submit, TextField},
    theme,
};

mod texts;

const TEXTS_HEIGHT: f32 = 264.0;

pub(crate) const LABEL: &str = "Metadata\u{2026}";

pub(crate) struct Keywords {
    photos: Vec<Photo>,
    /// None while the sidecars are being read.
    carried: Option<Vec<Tally>>,
    unread: usize,
    texts: texts::Fields,
    field: Entity<TextField>,
    added: Vec<String>,
    removed: BTreeSet<String>,
    applying: Option<Task<()>>,
    failures: Option<Vec<(String, String)>>,
    _reading: Task<()>,
    _typed: Subscription,
}

impl Keywords {
    pub(crate) fn busy(&self) -> bool {
        self.applying.is_some()
    }

    /// The typed text counts, so Apply does not drop a keyword still in the field.
    fn adding(&self, cx: &gpui::App) -> Vec<String> {
        let pending = typed(self.field.read(cx).text());
        self.added
            .iter()
            .cloned()
            .chain(
                pending
                    .into_iter()
                    .filter(|word| !self.added.contains(word)),
            )
            .collect()
    }
}

fn count_label(photos: usize) -> String {
    match photos {
        1 => "1 Photo".to_owned(),
        many => format!("{many} Photos"),
    }
}

impl Browser {
    pub(crate) fn begin_keywords(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let menu = &self.grid_menu;
        let photos: Vec<Photo> = self
            .shown
            .iter()
            .copied()
            .filter(|&index| self.selection.contains(index))
            .filter_map(|index| self.photos.get(index))
            .cloned()
            .collect();
        if menu.changing_files() || menu.asking() || photos.is_empty() || self.mode != Mode::Browse
        {
            return;
        }
        let field = cx.new(|cx| {
            TextField::new(
                "Add keywords, separated by commas",
                String::new(),
                &self.theme,
                cx,
            )
        });
        field.update(cx, |field, cx| field.focus(window, cx));
        let typed = cx.observe(&field, |_, _, cx| cx.notify());
        let reading = cx.background_executor().spawn({
            let photos = photos.clone();
            async move { photos.iter().map(read).collect::<Vec<_>>() }
        });
        let reading = cx.spawn(async move |this, cx| {
            let lists = reading.await;
            let _ = this.update(cx, |this, cx| {
                let unread = lists.iter().filter(|list| list.is_err()).count();
                let (words, texts): (Vec<_>, Vec<_>) = lists
                    .into_iter()
                    .flatten()
                    .map(|carried| (carried.words, carried.texts))
                    .unzip();
                let fields = this.text_fields(&texts, cx);
                if let Some(keywords) = this.grid_menu.keywords.as_mut() {
                    keywords.unread = unread;
                    keywords.texts = fields;
                    keywords.carried = Some(tally(&words));
                    cx.notify();
                }
            });
        });
        self.grid_menu.keywords = Some(Keywords {
            photos,
            carried: None,
            unread: 0,
            texts: texts::Fields::default(),
            field,
            added: Vec::new(),
            removed: BTreeSet::new(),
            applying: None,
            failures: None,
            _reading: reading,
            _typed: typed,
        });
        cx.notify();
    }

    /// Escape closes the sheet, except while the sidecars are being written.
    pub(crate) fn stop_keywords(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(keywords) = self.grid_menu.keywords.as_ref() else {
            return false;
        };
        if !keywords.busy() {
            self.grid_menu.keywords = None;
            window.focus(&self.focus, cx);
            cx.notify();
        }
        true
    }

    /// Enter in the field: keeps what was typed as chips; with nothing typed, applies.
    fn submit_keywords(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(keywords) = self.grid_menu.keywords.as_mut() else {
            return;
        };
        let pending = typed(keywords.field.read(cx).text());
        if pending.is_empty() {
            self.apply_keywords(window, cx);
            return;
        }
        keywords.added = keywords.adding(cx);
        let theme = &self.theme;
        let field = cx.new(|cx| {
            TextField::new(
                "Add keywords, separated by commas",
                String::new(),
                theme,
                cx,
            )
        });
        field.update(cx, |field, cx| field.focus(window, cx));
        let typed = cx.observe(&field, |_, _, cx| cx.notify());
        if let Some(keywords) = self.grid_menu.keywords.as_mut() {
            keywords.field = field;
            keywords._typed = typed;
        }
        cx.notify();
    }

    fn apply_keywords(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(keywords) = self.grid_menu.keywords.as_ref() else {
            return;
        };
        let added = keywords.adding(cx);
        let removed = keywords.removed.clone();
        let texts = keywords.texts.changes(cx);
        let idle = keywords.carried.is_some()
            && !keywords.busy()
            && keywords.failures.is_none()
            && keywords.texts.refusal(cx).is_none();
        if !idle || (added.is_empty() && removed.is_empty() && texts.is_empty()) {
            return;
        }
        let photos = keywords.photos.clone();
        let writing = cx.background_executor().spawn(async move {
            photos
                .iter()
                .map(|photo| {
                    write(photo, &added, &removed, &texts).map_err(|it| (photo.name.clone(), it))
                })
                .collect::<Vec<_>>()
        });
        let applying = cx.spawn_in(window, async move |this, cx| {
            let (written, failures): (Vec<_>, Vec<_>) =
                writing.await.into_iter().partition(Result::is_ok);
            let updated = written.len();
            let written = written.into_iter().filter_map(Result::ok).flatten();
            let failures: Vec<_> = failures.into_iter().filter_map(Result::err).collect();
            let _ = this.update_in(cx, |this, window, cx| {
                this.written_sidecars.extend(written);
                this.refilter();
                this.announce(crate::announce::finished(
                    "Updated the metadata of",
                    updated,
                    failures.len(),
                ));
                if failures.is_empty() {
                    this.grid_menu.keywords = None;
                    window.focus(&this.focus, cx);
                } else if let Some(keywords) = this.grid_menu.keywords.as_mut() {
                    keywords.applying = None;
                    keywords.failures = Some(failures);
                }
                cx.notify();
            });
        });
        if let Some(keywords) = self.grid_menu.keywords.as_mut() {
            keywords.applying = Some(applying);
        }
        cx.notify();
    }

    fn word_chip(
        &self,
        id: (&'static str, usize),
        text: String,
        struck: bool,
    ) -> gpui::Stateful<gpui::Div> {
        let theme = &self.theme;
        hairline(
            div()
                .id(id)
                .role(Role::Button)
                .px(px(theme::space(1)))
                .py(px(4.0))
                .rounded(px(theme::radius("control")))
                .border_color(theme.line)
                .text_size(px(12.0))
                .cursor_pointer()
                .when(struck, |chip| chip.opacity(0.45).line_through())
                .when(!struck, |chip| {
                    chip.bg(theme.float).font_weight(FontWeight::SEMIBOLD)
                })
                .child(text),
        )
    }

    pub(crate) fn keywords_sheet(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let keywords = self.grid_menu.keywords.as_ref()?;
        let theme = &self.theme;
        let muted = theme.ink_muted;
        if let Some(failures) = keywords.failures.as_ref() {
            let rows = failures.iter().map(|(name, failed)| {
                div()
                    .text_size(px(13.0))
                    .text_color(theme.error_text)
                    .child(format!("{name}: {failed}"))
                    .into_any_element()
            });
            let done: overlays::Chosen = Box::new(cx.listener(|this, _, window, cx| {
                this.stop_keywords(window, cx);
            }));
            let rows = rows
                .chain([overlays::sheet_button("Done", theme, done)])
                .collect();
            return Some(
                overlays::sheet(
                    "Metadata Not Saved".into(),
                    "The other photos were updated.".into(),
                    rows,
                    theme,
                    window,
                )
                .into_any_element(),
            );
        }
        let total = keywords.photos.len();
        let heading = |text: SharedString| div().text_size(px(12.0)).text_color(muted).child(text);
        let wrap = || div().flex().flex_wrap().gap(px(theme::space(1)));
        let carried = match keywords.carried.as_ref() {
            None => div()
                .text_size(px(13.0))
                .text_color(muted)
                .child("Reading keywords\u{2026}"),
            Some(carried) if carried.is_empty() => div()
                .text_size(px(13.0))
                .text_color(muted)
                .child("No keywords yet."),
            Some(carried) => wrap().children(carried.iter().enumerate().map(|(index, tally)| {
                let struck = keywords.removed.contains(&tally.word);
                let text = if tally.photos == total {
                    tally.word.clone()
                } else {
                    format!("{} \u{b7} {} of {total}", tally.word, tally.photos)
                };
                let word = tally.word.clone();
                self.word_chip(("keyword-carried", index), text, struck)
                    .aria_label(SharedString::from(if struck {
                        format!("Keep {word}")
                    } else {
                        format!("Remove {word}")
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(keywords) = this.grid_menu.keywords.as_mut() {
                            if !keywords.removed.remove(&word) {
                                keywords.removed.insert(word.clone());
                            }
                        }
                        cx.notify();
                    }))
            })),
        };
        let added = wrap().children(keywords.added.iter().enumerate().map(|(index, word)| {
            let word = word.clone();
            self.word_chip(("keyword-added", index), format!("+ {word}"), false)
                .aria_label(SharedString::from(format!("Do not add {word}")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(keywords) = this.grid_menu.keywords.as_mut() {
                        keywords.added.retain(|added| added != &word);
                    }
                    cx.notify();
                }))
        }));
        let unread = (keywords.unread > 0).then(|| {
            div()
                .text_size(px(12.0))
                .text_color(theme.error_text)
                .child(format!(
                    "{} could not be read and are left out of the list.",
                    count_label(keywords.unread)
                ))
        });
        let refusal = keywords.texts.refusal(cx);
        let form = div()
            .flex()
            .flex_col()
            .gap(px(theme::space(2)))
            .on_action(cx.listener(|this, _: &Submit, window, cx| this.submit_keywords(window, cx)))
            .child(
                div()
                    .id("metadata-texts")
                    .flex()
                    .flex_col()
                    .gap(px(theme::space(2)))
                    .max_h(px(TEXTS_HEIGHT))
                    .overflow_y_scroll()
                    .children(self.text_rows(&keywords.texts, cx)),
            )
            .children(refusal.map(|refusal| {
                div()
                    .text_size(px(12.0))
                    .text_color(theme.error_text)
                    .child(refusal)
            }))
            .child(heading(
                "Keywords on these photos (click one to remove it)".into(),
            ))
            .child(carried)
            .children(unread)
            .child(heading("Add keywords".into()))
            .child(keywords.field.clone())
            .when(!keywords.added.is_empty(), |form| form.child(added))
            .into_any_element();
        let changes = !keywords.adding(cx).is_empty()
            || !keywords.removed.is_empty()
            || !keywords.texts.changes(cx).is_empty();
        let asked = Dialog {
            title: format!("Metadata for {}", count_label(total)).into(),
            message: SharedString::default(),
            field: Some(form),
            action: "Apply".into(),
            destructive: false,
            enabled: changes && refusal.is_none() && keywords.carried.is_some() && !keywords.busy(),
        };
        let browser = cx.entity().downgrade();
        let cancel = {
            let browser = browser.clone();
            move |window: &mut Window, cx: &mut gpui::App| {
                let _ = browser.update(cx, |this, cx| {
                    this.stop_keywords(window, cx);
                });
            }
        };
        Some(
            overlays::dialog(asked, theme, window, cancel, move |window, cx| {
                let _ = browser.update(cx, |this, cx| this.apply_keywords(window, cx));
            })
            .into_any_element(),
        )
    }
}
