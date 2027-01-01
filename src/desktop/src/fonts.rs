//! The bundled typefaces, and the large Lato Light titles drawn with them.
use std::borrow::Cow;

use gpui::{px, App, FontWeight, Styled};

const FACES: [&[u8]; 5] = [
    include_bytes!("../../apple/Maple/Resources/Fonts/Lato-Regular.ttf"),
    include_bytes!("../../apple/Maple/Resources/Fonts/Lato-Light.ttf"),
    include_bytes!("../../apple/Maple/Resources/Fonts/Lato-Bold.ttf"),
    include_bytes!("../../apple/Maple/Resources/Fonts/Lato-Black.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
];

/// Lato Light's file names itself a family of its own and gives no typographic family. Linux
/// and the Mac file it under that name, and "Lato" at weight 300 falls back to Regular there.
/// DirectWrite groups the files by weight instead, so Windows knows it only as "Lato" at 300.
const LIGHT_FAMILY: &str = if cfg!(windows) { "Lato" } else { "Lato Light" };

/// The part of a title's size that `light_title` adds below the line for its descenders.
const DESCENDER_ROOM: f32 = 0.1;

pub fn load(cx: &App) -> gpui::Result<()> {
    cx.text_system()
        .add_fonts(FACES.iter().map(|face| Cow::Borrowed(*face)).collect())
}

/// A title in Lato Light. The display sizes' line heights are shorter than the face, so a
/// title that clips its overflow would lose the foot of a "g"; the padding keeps it inside the
/// clip, and the margin gives the same space back to the layout.
pub(crate) fn light_title<E: Styled>(element: E, size: f32) -> E {
    let room = (size * DESCENDER_ROOM).ceil();
    element
        .font_family(LIGHT_FAMILY)
        .font_weight(FontWeight::LIGHT)
        .text_size(px(size))
        .pb(px(room))
        .mb(px(-room))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use gpui::{font, Font};

    const LIGHT_G: f32 = 1009.0;
    const REGULAR_G: f32 = 1040.0;

    #[test]
    fn windows_finds_lato_light() {
        let text = gpui_platform::current_platform(false).text_system();
        text.add_fonts(FACES.iter().map(|face| Cow::Borrowed(*face)).collect())
            .expect("the bundled fonts load");
        let width_of_g = |weight| {
            let face = Font {
                weight,
                ..font(LIGHT_FAMILY)
            };
            let id = text.font_id(&face).expect("the face is found");
            let glyph = text.glyph_for_char(id, 'g').expect("the face has a g");
            text.advance(id, glyph).expect("the g has a width").width
        };
        assert_eq!(width_of_g(FontWeight::LIGHT), LIGHT_G);
        assert_eq!(width_of_g(FontWeight::NORMAL), REGULAR_G);
    }
}
