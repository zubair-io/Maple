//! Seam regions on the panorama preview, as the WinUI and Mac merge sheets author them:
//! a rectangle dragged over the preview says where one frame must be used or avoided.
//! Regions are measured in the pixels of the preview they were drawn on, and the merge
//! scales them onto its own canvas.
use std::{cell::RefCell, path::PathBuf, rc::Rc};

use gpui::{
    AppContext, Bounds, Context, Entity, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point,
};
use maple_pano::{
    seam::{SeamConstraintCanvas, SeamConstraintsRequest, SeamRegion, SeamRegionKind},
    stitch::StrategyRequest,
};

use super::{Merging, Shown};
use crate::{app::Browser, panorama::Choices, text_field::TextField, theme::Theme};

mod view;

/// A drag shorter than this, either way, is a click and draws nothing.
const SMALLEST_DRAG: f32 = 4.0;
const TILE_REASON: &str =
    "Seam regions are not supported for Tile. Choose Rotation, or Auto for a rotation panorama.";
const WAIT_REASON: &str = "Build a preview with these options to draw seam regions on it.";
const MOVED_REASON: &str = "The preview's shape changed, so the seam regions were cleared.";
const INVALID_NUMBERS: &str = "Enter X, Y, width and height as whole preview pixels.";
const INVALID_REGION: &str = "Enter a rectangle wholly inside the preview.";
const TYPED: [&str; 4] = ["X", "Y", "Width", "Height"];

#[derive(Default)]
pub(super) struct Seams {
    excluding: bool,
    frame: usize,
    regions: Vec<SeamRegion>,
    /// The preview the regions were drawn on.
    canvas: (u32, u32),
    drawing: Option<(Point<Pixels>, Point<Pixels>)>,
    place: Rc<RefCell<Option<Bounds<Pixels>>>>,
    note: Option<&'static str>,
    /// X, Y, width and height typed instead of dragged.
    typed: Option<[Entity<TextField>; 4]>,
}

impl Seams {
    pub(super) fn new(theme: &Theme, cx: &mut Context<Browser>) -> Self {
        let typed = TYPED.map(|label| cx.new(|cx| TextField::new(label, String::new(), theme, cx)));
        Self {
            typed: Some(typed),
            ..Self::default()
        }
    }

    /// Keeps a rectangle of a preview of `size` pixels for the chosen frame, and says it.
    fn add(&mut self, (x, y, width, height): (u32, u32, u32, u32), size: (u32, u32)) -> String {
        self.canvas = size;
        self.note = None;
        let region = SeamRegion {
            kind: self.kind(),
            frame: self.frame,
            x,
            y,
            width,
            height,
        };
        self.regions.push(region);
        described(self.regions.len() - 1, &region)
    }

    pub(super) fn regions(&self) -> &[SeamRegion] {
        &self.regions
    }

    pub(super) fn request(&self) -> Option<SeamConstraintsRequest> {
        (!self.regions.is_empty()).then(|| SeamConstraintsRequest {
            version: SeamConstraintsRequest::VERSION,
            canvas: SeamConstraintCanvas {
                width: self.canvas.0,
                height: self.canvas.1,
            },
            regions: self.regions.clone(),
        })
    }

    pub(super) fn clear(&mut self) {
        self.regions.clear();
        self.drawing = None;
        self.note = None;
    }

    /// Regions only mean something on the canvas they were drawn on.
    pub(super) fn follow_preview(&mut self, size: (u32, u32)) {
        if !self.regions.is_empty() && self.canvas != size {
            self.clear();
            self.note = Some(MOVED_REASON);
        }
    }

    fn kind(&self) -> SeamRegionKind {
        if self.excluding {
            SeamRegionKind::Exclude
        } else {
            SeamRegionKind::Include
        }
    }
}

/// Why regions cannot be drawn now, if they cannot.
fn refusal(shown: Option<&Shown>, choices: Choices) -> Option<&'static str> {
    let current = shown.filter(|shown| shown.choices == choices);
    if choices.strategy == StrategyRequest::Tile || current.is_some_and(|shown| shown.tile) {
        return Some(TILE_REASON);
    }
    current.is_none().then_some(WAIT_REASON)
}

/// The whole preview pixels a drag from `from` to `to` covers on a preview of `canvas`
/// pixels drawn at `bounds`; nothing for a click or a drag wholly off the picture.
fn dragged(
    bounds: Bounds<Pixels>,
    from: Point<Pixels>,
    to: Point<Pixels>,
    canvas: (u32, u32),
) -> Option<(u32, u32, u32, u32)> {
    let (wide, tall) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    if wide <= 0.0 || tall <= 0.0 {
        return None;
    }
    let across = |point: Point<Pixels>| f32::from(point.x - bounds.origin.x).clamp(0.0, wide);
    let down = |point: Point<Pixels>| f32::from(point.y - bounds.origin.y).clamp(0.0, tall);
    let (left, right) = (across(from).min(across(to)), across(from).max(across(to)));
    let (top, bottom) = (down(from).min(down(to)), down(from).max(down(to)));
    if right - left < SMALLEST_DRAG || bottom - top < SMALLEST_DRAG {
        return None;
    }
    let scaled = |value: f32, room: f32, pixels: u32| {
        ((value / room * pixels as f32).round() as u32).min(pixels)
    };
    let (x, y) = (scaled(left, wide, canvas.0), scaled(top, tall, canvas.1));
    let (width, height) = (
        scaled(right, wide, canvas.0) - x,
        scaled(bottom, tall, canvas.1) - y,
    );
    (width > 0 && height > 0).then_some((x, y, width, height))
}

/// The rectangle four typed numbers name on a preview of `canvas` pixels.
fn typed(texts: [&str; 4], canvas: (u32, u32)) -> Result<(u32, u32, u32, u32), &'static str> {
    let [x, y, width, height] = texts.map(|text| text.trim().parse::<u32>().ok());
    let (Some(x), Some(y), Some(width), Some(height)) = (x, y, width, height) else {
        return Err(INVALID_NUMBERS);
    };
    let inside = |start: u32, extent: u32, room: u32| {
        extent > 0 && start.checked_add(extent).is_some_and(|end| end <= room)
    };
    if inside(x, width, canvas.0) && inside(y, height, canvas.1) {
        Ok((x, y, width, height))
    } else {
        Err(INVALID_REGION)
    }
}

fn described(index: usize, region: &SeamRegion) -> String {
    let kind = match region.kind {
        SeamRegionKind::Include => "Include",
        SeamRegionKind::Exclude => "Exclude",
    };
    format!(
        "{}. {kind} frame {}: X {}, Y {}, {} \u{00d7} {}",
        index + 1,
        region.frame + 1,
        region.x,
        region.y,
        region.width,
        region.height
    )
}

fn frame_line(frames: &[PathBuf], frame: usize) -> String {
    let name = frames
        .get(frame)
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!("Frame {} of {}: {name}", frame + 1, frames.len())
}

impl Browser {
    fn seams(&mut self) -> Option<&mut Merging> {
        self.grid_menu.panorama.as_mut().filter(|it| !it.busy())
    }

    fn begin_seam(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if let Some(merging) = self.seams() {
            if refusal(merging.preview.as_ref(), merging.choices).is_none() {
                merging.seams.drawing = Some((event.position, event.position));
                cx.notify();
            }
        }
    }

    fn stretch_seam(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(drawing) = self.seams().and_then(|it| it.seams.drawing.as_mut()) else {
            return;
        };
        if event.pressed_button == Some(MouseButton::Left) {
            drawing.1 = event.position;
            cx.notify();
        }
    }

    fn end_seam(&mut self, cx: &mut Context<Self>) {
        let Some(merging) = self.seams() else {
            return;
        };
        let size = merging.preview.as_ref().map(|shown| shown.size);
        let seams = &mut merging.seams;
        let Some((from, to)) = seams.drawing.take() else {
            return;
        };
        let place = *seams.place.borrow();
        let drawn = place
            .zip(size)
            .and_then(|(bounds, size)| Some((dragged(bounds, from, to, size)?, size)));
        if let Some((rectangle, size)) = drawn {
            let said = seams.add(rectangle, size);
            self.announce(format!("Seam region added: {said}"));
        }
        cx.notify();
    }

    fn add_typed_seam(&mut self, cx: &mut Context<Self>) {
        let Some(merging) = self.seams() else {
            return;
        };
        let size = merging.preview.as_ref().map(|shown| shown.size);
        let closed = refusal(merging.preview.as_ref(), merging.choices);
        let seams = &mut merging.seams;
        let (Some(fields), Some(size), None) = (seams.typed.as_ref(), size, closed) else {
            return;
        };
        let texts = fields
            .each_ref()
            .map(|field| field.read(cx).text().to_owned());
        let said = match typed(texts.each_ref().map(String::as_str), size) {
            Ok(rectangle) => Some(seams.add(rectangle, size)),
            Err(reason) => {
                seams.note = Some(reason);
                None
            }
        };
        if let Some(said) = said {
            self.announce(format!("Seam region added: {said}"));
        }
        cx.notify();
    }

    fn change_seams(&mut self, change: impl FnOnce(&mut Seams, usize), cx: &mut Context<Self>) {
        if let Some(merging) = self.seams() {
            change(&mut merging.seams, merging.frames.len());
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size, Bounds};
    use maple_pano::seam::{SeamRegion, SeamRegionKind};

    use super::{described, dragged, typed, Seams, INVALID_NUMBERS, INVALID_REGION, MOVED_REASON};

    fn place() -> Bounds<gpui::Pixels> {
        Bounds::new(point(px(100.0), px(50.0)), size(px(400.0), px(100.0)))
    }

    #[test]
    fn a_drag_becomes_whole_preview_pixels_whichever_way_it_ran() {
        let forward = dragged(
            place(),
            point(px(200.0), px(75.0)),
            point(px(300.0), px(125.0)),
            (2000, 500),
        );
        let backward = dragged(
            place(),
            point(px(300.0), px(125.0)),
            point(px(200.0), px(75.0)),
            (2000, 500),
        );
        assert_eq!(forward, Some((500, 125, 500, 250)));
        assert_eq!(backward, forward);
    }

    #[test]
    fn a_drag_past_the_picture_stops_at_its_edge_and_a_click_draws_nothing() {
        let past = dragged(
            place(),
            point(px(450.0), px(100.0)),
            point(px(900.0), px(400.0)),
            (2000, 500),
        );
        assert_eq!(past, Some((1750, 250, 250, 250)));
        let click = dragged(
            place(),
            point(px(200.0), px(75.0)),
            point(px(202.0), px(140.0)),
            (2000, 500),
        );
        assert_eq!(click, None);
    }

    #[test]
    fn typed_numbers_must_be_whole_and_inside_the_preview() {
        assert_eq!(
            typed(["10", " 20 ", "30", "40"], (100, 60)),
            Ok((10, 20, 30, 40))
        );
        assert_eq!(
            typed(["10", "20", "x", "40"], (100, 60)),
            Err(INVALID_NUMBERS)
        );
        assert_eq!(
            typed(["-1", "20", "30", "40"], (100, 60)),
            Err(INVALID_NUMBERS)
        );
        assert_eq!(
            typed(["10", "20", "0", "40"], (100, 60)),
            Err(INVALID_REGION)
        );
        assert_eq!(
            typed(["10", "20", "30", "41"], (100, 60)),
            Err(INVALID_REGION)
        );
    }

    fn region() -> SeamRegion {
        SeamRegion {
            kind: SeamRegionKind::Exclude,
            frame: 1,
            x: 10,
            y: 20,
            width: 30,
            height: 40,
        }
    }

    #[test]
    fn regions_go_out_with_the_canvas_they_were_drawn_on() {
        let mut seams = Seams::default();
        assert!(seams.request().is_none());
        seams.regions.push(region());
        seams.canvas = (2000, 500);
        let request = seams.request().unwrap();
        assert_eq!((request.canvas.width, request.canvas.height), (2000, 500));
        assert!(request.validate(2).is_ok());
        assert_eq!(
            described(0, &region()),
            "1. Exclude frame 2: X 10, Y 20, 30 \u{00d7} 40"
        );
    }

    #[test]
    fn a_preview_of_another_shape_clears_the_regions_and_says_so() {
        let mut seams = Seams::default();
        seams.regions.push(region());
        seams.canvas = (2000, 500);
        seams.follow_preview((2000, 500));
        assert_eq!(seams.regions().len(), 1);
        seams.follow_preview((1900, 520));
        assert!(seams.regions().is_empty());
        assert_eq!(seams.note, Some(MOVED_REASON));
    }
}
