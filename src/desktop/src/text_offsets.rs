//! Where a text field's cursor can stand: grapheme steps for the keys, and the UTF-16
//! offsets the platform's input method speaks, against the UTF-8 the field stores.
use unicode_segmentation::UnicodeSegmentation;

pub(crate) fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

/// The start of the grapheme before `offset`, so one key press removes a whole emoji.
pub(crate) fn before(text: &str, offset: usize) -> usize {
    text.grapheme_indices(true)
        .map(|(index, _)| index)
        .take_while(|index| *index < offset)
        .last()
        .unwrap_or(0)
}

pub(crate) fn after(text: &str, offset: usize) -> usize {
    text.grapheme_indices(true)
        .map(|(index, _)| index)
        .find(|index| *index > offset)
        .unwrap_or(text.len())
}

pub(crate) fn utf16_units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The byte offset of the character `utf16` units in, as the platform counts them.
pub(crate) fn byte_offset(text: &str, utf16: usize) -> usize {
    text.char_indices()
        .scan(0, |units, (index, character)| {
            let before = *units;
            *units += character.len_utf16();
            Some((before, index))
        })
        .find(|(units, _)| *units >= utf16)
        .map_or(text.len(), |(_, index)| index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_steps_over_a_whole_grapheme() {
        let text = "a\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}e\u{301}";
        let family_end = text.len() - "e\u{301}".len();
        assert_eq!(after(text, 1), family_end);
        assert_eq!(before(text, family_end), 1);
        assert_eq!(before(text, text.len()), family_end);
        assert_eq!(after(text, text.len()), text.len());
        assert_eq!(before(text, 0), 0);
    }

    #[test]
    fn platform_offsets_count_utf16_units() {
        let text = "a\u{1f600}b";
        assert_eq!(utf16_units(text), 4);
        assert_eq!(byte_offset(text, 1), 1);
        assert_eq!(byte_offset(text, 3), 5);
        assert_eq!(byte_offset(text, 9), text.len());
    }

    #[test]
    fn pasted_lines_join_into_one() {
        assert_eq!(one_line("Maui\r\n2025"), "Maui  2025");
    }
}
