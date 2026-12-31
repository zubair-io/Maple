//! The editor's scopes, as the WinUI app's four-up panel (`MuiScopesPanel`): histogram,
//! luma waveform, RGB parade and vectorscope, all reduced by the shared core from the
//! frame the canvas shows.
use gpui::{
    accesskit::Role, canvas, div, fill, point, prelude::*, px, size, AnyElement, Bounds, Context,
    Hsla, PathBuilder, Pixels, RenderImage, Rgba,
};
use raw_core::scope::{
    bin_index, cb_cr_rec709,
    panel::{reduce_panel, PANEL_COLUMNS, PANEL_VALUES},
    snapshot_dims, VECTORSCOPE_BINS,
};

use super::{histogram::curves, Editor};
use crate::{app::Browser, preview::floating, theme::space};

const PLOT_WIDTH: f32 = 150.0;
const PLOT_HEIGHT: f32 = 100.0;
/// The vectorscope is drawn at half the core's resolution: one cell per 2 × 2 bins.
const CELLS: usize = VECTORSCOPE_BINS / 2;
const LEFT: f32 = 136.0;

#[derive(Clone, PartialEq, Debug)]
pub struct Scopes {
    /// Waveform luma, then parade red, green and blue: column means, 0 to 1.
    pub traces: [Vec<f32>; 4],
    /// How full each vectorscope cell is against the fullest, rows from the top.
    pub chroma: Vec<f32>,
}

impl Scopes {
    /// Reduces a BGRA frame, as GPUI stores images, through the core's bounded snapshot.
    pub fn of_bgra(bytes: &[u8], width: u32, height: u32) -> Option<Self> {
        if width == 0 || height == 0 || bytes.len() != width as usize * height as usize * 4 {
            return None;
        }
        let (columns, rows) = snapshot_dims(width, height);
        let rgb: Vec<u8> = (0..rows)
            .flat_map(|row| (0..columns).map(move |column| (column, row)))
            .flat_map(|(column, row)| {
                let x = (u64::from(column) * u64::from(width) / u64::from(columns)) as usize;
                let y = (u64::from(row) * u64::from(height) / u64::from(rows)) as usize;
                let at = (y * width as usize + x) * 4;
                [bytes[at + 2], bytes[at + 1], bytes[at]]
            })
            .collect();
        let mut panel = [0.0; PANEL_VALUES];
        reduce_panel(&rgb, columns, rows, &mut panel).ok()?;
        let trace = |block: usize| {
            panel[block * PANEL_COLUMNS..(block + 1) * PANEL_COLUMNS]
                .iter()
                .map(|value| *value as f32)
                .collect::<Vec<f32>>()
        };
        let counts =
            rgb.as_chunks::<3>()
                .0
                .iter()
                .fold(vec![0u32; CELLS * CELLS], |mut counts, pixel| {
                    let unit = |byte: u8| f32::from(byte) / 255.0;
                    let (cb, cr) = cb_cr_rec709(pixel.map(unit));
                    let bin = bin_index(cb, cr);
                    let (row, column) = (bin / VECTORSCOPE_BINS / 2, bin % VECTORSCOPE_BINS / 2);
                    counts[(CELLS - 1 - row) * CELLS + column] += 1;
                    counts
                });
        let fullest = counts.iter().copied().max().unwrap_or(0).max(1) as f32;
        Some(Self {
            traces: [trace(3), trace(4), trace(5), trace(6)],
            // The square root keeps thinly populated colours visible beside the neutrals.
            chroma: counts
                .into_iter()
                .map(|count| (count as f32 / fullest).sqrt())
                .collect(),
        })
    }

    pub fn of_image(image: &RenderImage) -> Option<Self> {
        let size = image.size(0);
        Self::of_bgra(
            image.as_bytes(0)?,
            u32::try_from(size.width.0).ok()?,
            u32::try_from(size.height.0).ok()?,
        )
    }
}

impl Editor {
    /// Opens or closes the panel; opening reads the frame already on screen.
    pub fn toggle_scopes(&mut self) {
        self.scopes_open = !self.scopes_open;
        self.scopes = self
            .shown
            .as_ref()
            .filter(|_| self.scopes_open)
            .and_then(|shown| shown.pixels.image())
            .and_then(|image| Scopes::of_image(image));
    }
}

/// One line of column means across `bounds`, 1 at the top.
fn trace(values: Vec<f32>, colour: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let last = values.len().saturating_sub(1).max(1) as f32;
            let mut path = PathBuilder::stroke(px(1.0));
            for (column, value) in values.iter().enumerate() {
                let at = point(
                    bounds.origin.x + bounds.size.width * (column as f32 / last),
                    bounds.origin.y + bounds.size.height * (1.0 - value.clamp(0.0, 1.0)),
                );
                if column == 0 {
                    path.move_to(at);
                } else {
                    path.line_to(at);
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, colour);
            }
        },
    )
    .size_full()
}

/// The colour a vectorscope cell stands for: its own chroma at a mid luma.
fn cell_colour(row: usize, column: usize, strength: f32) -> Hsla {
    let centre = |cell: usize| (cell as f32 + 0.5) / CELLS as f32 - 0.5;
    let (cb, cr) = (centre(column), -centre(row));
    let luma = 0.6;
    Rgba {
        r: (luma + 1.5748 * cr).clamp(0.0, 1.0),
        g: (luma - 0.1873 * cb - 0.4681 * cr).clamp(0.0, 1.0),
        b: (luma + 1.8556 * cb).clamp(0.0, 1.0),
        a: strength,
    }
    .into()
}

fn vectorscope(chroma: Vec<f32>, line: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let side = bounds.size.width.min(bounds.size.height);
            let origin = point(
                bounds.origin.x + (bounds.size.width - side) / 2.0,
                bounds.origin.y + (bounds.size.height - side) / 2.0,
            );
            let cell = side / CELLS as f32;
            let middle = point(origin.x + side / 2.0, origin.y + side / 2.0);
            for (from, to) in [
                (point(origin.x, middle.y), point(origin.x + side, middle.y)),
                (point(middle.x, origin.y), point(middle.x, origin.y + side)),
            ] {
                let mut axis = PathBuilder::stroke(px(1.0));
                axis.move_to(from);
                axis.line_to(to);
                if let Ok(axis) = axis.build() {
                    window.paint_path(axis, line);
                }
            }
            for (index, strength) in chroma.iter().enumerate().filter(|(_, it)| **it > 0.0) {
                let (row, column) = (index / CELLS, index % CELLS);
                window.paint_quad(fill(
                    Bounds::new(
                        point(
                            origin.x + cell * column as f32,
                            origin.y + cell * row as f32,
                        ),
                        size(cell, cell),
                    ),
                    cell_colour(row, column, *strength),
                ));
            }
        },
    )
    .size_full()
}

impl Browser {
    pub(super) fn scopes_panel(&self, _: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.editor.as_ref().filter(|editor| editor.scopes_open)?;
        let theme = &self.theme;
        let plot = |title: &'static str, content: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme.ink_muted)
                        .child(title),
                )
                .child(
                    div()
                        .id(title)
                        .role(Role::Image)
                        .aria_label(title)
                        .w(px(PLOT_WIDTH))
                        .h(px(PLOT_HEIGHT))
                        .rounded(px(crate::theme::radius("control")))
                        .bg(theme.base)
                        .overflow_hidden()
                        .child(content),
                )
        };
        let [red, green, blue] = theme.histogram;
        let plots = match (state.histogram.clone(), state.scopes.clone()) {
            (Some(histogram), Some(scopes)) => {
                let [luma, parade_red, parade_green, parade_blue] = scopes.traces;
                let parade = div()
                    .size_full()
                    .flex()
                    .child(trace(parade_red, red))
                    .child(trace(parade_green, green))
                    .child(trace(parade_blue, blue));
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .gap(px(10.0))
                            .child(plot(
                                "Histogram",
                                curves(histogram, theme.histogram).into_any_element(),
                            ))
                            .child(plot(
                                "Luma waveform",
                                trace(luma, theme.ink).into_any_element(),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(10.0))
                            .child(plot("RGB parade", parade.into_any_element()))
                            .child(plot(
                                "Vectorscope",
                                vectorscope(scopes.chroma, theme.line).into_any_element(),
                            )),
                    )
                    .into_any_element()
            }
            _ => div()
                .text_size(px(12.0))
                .text_color(theme.ink_muted)
                .child("Updating scopes\u{2026}")
                .into_any_element(),
        };
        Some(
            floating(div().id("editor-scopes"), theme)
                .role(Role::Group)
                .aria_label("Scopes")
                .absolute()
                .left(px(LEFT))
                .bottom(px(crate::breadcrumb::HEIGHT + space(2)))
                .p(px(space(2)))
                .rounded(px(crate::theme::radius("panel")))
                .child(plots)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(pixels: &[[u8; 3]]) -> Vec<u8> {
        pixels
            .iter()
            .flat_map(|[red, green, blue]| [*blue, *green, *red, 255])
            .collect()
    }

    #[test]
    fn a_grey_frame_sits_at_its_level_and_at_the_vectorscope_centre() {
        let scopes = Scopes::of_bgra(&frame(&[[128, 128, 128]; 64]), 64, 1).unwrap();
        for trace in &scopes.traces {
            assert!(trace
                .iter()
                .all(|value| (value - 128.0 / 255.0).abs() < 1e-6));
        }
        let lit: Vec<usize> = (0..scopes.chroma.len())
            .filter(|index| scopes.chroma[*index] > 0.0)
            .collect();
        assert_eq!(lit, [(CELLS / 2 - 1) * CELLS + CELLS / 2]);
    }

    #[test]
    fn red_lands_above_the_centre_and_blue_to_its_right() {
        let lit = |pixel: [u8; 3]| {
            let scopes = Scopes::of_bgra(&frame(&[pixel]), 1, 1).unwrap();
            let index = scopes.chroma.iter().position(|it| *it > 0.0).unwrap();
            (index / CELLS, index % CELLS)
        };
        let (red_row, _) = lit([255, 0, 0]);
        let (_, blue_column) = lit([0, 0, 255]);
        assert!(red_row < CELLS / 4, "red has the most Cr, drawn at the top");
        assert!(blue_column > CELLS * 3 / 4, "blue has the most Cb");
    }

    #[test]
    fn a_large_frame_is_reduced_and_a_malformed_one_refused() {
        let wide = frame(&vec![[10, 200, 30]; 2048 * 2]);
        let scopes = Scopes::of_bgra(&wide, 2048, 2).unwrap();
        assert!((scopes.traces[2][0] - 200.0 / 255.0).abs() < 1e-6);
        assert!(Scopes::of_bgra(&wide, 2048, 3).is_none());
        assert!(Scopes::of_bgra(&[], 0, 0).is_none());
    }
}
