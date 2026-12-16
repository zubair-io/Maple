//! The header's histogram: red, green and blue counts read from the frame the canvas
//! shows, drawn as three curves as the Mac editor's MiniHistogram does.
use gpui::{canvas, point, prelude::*, px, Bounds, Hsla, PathBuilder, Pixels, RenderImage};

pub const BINS: usize = 64;
/// Every pixel of a large frame is not needed for a 140-point-wide curve.
const SAMPLES: usize = 160_000;

#[derive(Clone, PartialEq, Debug)]
pub struct Histogram {
    /// Red, green and blue, each scaled so its own tallest bin is 1: one hot bin in a
    /// channel does not flatten the others.
    pub channels: [[f32; BINS]; 3],
}

impl Histogram {
    /// Counts a BGRA frame, as GPUI stores images.
    pub fn of_bgra(bytes: &[u8]) -> Option<Self> {
        let pixels = bytes.len() / 4;
        if pixels == 0 {
            return None;
        }
        let stride = (pixels / SAMPLES).max(1);
        let mut counts = [[0u32; BINS]; 3];
        for [blue, green, red, _] in bytes.as_chunks::<4>().0.iter().step_by(stride) {
            for (channel, &byte) in [red, green, blue].into_iter().enumerate() {
                counts[channel][usize::from(byte) * BINS / 256] += 1;
            }
        }
        Some(Self {
            channels: counts.map(|channel| {
                let tallest = channel.iter().copied().max().unwrap_or(0).max(1) as f32;
                channel.map(|count| count as f32 / tallest)
            }),
        })
    }

    pub fn of_image(image: &RenderImage) -> Option<Self> {
        Self::of_bgra(image.as_bytes(0)?)
    }
}

/// The three curves, filling `bounds`.
pub fn curves(histogram: Histogram, colours: [Hsla; 3]) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            for (channel, colour) in histogram.channels.iter().zip(colours) {
                let mut path = PathBuilder::stroke(px(1.0));
                for (bin, height) in channel.iter().enumerate() {
                    let x = bounds.origin.x + bounds.size.width * (bin as f32 / (BINS - 1) as f32);
                    let y = bounds.origin.y + bounds.size.height * (1.0 - height);
                    if bin == 0 {
                        path.move_to(point(x, y));
                    } else {
                        path.line_to(point(x, y));
                    }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, colour);
                }
            }
        },
    )
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_each_channel_from_bgra_bytes() {
        let frame = [[0, 0, 255, 255], [0, 128, 255, 255]].concat();
        let histogram = Histogram::of_bgra(&frame).unwrap();
        let [red, green, blue] = histogram.channels;
        assert_eq!(red[BINS - 1], 1.0, "both pixels are full red");
        assert_eq!(green[0], 1.0, "each channel is scaled to its own peak");
        assert_eq!(green[BINS / 2], 1.0);
        assert_eq!(blue[0], 1.0);
        assert!(Histogram::of_bgra(&[]).is_none());
    }
}
