//! The browser window, laid out as the Apple app's Mac browse screen: the folder sidebar,
//! then the toolbar, the filter chips and the photo grid (Browse), or the selected photo
//! filling the content area beside the info inspector (Preview).
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use futures::StreamExt;
use gpui::{
    div, prelude::*, px, Context, FocusHandle, PathPromptOptions, RenderImage, SharedString, Task,
    UniformListScrollHandle, Window,
};
use maple_browse::thumb_pack::ThumbPack;

use crate::{
    commands::{MenuName, OpenFolder, ShowBrowse, ShowPreview, ToggleInfo, ToggleSidebar, CONTEXT},
    culling::{self, Culling, Written},
    diag,
    elastic::Elastic,
    filter::GridFilter,
    fling::Fling,
    folders::FolderTree,
    glide::Glide,
    info::Facts,
    library::{self, Photo},
    pixels::{self, Pixels},
    probe::Probe,
    selection::{Extend, Selection},
    settings::SettingsStore,
    stage::{display_tier, PreviewCanvas},
    theme::Theme,
    tiles::{self, Tiles},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Browse,
    Preview,
}

pub enum Preview {
    Empty,
    Loading(usize),
    Ready(usize, Pixels),
    Failed(usize, SharedString),
}

/// How long quitting waits for queued rating and label writes to reach disk.
const QUIT_WRITE_LIMIT: Duration = Duration::from_secs(3);

pub struct Browser {
    pub(crate) theme: Theme,
    pub(crate) focus: FocusHandle,
    pub(crate) folder: Option<PathBuf>,
    /// What went wrong last, shown in a banner above the grid until the next folder opens.
    pub(crate) error: Option<SharedString>,
    pub(crate) photos: Arc<[Photo]>,
    /// The photo indices the grid shows under the current filter, in folder order.
    pub(crate) shown: Arc<[usize]>,
    pub(crate) filter: GridFilter,
    /// Sidecars saved since the folder was listed, so the Edited filter counts them.
    pub(crate) written_sidecars: HashSet<PathBuf>,
    pub(crate) tree: FolderTree,
    pub(crate) sidebar_visible: bool,
    /// Fit each photo inside its square instead of filling (cropping) it.
    pub(crate) fit: bool,
    pub(crate) select_mode: bool,
    pub(crate) tiles: Option<Tiles>,
    pub(crate) scroll: UniformListScrollHandle,
    pub(crate) elastic: Elastic,
    pub(crate) glide: Glide,
    pub(crate) fling: Fling,
    pub(crate) columns: usize,
    pub(crate) selection: Selection,
    pub(crate) preview: Preview,
    /// The cursor photo's headers, tagged with its photo.
    pub(crate) facts: Option<(usize, Arc<Facts>)>,
    /// Preview's info inspector is open; remembered across launches like the Mac's.
    pub(crate) info_open: bool,
    /// Preview's rail lists names instead of thumbnails.
    pub(crate) rail_list: bool,
    pub(crate) rail_scroll: UniformListScrollHandle,
    pub(crate) canvas: PreviewCanvas,
    pub(crate) probe: Option<Probe>,
    pub(crate) frame_visible: usize,
    pub(crate) frame_blank: usize,
    pub(crate) frame_failed: usize,
    pub(crate) mode: Mode,
    pub(crate) open_menu: Option<MenuName>,
    pub(crate) culling: Vec<Culling>,
    pub(crate) writer: culling::Writer,
    pub(crate) pending_writes: HashMap<PathBuf, usize>,
    /// Photos changed since the folder's sidecars started loading, which that load
    /// must not overwrite with what it read before the change.
    pub(crate) changed_since_read: HashSet<usize>,
    /// Which photos each sidecar backs (a RAW and its JPEG share one), built once per folder.
    pub(crate) by_sidecar: HashMap<PathBuf, Vec<usize>>,
    pub(crate) settings: Option<Arc<SettingsStore>>,
    pack: Option<Arc<Mutex<ThumbPack>>>,
    pub(crate) frame_started: Instant,
    wake_task: Option<Task<()>>,
    preview_task: Option<Task<()>>,
    pub(crate) facts_task: Option<Task<()>>,
    culling_task: Option<Task<()>>,
    /// False while the folder's sidecars are still being read.
    pub(crate) culling_ready: bool,
    /// The folder's subfolders, shown as tiles above the photos as on the Mac.
    pub(crate) subfolders: Vec<PathBuf>,
    /// The folder a failed open was for, so the error banner's Retry can try it again.
    pub(crate) retry: Option<PathBuf>,
    _written_task: Task<()>,
}

/// Maple's per-user cache folder: thumbnails and the diagnostic log live here.
pub fn cache_folder() -> Option<PathBuf> {
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        home().map(|home| home.join("Library/Caches"))
    } else if cfg!(target_os = "windows") {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| home().map(|home| home.join(".cache")))
    };
    base.map(|base| base.join("Maple"))
}

/// `MAPLE_THUMB_CACHE` overrides the per-user cache folder, so a benchmark can start cold.
fn thumbnail_cache() -> Option<PathBuf> {
    std::env::var_os("MAPLE_THUMB_CACHE")
        .map(PathBuf::from)
        .or_else(|| cache_folder().map(|folder| folder.join("desktop-thumbs")))
}

fn workers() -> usize {
    std::thread::available_parallelism().map_or(4, |count| count.get().clamp(2, 8))
}

impl Browser {
    pub fn new(
        probe: Option<Probe>,
        settings: Option<SettingsStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let (done, mut written) = futures::channel::mpsc::unbounded::<Written>();
        let written_task = cx.spawn_in(window, async move |this, cx| {
            while let Some(written) = written.next().await {
                if this
                    .update(cx, |this, cx| this.adopt_written(written, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        cx.on_app_quit(|this, _| {
            if !this.writer.drain(QUIT_WRITE_LIMIT) {
                diag::log("quit with sidecar writes still queued");
            }
            async {}
        })
        .detach();
        let saved = settings
            .as_ref()
            .map(SettingsStore::load)
            .unwrap_or_default();
        Self {
            theme: Theme::dark(),
            focus,
            folder: None,
            error: None,
            photos: Arc::from(Vec::new()),
            shown: Arc::from(Vec::new()),
            filter: saved
                .grid_filter
                .as_deref()
                .and_then(GridFilter::from_key)
                .unwrap_or_default(),
            written_sidecars: HashSet::new(),
            tree: FolderTree::with_roots(saved.folders),
            sidebar_visible: true,
            fit: false,
            select_mode: false,
            tiles: None,
            scroll: UniformListScrollHandle::new(),
            elastic: Elastic::default(),
            glide: Glide::default(),
            fling: Fling::default(),
            columns: 1,
            selection: Selection::default(),
            preview: Preview::Empty,
            facts: None,
            info_open: settings
                .as_ref()
                .and_then(|settings| settings.load().preview_info_open)
                .unwrap_or(true),
            rail_list: false,
            rail_scroll: UniformListScrollHandle::new(),
            canvas: PreviewCanvas::default(),
            probe,
            frame_visible: 0,
            frame_blank: 0,
            frame_failed: 0,
            mode: Mode::Browse,
            open_menu: None,
            culling: Vec::new(),
            writer: culling::Writer::start(done),
            pending_writes: HashMap::new(),
            changed_since_read: HashSet::new(),
            by_sidecar: HashMap::new(),
            settings: settings.map(Arc::new),
            pack: tiles::open_pack(thumbnail_cache()),
            frame_started: Instant::now(),
            wake_task: None,
            preview_task: None,
            facts_task: None,
            culling_task: None,
            culling_ready: false,
            subfolders: Vec::new(),
            retry: None,
            _written_task: written_task,
        }
    }

    /// The folder the last session had open, if it still exists.
    pub fn last_folder(&self) -> Option<PathBuf> {
        self.settings
            .as_ref()?
            .load()
            .last_folder
            .filter(|folder| folder.is_dir())
    }

    pub fn open(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let started = Instant::now();
        let photos: Arc<[Photo]> = match library::scan(folder) {
            Ok(photos) => photos.into(),
            Err(error) => {
                diag::log(format!("open {}: {error}", folder.display()));
                self.error = Some(format!("Can't open {}: {error}", folder.display()).into());
                self.retry = Some(folder.to_path_buf());
                cx.notify();
                return;
            }
        };
        self.release_folder(window);
        let (wake, mut woken) = futures::channel::mpsc::unbounded::<()>();
        self.tiles = Some(Tiles::new(
            photos.clone(),
            workers(),
            self.pack.clone(),
            move || {
                let _ = wake.unbounded_send(());
            },
        ));
        self.wake_task = Some(cx.spawn_in(window, async move |this, cx| {
            while woken.next().await.is_some() {
                while woken.try_recv().is_ok() {}
                let settled = this.update_in(cx, |this, window, cx| this.settle(window, cx));
                if settled.is_err() {
                    break;
                }
            }
        }));
        self.error = None;
        self.retry = None;
        self.subfolders = crate::folders::subfolders(folder);
        self.read_culling(photos.clone(), window, cx);
        self.remember(folder, cx);
        self.show_in_tree(folder, cx);
        self.by_sidecar = photos
            .iter()
            .enumerate()
            .filter_map(|(index, photo)| Some((photo.sidecar_target()?, index)))
            .fold(HashMap::new(), |mut by_sidecar, (sidecar, index)| {
                by_sidecar
                    .entry(sidecar)
                    .or_insert_with(Vec::new)
                    .push(index);
                by_sidecar
            });
        self.photos = photos;
        self.written_sidecars.clear();
        self.refilter();
        self.folder = Some(folder.to_path_buf());
        let name = folder.file_name().map_or_else(
            || folder.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        window.set_window_title(&format!("Library \u{2014} {name}"));
        self.selection.clear();
        self.preview = Preview::Empty;
        self.facts = None;
        self.mode = Mode::Browse;
        self.scroll = UniformListScrollHandle::new();
        self.rail_scroll = UniformListScrollHandle::new();
        self.elastic.reset();
        self.glide.cancel();
        self.fling.cancel();
        if let Some(probe) = self.probe.as_mut() {
            probe.folder_opened(started.elapsed());
        }
        cx.notify();
    }

    fn read_culling(&mut self, photos: Arc<[Photo]>, window: &mut Window, cx: &mut Context<Self>) {
        self.culling = vec![Culling::default(); photos.len()];
        self.culling_ready = false;
        self.changed_since_read.clear();
        let read = cx
            .background_executor()
            .spawn(async move { culling::read_all(&photos) });
        self.culling_task = Some(cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                if read.len() != this.photos.len() {
                    return;
                }
                this.culling_ready = true;
                for (index, culling) in read.into_iter().enumerate() {
                    if !this.changed_since_read.contains(&index) {
                        this.culling[index] = culling;
                    }
                }
                this.refilter();
                cx.notify();
            });
        }));
    }

    fn remember(&self, folder: &Path, cx: &mut Context<Self>) {
        let Some(settings) = self.settings.clone() else {
            return;
        };
        let folder = folder.to_path_buf();
        cx.background_executor()
            .spawn(async move {
                if let Err(error) = settings.update(|settings| settings.last_folder = Some(folder))
                {
                    diag::log(format!("settings: {error}"));
                }
            })
            .detach();
    }

    /// Saved inline: the write is a few bytes, and two quick adds must land in order.
    pub(crate) fn save_roots(&self) {
        let Some(settings) = self.settings.as_ref() else {
            return;
        };
        let roots = self.tree.roots().to_vec();
        if let Err(error) = settings.update(|settings| settings.folders = roots) {
            diag::log(format!("settings: {error}"));
        }
    }

    pub(crate) fn scroll_to_photo(&self, index: usize) {
        if let Some(position) = self.position_of(index) {
            self.scroll.scroll_to_item(
                position / self.columns.max(1),
                gpui::ScrollStrategy::Nearest,
            );
        }
    }

    fn release_folder(&mut self, window: &mut Window) {
        if let Some(tiles) = self.tiles.take() {
            free(window, tiles.release());
        }
        if let Preview::Ready(_, previous) = std::mem::replace(&mut self.preview, Preview::Empty) {
            free(window, [previous.image]);
        }
    }

    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let evicted = self.tiles.as_mut().map(Tiles::settle).unwrap_or_default();
        free(window, evicted);
        cx.notify();
    }

    pub fn select(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.choose(index, Extend::Replace, window, cx);
    }

    pub(crate) fn choose(
        &mut self,
        index: usize,
        extend: Extend,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if index >= self.photos.len() {
            return;
        }
        let moved = self.selection.cursor() != Some(index);
        let shown = self.shown.clone();
        self.selection.choose(index, extend, &shown);
        if moved {
            self.load_preview(index, window, cx);
        }
        self.scroll_to_photo(index);
        self.rail_scroll.scroll_to_item(
            self.position_of(index).unwrap_or(0),
            gpui::ScrollStrategy::Nearest,
        );
        cx.notify();
    }

    pub(crate) fn load_preview(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(photo) = self.photos.get(index).cloned() else {
            return;
        };
        if let Preview::Ready(_, previous) =
            std::mem::replace(&mut self.preview, Preview::Loading(index))
        {
            free(window, [previous.image]);
        }
        self.load_facts(index, &photo, window, cx);
        self.canvas.reset(window);
        let viewport = window.viewport_size();
        let edge =
            display_tier(f32::from(viewport.width.max(viewport.height)) * window.scale_factor());
        let produced = cx
            .background_executor()
            .spawn(async move { pixels::produce(&photo, edge) });
        self.preview_task = Some(cx.spawn_in(window, async move |this, cx| {
            let produced = produced.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.selection.cursor() != Some(index) {
                    if let Ok(pixels) = produced {
                        free(window, [pixels.image]);
                    }
                    return;
                }
                this.preview = match produced {
                    Ok(pixels) => Preview::Ready(index, pixels),
                    Err(error) => Preview::Failed(index, error.into()),
                };
                cx.notify();
            });
        }));
    }

    pub(crate) fn step(
        &mut self,
        delta: isize,
        extend: Extend,
        wrap: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(next) = next_position(&self.shown, self.selection.cursor(), delta, wrap) else {
            return;
        };
        self.choose(self.shown[next], extend, window, cx);
    }

    fn prompt_for_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            if let Some(folder) = paths.into_iter().next() {
                let _ = this.update_in(cx, |this, window, cx| this.open(&folder, window, cx));
            }
        })
        .detach();
    }
}

pub fn free(window: &mut Window, images: impl IntoIterator<Item = Arc<RenderImage>>) {
    for image in images {
        let _ = window.drop_image(image);
    }
}

impl Render for Browser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frame_started = Instant::now();
        let content = self.content(window, cx);
        let theme = &self.theme;
        div()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .map(|root| self.culling_actions(root, cx))
            .map(|root| self.movement_actions(root, cx))
            .map(|root| self.zoom_actions(root, cx))
            .on_action(cx.listener(|this, _: &ShowBrowse, _, cx| {
                this.open_menu = None;
                this.show(Mode::Browse, cx)
            }))
            .on_action(cx.listener(|this, _: &ShowPreview, _, cx| this.show(Mode::Preview, cx)))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
            .on_action(cx.listener(|this, _: &ToggleInfo, _, cx| this.toggle_info(cx)))
            .on_action(
                cx.listener(|this, _: &OpenFolder, window, cx| this.prompt_for_folder(window, cx)),
            )
            .size_full()
            .flex()
            .flex_row()
            .bg(theme.base)
            .text_color(theme.ink)
            .font_family("Lato")
            .text_size(px(13.0))
            .when(self.sidebar_visible, |root| root.child(self.sidebar(cx)))
            .child(content)
    }
}

/// Where a step of `delta` from the photo `cursor` lands in `shown`, the grid's order.
/// A cursor the filter now hides still has a place between its neighbours, so unflagging
/// under Picks moves on rather than back to the start.
pub(crate) fn next_position(
    shown: &[usize],
    cursor: Option<usize>,
    delta: isize,
    wrap: bool,
) -> Option<usize> {
    let last = shown.len().checked_sub(1)?;
    let Some(cursor) = cursor else {
        return Some(0);
    };
    let target = match shown.binary_search(&cursor) {
        Ok(position) => position as isize + delta,
        Err(after) if delta > 0 => after as isize + delta - 1,
        Err(after) => after as isize + delta,
    };
    Some(match (wrap, target) {
        (true, target) if target < 0 => last,
        (true, target) if target > last as isize => 0,
        (_, target) => target.clamp(0, last as isize) as usize,
    })
}

#[cfg(test)]
mod tests {
    use super::next_position;

    #[test]
    fn steps_follow_the_grid_and_wrap_only_when_asked() {
        let shown = [1, 4, 6, 9];
        assert_eq!(next_position(&shown, None, 1, true), Some(0));
        assert_eq!(next_position(&shown, Some(4), 1, false), Some(2));
        assert_eq!(next_position(&shown, Some(9), 1, true), Some(0));
        assert_eq!(next_position(&shown, Some(1), -1, true), Some(3));
        assert_eq!(next_position(&shown, Some(9), 4, false), Some(3));
        assert_eq!(next_position(&shown, Some(5), 1, false), Some(2));
        assert_eq!(next_position(&shown, Some(5), -1, false), Some(1));
        assert_eq!(next_position(&[], Some(5), 1, true), None);
    }
}
