//! Each photo's rating, flag, colour label and whether it has edits, read from its
//! sidecar off the UI thread, and changed through one writer thread that keeps every
//! change in the order it was made. Only photos the listing paired with a sidecar are read.
use std::{path::PathBuf, sync::mpsc};

use futures::channel::mpsc::UnboundedSender;
use maple_sidecar::{ColorLabel, Flag, SidecarDocument, SidecarStore};

use crate::library::Photo;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Culling {
    pub rating: u8,
    pub flag: Flag,
    pub label: Option<ColorLabel>,
    pub edited: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Rating(u8),
    Flag(Flag),
    Label(Option<ColorLabel>),
}

impl Change {
    pub fn apply(self, culling: &mut maple_sidecar::Culling) {
        match self {
            Change::Rating(rating) => culling.rating = rating.min(5),
            Change::Flag(flag) => culling.flag = flag,
            Change::Label(label) => culling.label = label,
        }
    }

    pub fn applied_to(self, culling: &Culling) -> Culling {
        let mut sidecar = maple_sidecar::Culling {
            rating: culling.rating,
            flag: culling.flag,
            label: culling.label,
        };
        self.apply(&mut sidecar);
        Culling {
            rating: sidecar.rating,
            flag: sidecar.flag,
            label: sidecar.label,
            edited: culling.edited,
        }
    }
}

fn of(document: &SidecarDocument) -> Culling {
    Culling {
        rating: document.culling.rating,
        flag: document.culling.flag,
        label: document.culling.label,
        edited: document.model.has_render_adjustments(),
    }
}

/// Opens, changes and saves one sidecar; the result is what the file now says,
/// including any change made outside Maple that the save merged.
pub fn write(original: &std::path::Path, change: Change) -> Result<Culling, String> {
    let (mut store, mut document) =
        SidecarStore::open(original).map_err(|error| error.to_string())?;
    change.apply(&mut document.culling);
    let merged = store.save(&document).map_err(|error| error.to_string())?;
    Ok(of(merged
        .as_ref()
        .map_or(&document, |merged| &merged.document)))
}

pub struct Written {
    pub path: PathBuf,
    pub result: Result<Culling, String>,
}

/// One thread for every sidecar write, so two changes to a photo land in order.
pub struct Writer {
    jobs: mpsc::Sender<(PathBuf, Change)>,
}

impl Writer {
    pub fn start(done: UnboundedSender<Written>) -> Self {
        let (jobs, queued) = mpsc::channel::<(PathBuf, Change)>();
        let _ = std::thread::Builder::new()
            .name("maple-sidecars".into())
            .spawn(move || {
                for (path, change) in queued {
                    let result = write(&path, change);
                    if done.unbounded_send(Written { path, result }).is_err() {
                        break;
                    }
                }
            });
        Self { jobs }
    }

    pub fn queue(&self, path: PathBuf, change: Change) -> bool {
        self.jobs.send((path, change)).is_ok()
    }
}

pub fn read(photo: &Photo) -> Option<Culling> {
    if !photo.has_sidecar {
        return None;
    }
    let path = maple_sidecar::sidecar_path(&photo.path).ok()?;
    let source = std::fs::read_to_string(path).ok()?;
    SidecarDocument::parse(&source).ok().as_ref().map(of)
}

pub fn read_all(photos: &[Photo]) -> Vec<Culling> {
    photos
        .iter()
        .map(|photo| read(photo).unwrap_or_default())
        .collect()
}

/// What a screen reader says for a tile: its name, then rating, flag and edits when set.
pub fn spoken(name: &str, culling: Option<&Culling>) -> String {
    let Some(culling) = culling else {
        return name.to_owned();
    };
    let rating = match culling.rating {
        0 => None,
        1 => Some("1 star".to_owned()),
        stars => Some(format!("{stars} stars")),
    };
    let flag = match culling.flag {
        Flag::Pick => Some("Pick".to_owned()),
        Flag::Reject => Some("Rejected".to_owned()),
        Flag::Unflagged => None,
    };
    let label = culling
        .label
        .map(|label| format!("{} label", label.adobe_word()));
    let edited = culling.edited.then(|| "edited".to_owned());
    std::iter::once(name.to_owned())
        .chain(rating)
        .chain(flag)
        .chain(label)
        .chain(edited)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library;
    use std::fs;

    const RATED_PICK: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:papp="http://ns.justmaple.app/photo/1.0/" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" xmp:Rating="4" papp:Flag="pick" crs:Exposure2012="+0.50"/></rdf:RDF></x:xmpmeta>"#;

    #[test]
    fn reads_rating_flag_and_edits_from_paired_sidecars_only() {
        let folder =
            std::env::temp_dir().join(format!("maple-desktop-culling-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.jpg"), b"x").unwrap();
        fs::write(folder.join("a.xmp"), RATED_PICK).unwrap();
        fs::write(folder.join("b.jpg"), b"x").unwrap();
        let photos = library::scan(&folder).unwrap();
        let culling = read_all(&photos);
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(
            culling[0],
            Culling {
                rating: 4,
                flag: Flag::Pick,
                label: None,
                edited: true
            }
        );
        assert_eq!(culling[1], Culling::default());
    }

    #[test]
    fn a_change_is_written_beside_the_original_and_read_back() {
        let folder =
            std::env::temp_dir().join(format!("maple-desktop-cull-write-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let original = folder.join("a.dng");
        fs::write(&original, b"raw").unwrap();
        write(&original, Change::Rating(3)).unwrap();
        let after = write(&original, Change::Label(Some(ColorLabel::Blue))).unwrap();
        let photos = library::scan(&folder).unwrap();
        let reread = read(&photos[0]);
        let untouched = fs::read(&original).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!((after.rating, after.label), (3, Some(ColorLabel::Blue)));
        assert_eq!(reread, Some(after));
        assert_eq!(untouched, b"raw");
    }

    #[test]
    fn a_tile_name_carries_its_state_in_words() {
        let culling = Culling {
            rating: 4,
            flag: Flag::Pick,
            label: Some(ColorLabel::Red),
            edited: true,
        };
        assert_eq!(
            spoken("DSCF4111.RAF", Some(&culling)),
            "DSCF4111.RAF, 4 stars, Pick, Red label, edited"
        );
        assert_eq!(
            spoken("a.jpg", Some(&Culling::default())),
            "a.jpg".to_owned()
        );
        assert_eq!(spoken("a.jpg", None), "a.jpg");
    }
}
