//! The browser window, laid out as the Apple app's Mac browse screen: the folder sidebar,
//! then the toolbar, the filter chips and the photo grid (Browse), or the selected photo
//! filling the content area (Preview).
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
    commands::{
        MenuName, OpenFolder, Redo, ShowBrowse, ShowPreview, ShowSettings, ToggleSidebar, Undo,
    },
    culling::{self, Culling, Written},
    diag,
    elastic::Elastic,
    filter::GridFilter,
    fling::Fling,
    folders::FolderTree,
    glide::Glide,
    library::{self, Photo},
    pixels::{self, Pixels},
    preview::Viewer,
    probe::Probe,
    selection::{Extend, Selection},
    settings::{thumbnail_cache, SettingsStore},
    theme::Theme,
    tiles::{self, Tiles},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Browse,
    Preview,
    Edit,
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
    pub(crate) stack_pairs: bool,
    pub(crate) tile_size: crate::grid::TileSize,
    /// Fit each photo inside its square instead of filling (cropping) it.
    pub(crate) fit: bool,
    pub(crate) select_mode: bool,
    pub(crate) viewer: Viewer,
    pub(crate) editor: Option<crate::editor::Editor>,
    pub(crate) tiles: Option<Tiles>,
    pub(crate) scroll: UniformListScrollHandle,
    pub(crate) elastic: Elastic,
    pub(crate) glide: Glide,
    pub(crate) fling: Fling,
    pub(crate) columns: usize,
    pub(crate) selection: Selection,
    pub(crate) preview: Preview,
    pub(crate) probe: Option<Probe>,
    pub(crate) frame_visible: usize,
    pub(crate) frame_blank: usize,
    pub(crate) frame_failed: usize,
    pub(crate) mode: Mode,
    pub(crate) open_menu: Option<MenuName>,
    pub(crate) grid_menu: crate::context_menu::GridMenu,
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
    pub(crate) watch: Option<crate::folder_watch::Watch>,
    preview_task: Option<Task<()>>,
    culling_task: Option<Task<()>>,
    /// False while the folder's sidecars are still being read.
    pub(crate) culling_ready: bool,
    /// The folder's subfolders, shown as tiles above the photos as on the Mac.
    pub(crate) subfolders: Vec<PathBuf>,
    /// The folder a failed open was for, so the error banner's Retry can try it again.
    pub(crate) retry: Option<PathBuf>,
    _written_task: Task<()>,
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
        std::thread::spawn(crate::finder::clear_staged);
        window.focus(&focus, cx);
        // A compare key released over another application never reports its release.
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.compare(false, cx);
            }
        })
        .detach();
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
            match this.editor.as_mut().map(crate::editor::Editor::close) {
                Some(crate::editor::Closing::Queued) => {
                    diag::log("quit with an edit still being saved")
                }
                Some(crate::editor::Closing::Failed(error)) => {
                    diag::log(format!("quit with an edit that couldn't be saved: {error}"))
                }
                _ => {}
            }
            async {}
        })
        .detach();
        let saved = settings
            .as_ref()
            .map(SettingsStore::load)
            .unwrap_or_default();
        std::thread::spawn({
            let roots = saved.folders.clone();
            move || crate::maple_trash::sweep_all(&roots)
        });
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
            sidebar_visible: saved.sidebar_visible.unwrap_or(true),
            stack_pairs: saved.stack_raw_jpeg.unwrap_or(true),
            tile_size: crate::grid::TileSize::of(saved.thumbnail_size),
            fit: false,
            select_mode: false,
            viewer: Viewer::new(saved.preview_info_open.unwrap_or(true)),
            editor: None,
            tiles: None,
            scroll: UniformListScrollHandle::new(),
            elastic: Elastic::default(),
            glide: Glide::default(),
            fling: Fling::default(),
            columns: 1,
            selection: Selection::default(),
            preview: Preview::Empty,
            probe,
            frame_visible: 0,
            frame_blank: 0,
            frame_failed: 0,
            mode: Mode::Browse,
            open_menu: None,
            grid_menu: crate::context_menu::GridMenu::sorted(saved.grid_sort.as_deref()),
            culling: Vec::new(),
            writer: culling::Writer::start(done),
            pending_writes: HashMap::new(),
            changed_since_read: HashSet::new(),
            by_sidecar: HashMap::new(),
            settings: settings.map(Arc::new),
            pack: tiles::open_pack(thumbnail_cache()),
            frame_started: Instant::now(),
            wake_task: None,
            watch: None,
            preview_task: None,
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
        let photos: Arc<[Photo]> = match library::listing(folder, self.stack_pairs) {
            Ok(photos) => photos.into(),
            Err(error) => {
                diag::log(format!("open {}: {error}", folder.display()));
                self.error = Some(format!("Can't open {}: {error}", folder.display()).into());
                self.retry = Some(folder.to_path_buf());
                cx.notify();
                return;
            }
        };
        if self.editor.is_some() && !self.leave_editor(window, cx) {
            return;
        }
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
        self.follow_outside_renames(folder, window, cx);
        self.watch_folder(folder, window, cx);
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
        self.search_follows(folder, cx);
        self.sort_follows(cx);
        self.refilter();
        self.folder = Some(folder.to_path_buf());
        let name = folder.file_name().map_or_else(
            || folder.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        window.set_window_title(&format!("Library \u{2014} {name}"));
        self.selection.clear();
        self.preview = Preview::Empty;
        self.viewer.forget();
        self.mode = Mode::Browse;
        self.scroll = UniformListScrollHandle::new();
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
                culling::adopt_read(&mut this.culling, read, &this.changed_since_read);
                this.refilter();
                // A filtered grid was empty until now, so the cursor could not be scrolled to.
                if let Some(index) = this
                    .selection
                    .cursor()
                    .filter(|_| this.filter != GridFilter::All)
                {
                    this.scroll_to_photo(index);
                }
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

    pub(crate) fn release_folder(&mut self, window: &mut Window) {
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
            self.stop_photo_naming(window, cx);
            self.load_preview(index, window, cx);
        }
        self.scroll_to_photo(index);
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
        self.load_info(index, cx);
        let viewport = window.viewport_size();
        let edge = f32::from(viewport.width.max(viewport.height)) * window.scale_factor();
        let produced = cx
            .background_executor()
            .spawn(async move { pixels::produce(&photo, pixels::display_tier(edge)) });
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

    pub(crate) fn show(&mut self, mode: Mode, cx: &mut Context<Self>) {
        let mode = if self.selection.cursor().is_none() {
            Mode::Browse
        } else {
            mode
        };
        if mode == Mode::Browse {
            if let Some(index) = self.selection.cursor() {
                self.scroll_to_photo(index);
            }
        }
        self.switching_to(mode);
        let entering_preview = mode == Mode::Preview && self.mode != Mode::Preview;
        self.mode = mode;
        if let Some(index) = self.selection.cursor().filter(|_| entering_preview) {
            self.load_info(index, cx);
        }
        cx.notify();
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
                let _ = this.update_in(cx, |this, window, cx| this.pick(&folder, window, cx));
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
            .key_context(self.key_context(window, cx))
            .track_focus(&self.focus)
            .when(self.mode != Mode::Edit, |root| {
                root.map(|root| self.culling_actions(root, cx))
                    .map(|root| self.movement_actions(root, cx))
            })
            .on_action(cx.listener(|this, _: &ShowBrowse, window, cx| {
                if this.stop_photo_naming(window, cx)
                    || this.stop_photo_moving(window, cx)
                    || this.stop_folder_moving(window, cx)
                    || this.stop_batch_rename(window, cx)
                    || this.stop_export(window, cx)
                    || this.stop_pasting(window, cx)
                    || this.stop_white_balance_pick(cx)
                    || this.stop_trash_browser(cx)
                    || this.stop_preferences(cx)
                    || this.stop_keywords(window, cx)
                    || this.stop_search(window, cx)
                    || this.stop_presets(window, cx)
                    || this.stop_panorama(window, cx)
                {
                    return;
                }
                this.stop_naming(window, cx);
                this.close_menus();
                if this.mode == Mode::Edit {
                    this.leave_editor(window, cx);
                } else {
                    this.show(Mode::Browse, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &ShowPreview, _, cx| {
                if this.mode != Mode::Edit {
                    this.show(Mode::Preview, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
            .on_action(cx.listener(|this, _: &ShowSettings, _, cx| this.show_preferences(cx)))
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.undo_edit(cx)))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.redo_edit(cx)))
            .map(|root| self.compare_keys(root, cx))
            .map(|root| self.slider_keys(root, cx))
            .map(|root| self.drop_target(root, cx))
            .map(|root| self.drag_out(root, cx))
            .when(self.mode != Mode::Browse, |root| {
                self.zoom_actions(root, cx)
            })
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
            .when(self.sidebar_visible && self.mode == Mode::Browse, |root| {
                root.child(self.sidebar(cx))
            })
            .child(content)
            .map(|root| crate::window_controls::over(root, theme, window))
    }
}
