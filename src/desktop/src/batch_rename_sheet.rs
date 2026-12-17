//! The Batch Rename sheet, as the Mac's `BatchRenameSheet`: a template with token
//! buttons, where the count starts and how it is padded, what to do with a taken name,
//! and a live list of old and new names that turns into the results once applied.
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString,
    Subscription, Task, Window,
};
use raw_core::filename::SequenceOptions;

use crate::{
    app::{Browser, Mode},
    batch_rename::{
        apply, can_apply, changes_an_extension, plan, uses_dates, Choice, Dates, Outcome, Planned,
        DEFAULT_TEMPLATE, EXTENSION_ERROR, TOKENS,
    },
    chrome::hairline,
    icons::icon,
    info,
    overlays::{self, Dialog},
    text_field::{Submit, TextField},
    theme,
};

pub(crate) const LABEL: &str = "Batch Rename\u{2026}";
const LIST_HEIGHT: f32 = 220.0;

pub(crate) struct BatchRename {
    photos: Vec<PathBuf>,
    template: Entity<TextField>,
    start: Entity<TextField>,
    pad: Entity<TextField>,
    choice: Choice,
    /// Read once, off the main thread, the first time the template asks for a date.
    dates: Option<Dates>,
    reading: Option<Task<()>>,
    applying: Option<Task<()>>,
    results: Option<Vec<(String, Outcome)>>,
    _typed: [Subscription; 3],
}

impl BatchRename {
    pub(crate) fn busy(&self) -> bool {
        self.applying.is_some()
    }

    fn planned(&self, cx: &gpui::App) -> Vec<Planned> {
        let number = |field: &Entity<TextField>| field.read(cx).text().trim().parse().ok();
        let sequence = SequenceOptions {
            start: number(&self.start).unwrap_or(0),
            pad_width: number(&self.pad)
                .and_then(|width: u64| usize::try_from(width).ok())
                .unwrap_or(0),
        };
        let none = Dates::new();
        plan(
            &self.photos,
            self.template.read(cx).text(),
            sequence,
            self.dates.as_ref().unwrap_or(&none),
        )
    }
}

fn count_label(photos: usize) -> String {
    match photos {
        1 => "1 Photo".to_owned(),
        many => format!("{many} Photos"),
    }
}

impl Browser {
    /// The chosen photos, in grid order.
    pub(crate) fn begin_batch_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let menu = &self.grid_menu;
        let busy = menu.changing_files() || menu.folders.asking() || menu.naming.asking();
        let photos: Vec<PathBuf> = self
            .shown
            .iter()
            .copied()
            .filter(|&index| self.selection.contains(index))
            .filter_map(|index| self.photos.get(index))
            .map(|photo| photo.path.clone())
            .collect();
        if busy || photos.is_empty() || self.mode != Mode::Browse {
            return;
        }
        let theme = &self.theme;
        let field = |label, text: &str, cx: &mut Context<Self>| {
            cx.new(|cx| TextField::new(label, text.to_owned(), theme, cx))
        };
        let template = field("{original}", DEFAULT_TEMPLATE, cx);
        let start = field("1", "1", cx);
        let pad = field("0", "0", cx);
        template.update(cx, |template, cx| template.focus(window, cx));
        let typed = |field: &Entity<TextField>, cx: &mut Context<Self>| {
            cx.observe(field, |this, _, cx| {
                this.read_capture_dates(cx);
                cx.notify();
            })
        };
        self.grid_menu.batch = Some(BatchRename {
            photos,
            _typed: [typed(&template, cx), typed(&start, cx), typed(&pad, cx)],
            template,
            start,
            pad,
            choice: Choice::KeepBoth,
            dates: None,
            reading: None,
            applying: None,
            results: None,
        });
        cx.notify();
    }

    fn read_capture_dates(&mut self, cx: &mut Context<Self>) {
        let Some(batch) = self.grid_menu.batch.as_mut() else {
            return;
        };
        let wanted = uses_dates(batch.template.read(cx).text());
        if !wanted || batch.dates.is_some() || batch.reading.is_some() {
            return;
        }
        let photos = batch.photos.clone();
        batch.reading = Some(cx.spawn(async move |this, cx| {
            let dates = cx
                .background_executor()
                .spawn(async move {
                    photos
                        .into_iter()
                        .filter_map(|photo| {
                            let taken = info::captured_at(&photo)?;
                            Some((photo, taken))
                        })
                        .collect::<Dates>()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(batch) = this.grid_menu.batch.as_mut() {
                    batch.dates = Some(dates);
                    batch.reading = None;
                }
                cx.notify();
            });
        }));
    }

    /// Escape closes the sheet, except while the renames are running. True when it was up.
    pub(crate) fn stop_batch_rename(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(batch) = self.grid_menu.batch.as_ref() else {
            return false;
        };
        if !batch.busy() {
            self.grid_menu.batch = None;
            window.focus(&self.focus, cx);
            cx.notify();
        }
        true
    }

    fn apply_batch_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(batch) = self.grid_menu.batch.as_ref() else {
            return;
        };
        let planned = batch.planned(cx);
        if batch.busy() || batch.results.is_some() || !can_apply(&planned) {
            return;
        }
        let (photos, choice) = (batch.photos.clone(), batch.choice);
        let held: HashSet<PathBuf> = self
            .photos
            .iter()
            .filter(|listed| {
                listed
                    .sidecar_target()
                    .is_some_and(|sidecar| self.pending_writes.contains_key(&sidecar))
            })
            .map(|listed| listed.path.clone())
            .collect();
        let folder = photos
            .first()
            .and_then(|photo| photo.parent())
            .map(Path::to_path_buf);
        let applying = cx.spawn_in(window, async move |this, cx| {
            let results = cx
                .background_executor()
                .spawn(async move { apply(&photos, &planned, choice, &held) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let moved = results
                    .iter()
                    .any(|(old, outcome)| matches!(outcome, Outcome::Renamed(new) if new != old));
                if let Some(batch) = this.grid_menu.batch.as_mut() {
                    batch.applying = None;
                    batch.results = Some(results);
                }
                if let Some(folder) =
                    folder.filter(|folder| moved && this.folder.as_ref() == Some(folder))
                {
                    this.open(&folder, window, cx);
                }
                cx.notify();
            });
        });
        if let Some(batch) = self.grid_menu.batch.as_mut() {
            batch.applying = Some(applying);
        }
        cx.notify();
    }

    pub(crate) fn batch_rename_sheet(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let batch = self.grid_menu.batch.as_ref()?;
        let theme = &self.theme;
        let muted = theme.ink_muted;
        let row =
            |lead: Option<AnyElement>, old: String, shown: gpui::Div, trail: Option<AnyElement>| {
                div()
                    .flex()
                    .items_start()
                    .gap(px(theme::space(1)))
                    .text_size(px(13.0))
                    .children(lead)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(muted)
                            .child(old),
                    )
                    .child(icon("chevron_right", 14.0, muted))
                    .child(shown.flex_1().min_w_0())
                    .children(trail)
            };
        let list = |rows: Vec<gpui::Div>| {
            div()
                .id("batch-rename-preview-list")
                .role(Role::List)
                .aria_label("New names")
                .max_h(px(LIST_HEIGHT))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .children(rows)
                .into_any_element()
        };
        if let Some(results) = batch.results.as_ref() {
            let rows = results
                .iter()
                .map(|(old, outcome)| {
                    let (mark, ink) = match outcome {
                        Outcome::Renamed(_) => ("check_circle_filled", theme.done),
                        Outcome::Skipped(_) => ("redo", theme.star),
                        Outcome::Failed(_) => ("close", theme.error_text),
                    };
                    let text = match outcome {
                        Outcome::Renamed(_) => theme.ink,
                        _ => ink,
                    };
                    let mark = icon(mark, 14.0, ink).into_any_element();
                    let line = div().text_color(text).child(outcome.line());
                    row(Some(mark), old.clone(), line, None)
                })
                .collect();
            let done: overlays::Chosen = Box::new(cx.listener(|this, _, window, cx| {
                this.stop_batch_rename(window, cx);
            }));
            return Some(
                overlays::sheet(
                    "Rename Results".into(),
                    SharedString::default(),
                    vec![list(rows), overlays::sheet_button("Done", theme, done)],
                    theme,
                    window,
                )
                .into_any_element(),
            );
        }
        let planned = batch.planned(cx);
        let ready = can_apply(&planned) && !batch.busy();
        let heading = |text: &'static str| div().text_size(px(12.0)).text_color(muted).child(text);
        let chip = |label: &'static str, on: bool| {
            hairline(
                div()
                    .id(label)
                    .role(Role::Button)
                    .aria_label(label)
                    .px(px(theme::space(1)))
                    .py(px(4.0))
                    .rounded(px(theme::radius("control")))
                    .border_color(theme.line)
                    .text_size(px(12.0))
                    .cursor_pointer()
                    .when(on, |chip| {
                        chip.bg(theme.float).font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(label),
            )
        };
        let tokens = TOKENS.map(|token| {
            chip(token, false)
                .aria_label(SharedString::from(format!("Insert {token} token")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(batch) = this.grid_menu.batch.as_ref() {
                        batch
                            .template
                            .update(cx, |template, cx| template.append(token, cx));
                    }
                }))
        });
        let choices = Choice::ALL.map(|choice| {
            chip(choice.label(), batch.choice == choice)
                .aria_selected(batch.choice == choice)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(batch) = this.grid_menu.batch.as_mut() {
                        batch.choice = choice;
                    }
                    cx.notify();
                }))
        });
        let number = |label: &'static str, field: &Entity<TextField>| {
            div()
                .w(px(96.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(heading(label))
                .child(field.clone())
        };
        let rows = planned
            .iter()
            .map(|item| match (&item.new, &item.error) {
                (Some(new), error) => {
                    let mark = item
                        .duplicate
                        .then(|| icon("warning", 14.0, theme.star).into_any_element());
                    let ink = if error.is_some() {
                        theme.error_text
                    } else {
                        theme.ink
                    };
                    let name = div().truncate().text_color(ink).child(new.clone());
                    row(None, item.old.clone(), name, mark)
                }
                (None, error) => {
                    let reason = error.clone().unwrap_or_else(|| "Unavailable".into());
                    let line = div().text_color(theme.error_text).child(reason);
                    row(None, item.old.clone(), line, None)
                }
            })
            .collect();
        let gap = px(theme::space(1));
        let form = div()
            .flex()
            .flex_col()
            .gap(px(theme::space(2)))
            .on_action(
                cx.listener(|this, _: &Submit, window, cx| this.apply_batch_rename(window, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(heading("Template"))
                    .child(batch.template.clone()),
            )
            .child(div().flex().flex_wrap().gap(gap).children(tokens))
            .child(
                div()
                    .flex()
                    .gap(px(theme::space(2)))
                    .child(number("Start at", &batch.start))
                    .child(number("Pad digits", &batch.pad)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(heading("On name collision"))
                    .child(div().flex().flex_wrap().gap(gap).children(choices)),
            )
            .child(div().h(px(0.5)).bg(theme.line))
            .children(changes_an_extension(&planned).then(|| {
                div()
                    .id("batch-rename-extension-error")
                    .text_size(px(13.0))
                    .text_color(theme.error_text)
                    .child(EXTENSION_ERROR)
            }))
            .child(list(rows))
            .into_any_element();
        let count = count_label(batch.photos.len());
        let asked = Dialog {
            title: format!("Batch Rename {count}").into(),
            message: SharedString::default(),
            field: Some(form),
            action: format!("Rename {count}").into(),
            destructive: false,
            enabled: ready,
        };
        let browser = cx.entity().downgrade();
        let cancel = {
            let browser = browser.clone();
            move |window: &mut Window, cx: &mut gpui::App| {
                let _ = browser.update(cx, |this, cx| {
                    this.stop_batch_rename(window, cx);
                });
            }
        };
        Some(
            overlays::dialog(asked, theme, window, cancel, move |window, cx| {
                let _ = browser.update(cx, |this, cx| this.apply_batch_rename(window, cx));
            })
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::count_label;

    #[test]
    fn the_title_counts_the_photos() {
        assert_eq!(count_label(1), "1 Photo");
        assert_eq!(count_label(12), "12 Photos");
    }
}
