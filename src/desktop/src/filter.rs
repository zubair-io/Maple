//! The grid's filter chips, with the Apple app's labels and rules (GridFilter.swift and
//! BrowseViewModel+GridFilter.swift): which photos each one keeps.
use maple_sidecar::Flag;

use crate::{culling::Culling, library::Photo};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridFilter {
    #[default]
    All,
    Picks,
    Rejected,
    FourStars,
    Edited,
}

impl GridFilter {
    pub const ALL: [GridFilter; 5] = [
        GridFilter::All,
        GridFilter::Picks,
        GridFilter::Rejected,
        GridFilter::FourStars,
        GridFilter::Edited,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GridFilter::All => "All",
            GridFilter::Picks => "Picks",
            GridFilter::Rejected => "Rejected",
            GridFilter::FourStars => "4+ stars",
            GridFilter::Edited => "Edited",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|filter| filter.label() == label)
    }

    /// Edited means the photo has a sidecar at all, as on the Apple app.
    pub fn keeps(self, photo: &Photo, culling: &Culling) -> bool {
        match self {
            GridFilter::All => true,
            GridFilter::Picks => culling.flag == Flag::Pick,
            GridFilter::Rejected => culling.flag == Flag::Reject,
            GridFilter::FourStars => culling.rating >= 4,
            GridFilter::Edited => photo.sidecar.is_some() || culling.edited,
        }
    }

    /// The photo indices the grid shows, in folder order.
    pub fn shown(self, photos: &[Photo], culling: &[Culling]) -> Vec<usize> {
        photos
            .iter()
            .enumerate()
            .filter(|(index, photo)| {
                self.keeps(photo, culling.get(*index).unwrap_or(&Culling::default()))
            })
            .map(|(index, _)| index)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::MediaKind;
    use std::path::PathBuf;

    fn photo(name: &str, sidecar: bool) -> Photo {
        Photo {
            path: PathBuf::from(name),
            name: name.to_owned(),
            kind: MediaKind::Raw,
            modified_ns: 0,
            size: 0,
            sidecar: sidecar.then(|| PathBuf::from(format!("{name}.xmp"))),
        }
    }

    #[test]
    fn each_chip_keeps_what_the_apple_app_keeps() {
        let photos = [
            photo("a", false),
            photo("b", true),
            photo("c", true),
            photo("d", false),
        ];
        let culling = [
            Culling::default(),
            Culling {
                flag: Flag::Pick,
                rating: 5,
                ..Culling::default()
            },
            Culling {
                flag: Flag::Reject,
                rating: 3,
                ..Culling::default()
            },
            Culling {
                rating: 4,
                edited: true,
                ..Culling::default()
            },
        ];
        assert_eq!(GridFilter::All.shown(&photos, &culling), [0, 1, 2, 3]);
        assert_eq!(GridFilter::Picks.shown(&photos, &culling), [1]);
        assert_eq!(GridFilter::Rejected.shown(&photos, &culling), [2]);
        assert_eq!(GridFilter::FourStars.shown(&photos, &culling), [1, 3]);
        assert_eq!(GridFilter::Edited.shown(&photos, &culling), [1, 2, 3]);
    }

    #[test]
    fn labels_round_trip() {
        for filter in GridFilter::ALL {
            assert_eq!(GridFilter::from_label(filter.label()), Some(filter));
        }
        assert_eq!(GridFilter::from_label("nope"), None);
    }
}
