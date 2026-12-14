//! The packed hot thumbnail tier: small encoded thumbnails appended to a few
//! segment files instead of one file each.
//!
//! The `.maple/thumbs/<sha16>.avif` cache is portable and shared with other
//! devices, but a warm grid paid one file open, a stat and an AVIF decode
//! (2–5 ms) per tile. This tier keeps a small JPEG per thumbnail in at most
//! [`PackLimits::max_segments`] files held open, so a warm 2,000-tile folder
//! is a few thousand reads from open handles and sub-millisecond decodes.
//!
//! Keys carry the freshness stamp (see [`ThumbKey`]), so a changed original
//! or sidecar simply misses. A record that fails its checksum is a miss. When
//! the pack is full the oldest segment goes, and the entries read since the
//! last time round (a clock) are appended again first. A crash loses at most
//! the index snapshot's tail, which [`ThumbPack::open`] rebuilds by scanning
//! only the records written after it.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io;
use std::io::Read;
use std::io::Seek;
use std::io::SeekFrom;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

use crate::thumb_pack_format::decode_body;
use crate::thumb_pack_format::decode_header;
use crate::thumb_pack_format::decode_index;
use crate::thumb_pack_format::encode_index;
use crate::thumb_pack_format::encode_record;
use crate::thumb_pack_format::IndexSnapshot;
use crate::thumb_pack_format::Location;
use crate::thumb_pack_format::RECORD_HEADER_LEN;
use crate::thumb_pack_format::RECORD_TRAILER_LEN;

const INDEX_FILE: &str = "index";
const INDEX_STAGING_FILE: &str = "index.tmp";
const CHANGES_PER_INDEX_SAVE: usize = 256;

/// How big the pack may grow: `segment_bytes × max_segments` on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackLimits {
    pub segment_bytes: u64,
    pub max_segments: usize,
}

impl Default for PackLimits {
    /// 32 segments of 8 MB: roughly 6,000 grid thumbnails at 512 px.
    fn default() -> Self {
        Self {
            segment_bytes: 8 * 1024 * 1024,
            max_segments: 32,
        }
    }
}

/// The freshness identity of one thumbnail. Any change to the original or
/// its sidecar is a different key, the same rule `.maple/` thumbnails use.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ThumbKey<'a> {
    pub path: &'a str,
    pub modified_ns: i128,
    pub size: u64,
    pub sidecar_modified_ns: Option<i128>,
    /// Which rendering of the photo: the grid tier, an edit revision.
    pub variant: &'a str,
}

impl fmt::Display for ThumbKey<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sidecar = self
            .sidecar_modified_ns
            .map_or_else(|| "-".to_owned(), |ns| ns.to_string());
        write!(
            formatter,
            "{}|{}|{}|{}|{}",
            self.variant, self.modified_ns, self.size, sidecar, self.path
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackError {
    Io(io::ErrorKind),
    KeyTooLong,
    PayloadTooLarge,
}

impl fmt::Display for PackError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(kind) => write!(formatter, "thumbnail pack I/O error: {kind}"),
            Self::KeyTooLong => formatter.write_str("thumbnail pack key longer than 65,535 bytes"),
            Self::PayloadTooLarge => {
                formatter.write_str("thumbnail record larger than a quarter of a pack segment")
            }
        }
    }
}

impl std::error::Error for PackError {}

impl From<io::Error> for PackError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.kind())
    }
}

#[derive(Debug, Clone, Copy)]
struct Slot {
    location: Location,
    referenced: bool,
}

#[derive(Debug)]
struct Segment {
    file: File,
    len: u64,
}

/// A directory of packed thumbnails. Not thread-safe; wrap it in a `Mutex`.
#[derive(Debug)]
pub struct ThumbPack {
    dir: PathBuf,
    limits: PackLimits,
    slots: HashMap<String, Slot>,
    segments: BTreeMap<u64, Segment>,
    next_segment: u64,
    changes_since_save: usize,
}

impl ThumbPack {
    /// Opens (creating if needed) the pack in `dir`.
    pub fn open(dir: &Path, limits: PackLimits) -> Result<Self, PackError> {
        fs::create_dir_all(dir)?;
        let limits = PackLimits {
            segment_bytes: limits.segment_bytes.max(64 * 1024),
            max_segments: limits.max_segments.max(2),
        };
        let snapshot = fs::read(dir.join(INDEX_FILE))
            .ok()
            .and_then(|bytes| decode_index(&bytes))
            .unwrap_or_default();
        let mut pack = Self {
            dir: dir.to_owned(),
            limits,
            slots: HashMap::new(),
            segments: BTreeMap::new(),
            next_segment: snapshot.next_segment,
            changes_since_save: 0,
        };
        for id in segment_ids(dir)? {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .open(pack.segment_path(id))?;
            let len = file.metadata()?.len();
            pack.segments.insert(id, Segment { file, len });
            pack.next_segment = pack.next_segment.max(id + 1);
        }
        pack.adopt_snapshot(&snapshot);
        let tails: Vec<(u64, u64)> = pack
            .segments
            .keys()
            .map(|&id| (id, snapshot.covered.get(&id).copied().unwrap_or(0)))
            .collect();
        for (id, from) in tails {
            pack.scan_tail(id, from)?;
        }
        if pack.segments.is_empty() {
            pack.start_segment()?;
        }
        Ok(pack)
    }

    /// The thumbnail stored under `key`, or `None` on a miss. A record that
    /// cannot be read back intact is forgotten and reported as a miss.
    pub fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        let slot = *self.slots.get(key)?;
        match self.read_record(slot.location, key) {
            Some(payload) => {
                if let Some(slot) = self.slots.get_mut(key) {
                    slot.referenced = true;
                }
                Some(payload)
            }
            None => {
                self.slots.remove(key);
                None
            }
        }
    }

    /// Stores `payload` under `key`, replacing any earlier thumbnail.
    pub fn put(&mut self, key: &str, payload: &[u8]) -> Result<(), PackError> {
        if u16::try_from(key.len()).is_err() {
            return Err(PackError::KeyTooLong);
        }
        let record_len = RECORD_HEADER_LEN + key.len() + payload.len() + RECORD_TRAILER_LEN;
        if record_len as u64 > self.limits.segment_bytes / 4 {
            return Err(PackError::PayloadTooLarge);
        }
        self.append(key, payload)?;
        self.note_change()
    }

    /// Forgets `key` (its photo was deleted or re-rendered under a new key).
    pub fn remove(&mut self, key: &str) -> Result<(), PackError> {
        if self.slots.remove(key).is_none() {
            return Ok(());
        }
        self.note_change()
    }

    fn note_change(&mut self) -> Result<(), PackError> {
        self.changes_since_save += 1;
        if self.changes_since_save >= CHANGES_PER_INDEX_SAVE {
            self.save_index()?;
        }
        Ok(())
    }

    /// Writes the index snapshot so the next open skips scanning.
    pub fn save_index(&mut self) -> Result<(), PackError> {
        let snapshot = IndexSnapshot {
            next_segment: self.next_segment,
            covered: self.segments.iter().map(|(&id, s)| (id, s.len)).collect(),
            entries: self
                .slots
                .iter()
                .map(|(key, slot)| (key.clone(), slot.location))
                .collect(),
        };
        let staging = self.dir.join(INDEX_STAGING_FILE);
        fs::write(&staging, encode_index(&snapshot))?;
        fs::rename(&staging, self.dir.join(INDEX_FILE))?;
        self.changes_since_save = 0;
        Ok(())
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    #[must_use]
    pub fn segment_count(&self) -> usize {
        self.segments.len()
    }

    #[must_use]
    pub fn disk_bytes(&self) -> u64 {
        self.segments.values().map(|segment| segment.len).sum()
    }

    fn segment_path(&self, id: u64) -> PathBuf {
        self.dir.join(format!("seg-{id:08}.pack"))
    }

    fn adopt_snapshot(&mut self, snapshot: &IndexSnapshot) {
        for (key, location) in &snapshot.entries {
            let covered = snapshot.covered.get(&location.segment).copied();
            let on_disk = self.segments.get(&location.segment).map(|s| s.len);
            let end = location.offset + location.record_len(key.len());
            if covered.is_some_and(|c| end <= c) && on_disk.is_some_and(|len| end <= len) {
                self.slots.insert(
                    key.clone(),
                    Slot {
                        location: *location,
                        referenced: false,
                    },
                );
            }
        }
    }

    /// Indexes records from `from` to the end of segment `id`, truncating the
    /// segment at the first record that does not read back whole.
    fn scan_tail(&mut self, id: u64, from: u64) -> Result<(), PackError> {
        let Some(segment) = self.segments.get_mut(&id) else {
            return Ok(());
        };
        let start = if from <= segment.len { from } else { 0 };
        let mut tail: Vec<u8> = Vec::new();
        segment.file.seek(SeekFrom::Start(start))?;
        segment.file.read_to_end(&mut tail)?;
        let mut cursor = 0usize;
        let mut found: Vec<(String, Location)> = Vec::new();
        while let Some((key, payload_len, record_len)) = parse_record(&tail[cursor..]) {
            let location = Location {
                segment: id,
                offset: start + cursor as u64,
                payload_len,
            };
            found.push((key, location));
            cursor += record_len;
        }
        let good_len = start + cursor as u64;
        if good_len < segment.len {
            segment.file.set_len(good_len)?;
            segment.len = good_len;
        }
        for (key, location) in found {
            if self
                .slots
                .get(&key)
                .is_some_and(|slot| slot.location.segment > id)
            {
                continue;
            }
            self.slots.insert(
                key,
                Slot {
                    location,
                    referenced: false,
                },
            );
        }
        Ok(())
    }

    fn read_record(&mut self, location: Location, key: &str) -> Option<Vec<u8>> {
        let segment = self.segments.get_mut(&location.segment)?;
        let len = usize::try_from(location.record_len(key.len())).ok()?;
        let mut record = vec![0u8; len];
        segment.file.seek(SeekFrom::Start(location.offset)).ok()?;
        segment.file.read_exact(&mut record).ok()?;
        let (stored_key, payload_len, _) = parse_record(&record)?;
        if stored_key != key || payload_len != location.payload_len {
            return None;
        }
        let payload_start = RECORD_HEADER_LEN + key.len();
        Some(record[payload_start..payload_start + payload_len as usize].to_vec())
    }

    fn append(&mut self, key: &str, payload: &[u8]) -> Result<(), PackError> {
        let record = encode_record(key, payload);
        // Starting a segment can retire the oldest one, whose read entries are
        // copied into the new segment first, so the room is checked again.
        while self
            .segments
            .last_key_value()
            .map_or(u64::MAX, |(_, s)| s.len)
            .saturating_add(record.len() as u64)
            > self.limits.segment_bytes
        {
            self.start_segment()?;
        }
        let mut active = self
            .segments
            .last_entry()
            .ok_or(PackError::Io(io::ErrorKind::NotFound))?;
        let id = *active.key();
        let segment = active.get_mut();
        segment.file.seek(SeekFrom::Start(segment.len))?;
        segment.file.write_all(&record)?;
        let location = Location {
            segment: id,
            offset: segment.len,
            payload_len: payload.len() as u32,
        };
        segment.len += record.len() as u64;
        self.slots.insert(
            key.to_owned(),
            Slot {
                location,
                referenced: false,
            },
        );
        Ok(())
    }

    fn start_segment(&mut self) -> Result<(), PackError> {
        let id = self.next_segment;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(self.segment_path(id))?;
        self.next_segment += 1;
        self.segments.insert(id, Segment { file, len: 0 });
        while self.segments.len() > self.limits.max_segments {
            self.retire_oldest_segment()?;
        }
        Ok(())
    }

    /// Deletes the oldest segment after copying forward the entries that
    /// were read since they were written, clearing their reference bit.
    fn retire_oldest_segment(&mut self) -> Result<(), PackError> {
        let Some((&oldest, _)) = self.segments.first_key_value() else {
            return Ok(());
        };
        let resident: Vec<(String, Slot)> = self
            .slots
            .iter()
            .filter(|(_, slot)| slot.location.segment == oldest)
            .map(|(key, slot)| (key.clone(), *slot))
            .collect();
        let survivors: Vec<(String, Vec<u8>)> = resident
            .iter()
            .filter(|(_, slot)| slot.referenced)
            .filter_map(|(key, slot)| Some((key.clone(), self.read_record(slot.location, key)?)))
            .collect();
        for (key, _) in &resident {
            self.slots.remove(key);
        }
        self.segments.remove(&oldest);
        fs::remove_file(self.segment_path(oldest))?;
        for (key, payload) in survivors {
            self.append(&key, &payload)?;
        }
        Ok(())
    }
}

impl Drop for ThumbPack {
    fn drop(&mut self) {
        if self.changes_since_save > 0 {
            let _ = self.save_index();
        }
    }
}

/// Key, payload length and total length of the record at the start of
/// `bytes`, if one is there whole and intact.
fn parse_record(bytes: &[u8]) -> Option<(String, u32, usize)> {
    let (key_len, payload_len) = decode_header(bytes.get(..RECORD_HEADER_LEN)?)?;
    let record_len = RECORD_HEADER_LEN + key_len + payload_len + RECORD_TRAILER_LEN;
    let body = bytes.get(RECORD_HEADER_LEN..record_len)?;
    let (key, _) = decode_body(body, key_len)?;
    Some((key.to_owned(), u32::try_from(payload_len).ok()?, record_len))
}

fn segment_ids(dir: &Path) -> Result<Vec<u64>, PackError> {
    let mut ids: Vec<u64> = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?;
            name.strip_prefix("seg-")?
                .strip_suffix(".pack")?
                .parse()
                .ok()
        })
        .collect();
    ids.sort_unstable();
    Ok(ids)
}
