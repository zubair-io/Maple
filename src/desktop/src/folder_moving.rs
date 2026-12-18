//! Moving a folder into another one, as the Mac's "Move Folder to…" does
//! (`AppShell+FolderMove`, `MuiMoveToModal`): the folders under the same saved folder
//! are found off the main thread behind a "Finding folders…" sheet, then picked from a
//! tree that can be searched.
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, Entity, SharedString, Subscription,
    Task, Window,
};

use crate::{
    app::Browser,
    diag,
    folder_menu::name_of,
    folders,
    icons::icon,
    overlays::{self, Dialog},
    text_field::TextField,
    theme,
};

pub(crate) const LABEL: &str = "Move Folder to\u{2026}";
const TITLE: &str = "Move To";
const TREE_HEIGHT: f32 = 320.0;
const ROW_INDENT: f32 = 16.0;

/// One folder the moving folder could land in.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Destination {
    path: PathBuf,
    parent: Option<PathBuf>,
    name: String,
    depth: usize,
    has_children: bool,
}

/// Every folder under `root`, parents before children, without hidden folders and
/// without the moving folder's own subtree. Stops early once `stopped` is set.
fn destinations(root: &Path, moving: Option<&Path>, stopped: &AtomicBool) -> Vec<Destination> {
    let mut found = Vec::new();
    let mut waiting = vec![(root.to_path_buf(), None::<PathBuf>, 0)];
    while let Some((folder, parent, depth)) = waiting.pop() {
        if stopped.load(Ordering::Relaxed) {
            return Vec::new();
        }
        let children: Vec<PathBuf> = folders::subfolders(&folder)
            .into_iter()
            .filter(|child| Some(child.as_path()) != moving)
            .collect();
        found.push(Destination {
            name: name_of(&folder),
            has_children: !children.is_empty(),
            parent,
            depth,
            path: folder.clone(),
        });
        waiting.extend(
            children
                .into_iter()
                .rev()
                .map(|child| (child, Some(folder.clone()), depth + 1)),
        );
    }
    found
}

/// A search lists every match flat; otherwise a folder shows once every folder above it
/// is open.
fn visible<'a>(
    nodes: &'a [Destination],
    query: &str,
    expanded: &HashSet<PathBuf>,
) -> Vec<&'a Destination> {
    let query = query.trim().to_lowercase();
    if !query.is_empty() {
        return nodes
            .iter()
            .filter(|node| node.name.to_lowercase().contains(&query))
            .collect();
    }
    let root = nodes.first().map(|node| node.path.as_path());
    nodes
        .iter()
        .filter(|node| {
            node.path
                .ancestors()
                .skip(1)
                .take_while(|above| root.is_some_and(|root| above.starts_with(root)))
                .all(|above| expanded.contains(above))
        })
        .collect()
}

fn move_into(folder: &Path, parent: &Path) -> io::Result<PathBuf> {
    let refused = |kind, reason: String| Err(io::Error::new(kind, reason));
    let Some(name) = folder.file_name() else {
        return refused(
            io::ErrorKind::InvalidInput,
            "that folder has no name".into(),
        );
    };
    if parent.starts_with(folder) {
        return refused(
            io::ErrorKind::InvalidInput,
            "a folder can't move into itself".into(),
        );
    }
    let target = parent.join(name);
    if target.symlink_metadata().is_ok() {
        return refused(
            io::ErrorKind::AlreadyExists,
            format!(
                "\u{201c}{}\u{201d} already exists there",
                name.to_string_lossy()
            ),
        );
    }
    fs::rename(folder, &target)?;
    Ok(target)
}

/// The walk for the tree; letting go of it stops the walk at the next folder.
struct Finding {
    stopped: Arc<AtomicBool>,
    _walk: Task<()>,
}

impl Drop for Finding {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}

struct Picker {
    nodes: Vec<Destination>,
    expanded: HashSet<PathBuf>,
    chosen: Option<PathBuf>,
    search: Entity<TextField>,
    _typed: Subscription,
}

enum Phase {
    Finding { _walk: Finding },
    Picking(Picker),
}

/// What the sheet finds a place for: `folder` itself, or the selected photos inside it.
pub(crate) struct FolderMoving {
    folder: PathBuf,
    photos: bool,
    phase: Phase,
}

impl Browser {
    pub(crate) fn begin_folder_move(
        &mut self,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(root) = self.tree.root_of(folder).filter(|root| root != folder) {
            self.find_destinations(folder, false, root, window, cx);
        }
    }

    /// The same sheet for the selected photos, which may land in any folder of their root.
    pub(crate) fn begin_photo_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let root = self.tree.root_of(&folder).unwrap_or_else(|| folder.clone());
        self.find_destinations(&folder, true, root, window, cx);
    }

    fn find_destinations(
        &mut self,
        folder: &Path,
        photos: bool,
        root: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = &self.grid_menu;
        if menu.changing_files() || menu.folders.asking() {
            return;
        }
        let stopped = Arc::new(AtomicBool::new(false));
        let found = cx.background_executor().spawn({
            let (moving, stopped) = ((!photos).then(|| folder.to_path_buf()), stopped.clone());
            async move { destinations(&root, moving.as_deref(), &stopped) }
        });
        let walk = cx.spawn_in(window, async move |this, cx| {
            let nodes = found.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(moving) = this.grid_menu.folders.moving.as_mut() else {
                    return;
                };
                let search = cx.new(|cx| {
                    TextField::new("Search folders\u{2026}", String::new(), &this.theme, cx)
                });
                search.update(cx, |search, cx| search.focus(window, cx));
                moving.phase = Phase::Picking(Picker {
                    nodes,
                    expanded: HashSet::new(),
                    chosen: None,
                    _typed: cx.observe(&search, |_, _, cx| cx.notify()),
                    search,
                });
                cx.notify();
            });
        });
        self.grid_menu.folders.moving = Some(FolderMoving {
            folder: folder.to_path_buf(),
            photos,
            phase: Phase::Finding {
                _walk: Finding {
                    stopped,
                    _walk: walk,
                },
            },
        });
        cx.notify();
    }

    /// Takes the sheet down and gives the keys back to the window. True when it was up.
    pub(crate) fn stop_folder_moving(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let stopped = self.grid_menu.folders.moving.take().is_some();
        if stopped {
            window.focus(&self.focus, cx);
            cx.notify();
        }
        stopped
    }

    fn confirm_folder_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = match self.grid_menu.folders.moving.as_ref() {
            Some(FolderMoving {
                folder,
                photos,
                phase: Phase::Picking(picker),
            }) => picker
                .chosen
                .clone()
                .map(|parent| (folder.clone(), *photos, parent)),
            _ => None,
        };
        let Some((folder, photos, parent)) = chosen else {
            return;
        };
        self.stop_folder_moving(window, cx);
        if photos {
            if folder != parent {
                self.relocate_chosen(crate::relocate::Transfer::Move, &parent, window, cx);
            }
            return;
        }
        if folder.parent() == Some(parent.as_path()) || self.grid_menu.changing_files() {
            return;
        }
        let saving = self
            .pending_writes
            .keys()
            .any(|sidecar| sidecar.starts_with(&folder));
        if saving {
            self.error = Some("These photos are still saving. Try again in a moment.".into());
            return;
        }
        self.grid_menu.folders.renaming = Some(cx.spawn_in(window, async move |this, cx| {
            let done = cx
                .background_executor()
                .spawn({
                    let (folder, parent) = (folder.clone(), parent.clone());
                    async move { move_into(&folder, &parent) }
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.grid_menu.folders.renaming = None;
                match done {
                    Ok(moved) => this.folder_moved(&folder, &moved, window, cx),
                    Err(error) => {
                        diag::log(format!("move {}: {error}", folder.display()));
                        this.error = Some(
                            format!(
                                "Couldn't move \u{201c}{}\u{201d}: {error}",
                                name_of(&folder)
                            )
                            .into(),
                        );
                    }
                }
                cx.notify();
            });
        }));
    }

    /// The tree follows the folder to its new parent, and so does the grid when it was
    /// showing the folder or anything inside it.
    fn folder_moved(
        &mut self,
        from: &Path,
        to: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.folder_renamed(from, to, window, cx);
        let parents: Vec<PathBuf> = [from.parent(), to.parent()]
            .into_iter()
            .flatten()
            .map(Path::to_path_buf)
            .collect();
        if let Some(open) = self.folder.clone().filter(|open| parents.contains(open)) {
            self.subfolders = folders::subfolders(&open);
        }
        if let Some(landed) = to.parent() {
            self.tree.expand(landed);
        }
        self.list_folders(parents, cx);
    }

    pub(crate) fn folder_moving_sheet(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let moving = self.grid_menu.folders.moving.as_ref()?;
        let theme = &self.theme;
        let browser = cx.entity().downgrade();
        let cancel = move |window: &mut Window, cx: &mut gpui::App| {
            let _ = browser.update(cx, |this, cx| {
                this.stop_folder_moving(window, cx);
            });
        };
        let picker = match &moving.phase {
            Phase::Picking(picker) => picker,
            Phase::Finding { .. } => {
                let stop: overlays::Chosen = Box::new(move |_, window, cx| cancel(window, cx));
                return Some(
                    overlays::sheet(
                        TITLE.into(),
                        "Finding folders\u{2026}".into(),
                        vec![overlays::sheet_button("Cancel", theme, stop)],
                        theme,
                        window,
                    )
                    .into_any_element(),
                );
            }
        };
        let query = picker.search.read(cx).text().to_owned();
        let searching = !query.trim().is_empty();
        let rows = visible(&picker.nodes, &query, &picker.expanded)
            .into_iter()
            .map(|node| {
                let open = picker.expanded.contains(&node.path);
                let chosen = picker.chosen.as_deref() == Some(node.path.as_path());
                let chevron = (node.has_children && !searching).then(|| {
                    let path = node.path.clone();
                    div()
                        .id(SharedString::from(format!(
                            "move-to-chevron:{}",
                            node.path.display()
                        )))
                        .role(Role::Button)
                        .aria_label(if open { "Collapse" } else { "Expand" })
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(picker) = this.folder_picker() {
                                if !picker.expanded.remove(&path) {
                                    picker.expanded.insert(path.clone());
                                }
                            }
                            cx.notify();
                        }))
                        .child(icon(
                            if open { "expand_more" } else { "chevron_right" },
                            16.0,
                            theme.ink_muted,
                        ))
                        .into_any_element()
                });
                let path = node.path.clone();
                let indent = if searching { 0 } else { node.depth };
                div()
                    .id(SharedString::from(format!(
                        "move-to:{}",
                        node.path.display()
                    )))
                    .role(Role::TreeItem)
                    .aria_label(node.name.clone())
                    .aria_selected(chosen)
                    .py(px(6.0))
                    .pl(px(8.0 + indent as f32 * ROW_INDENT))
                    .pr(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .rounded(px(theme::radius("control")))
                    .cursor_pointer()
                    .when(chosen, |row| row.bg(theme.float))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(picker) = this.folder_picker() {
                            picker.chosen = Some(path.clone());
                        }
                        cx.notify();
                    }))
                    .child(
                        chevron.unwrap_or_else(|| div().w(px(16.0)).flex_none().into_any_element()),
                    )
                    .child(icon("folder", 16.0, theme.ink_muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(14.0))
                            .child(node.name.clone()),
                    )
            });
        let tree = div()
            .id("move-to-tree")
            .role(Role::Tree)
            .aria_label("Folders")
            .max_h(px(TREE_HEIGHT))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .children(rows);
        let field = div()
            .flex()
            .flex_col()
            .gap(px(theme::space(1)))
            .child(picker.search.clone())
            .child(tree)
            .into_any_element();
        let asked = Dialog {
            title: TITLE.into(),
            message: SharedString::default(),
            field: Some(field),
            action: "Move".into(),
            destructive: false,
            enabled: picker.chosen.is_some(),
        };
        let browser = cx.entity().downgrade();
        Some(
            overlays::dialog(asked, theme, window, cancel, move |window, cx| {
                let _ = browser.update(cx, |this, cx| this.confirm_folder_move(window, cx));
            })
            .into_any_element(),
        )
    }

    fn folder_picker(&mut self) -> Option<&mut Picker> {
        match self.grid_menu.folders.moving.as_mut() {
            Some(FolderMoving {
                phase: Phase::Picking(picker),
                ..
            }) => Some(picker),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for folder in [
            "2024/spring",
            "2025/maui/day one",
            "2025/oahu",
            ".maple/trash",
        ] {
            fs::create_dir_all(root.path().join(folder)).unwrap();
        }
        root
    }

    fn names(nodes: &[&Destination]) -> Vec<String> {
        nodes.iter().map(|node| node.name.clone()).collect()
    }

    #[test]
    fn the_tree_lists_parents_first_and_leaves_out_the_moving_folder() {
        let root = library();
        let moving = root.path().join("2025/maui");
        let found = destinations(root.path(), Some(&moving), &AtomicBool::new(false));
        let listed: Vec<(String, usize, bool)> = found
            .iter()
            .skip(1)
            .map(|node| (node.name.clone(), node.depth, node.has_children))
            .collect();
        assert_eq!(found[0].path, root.path());
        assert_eq!(found[0].parent, None);
        assert_eq!(
            listed,
            [
                ("2024".to_owned(), 1, true),
                ("spring".to_owned(), 2, false),
                ("2025".to_owned(), 1, true),
                ("oahu".to_owned(), 2, false),
            ]
        );
    }

    #[test]
    fn a_stopped_walk_offers_nothing() {
        let root = library();
        let found = destinations(
            root.path(),
            Some(&root.path().join("2024")),
            &AtomicBool::new(true),
        );
        assert!(found.is_empty());
    }

    #[test]
    fn folders_show_only_under_open_parents_and_a_search_lists_matches_flat() {
        let root = library();
        let found = destinations(root.path(), None, &AtomicBool::new(false));
        let closed = visible(&found, "", &HashSet::new());
        assert_eq!(closed.len(), 1);
        let open: HashSet<PathBuf> = [root.path().to_path_buf(), root.path().join("2025")].into();
        assert_eq!(
            names(&visible(&found, "", &open))[1..],
            ["2024", "2025", "maui", "oahu"]
        );
        assert_eq!(
            names(&visible(&found, " DAY ", &HashSet::new())),
            ["day one"]
        );
    }

    #[test]
    fn a_folder_moves_with_what_is_inside_it() {
        let root = library();
        fs::write(root.path().join("2025/maui/day one/a.dng"), b"raw").unwrap();
        let moved = move_into(&root.path().join("2025/maui"), &root.path().join("2024")).unwrap();
        assert_eq!(moved, root.path().join("2024/maui"));
        assert_eq!(fs::read(moved.join("day one/a.dng")).unwrap(), b"raw");
        assert!(!root.path().join("2025/maui").exists());
    }

    #[test]
    fn a_taken_name_or_its_own_subtree_refuses_the_move() {
        let root = library();
        fs::create_dir_all(root.path().join("2024/maui")).unwrap();
        let maui = root.path().join("2025/maui");
        let taken = move_into(&maui, &root.path().join("2024")).unwrap_err();
        assert_eq!(taken.kind(), io::ErrorKind::AlreadyExists);
        let inside = move_into(&maui, &maui.join("day one")).unwrap_err();
        assert_eq!(inside.kind(), io::ErrorKind::InvalidInput);
        assert!(maui.join("day one").is_dir());
    }
}
