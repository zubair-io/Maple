//! The Export sheet, as the Mac's `ExportPanel`: format, resolution and quality, then a
//! folder. The photos develop one at a time off the main thread, and the sheet turns
//! into the list of what was written.
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, Entity, PathPromptOptions,
    SharedString, Subscription, Task, Window,
};

use raw_core::export_recipe::ExportRecipe;

use crate::{
    app::{Browser, Mode},
    export::{export, quality, Choices, Format, Job, Plan, Size, DEFAULT_QUALITY},
    export_queue::{Ledger, Running},
    export_recipes, finder,
    icons::icon,
    overlays::{self, Dialog},
    text_field::{Submit, TextField},
    theme,
};

pub(crate) const LABEL: &str = "Export\u{2026}";
const LIST_HEIGHT: f32 = 220.0;

pub(crate) struct Exporting {
    jobs: Vec<Job>,
    format: Format,
    size: Size,
    quality: Entity<TextField>,
    pub(crate) recipes: Vec<ExportRecipe>,
    /// The saved recipe the export runs, in place of the choices above.
    pub(crate) recipe: Option<ExportRecipe>,
    pub(crate) name: Entity<TextField>,
    pub(crate) note: Option<SharedString>,
    cancel: Arc<AtomicBool>,
    running: Option<Task<()>>,
    written: usize,
    results: Option<Vec<(String, Result<PathBuf, String>)>>,
    /// The export Maple was closed on, until it is resumed or dropped.
    interrupted: Option<Ledger>,
    _typed: Subscription,
    _named: Subscription,
}

impl Exporting {
    pub(crate) fn busy(&self) -> bool {
        self.running.is_some()
    }

    fn plan(&self, cx: &gpui::App) -> Option<Plan> {
        match &self.recipe {
            Some(recipe) => Some(Plan::Recipe(Box::new(recipe.clone()))),
            None => self.choices(cx).map(Plan::Sheet),
        }
    }

    pub(crate) fn choices(&self, cx: &gpui::App) -> Option<Choices> {
        let typed = quality(self.quality.read(cx).text());
        let quality = if self.format.has_quality() {
            typed?
        } else {
            DEFAULT_QUALITY
        };
        Some(Choices {
            format: self.format,
            size: self.size,
            quality,
        })
    }
}

fn title(photos: usize) -> String {
    match photos {
        1 => "Export".to_owned(),
        many => format!("Export {many} Photos"),
    }
}

fn progress(written: usize, photos: usize, stopping: bool) -> String {
    if stopping {
        return "Stopping\u{2026}".to_owned();
    }
    match photos {
        1 => "Rendering\u{2026}".to_owned(),
        many => format!("Rendering {} of {many}\u{2026}", (written + 1).min(many)),
    }
}

impl Browser {
    fn begin_export(&mut self, jobs: Vec<Job>, cx: &mut Context<Self>) {
        let menu = &self.grid_menu;
        if jobs.is_empty() || menu.changing_files() || menu.asking() {
            return;
        }
        self.show_export(jobs, None, cx);
    }

    pub(crate) fn begin_interrupted_export(
        &mut self,
        jobs: Vec<Job>,
        ledger: Ledger,
        cx: &mut Context<Self>,
    ) {
        self.show_export(jobs, Some(ledger), cx);
    }

    fn show_export(&mut self, jobs: Vec<Job>, interrupted: Option<Ledger>, cx: &mut Context<Self>) {
        let theme = &self.theme;
        let quality = cx.new(|cx| TextField::new("92", DEFAULT_QUALITY.to_string(), theme, cx));
        let name = cx.new(|cx| TextField::new("Recipe name", String::new(), theme, cx));
        self.grid_menu.export = Some(Exporting {
            recipes: export_recipes::folder()
                .map(|folder| export_recipes::saved(&folder))
                .unwrap_or_default(),
            recipe: None,
            _named: cx.observe(&name, |_, _, cx| cx.notify()),
            name,
            note: None,
            jobs,
            format: Format::JpegSrgb,
            size: Size::Fit,
            _typed: cx.observe(&quality, |_, _, cx| cx.notify()),
            quality,
            cancel: Arc::new(AtomicBool::new(false)),
            running: None,
            written: 0,
            results: None,
            interrupted,
        });
        cx.notify();
    }

    /// The photos a menu item or the selection bar names, with what their sidecars hold.
    pub(crate) fn export_photos(&mut self, photos: &[PathBuf], cx: &mut Context<Self>) {
        let jobs = self
            .photos
            .iter()
            .filter(|photo| photos.contains(&photo.path))
            .map(|photo| Job {
                photo: photo.clone(),
                model: None,
            })
            .collect();
        self.begin_export(jobs, cx);
    }

    pub(crate) fn export_selected(&mut self, cx: &mut Context<Self>) {
        let photos: Vec<PathBuf> = self
            .shown
            .iter()
            .copied()
            .filter(|&index| self.selection.contains(index))
            .filter_map(|index| self.photos.get(index))
            .map(|photo| photo.path.clone())
            .collect();
        self.export_photos(&photos, cx);
    }

    /// The photo in the editor, as it is on screen, saved or not.
    pub(crate) fn export_edited(&mut self, cx: &mut Context<Self>) {
        let job = self
            .editor
            .as_ref()
            .filter(|_| self.mode == Mode::Edit)
            .and_then(|editor| {
                Some(Job {
                    photo: editor.photo.clone(),
                    model: Some(editor.session()?.document.model.clone()),
                })
            });
        self.begin_export(job.into_iter().collect(), cx);
    }

    /// Escape stops a running export, and otherwise closes the sheet. True when it was up.
    pub(crate) fn stop_export(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(exporting) = self.grid_menu.export.as_ref() else {
            return false;
        };
        if exporting.busy() {
            exporting.cancel.store(true, Ordering::Release);
        } else {
            if exporting.interrupted.is_some() {
                self.drop_interrupted_export();
            }
            self.grid_menu.export = None;
            window.focus(&self.focus, cx);
            self.offer_interrupted_paste(cx);
        }
        cx.notify();
        true
    }

    fn choose_export_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ready = self
            .grid_menu
            .export
            .as_ref()
            .is_some_and(|exporting| !exporting.busy() && exporting.plan(cx).is_some());
        if !ready {
            return;
        }
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Export".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            if let Some(folder) = paths.into_iter().next() {
                let _ = this.update_in(cx, |this, window, cx| this.run_export(folder, window, cx));
            }
        })
        .detach();
    }

    fn run_export(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(exporting) = self.grid_menu.export.as_ref() else {
            return;
        };
        let Some(plan) = exporting.plan(cx).filter(|_| !exporting.busy()) else {
            return;
        };
        self.run_plan(plan, folder, 0, window, cx);
    }

    pub(crate) fn resume_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ledger = self
            .grid_menu
            .export
            .as_mut()
            .and_then(|exporting| exporting.interrupted.take());
        if let Some(ledger) = ledger {
            self.run_plan(ledger.plan, ledger.folder, ledger.done, window, cx);
        }
    }

    /// `done` photos of the run were exported before these; a recipe's sequence goes on
    /// from there.
    fn run_plan(
        &mut self,
        plan: Plan,
        folder: PathBuf,
        done: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(exporting) = self.grid_menu.export.as_ref() else {
            return;
        };
        let (jobs, cancel) = (exporting.jobs.clone(), exporting.cancel.clone());
        let ledger = Ledger {
            folder: folder.clone(),
            plan: plan.clone(),
            done,
            left: jobs.iter().map(|job| job.photo.path.clone()).collect(),
        };
        let mut queue = export_recipes::folder().and_then(|kept| Running::begin(&kept, ledger));
        let running = cx.spawn_in(window, async move |this, cx| {
            let mut results = Vec::with_capacity(jobs.len());
            for (index, job) in jobs.into_iter().enumerate() {
                let name = job.photo.name.clone();
                let (folder, cancel, plan) = (folder.clone(), cancel.clone(), plan.clone());
                let (result, kept) = cx
                    .background_executor()
                    .spawn(async move {
                        if cancel.load(Ordering::Acquire) {
                            return (Err("Cancelled".to_owned()), queue);
                        }
                        let result = export(&job, done + index as u64, &plan, &folder, &cancel);
                        if let Some(queue) = queue.as_mut() {
                            queue.advance();
                        }
                        (result, queue)
                    })
                    .await;
                queue = kept;
                results.push((name, result));
                let written = results.len();
                let _ = this.update(cx, |this, cx| {
                    if let Some(exporting) = this.grid_menu.export.as_mut() {
                        exporting.written = written;
                    }
                    cx.notify();
                });
            }
            if let Some(queue) = queue {
                queue.end();
            }
            let _ = this.update_in(cx, |this, window, cx| {
                let wrote = results.iter().any(|(_, result)| result.is_ok());
                let done = results.iter().filter(|(_, result)| result.is_ok()).count();
                this.announce(crate::announce::finished(
                    "Exported",
                    done,
                    results.len() - done,
                ));
                if let Some(exporting) = this.grid_menu.export.as_mut() {
                    exporting.running = None;
                    exporting.results = Some(results);
                }
                let listed = this.folder.as_ref() == Some(&folder) && this.mode != Mode::Edit;
                if wrote && listed {
                    this.open(&folder, window, cx);
                }
                cx.notify();
            });
        });
        if let Some(exporting) = self.grid_menu.export.as_mut() {
            exporting.running = Some(running);
        }
        cx.notify();
    }

    pub(crate) fn export_sheet(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let exporting = self.grid_menu.export.as_ref()?;
        let theme = &self.theme;
        let muted = theme.ink_muted;
        if let Some(results) = exporting.results.as_ref() {
            return Some(self.export_results(results, window, cx));
        }
        if let Some(ledger) = exporting.interrupted.as_ref() {
            return Some(self.interrupted_export_sheet(ledger, window, cx));
        }
        let heading = |text: &'static str| div().text_size(px(12.0)).text_color(muted).child(text);
        let group = |label: &'static str, chips: Vec<gpui::Stateful<gpui::Div>>| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(heading(label))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(theme::space(1)))
                        .children(chips),
                )
        };
        let busy = exporting.busy();
        let formats = Format::ALL
            .map(|format| {
                overlays::chip(format.label(), exporting.format == format, theme)
                    .aria_selected(exporting.format == format)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(exporting) =
                            this.grid_menu.export.as_mut().filter(|it| !it.busy())
                        {
                            exporting.format = format;
                        }
                        cx.notify();
                    }))
            })
            .into();
        let sizes = Size::ALL
            .map(|size| {
                overlays::chip(size.label(), exporting.size == size, theme)
                    .aria_selected(exporting.size == size)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(exporting) =
                            this.grid_menu.export.as_mut().filter(|it| !it.busy())
                        {
                            exporting.size = size;
                        }
                        cx.notify();
                    }))
            })
            .into();
        let photos = exporting.jobs.len();
        let output = match exporting.jobs.as_slice() {
            [one] => format!("From {}", one.photo.name),
            _ => "Each photo is exported with its saved adjustments. Files remain separate."
                .to_owned(),
        };
        let stopping = exporting.cancel.load(Ordering::Acquire);
        let form = div()
            .flex()
            .flex_col()
            .gap(px(theme::space(2)))
            .on_action(
                cx.listener(|this, _: &Submit, window, cx| this.choose_export_folder(window, cx)),
            )
            .child(self.recipe_group(exporting, cx))
            .children(exporting.recipe.is_none().then(|| group("Format", formats)))
            .children(
                exporting
                    .recipe
                    .is_none()
                    .then(|| group("Resolution", sizes)),
            )
            .children(exporting.recipe.as_ref().map(|recipe| {
                div()
                    .text_size(px(13.0))
                    .child(export_recipes::summary(recipe))
            }))
            .children(
                (exporting.recipe.is_none() && exporting.format.has_quality()).then(|| {
                    div()
                        .w(px(96.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(heading("Quality (1 to 100)"))
                        .child(exporting.quality.clone())
                }),
            )
            .children(self.recipe_saver(exporting, cx))
            .child(div().text_size(px(13.0)).text_color(muted).child(output))
            .children(busy.then(|| {
                div()
                    .id("export-progress")
                    .role(Role::Status)
                    .text_size(px(13.0))
                    .child(progress(exporting.written, photos, stopping))
            }))
            .into_any_element();
        let asked = Dialog {
            title: title(photos).into(),
            message: SharedString::default(),
            field: Some(form),
            action: if busy { "Exporting\u{2026}" } else { "Export" }.into(),
            destructive: false,
            enabled: !busy && exporting.plan(cx).is_some(),
        };
        let browser = cx.entity().downgrade();
        let cancel = {
            let browser = browser.clone();
            move |window: &mut Window, cx: &mut gpui::App| {
                let _ = browser.update(cx, |this, cx| {
                    this.stop_export(window, cx);
                });
            }
        };
        Some(
            overlays::dialog(asked, theme, window, cancel, move |window, cx| {
                let _ = browser.update(cx, |this, cx| this.choose_export_folder(window, cx));
            })
            .into_any_element(),
        )
    }

    fn export_results(
        &self,
        results: &[(String, Result<PathBuf, String>)],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let rows = results.iter().map(|(photo, result)| {
            let (mark, ink, line) = match result {
                Ok(file) => (
                    "check_circle_filled",
                    theme.done,
                    file.file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                ),
                Err(error) => ("close", theme.error_text, error.clone()),
            };
            let text = if result.is_ok() { theme.ink } else { ink };
            div()
                .flex()
                .items_start()
                .gap(px(theme::space(1)))
                .text_size(px(13.0))
                .child(icon(mark, 14.0, ink))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(theme.ink_muted)
                        .child(photo.clone()),
                )
                .child(icon("chevron_right", 14.0, theme.ink_muted))
                .child(div().flex_1().min_w_0().text_color(text).child(line))
        });
        let list = div()
            .id("export-results-list")
            .role(Role::List)
            .aria_label("Exported files")
            .max_h(px(LIST_HEIGHT))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .children(rows)
            .into_any_element();
        let written: Vec<PathBuf> = results
            .iter()
            .filter_map(|(_, result)| result.as_ref().ok().cloned())
            .collect();
        let folder = written
            .first()
            .and_then(|file| file.parent())
            .map(|folder| folder.to_string_lossy().into_owned())
            .unwrap_or_default();
        let reveal = (!written.is_empty()).then(|| {
            let shown: overlays::Chosen = Box::new(move |_, _, cx| finder::reveal(&written, cx));
            overlays::sheet_button(finder::REVEAL_LABEL, theme, shown)
        });
        let done: overlays::Chosen = Box::new(cx.listener(|this, _, window, cx| {
            this.stop_export(window, cx);
        }));
        let rows = [
            Some(list),
            reveal,
            Some(overlays::sheet_button("Done", theme, done)),
        ];
        overlays::sheet(
            "Export Results".into(),
            folder.into(),
            rows.into_iter().flatten().collect(),
            theme,
            window,
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{progress, title};

    #[test]
    fn the_sheet_counts_the_photos() {
        assert_eq!(title(1), "Export");
        assert_eq!(title(3), "Export 3 Photos");
        assert_eq!(progress(0, 1, false), "Rendering\u{2026}");
        assert_eq!(progress(1, 3, false), "Rendering 2 of 3\u{2026}");
        assert_eq!(progress(3, 3, false), "Rendering 3 of 3\u{2026}");
        assert_eq!(progress(1, 3, true), "Stopping\u{2026}");
    }
}
