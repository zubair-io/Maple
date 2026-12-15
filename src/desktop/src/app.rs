//! The browser window: a toolbar, then the photo grid with a preview pane (Browse) or
//! the selected photo filling the window (Preview).
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Instant,
};

use futures::StreamExt;
use gpui::{
    div, prelude::*, px, Context, FocusHandle, PathPromptOptions, RenderImage, SharedString, Task,
    UniformListScrollHandle, Window,
};
use maple_browse::thumb_pack::ThumbPack;

use crate::{
    commands::{
        MenuName, NextPhoto, OpenFolder, PreviousPhoto, RowDown, RowUp, ShowBrowse, ShowPreview,
        CONTEXT,
    },
    culling::{self, Culling},
    diag,
    elastic::Elastic,
    fling::Fling,
    glide::Glide,
    library::{self, Photo},
    pixels::{self, Pixels},
    probe::Probe,
    settings::SettingsStore,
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

pub struct Browser {
    pub(crate) theme: Theme,
    pub(crate) focus: FocusHandle,
    pub(crate) folder: Option<PathBuf>,
    pub(crate) status: SharedString,
    pub(crate) photos: Arc<[Photo]>,
    pub(crate) tiles: Option<Tiles>,
    pub(crate) scroll: UniformListScrollHandle,
    pub(crate) elastic: Elastic,
    pub(crate) glide: Glide,
    pub(crate) fling: Fling,
    pub(crate) columns: usize,
    pub(crate) selected: Option<usize>,
    pub(crate) preview: Preview,
    pub(crate) probe: Option<Probe>,
    pub(crate) frame_visible: usize,
    pub(crate) frame_blank: usize,
    pub(crate) frame_failed: usize,
    pub(crate) mode: Mode,
    pub(crate) open_menu: Option<MenuName>,
    pub(crate) culling: Arc<[Culling]>,
    settings: Option<Arc<SettingsStore>>,
    pack: Option<Arc<Mutex<ThumbPack>>>,
    pub(crate) frame_started: Instant,
    wake_task: Option<Task<()>>,
    preview_task: Option<Task<()>>,
    culling_task: Option<Task<()>>,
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
        Self {
            theme: Theme::dark(),
            focus,
            folder: None,
            status: "Open a folder to browse its photos".into(),
            photos: Arc::from(Vec::new()),
            tiles: None,
            scroll: UniformListScrollHandle::new(),
            elastic: Elastic::default(),
            glide: Glide::default(),
            fling: Fling::default(),
            columns: 1,
            selected: None,
            preview: Preview::Empty,
            probe,
            frame_visible: 0,
            frame_blank: 0,
            frame_failed: 0,
            mode: Mode::Browse,
            open_menu: None,
            culling: Arc::from(Vec::new()),
            settings: settings.map(Arc::new),
            pack: tiles::open_pack(thumbnail_cache()),
            frame_started: Instant::now(),
            wake_task: None,
            preview_task: None,
            culling_task: None,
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
                self.status = format!("Can't open {}: {error}", folder.display()).into();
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
        self.status = format!("{} photos", photos.len()).into();
        self.read_culling(photos.clone(), window, cx);
        self.remember(folder, cx);
        self.photos = photos;
        self.folder = Some(folder.to_path_buf());
        self.selected = None;
        self.preview = Preview::Empty;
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
        self.culling = Arc::from(Vec::new());
        let read = cx
            .background_executor()
            .spawn(async move { culling::read_all(&photos) });
        self.culling_task = Some(cx.spawn_in(window, async move |this, cx| {
            let read: Arc<[Culling]> = read.await.into();
            let _ = this.update(cx, |this, cx| {
                if read.len() == this.photos.len() {
                    this.culling = read;
                    cx.notify();
                }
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
        let Some(photo) = self.photos.get(index).cloned() else {
            return;
        };
        if self.selected == Some(index) {
            return;
        }
        self.selected = Some(index);
        if let Preview::Ready(_, previous) =
            std::mem::replace(&mut self.preview, Preview::Loading(index))
        {
            free(window, [previous.image]);
        }
        let produced = cx
            .background_executor()
            .spawn(async move { pixels::produce(&photo, pixels::PREVIEW_EDGE) });
        self.preview_task = Some(cx.spawn_in(window, async move |this, cx| {
            let produced = produced.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.selected != Some(index) {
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
        self.scroll
            .scroll_to_item(index / self.columns.max(1), gpui::ScrollStrategy::Nearest);
        cx.notify();
    }

    pub(crate) fn show(&mut self, mode: Mode, cx: &mut Context<Self>) {
        let mode = if self.selected.is_none() {
            Mode::Browse
        } else {
            mode
        };
        if mode == Mode::Browse {
            if let Some(index) = self.selected {
                self.scroll
                    .scroll_to_item(index / self.columns.max(1), gpui::ScrollStrategy::Nearest);
            }
        }
        self.mode = mode;
        cx.notify();
    }

    fn step(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let last = self.photos.len().saturating_sub(1);
        let next = self
            .selected
            .map_or(0, |index| index.saturating_add_signed(delta).min(last));
        self.select(next, window, cx);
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
        let body = match self.mode {
            Mode::Browse => div()
                .flex()
                .flex_row()
                .flex_1()
                .min_h_0()
                .child(self.grid(window, cx))
                .child(self.preview_pane())
                .into_any_element(),
            Mode::Preview => self.preview_full().into_any_element(),
        };
        let theme = &self.theme;
        div()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &PreviousPhoto, window, cx| this.step(-1, window, cx)))
            .on_action(cx.listener(|this, _: &NextPhoto, window, cx| this.step(1, window, cx)))
            .on_action(cx.listener(|this, _: &RowUp, window, cx| {
                let columns = this.row_step();
                this.step(-columns, window, cx)
            }))
            .on_action(cx.listener(|this, _: &RowDown, window, cx| {
                let columns = this.row_step();
                this.step(columns, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ShowBrowse, _, cx| {
                this.open_menu = None;
                this.show(Mode::Browse, cx)
            }))
            .on_action(cx.listener(|this, _: &ShowPreview, _, cx| this.show(Mode::Preview, cx)))
            .on_action(
                cx.listener(|this, _: &OpenFolder, window, cx| this.prompt_for_folder(window, cx)),
            )
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.base)
            .text_color(theme.ink)
            .font_family("Lato")
            .text_size(px(15.0))
            .child(self.toolbar(cx))
            .child(body)
    }
}

impl Browser {
    /// Up and Down move a row in the grid and one photo in Preview, where there are no rows.
    fn row_step(&self) -> isize {
        match self.mode {
            Mode::Browse => self.columns as isize,
            Mode::Preview => 1,
        }
    }
}
