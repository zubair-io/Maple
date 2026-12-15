//! Each photo's rating, flag and whether it has edits, read from its sidecar off the UI
//! thread. Only photos the folder listing paired with a sidecar are read.
use maple_sidecar::{Flag, SidecarDocument};

use crate::library::Photo;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Culling {
    pub rating: u8,
    pub flag: Flag,
    pub edited: bool,
}

pub fn read(photo: &Photo) -> Option<Culling> {
    if !photo.has_sidecar {
        return None;
    }
    let path = maple_sidecar::sidecar_path(&photo.path).ok()?;
    let source = std::fs::read_to_string(path).ok()?;
    let document = SidecarDocument::parse(&source).ok()?;
    Some(Culling {
        rating: document.culling.rating,
        flag: document.culling.flag,
        edited: document.model.has_render_adjustments(),
    })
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
    let edited = culling.edited.then(|| "edited".to_owned());
    std::iter::once(name.to_owned())
        .chain(rating)
        .chain(flag)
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
                edited: true
            }
        );
        assert_eq!(culling[1], Culling::default());
    }

    #[test]
    fn a_tile_name_carries_its_state_in_words() {
        let culling = Culling {
            rating: 4,
            flag: Flag::Pick,
            edited: true,
        };
        assert_eq!(
            spoken("DSCF4111.RAF", Some(&culling)),
            "DSCF4111.RAF, 4 stars, Pick, edited"
        );
        assert_eq!(
            spoken("a.jpg", Some(&Culling::default())),
            "a.jpg".to_owned()
        );
        assert_eq!(spoken("a.jpg", None), "a.jpg");
    }
}
