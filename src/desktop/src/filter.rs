//! The grid's filter chips, with the Apple app's labels and rules (GridFilter.swift and
//! BrowseViewModel+GridFilter.swift): which photos each one keeps.
use std::{collections::HashSet, path::PathBuf};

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

    /// The value the Mac app saves for the filter (GridFilter's raw value).
    pub fn key(self) -> &'static str {
        match self {
            GridFilter::All => "all",
            GridFilter::Picks => "picks",
            GridFilter::Rejected => "rejected",
            GridFilter::FourStars => "4stars",
            GridFilter::Edited => "edited",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|filter| filter.key() == key)
    }

    /// Edited means the photo has a sidecar at all, as on the Apple app.
    pub fn keeps(self, has_sidecar: bool, culling: &Culling) -> bool {
        match self {
            GridFilter::All => true,
            GridFilter::Picks => culling.flag == Flag::Pick,
            GridFilter::Rejected => culling.flag == Flag::Reject,
            GridFilter::FourStars => culling.rating >= 4,
            GridFilter::Edited => has_sidecar || culling.edited,
        }
    }

    /// The photo indices the grid shows, in folder order. `written` holds the sidecars
    /// saved since the folder was listed, which `Photo::sidecar` doesn't know about yet.
    pub fn shown(
        self,
        photos: &[Photo],
        culling: &[Culling],
        written: &HashSet<PathBuf>,
    ) -> Vec<usize> {
        photos
            .iter()
            .enumerate()
            .filter(|(index, photo)| {
                let has_sidecar = photo.sidecar.is_some()
                    || photo
                        .sidecar_target()
                        .is_some_and(|sidecar| written.contains(&sidecar));
                self.keeps(
                    has_sidecar,
                    culling.get(*index).unwrap_or(&Culling::default()),
                )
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
            photo("a.dng", false),
            photo("b.dng", true),
            photo("c.dng", true),
            photo("d.dng", false),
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
        let none = HashSet::new();
        assert_eq!(
            GridFilter::All.shown(&photos, &culling, &none),
            [0, 1, 2, 3]
        );
        assert_eq!(GridFilter::Picks.shown(&photos, &culling, &none), [1]);
        assert_eq!(GridFilter::Rejected.shown(&photos, &culling, &none), [2]);
        assert_eq!(
            GridFilter::FourStars.shown(&photos, &culling, &none),
            [1, 3]
        );
        assert_eq!(
            GridFilter::Edited.shown(&photos, &culling, &none),
            [1, 2, 3]
        );
        let first_saved = HashSet::from([photos[0].sidecar_target().unwrap()]);
        assert_eq!(
            GridFilter::Edited.shown(&photos, &culling, &first_saved),
            [0, 1, 2, 3]
        );
    }

    #[test]
    fn saved_keys_round_trip() {
        for filter in GridFilter::ALL {
            assert_eq!(GridFilter::from_key(filter.key()), Some(filter));
        }
        assert_eq!(GridFilter::from_key("4+ stars"), None);
    }
}
