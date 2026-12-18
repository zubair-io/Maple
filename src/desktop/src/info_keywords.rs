//! Keywords in the Info panel, as the Mac's chip row: a chip takes its keyword off the
//! photo, and Enter in the field adds what was typed. Each change is written at once.
use std::collections::BTreeSet;

use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString,
    Subscription, Task, Window,
};

use crate::{
    app::Browser,
    chrome::{eyebrow, hairline},
    keywords::{changed, typed, write},
    text_field::{Submit, TextField},
    theme,
};

const PLACEHOLDER: &str = "Add keywords";

pub(crate) struct Tags {
    index: usize,
    words: Vec<String>,
    field: Entity<TextField>,
    error: Option<SharedString>,
    writing: Option<Task<()>>,
    _typed: Subscription,
}

impl Browser {
    fn tag_field(&self, cx: &mut Context<Self>) -> (Entity<TextField>, Subscription) {
        let field = cx.new(|cx| TextField::new(PLACEHOLDER, String::new(), &self.theme, cx));
        let typed = cx.observe(&field, |_, _, cx| cx.notify());
        (field, typed)
    }

    /// What the photo's sidecar carries, shown once Preview has read it.
    pub(crate) fn show_tags(
        &mut self,
        index: usize,
        read: Result<Vec<String>, String>,
        cx: &mut Context<Self>,
    ) {
        let (field, typed) = self.tag_field(cx);
        let (words, error) = match read {
            Ok(words) => (words, None),
            Err(error) => (Vec::new(), Some(error.into())),
        };
        self.viewer.tags = Some(Tags {
            index,
            words,
            field,
            error,
            writing: None,
            _typed: typed,
        });
    }

    pub(crate) fn tagging(&self, window: &Window, cx: &gpui::App) -> bool {
        self.viewer
            .tags
            .as_ref()
            .is_some_and(|tags| tags.field.read(cx).focus_handle().is_focused(window))
    }

    /// Escape in the field: drops what was typed and gives the keys back to the photo.
    pub(crate) fn stop_tagging(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.tagging(window, cx) {
            return false;
        }
        let (field, typed) = self.tag_field(cx);
        if let Some(tags) = self.viewer.tags.as_mut() {
            tags.field = field;
            tags._typed = typed;
        }
        window.focus(&self.focus, cx);
        cx.notify();
        true
    }

    fn retag(
        &mut self,
        added: Vec<String>,
        removed: BTreeSet<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tags) = self.viewer.tags.as_ref() else {
            return;
        };
        let index = tags.index;
        let wanted = changed(&tags.words, &added, &removed);
        let Some(photo) = self.photos.get(index).cloned() else {
            return;
        };
        if tags.writing.is_some() || wanted == tags.words || self.grid_menu.changing_files() {
            return;
        }
        let writing = cx
            .background_executor()
            .spawn(async move { write(&photo, &added, &removed, &[]) });
        let task = cx.spawn_in(window, async move |this, cx| {
            let written = writing.await;
            let _ = this.update(cx, |this, cx| {
                let Some(tags) = this.viewer.tags.as_mut().filter(|tags| tags.index == index)
                else {
                    return;
                };
                tags.writing = None;
                match written {
                    Ok(sidecar) => {
                        tags.words = wanted;
                        tags.error = None;
                        this.written_sidecars.extend(sidecar);
                    }
                    Err(error) => tags.error = Some(error.into()),
                }
                cx.notify();
            });
        });
        if let Some(tags) = self.viewer.tags.as_mut() {
            tags.writing = Some(task);
        }
    }

    fn submit_tags(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tags) = self.viewer.tags.as_ref() else {
            return;
        };
        let added = typed(tags.field.read(cx).text());
        if added.is_empty() || tags.writing.is_some() {
            return;
        }
        let (field, typed) = self.tag_field(cx);
        field.update(cx, |field, cx| field.focus(window, cx));
        if let Some(tags) = self.viewer.tags.as_mut() {
            tags.field = field;
            tags._typed = typed;
        }
        self.retag(added, BTreeSet::new(), window, cx);
        cx.notify();
    }

    /// The KEYWORDS section, for the photo whose sidecar was read.
    pub(crate) fn tag_section(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = &self.theme;
        let tags = self
            .viewer
            .tags
            .as_ref()
            .filter(|tags| Some(tags.index) == self.selection.cursor())?;
        let chips = tags.words.iter().enumerate().map(|(position, word)| {
            let word = word.clone();
            hairline(
                div()
                    .id(("info-keyword", position))
                    .role(Role::Button)
                    .aria_label(SharedString::from(format!("Remove keyword {word}")))
                    .px(px(theme::space(1)))
                    .py(px(4.0))
                    .rounded(px(theme::radius("control")))
                    .border_color(theme.line)
                    .bg(theme.float)
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .child(format!("{word} \u{00d7}")),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.retag(Vec::new(), BTreeSet::from([word.clone()]), window, cx);
                cx.notify();
            }))
        });
        let error = tags.error.clone().map(|error| {
            div()
                .text_size(px(12.0))
                .text_color(theme.error_text)
                .child(error)
        });
        Some(
            div()
                .id("info-keywords")
                .flex()
                .flex_col()
                .gap(px(6.0))
                .on_action(cx.listener(|this, _: &Submit, window, cx| this.submit_tags(window, cx)))
                .child(
                    div()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.ink_muted)
                        .child(eyebrow("Keywords")),
                )
                .when(!tags.words.is_empty(), |section| {
                    section.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(theme::space(1)))
                            .children(chips),
                    )
                })
                .child(tags.field.clone())
                .children(error)
                .into_any_element(),
        )
    }
}
