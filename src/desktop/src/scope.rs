//! How far the filter row looks: the open folder, the folders inside it too, or every
//! folder saved in the sidebar. A wider scope lists the photos of every folder it covers
//! into the one grid; the query, the groups and the sort then treat them as one folder.
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

use gpui::{
    accesskit::Role, anchored, deferred, div, point, prelude::*, px, Anchor, AnchoredPositionMode,
    AnyElement, Context, FontWeight, Task, Window,
};
use maple_browse::query::{self, Query};

use crate::{
    app::Browser,
    arranging, culling, folders,
    icons::icon,
    library::{self, Photo},
    theme,
};

const CHIP_HEIGHT: f32 = 32.0;
const MENU_WIDTH: f32 = 240.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Scope {
    #[default]
    Folder,
    Inside,
    Everywhere,
}

impl Scope {
    pub(crate) const ALL: [Self; 3] = [Self::Folder, Self::Inside, Self::Everywhere];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Folder => "This folder",
            Self::Inside => "With folders inside",
            Self::Everywhere => "Everywhere",
        }
    }
}

/// What the wider scopes would show for a query that matches nothing here.
#[derive(Default)]
pub(crate) struct Wider {
    pub(crate) inside: Option<usize>,
    pub(crate) everywhere: Option<usize>,
    stop: Option<Arc<AtomicBool>>,
    counting: Option<Task<()>>,
}

/// The folders a scope covers, the open one first, each once.
pub(crate) fn covered(scope: Scope, folder: &Path, roots: &[PathBuf]) -> Vec<PathBuf> {
    let with_inside =
        |folder: &Path| std::iter::once(folder.to_path_buf()).chain(folders::descendants(folder));
    let found: Vec<PathBuf> = match scope {
        Scope::Folder => vec![folder.to_path_buf()],
        Scope::Inside => with_inside(folder).collect(),
        Scope::Everywhere => with_inside(folder)
            .chain(roots.iter().flat_map(|root| with_inside(root)))
            .collect(),
    };
    let mut seen = HashSet::new();
    found
        .into_iter()
        .filter(|folder| seen.insert(folder.clone()))
        .collect()
}

/// The photos of every folder the scope covers. Only the open folder must be readable:
/// one that cannot be listed further in is left out.
pub(crate) fn listing(
    scope: Scope,
    folder: &Path,
    roots: &[PathBuf],
    pairs_as_one: bool,
) -> std::io::Result<Vec<Photo>> {
    let open = library::listing(folder, pairs_as_one)?;
    let open_folder = open
        .first()
        .and_then(|photo| photo.path.parent())
        .map(Path::to_path_buf);
    let further = covered(scope, folder, roots)
        .into_iter()
        .skip(1)
        .filter_map(|inside| library::listing(&inside, pairs_as_one).ok())
        .flatten()
        .filter(|photo| photo.path.parent() != open_folder.as_deref());
    Ok(open.into_iter().chain(further).collect())
}

/// How many photos under `folders` the query matches, reading each folder's sidecars and
/// files as the open folder's are read. Stops early once `stop` is set.
fn matching(folders: &[PathBuf], query: &Query, pairs_as_one: bool, stop: &AtomicBool) -> usize {
    folders
        .iter()
        .take_while(|_| !stop.load(Ordering::Relaxed))
        .filter_map(|folder| library::listing(folder, pairs_as_one).ok())
        .map(|photos| {
            let marks = culling::read_all(&photos);
            let taken: HashMap<PathBuf, arranging::Taken> = photos
                .iter()
                .map(|photo| (photo.path.clone(), arranging::read(photo, pairs_as_one)))
                .collect();
            let facts = arranging::photo_facts(&photos, &marks, &HashSet::new(), &taken);
            query::prepare(&facts)
                .iter()
                .filter(|photo| query::matches(query, photo, None))
                .count()
        })
        .sum()
}

impl Browser {
    /// Lists the open folder again at `scope`, off the UI thread: a whole library can
    /// take a while to walk.
    pub(crate) fn set_scope(&mut self, scope: Scope, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let arranging = &mut self.grid_menu.arranging;
        arranging.scope_open = false;
        if arranging.scope == scope {
            cx.notify();
            return;
        }
        arranging.scope = scope;
        let (roots, pairs_as_one) = (self.tree.roots().to_vec(), self.stack_pairs);
        let listed = cx.background_executor().spawn({
            let folder = folder.clone();
            async move { listing(scope, &folder, &roots, pairs_as_one) }
        });
        self.grid_menu.arranging.scoping = Some(cx.spawn_in(window, async move |this, cx| {
            let listed = listed.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.grid_menu.arranging.scoping = None;
                let current = this.folder.as_deref() == Some(folder.as_path())
                    && this.grid_menu.arranging.scope == scope;
                match listed {
                    Ok(photos) if current => {
                        let started = std::time::Instant::now();
                        this.show_listing(&folder, photos.into(), started, window, cx)
                    }
                    Ok(_) => {}
                    Err(error) => {
                        this.error =
                            Some(format!("Can't open {}: {error}", folder.display()).into());
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Counts what the wider scopes hold for a query that matches nothing in this one,
    /// for the "Search inside" and "Search everywhere" buttons.
    pub(crate) fn count_wider(&mut self, cx: &mut Context<Self>) {
        let arranging = &mut self.grid_menu.arranging;
        if let Some(stop) = arranging.wider.stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
        arranging.wider = Wider::default();
        let nothing_here = arranging.filtering() && arranging.matched.is_empty();
        let (scope, query) = (arranging.scope, arranging.query.clone());
        let Some(folder) = self.folder.clone().filter(|_| nothing_here) else {
            return;
        };
        if self.waits_for_sidecars() || scope == Scope::Everywhere {
            return;
        }
        let (roots, pairs_as_one) = (self.tree.roots().to_vec(), self.stack_pairs);
        let stop = Arc::new(AtomicBool::new(false));
        let counted = cx.background_executor().spawn({
            let stop = stop.clone();
            async move {
                let inside = covered(Scope::Inside, &folder, &roots);
                let everywhere = covered(Scope::Everywhere, &folder, &roots);
                let beyond: Vec<PathBuf> = everywhere[inside.len().min(everywhere.len())..].into();
                let within = matching(&inside[1..], &query, pairs_as_one, &stop);
                let outside = matching(&beyond, &query, pairs_as_one, &stop);
                let asked_inside = scope == Scope::Folder && inside.len() > 1;
                (asked_inside.then_some(within), within + outside)
            }
        });
        let arranging = &mut self.grid_menu.arranging;
        arranging.wider.stop = Some(stop.clone());
        arranging.wider.counting = Some(cx.spawn(async move |this, cx| {
            let (inside, everywhere) = counted.await;
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let _ = this.update(cx, |this, cx| {
                let wider = &mut this.grid_menu.arranging.wider;
                wider.inside = inside;
                wider.everywhere = Some(everywhere);
                cx.notify();
            });
        }));
    }

    /// The chip beside the field that names the scope and opens the three to choose from.
    pub(crate) fn scope_chip(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let arranging = &self.grid_menu.arranging;
        let (scope, open) = (arranging.scope, arranging.scope_open);
        let line = theme.line;
        let rows = Scope::ALL.map(|choice| {
            div()
                .id(choice.label())
                .role(Role::MenuItemRadio)
                .aria_label(choice.label())
                .aria_selected(choice == scope)
                .flex()
                .items_center()
                .gap(px(theme::space(1)))
                .px(px(theme::space(2)))
                .py(px(theme::space(1)))
                .rounded(px(theme::radius("control")))
                .hover(move |row| row.bg(line))
                .cursor_pointer()
                .when(choice == scope, |row| row.font_weight(FontWeight::BOLD))
                .child(div().flex_1().child(choice.label()))
                .child(
                    div()
                        .size(px(6.0))
                        .rounded_full()
                        .when(choice == scope, |dot| dot.bg(theme.marker)),
                )
                .on_click(
                    cx.listener(move |this, _, window, cx| this.set_scope(choice, window, cx)),
                )
        });
        let menu = div()
            .id("scope-menu")
            .role(Role::Menu)
            .aria_label("Where to look")
            .w(px(MENU_WIDTH))
            .p(px(theme::space(1)))
            .bg(theme.raised)
            .border_1()
            .border_color(theme.line)
            .rounded(px(theme::radius("panel")))
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.grid_menu.arranging.scope_open = false;
                cx.notify();
            }))
            .children(rows);
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(theme::space(1)))
            .child(
                div()
                    .id("scope")
                    .role(Role::Button)
                    .aria_label(format!("Look in: {}", scope.label()))
                    .aria_expanded(open)
                    .h(px(CHIP_HEIGHT))
                    .px(px(theme::space(2)))
                    .flex()
                    .items_center()
                    .gap(px(theme::space(0)))
                    .rounded_full()
                    .cursor_pointer()
                    .hover(|chip| chip.bg(theme.raised))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let arranging = &mut this.grid_menu.arranging;
                        arranging.scope_open = !arranging.scope_open;
                        cx.notify();
                    }))
                    .child(icon("folder", 16.0, theme.ink_muted))
                    .child(div().ml(px(theme::space(0))).child(scope.label()))
                    .child(icon("expand_more", 16.0, theme.ink_muted)),
            )
            .child(div().w(px(1.0)).h(px(CHIP_HEIGHT / 2.0)).bg(theme.line))
            .when(open, |anchor| {
                anchor.child(deferred(
                    anchored()
                        .position_mode(AnchoredPositionMode::Local)
                        .anchor(Anchor::TopLeft)
                        .position(point(px(0.0), px(CHIP_HEIGHT + theme::space(0))))
                        .snap_to_window()
                        .child(menu),
                ))
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tree() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for folder in ["trip/day1", "trip/day2/late", "scans", "trip/.maple"] {
            fs::create_dir_all(root.path().join(folder)).unwrap();
        }
        for photo in [
            "trip/a.jpg",
            "trip/day1/b.jpg",
            "trip/day2/late/c.jpg",
            "scans/d.jpg",
            "trip/.maple/hidden.jpg",
        ] {
            fs::write(root.path().join(photo), b"x").unwrap();
        }
        root
    }

    fn names(photos: &[Photo]) -> Vec<&str> {
        photos.iter().map(|photo| photo.name.as_str()).collect()
    }

    #[test]
    fn a_wider_scope_lists_the_folders_inside_and_then_every_saved_folder() {
        let root = tree();
        let trip = fs::canonicalize(root.path().join("trip")).unwrap();
        let roots = [fs::canonicalize(root.path()).unwrap()];
        let listed = |scope| listing(scope, &trip, &roots, true).unwrap();
        assert_eq!(names(&listed(Scope::Folder)), ["a.jpg"]);
        assert_eq!(names(&listed(Scope::Inside)), ["a.jpg", "b.jpg", "c.jpg"]);
        assert_eq!(
            names(&listed(Scope::Everywhere)),
            ["a.jpg", "b.jpg", "c.jpg", "d.jpg"]
        );
        assert_eq!(covered(Scope::Everywhere, &trip, &roots).len(), 6);
    }

    #[test]
    fn a_wider_scope_counts_what_the_query_matches_further_in() {
        let root = tree();
        let trip = fs::canonicalize(root.path().join("trip")).unwrap();
        let inside = covered(Scope::Inside, &trip, &[]);
        let go = AtomicBool::new(false);
        let count = |input| matching(&inside[1..], &query::parse(input), true, &go);
        assert_eq!(count("kind:jpeg"), 2);
        assert_eq!(count("late"), 1);
        assert_eq!(count("flag:pick"), 0);
        assert_eq!(
            matching(&inside, &query::parse(""), true, &AtomicBool::new(true)),
            0
        );
    }
}
