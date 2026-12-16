//! The crop tool's aspect-ratio presets, in the order and with the labels and ids
//! every editor shows (Apple's `CropAspect`, the web `ASPECT_PRESETS`), and how a
//! preset resolves to an image-space ratio for [`super::crop`]'s aspect lock.

use super::geometry::Size;

/// What a preset locks the crop to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CropAspectRatio {
    /// No lock.
    Free,
    /// The photo's own width ÷ height.
    Original,
    /// A fixed image-space width ÷ height.
    Fixed(f64),
}

/// One preset: `id` is the shared identifier (accessibility ids end in it), `label`
/// what the chip shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropAspectPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub ratio: CropAspectRatio,
}

impl CropAspectPreset {
    /// The locked width ÷ height for an `image`-sized photo, or `None` for a free
    /// crop and for Original before the photo's size is known.
    #[must_use]
    pub fn resolve(&self, image: Size) -> Option<f64> {
        match self.ratio {
            CropAspectRatio::Free => None,
            CropAspectRatio::Original => {
                (image.width > 0.0 && image.height > 0.0).then(|| image.width / image.height)
            }
            CropAspectRatio::Fixed(ratio) => Some(ratio),
        }
    }
}

const fn preset(id: &'static str, label: &'static str, ratio: CropAspectRatio) -> CropAspectPreset {
    CropAspectPreset { id, label, ratio }
}

/// The presets in toolbar order; the first, Free, is the one the tool opens on.
pub const CROP_ASPECT_PRESETS: [CropAspectPreset; 9] = [
    preset("free", "Free", CropAspectRatio::Free),
    preset("original", "Original", CropAspectRatio::Original),
    preset("square", "1:1", CropAspectRatio::Fixed(1.0)),
    preset("3:2", "3:2", CropAspectRatio::Fixed(3.0 / 2.0)),
    preset("4:3", "4:3", CropAspectRatio::Fixed(4.0 / 3.0)),
    preset("16:9", "16:9", CropAspectRatio::Fixed(16.0 / 9.0)),
    preset("2:3", "2:3", CropAspectRatio::Fixed(2.0 / 3.0)),
    preset("3:4", "3:4", CropAspectRatio::Fixed(3.0 / 4.0)),
    preset("9:16", "9:16", CropAspectRatio::Fixed(9.0 / 16.0)),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_presets_match_the_other_editors_in_order() {
        let ids: Vec<_> = CROP_ASPECT_PRESETS.iter().map(|preset| preset.id).collect();
        assert_eq!(
            ids,
            ["free", "original", "square", "3:2", "4:3", "16:9", "2:3", "3:4", "9:16"]
        );
        let labels: Vec<_> = CROP_ASPECT_PRESETS
            .iter()
            .map(|preset| preset.label)
            .collect();
        assert_eq!(
            labels,
            ["Free", "Original", "1:1", "3:2", "4:3", "16:9", "2:3", "3:4", "9:16"]
        );
    }

    #[test]
    fn a_preset_resolves_to_its_image_space_ratio() {
        let photo = Size::new(6000.0, 4000.0);
        assert_eq!(CROP_ASPECT_PRESETS[0].resolve(photo), None);
        assert_eq!(CROP_ASPECT_PRESETS[1].resolve(photo), Some(1.5));
        assert_eq!(
            CROP_ASPECT_PRESETS[1].resolve(Size::new(0.0, 4000.0)),
            None,
            "Original waits for the photo's size"
        );
        assert_eq!(CROP_ASPECT_PRESETS[2].resolve(photo), Some(1.0));
        assert_eq!(CROP_ASPECT_PRESETS[8].resolve(photo), Some(9.0 / 16.0));
    }
}
