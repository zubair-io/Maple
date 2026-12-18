//! Keywords for one photo or a selection, as the batch metadata sheets on the Mac and in
//! the WinUI app treat them: a keyword on every photo, or on only some, can be removed
//! from all of them, and new ones are added to all of them. Each photo keeps the rest.
use std::{collections::BTreeSet, path::PathBuf};

use maple_sidecar::SidecarStore;

use crate::library::Photo;

/// A keyword and how many of the photos carry it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tally {
    pub word: String,
    pub photos: usize,
}

/// Every keyword on the photos, in the order first met.
pub(crate) fn tally(lists: &[Vec<String>]) -> Vec<Tally> {
    lists
        .iter()
        .flatten()
        .fold(Vec::new(), |mut tallied, word| {
            match tallied
                .iter_mut()
                .find(|tally: &&mut Tally| &tally.word == word)
            {
                Some(tally) => tally.photos += 1,
                None => tallied.push(Tally {
                    word: word.clone(),
                    photos: 1,
                }),
            }
            tallied
        })
}

/// What was typed, split at commas, without blanks or repeats.
pub(crate) fn typed(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .fold(Vec::new(), |mut words, word| {
            if !words.iter().any(|seen| seen == word) {
                words.push(word.to_owned());
            }
            words
        })
}

/// One photo's keywords after the change: its own less the removed, then the added it lacks.
pub(crate) fn changed(own: &[String], added: &[String], removed: &BTreeSet<String>) -> Vec<String> {
    let kept: Vec<String> = own
        .iter()
        .filter(|word| !removed.contains(*word))
        .cloned()
        .collect();
    let new: Vec<String> = added
        .iter()
        .filter(|word| !kept.contains(word))
        .cloned()
        .collect();
    kept.into_iter().chain(new).collect()
}

fn opened(photo: &Photo) -> Result<(SidecarStore, maple_sidecar::SidecarDocument), String> {
    let sidecar = photo
        .sidecar_target()
        .ok_or("This photo has no place for a sidecar")?;
    SidecarStore::open_sidecar(sidecar).map_err(|error| error.to_string())
}

pub(crate) fn read(photo: &Photo) -> Result<Vec<String>, String> {
    let (_, document) = opened(photo)?;
    document.keywords().map_err(|error| error.to_string())
}

/// Writes the photo's sidecar only when its keywords really change, and names it then.
pub(crate) fn write(
    photo: &Photo,
    added: &[String],
    removed: &BTreeSet<String>,
) -> Result<Option<PathBuf>, String> {
    let (mut store, mut document) = opened(photo)?;
    let own = document.keywords().map_err(|error| error.to_string())?;
    let wanted = changed(&own, added, removed);
    if wanted == own {
        return Ok(None);
    }
    document
        .set_keywords(&wanted)
        .map_err(|error| error.to_string())?;
    store
        .save(&document)
        .map(|_| photo.sidecar_target())
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library;

    fn words(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn a_tally_counts_the_photos_that_carry_each_keyword() {
        let tallied = tally(&[words(&["sea", "dusk"]), words(&["dusk"]), Vec::new()]);
        let counted: Vec<(&str, usize)> = tallied
            .iter()
            .map(|tally| (tally.word.as_str(), tally.photos))
            .collect();
        assert_eq!(counted, [("sea", 1), ("dusk", 2)]);
    }

    #[test]
    fn typing_splits_at_commas() {
        assert_eq!(typed(" sea, , dusk,sea "), words(&["sea", "dusk"]));
        assert!(typed(" , ").is_empty());
    }

    #[test]
    fn a_change_keeps_what_was_not_named() {
        let removed = BTreeSet::from(["dusk".to_owned()]);
        assert_eq!(
            changed(
                &words(&["sea", "dusk"]),
                &words(&["sea", "boats"]),
                &removed
            ),
            words(&["sea", "boats"])
        );
        assert_eq!(
            changed(&[], &words(&["boats"]), &BTreeSet::new()),
            words(&["boats"])
        );
    }

    #[test]
    fn keywords_are_written_beside_each_photo_and_read_back() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["a.dng", "b.dng"] {
            std::fs::write(folder.path().join(name), b"raw").unwrap();
        }
        let photos = library::scan(folder.path()).unwrap();
        let written = write(&photos[0], &words(&["sea", "dusk"]), &BTreeSet::new());
        assert_eq!(written, Ok(photos[0].sidecar_target()));
        let removed = BTreeSet::from(["dusk".to_owned()]);
        for photo in &photos {
            write(photo, &words(&["boats"]), &removed).unwrap();
        }
        let photos = library::scan(folder.path()).unwrap();
        assert_eq!(read(&photos[0]).unwrap(), words(&["sea", "boats"]));
        assert_eq!(read(&photos[1]).unwrap(), words(&["boats"]));
    }

    #[test]
    fn a_photo_whose_keywords_stay_gets_no_sidecar() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.dng"), b"raw").unwrap();
        let photos = library::scan(folder.path()).unwrap();
        let removed = BTreeSet::from(["dusk".to_owned()]);
        assert_eq!(write(&photos[0], &[], &removed), Ok(None));
        assert!(!folder.path().join("a.xmp").exists());
    }
}
