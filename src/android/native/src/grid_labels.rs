//! C entry points for the labels of [`super::AndroidGrid`]: the day names and
//! folder tiles that scroll with the photos.

use super::abi::grid;
use super::photos::or_none;
use super::AndroidGrid;
use crate::guarded;
use maple_surfaces::labels::Label;
use maple_surfaces::zoom::Rect;
use std::{ffi::c_void, slice};

impl AndroidGrid {
    fn set_label(&mut self, id: u32, size: (u32, u32), rgba: &[u8]) -> bool {
        let Some(shape) = self.model.label_shape() else {
            return false;
        };
        let (device, queue) = (&self.ctx.device, &self.ctx.queue);
        self.model
            .deliver_label(id, size.0, size.1)
            .is_some_and(|picture| {
                self.renderer
                    .upload_label(device, queue, shape, picture, rgba)
            })
    }
}

/// `rects` holds x, y, width and height in dp for each of `count` labels, and
/// `keys` what tells their pictures apart.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_set_labels(
    handle: *mut c_void,
    keys: *const i64,
    rects: *const f32,
    count: usize,
) -> bool {
    guarded(false, || {
        let model = &mut grid(handle)?.model;
        if count == 0 {
            return Ok(model.set_labels(Vec::new()));
        }
        if keys.is_null() || rects.is_null() {
            return Err("Missing labels".into());
        }
        let keys = slice::from_raw_parts(keys, count);
        let rects = slice::from_raw_parts(rects, count * 4);
        let labels = keys.iter().zip(rects.chunks_exact(4));
        Ok(model.set_labels(
            labels
                .map(|(key, rect)| Label {
                    key: *key as u64,
                    rect: Rect {
                        x: rect[0],
                        y: rect[1],
                        width: rect[2],
                        height: rect[3],
                    },
                })
                .collect(),
        ))
    })
}

/// The next label to draw, on screen or near it, or -1.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_next_label(
    handle: *mut c_void,
    is_on_screen: bool,
) -> i32 {
    guarded(-1, || {
        Ok(or_none(grid(handle)?.model.next_label(is_on_screen)))
    })
}

/// The picture of a label: premultiplied RGBA8.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_set_label(
    handle: *mut c_void,
    id: u32,
    width: u32,
    height: u32,
    rgba: *const u8,
    len: usize,
) -> bool {
    guarded(false, || {
        if rgba.is_null() {
            return Err("Missing label pixels".into());
        }
        let bytes = width as usize * height as usize * 4;
        if len < bytes {
            return Err("Too few label pixels".into());
        }
        let pixels = slice::from_raw_parts(rgba, bytes);
        Ok(grid(handle)?.set_label(id, (width, height), pixels))
    })
}
