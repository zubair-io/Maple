//! Pinch to zoom (#6876). The page passes the fingers in, calls `advance`
//! once a frame, and takes the grid's offset and height over when
//! `takeMoved` says so.

use super::WebGrid;
use wasm_bindgen::prelude::*;

pub(super) fn or_none(id: Option<u32>) -> i32 {
    id.map_or(-1, |id| id as i32)
}

#[wasm_bindgen]
impl WebGrid {
    /// Two fingers came down around a viewport point; false when there is no
    /// photo to zoom.
    #[wasm_bindgen(js_name = pinchBegin)]
    pub fn pinch_begin(&mut self, x: f32, y: f32) -> bool {
        self.model.pinch_begin(x, y)
    }

    /// The fingers' middle and how far apart they are against the start, at
    /// `time` seconds.
    #[wasm_bindgen(js_name = pinchMove)]
    pub fn pinch_move(&mut self, x: f32, y: f32, scale: f32, time: f64) {
        self.model.pinch_move(x, y, scale, time);
    }

    #[wasm_bindgen(js_name = pinchEnd)]
    pub fn pinch_end(&mut self, time: f64) {
        self.model.pinch_end(time);
    }

    /// One level larger (-1) or smaller (1).
    #[wasm_bindgen(js_name = zoomStep)]
    pub fn zoom_step(&mut self, by: i32) {
        self.model.zoom_step(by);
    }

    /// Moves the zoom on; returns whether it is still moving.
    pub fn advance(&mut self, seconds: f32) -> bool {
        self.model.advance(seconds)
    }

    /// True once after the grid changed its own offset or height.
    #[wasm_bindgen(js_name = takeMoved)]
    pub fn take_moved(&mut self) -> bool {
        self.model.take_moved()
    }

    /// Settles without a bounce, for `prefers-reduced-motion`.
    #[wasm_bindgen(js_name = setCalm)]
    pub fn set_calm(&mut self, is_calm: bool) {
        self.model.set_calm(is_calm);
    }

    /// The reader's level: 0 for whole photos, a negative number for the
    /// grid's own columns, or else a tile's side in CSS pixels.
    #[wasm_bindgen(getter)]
    pub fn zoom(&self) -> f32 {
        self.model.zoom()
    }

    #[wasm_bindgen(js_name = setZoom)]
    pub fn set_zoom(&mut self, zoom: f32) {
        self.model.set_zoom(zoom);
    }

    /// The width over the height of a photo, as soon as it is known.
    #[wasm_bindgen(js_name = setAspect)]
    pub fn set_aspect(&mut self, id: u32, aspect: f32) {
        self.model.set_aspect(id, aspect);
    }

    /// How far down the content is drawn, which a zoom moves past either end.
    #[wasm_bindgen(getter)]
    pub fn offset(&self) -> f32 {
        self.model.offset()
    }

    /// The longest edge, in pixels, of what `deliverWhole` takes.
    #[wasm_bindgen(getter, js_name = wholeSide)]
    pub fn whole_side(&self) -> u32 {
        self.model.whole_shape().side
    }

    /// The next photo to load whole, or -1.
    #[wasm_bindgen(js_name = nextWholeRequest)]
    pub fn next_whole_request(&mut self) -> i32 {
        or_none(self.model.next_whole_request())
    }

    /// The next whole photo nobody waits for any more, or -1. Ask until -1
    /// before `nextWholeRequest`.
    #[wasm_bindgen(js_name = nextWholeDropped)]
    pub fn next_whole_dropped(&mut self) -> i32 {
        or_none(self.model.next_whole_dropped())
    }

    /// The load takes long and leaves its place to the next photo.
    #[wasm_bindgen(js_name = waitWhole)]
    pub fn wait_whole(&mut self, id: u32) {
        self.model.wait_whole(id);
    }

    /// `width` × `height` RGBA8 pixels of a whole photo, or with `is_sharp`
    /// false a quick stand-in for it. Returns whether it was kept.
    #[wasm_bindgen(js_name = deliverWhole)]
    pub fn deliver_whole(
        &mut self,
        id: u32,
        width: u32,
        height: u32,
        rgba: &[u8],
        is_sharp: bool,
    ) -> bool {
        if rgba.len() != width as usize * height as usize * 4 {
            self.model.fail_whole(id);
            return false;
        }
        let shape = self.model.whole_shape();
        match self.model.deliver_whole(id, width, height, is_sharp) {
            Some(whole) => {
                self.renderer
                    .upload_whole(&self.device, &self.queue, shape, whole, rgba)
            }
            None => false,
        }
    }

    #[wasm_bindgen(js_name = failWhole)]
    pub fn fail_whole(&mut self, id: u32) {
        self.model.fail_whole(id);
    }
}
