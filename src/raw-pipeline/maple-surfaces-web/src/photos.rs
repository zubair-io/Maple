//! The photos of a [`WebGrid`]: where they are, what is loaded and how they
//! look.

use super::zoom::or_none;
use super::WebGrid;
use maple_surfaces::marks::TileLook;
use maple_surfaces::places::Places;
use maple_surfaces::theme::GridColours;
use maple_surfaces::zoom::Rect;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
impl WebGrid {
    /// `rects` holds x, y, width and height for each photo, from the top left
    /// of the room below the head. `previous` holds each photo's index before
    /// or -1, and is left out when only the places changed. Returns false when
    /// the rects can't be drawn.
    pub fn arrange(&mut self, rects: &[f32], height: f32, previous: Option<Vec<i32>>) -> bool {
        let rects = rects
            .chunks_exact(4)
            .map(|rect| Rect {
                x: rect[0],
                y: rect[1],
                width: rect[2],
                height: rect[3],
            })
            .collect();
        let Some(places) = Places::new(rects, height) else {
            return false;
        };
        match previous {
            Some(previous) => self.model.arrange(places, &previous),
            None => self.model.set_places(places),
        }
        true
    }

    /// Whether the photos rest where the page put them.
    #[wasm_bindgen(getter, js_name = isPlaced)]
    pub fn is_placed(&self) -> bool {
        self.model.is_placed()
    }

    /// x, y, width and height of a photo from the top of the content, or
    /// nothing when there is no such photo.
    pub fn rect(&self, id: u32) -> Option<Box<[f32]>> {
        let rect = self.model.rect(id)?;
        Some(Box::new([rect.x, rect.y, rect.width, rect.height]))
    }

    /// The first photo on screen.
    #[wasm_bindgen(getter, js_name = shownFirst)]
    pub fn shown_first(&self) -> u32 {
        self.model.shown_items().start
    }

    /// The photo after the last one on screen.
    #[wasm_bindgen(getter, js_name = shownEnd)]
    pub fn shown_end(&self) -> u32 {
        self.model.shown_items().end
    }

    /// Photos on screen that are still without their picture.
    #[wasm_bindgen(getter)]
    pub fn missing(&self) -> u32 {
        self.model.missing()
    }

    /// Looks as [`TileLook::from_bits`] takes them.
    #[wasm_bindgen(js_name = setLook)]
    pub fn set_look(&mut self, id: u32, look: u32) {
        self.model.set_look(id, TileLook::from_bits(look));
    }

    #[wasm_bindgen(js_name = setFrameInset)]
    pub fn set_frame_inset(&mut self, inset: f32) {
        self.model.set_frame_inset(inset);
    }

    /// Red, green and blue from 0 to 1 for the page behind the photos, a
    /// photo still to come, one that failed and a checked photo's outline.
    #[wasm_bindgen(js_name = setColours)]
    pub fn set_colours(&mut self, rgb: &[f32]) {
        let colour = |at: usize, alpha: f32| {
            let part = |offset: usize| rgb.get(at * 3 + offset).copied().unwrap_or(0.0);
            [part(0), part(1), part(2), alpha]
        };
        self.renderer.set_colours(GridColours {
            background: colour(0, 0.0),
            placeholder: colour(1, 1.0),
            failed: colour(2, 1.0),
            selection: colour(3, 1.0),
        });
        self.model.redraw();
    }

    /// The next photo to load, or -1 when nothing is wanted.
    #[wasm_bindgen(js_name = nextRequest)]
    pub fn next_request(&mut self) -> i32 {
        let max_layers = self.device.limits().max_texture_array_layers;
        if let Some(shape) = self.model.grow(max_layers) {
            self.renderer.grow(&self.device, &self.queue, shape);
        }
        or_none(self.model.next_request())
    }

    /// A photo whose load can stop, or -1. Ask until -1 before `nextRequest`.
    #[wasm_bindgen(js_name = nextDropped)]
    pub fn next_dropped(&mut self) -> i32 {
        or_none(self.model.next_dropped())
    }

    /// `width` × `height` RGBA8 pixels of a photo, no larger than 480 × 320
    /// either way up. Returns whether it was kept.
    pub fn deliver(&mut self, id: u32, width: u32, height: u32, rgba: &[u8]) -> bool {
        if rgba.len() != width as usize * height as usize * 4 {
            self.model.fail(id);
            return false;
        }
        match self.model.deliver_photo(id, width, height, true) {
            Some(tile) => self.renderer.upload_photo(&self.queue, tile, rgba),
            None => false,
        }
    }

    /// The load waits for a picture that isn't there yet, and leaves its place
    /// to the next photo.
    pub fn wait(&mut self, id: u32) {
        self.model.wait(id);
    }

    pub fn fail(&mut self, id: u32) {
        self.model.fail(id);
    }

    /// Forgets the picture of a photo that has changed, and asks for it again.
    pub fn reload(&mut self, id: u32) {
        self.model.reload(id);
    }
}
