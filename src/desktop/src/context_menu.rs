//! The grid's right-click menu, as the Mac app's (`BrowseGrid` context menu): Copy and
//! Move to Trash and Reveal in Finder, acting on the selection when the photo is part of a
//! larger one. The Mac's Rename… isn't here yet (#6492).
use gpui::{
    accesskit::Role, anchored, deferred, div, prelude::*, px, AnchoredPositionMode, Context,
    MouseButton, MouseDownEvent, Pixels, Point, Window,
};

use std::collections::HashSet;

use crate::{
    app::{Browser, Mode},
    diag, finder,
    library::MediaKind,
    theme, trash,
};

#[cfg(target_os = "macos")]
fn publish(staged: &[std::path::PathBuf]) -> bool {
    finder::publish(staged)
}

/// Only the Mac has a Copy item.
#[cfg(not(target_os = "macos"))]
fn publish(_staged: &[std::path::PathBuf]) -> bool {
    false
}

const MENU_WIDTH: f32 = 200.0;

/// Where the menu is open (the photo and the click), and the Copy still staging files.
#[derive(Default)]
pub(crate) struct GridMenu {
    /// Kept by path, so a menu left open across a folder change can't reach another photo.
    pub(crate) open: Option<(std::path::PathBuf, Point<Pixels>)>,
    copying: Option<gpui::Task<()>>,
    /// One batch at a time: a second would plan against files the first is still moving.
    trashing: Option<gpui::Task<()>>,
}

/// Copy is listed only on the Mac, where the files reach the pasteboard.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Copy)]
enum Item {
    Copy,
    Trash,
    Reveal,
}

impl Item {
    fn label(self) -> &'static str {
        match self {
            Item::Copy => "Copy",
            Item::Trash => trash::LABEL,
            Item::Reveal => finder::REVEAL_LABEL,
        }
    }
}

const ITEMS: &[Item] = if cfg!(target_os = "macos") {
    &[Item::Copy, Item::Trash, Item::Reveal]
} else {
    &[Item::Trash, Item::Reveal]
};

impl Browser {
    pub(crate) fn open_context_menu(
        &mut self,
        index: usize,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        if let Some(photo) = self.photos.get(index) {
            self.grid_menu.open = Some((photo.path.clone(), event.position));
        }
        cx.notify();
    }

    /// Closes the menu bar's menu and the photo menu, on Escape or a change of screen.
    pub(crate) fn close_menus(&mut self) {
        self.open_menu = None;
        self.grid_menu.open = None;
    }

    /// The photos a menu item acts on, in grid order: the selection when the photo is one
    /// of several selected, else the photo alone. None once the photo has left the grid.
    fn context_targets(&self, photo: &std::path::Path) -> Vec<(std::path::PathBuf, bool)> {
        let Some(index) = self.shown.iter().copied().find(|&index| {
            self.photos
                .get(index)
                .is_some_and(|shown| shown.path == photo)
        }) else {
            return Vec::new();
        };
        let targets: Vec<usize> = if self.selection.contains(index) && self.selection.len() > 1 {
            self.shown
                .iter()
                .copied()
                .filter(|&shown| self.selection.contains(shown))
                .collect()
        } else {
            vec![index]
        };
        targets
            .into_iter()
            .filter_map(|index| self.photos.get(index))
            .map(|photo| (photo.path.clone(), photo.kind == MediaKind::Raw))
            .collect()
    }

    fn run_context_item(
        &mut self,
        item: Item,
        photo: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let targets = self.context_targets(photo);
        if targets.is_empty() {
            return;
        }
        match item {
            Item::Trash => self.trash(targets, window, cx),
            Item::Reveal => {
                let paths: Vec<_> = targets.into_iter().map(|(path, _)| path).collect();
                finder::reveal(&paths, cx);
            }
            Item::Copy => {
                self.grid_menu.copying = Some(cx.spawn(async move |this, cx| {
                    let staged = cx
                        .background_executor()
                        .spawn(async move { finder::stage(&finder::with_companions(&targets)) })
                        .await;
                    let failure = match staged {
                        Ok((batch, staged)) => {
                            let published = publish(&staged);
                            let kept = published.then_some(batch.clone());
                            cx.background_executor()
                                .spawn(async move {
                                    match kept {
                                        Some(batch) => finder::clear_staged_before(&batch),
                                        None => {
                                            let _ = std::fs::remove_dir_all(batch);
                                        }
                                    }
                                })
                                .detach();
                            (!published).then(|| {
                                "The photos couldn't be copied to the clipboard.".to_owned()
                            })
                        }
                        Err(error) => Some(format!("The photos couldn't be copied: {error}")),
                    };
                    if let Some(failure) = failure {
                        diag::log(format!("copy: {failure}"));
                        let _ = this.update(cx, |this, cx| {
                            this.error = Some(failure.into());
                            cx.notify();
                        });
                    }
                }));
            }
        }
    }

    /// The Delete key: the chosen photos, as the Mac's grid and Preview do.
    pub(crate) fn trash_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let targets = self
            .selection
            .targets()
            .into_iter()
            .filter_map(|index| self.photos.get(index))
            .map(|photo| (photo.path.clone(), photo.kind == MediaKind::Raw))
            .collect();
        self.trash(targets, window, cx);
    }

    /// Photos leave the grid only once the trash has them; the rest stay, with the reason.
    fn trash(
        &mut self,
        targets: Vec<(std::path::PathBuf, bool)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        // The editor holds the photo's sidecar open; trashing waits until it closes.
        if targets.is_empty() || self.grid_menu.trashing.is_some() || self.mode == Mode::Edit {
            return;
        }
        let saving = self
            .photos
            .iter()
            .filter(|photo| targets.iter().any(|(target, _)| *target == photo.path))
            .filter_map(|photo| photo.sidecar_target())
            .any(|sidecar| self.pending_writes.contains_key(&sidecar));
        if saving {
            self.error = Some("These photos are still saving. Try again in a moment.".into());
            cx.notify();
            return;
        }
        let leaving: HashSet<&std::path::Path> =
            targets.iter().map(|(path, _)| path.as_path()).collect();
        let last = self
            .shown
            .iter()
            .rposition(|&index| leaving.contains(self.photos[index].path.as_path()));
        let stays = |index: &&usize| !leaving.contains(self.photos[**index].path.as_path());
        let next = last.and_then(|last| {
            self.shown[last..]
                .iter()
                .find(stays)
                .or_else(|| self.shown[..last].iter().rev().find(stays))
                .map(|&index| self.photos[index].path.clone())
        });
        let mode = match self.mode {
            Mode::Edit => Mode::Preview,
            mode => mode,
        };
        self.grid_menu.trashing = Some(cx.spawn_in(window, async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { trash::send(&finder::with_companions(&targets)) })
                .await;
            for failure in &outcome.failures {
                diag::log(format!("trash: {failure}"));
            }
            let _ = this.update_in(cx, |this, window, cx| {
                this.grid_menu.trashing = None;
                if !outcome.trashed.is_empty() && this.folder.as_deref() == Some(&*folder) {
                    this.open(&folder, window, cx);
                    let landed = next
                        .and_then(|next| this.photos.iter().position(|photo| photo.path == next));
                    if let Some(index) = landed {
                        this.select(index, window, cx);
                        this.show(mode, cx);
                    }
                }
                if let Some(first) = outcome.failures.first() {
                    let others = outcome.failures.len() - 1;
                    this.error = Some(
                        match others {
                            0 => format!("Couldn't move to the trash: {first}"),
                            _ => format!("Couldn't move to the trash: {first}, and {others} more"),
                        }
                        .into(),
                    );
                }
                cx.notify();
            });
        }));
    }

    pub(crate) fn context_menu(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if self.mode != Mode::Browse {
            return None;
        }
        let (photo, position) = self.grid_menu.open.clone()?;
        if self.context_targets(&photo).is_empty() {
            return None;
        }
        let theme = &self.theme;
        let list = div()
            .id("grid-context-menu")
            .role(Role::Menu)
            .aria_label("Photo")
            .w(px(MENU_WIDTH))
            .p(px(theme::space(1)))
            .bg(theme.raised)
            .border_1()
            .border_color(theme.line)
            .rounded(px(theme::radius("control")))
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.grid_menu.open = None;
                cx.notify();
            }))
            .children(ITEMS.iter().map(|&item| {
                div()
                    .id(item.label())
                    .role(Role::MenuItem)
                    .aria_label(item.label())
                    .px(px(theme::space(2)))
                    .py(px(theme::space(1)))
                    .rounded(px(theme::radius("control")))
                    .hover(|style| style.bg(theme.line))
                    .cursor_pointer()
                    .child(item.label())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener({
                        let photo = photo.clone();
                        move |this, _, window, cx| {
                            this.grid_menu.open = None;
                            this.run_context_item(item, &photo, window, cx);
                            cx.notify();
                        }
                    }))
            }));
        Some(deferred(
            anchored()
                .position_mode(AnchoredPositionMode::Window)
                .position(position)
                .snap_to_window()
                .child(list),
        ))
    }
}
