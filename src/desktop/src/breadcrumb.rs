//! The path line along the foot of the window in the Transit design: the camera and
//! "Photos", then the folders down to the open one, the photo while Preview shows it, and
//! "Editor" while it is being edited. Where you are is underlined in maple, and pressing
//! anything before it walks back there, which is how Preview and the editor are left.
//! Under the grid it is a row of its own; over a photo it floats, so the photo keeps the
//! whole window and stays where it is.
use std::path::{Path, PathBuf};

use gpui::{
    accesskit::Role, div, linear_color_stop, linear_gradient, prelude::*, px, AnyElement, App,
    ClickEvent, Context, Hsla, SharedString, Window,
};

use crate::{
    app::{Browser, Mode},
    icons::icon,
    theme::{self, ink_step},
};

pub(crate) const HEIGHT: f32 = 56.0;
const UNDERLINE: f32 = 2.0;
const CHEVRON: f32 = 14.0;
/// Narrower than this, a photo's path starts at its own folder.
const SHORT_BELOW: f32 = 760.0;
/// How far the shade behind the editor's path line reaches, and how dark it gets.
const SHADE: (f32, f32) = (112.0, 0.86);

type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The line's text colours: the theme's under the grid, the plate's over a photo.
#[derive(Clone, Copy)]
struct Inks {
    here: Hsla,
    before: Hsla,
}

fn chevron(inks: Inks) -> impl IntoElement {
    div()
        .flex_none()
        .child(icon("chevron_right", CHEVRON, inks.before))
}

/// A step before where you are: pressing it goes back there.
fn step(id: SharedString, name: String, press: Press, inks: Inks) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .role(Role::Link)
        .aria_label(SharedString::from(name.clone()))
        .h(px(HEIGHT))
        .min_w_0()
        .flex()
        .items_center()
        .text_color(inks.before)
        .hover(move |step| step.text_color(inks.here))
        .cursor_pointer()
        .on_click(press)
        .child(div().min_w_0().truncate().child(name))
}

impl Browser {
    /// Where you are, underlined.
    fn here(&self, name: String, inks: Inks) -> gpui::Stateful<gpui::Div> {
        div()
            .id("breadcrumb-here")
            .role(Role::Label)
            .aria_label(SharedString::from(name.clone()))
            .h(px(HEIGHT))
            .min_w_0()
            .flex()
            .items_center()
            .font_weight(gpui::FontWeight::BOLD)
            .text_color(inks.here)
            .border_b(px(UNDERLINE))
            .border_color(self.theme.marker)
            .child(div().min_w_0().truncate().child(name))
    }

    /// The path line under the grid.
    pub(crate) fn breadcrumb_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let inks = Inks {
            here: theme.ink,
            before: theme.ink_muted,
        };
        let toggle = if self.sidebar_visible {
            "Hide sidebar"
        } else {
            "Show sidebar"
        };
        let camera = self
            .camera(toggle, inks)
            .aria_expanded(self.sidebar_visible)
            .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)))
            .when(self.folder.is_none(), |toggle| toggle.child("Photos"));
        let here = self
            .folder
            .as_deref()
            .map(crate::folder_menu::name_of)
            .map(|name| self.here(name, inks).into_any_element());
        let chosen = self.inspected();
        let inspected = match (self.inspecting(), chosen.as_slice()) {
            (false, _) | (true, []) => None,
            (true, [one]) => self.photos.get(*one).map(|photo| photo.name.clone()),
            (true, several) => Some(format!("{} photos", several.len())),
        };
        let inspected =
            inspected.map(|name| div().text_color(inks.before).child(name).into_any_element());
        let steps = self
            .steps_above(inks, cx)
            .into_iter()
            .chain(here)
            .chain(inspected);
        self.line(camera, steps, inks)
            .flex_none()
            .bg(theme.base)
            .border_t_1()
            .border_color(theme.line)
    }

    /// The path line over a photo `width` points wide, in Preview and in the editor.
    pub(crate) fn photo_path_line(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let inks = Inks {
            here: theme.plate_ink,
            before: theme.plate_ink.opacity(ink_step("ink_2")),
        };
        let camera = self
            .camera("Back to photos", inks)
            .on_click(cx.listener(|this, _, window, cx| this.back_to_grid(window, cx)));
        let above = if width < SHORT_BELOW {
            Vec::new()
        } else {
            self.steps_above(inks, cx)
        };
        let folder = self.folder.as_deref().map(|folder| {
            step(
                "breadcrumb-folder".into(),
                crate::folder_menu::name_of(folder),
                Box::new(cx.listener(|this, _, window, cx| this.back_to_grid(window, cx))),
                inks,
            )
            .into_any_element()
        });
        let editing = self.mode == Mode::Edit;
        let name = self
            .selection
            .cursor()
            .and_then(|index| self.photos.get(index))
            .map(|photo| photo.name.clone());
        let photo = name.map(|name| {
            if editing {
                let leave = cx.listener(|this, _, window, cx| {
                    this.leave_editor(window, cx);
                });
                step("breadcrumb-photo".into(), name, Box::new(leave), inks).into_any_element()
            } else {
                self.here(name, inks).into_any_element()
            }
        });
        let editor = editing.then(|| {
            self.here("Editor".to_owned(), inks)
                .flex_none()
                .into_any_element()
        });
        let steps = above.into_iter().chain(folder).chain(photo).chain(editor);
        let shade = editing.then(|| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(SHADE.0))
                .bg(linear_gradient(
                    0.0,
                    linear_color_stop(theme.photo.opacity(SHADE.1), 0.0),
                    linear_color_stop(theme.photo.opacity(0.0), 1.0),
                ))
        });
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .children(shade)
            .child(self.line(camera, steps, inks).relative().occlude())
    }

    /// Leaves the photo for the folder it was opened from. The editor stays if its last
    /// save failed.
    fn back_to_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == Mode::Edit && !self.leave_editor(window, cx) {
            return;
        }
        self.show(Mode::Browse, cx);
    }

    fn camera(&self, label: &'static str, inks: Inks) -> gpui::Stateful<gpui::Div> {
        div()
            .id("sidebar-toggle")
            .role(Role::Button)
            .aria_label(label)
            .flex_none()
            .h(px(f32::from(raw_core::transit_tokens::TRANSIT_TARGET)))
            .flex()
            .items_center()
            .gap(px(theme::space(1)))
            .text_color(inks.before)
            .cursor_pointer()
            .child(icon("photo_camera", 18.0, inks.before))
    }

    fn line(
        &self,
        camera: gpui::Stateful<gpui::Div>,
        steps: impl Iterator<Item = AnyElement>,
        inks: Inks,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id("breadcrumb-bar")
            .role(Role::Navigation)
            .aria_label("Where you are")
            .h(px(HEIGHT))
            .px(px(theme::space(3)))
            .flex()
            .items_center()
            .gap(px(theme::space(1)))
            .text_size(px(f32::from(theme::type_role("callout").size)))
            .child(camera)
            .children(steps.enumerate().map(|(depth, step)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::space(1)))
                    .min_w_0()
                    .when(depth > 0, |crumb| crumb.child(chevron(inks)))
                    .child(step)
            }))
    }

    fn steps_above(&self, inks: Inks, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.folder
            .as_deref()
            .map(|folder| self.folders_above(folder))
            .unwrap_or_default()
            .into_iter()
            .map(|folder| {
                let id = SharedString::from(format!("breadcrumb:{}", folder.display()));
                let name = crate::folder_menu::name_of(&folder);
                let open = cx.listener(move |this, _, window, cx| this.open(&folder, window, cx));
                step(id, name, Box::new(open), inks).into_any_element()
            })
            .collect()
    }

    /// The folders between the saved folder holding `folder` and `folder` itself, from
    /// the top down, the saved folder included.
    fn folders_above(&self, folder: &Path) -> Vec<PathBuf> {
        let Some(root) = self.tree.root_of(folder) else {
            return Vec::new();
        };
        let upward: Vec<PathBuf> = folder
            .ancestors()
            .skip(1)
            .take_while(|parent| parent.starts_with(&root))
            .map(Path::to_path_buf)
            .collect();
        upward.into_iter().rev().collect()
    }
}
