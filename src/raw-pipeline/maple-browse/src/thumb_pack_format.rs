//! On-disk layout of the packed thumbnail tier.
//!
//! A segment file is a run of records:
//!
//! ```text
//! magic u32 | key_len u16 | payload_len u32 | key | payload | crc32 u32
//! ```
//!
//! little-endian, the CRC-32 over key and payload. The index
//! file is a snapshot of where every live record is, so opening a pack does
//! not read every segment:
//!
//! ```text
//! magic u32 | version u32 | next_segment u64
//! | segment_count u32 | (segment u64 | covered_len u64)*
//! | entry_count u32 | (segment u64 | offset u64 | payload_len u32 | key_len u16 | key)*
//! | crc32 u32
//! ```
//!
//! `covered_len` is how much of a segment the snapshot accounts for; records
//! appended after it are recovered by scanning just that tail.

use std::collections::BTreeMap;
use std::collections::HashMap;

pub(crate) const RECORD_MAGIC: u32 = 0x3150_544d;
pub(crate) const INDEX_MAGIC: u32 = 0x4950_544d;
pub(crate) const INDEX_VERSION: u32 = 1;
pub(crate) const RECORD_HEADER_LEN: usize = 10;
pub(crate) const RECORD_TRAILER_LEN: usize = 4;

/// Where one record lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Location {
    pub segment: u64,
    pub offset: u64,
    pub payload_len: u32,
}

impl Location {
    pub fn record_len(&self, key_len: usize) -> u64 {
        (RECORD_HEADER_LEN + key_len + self.payload_len as usize + RECORD_TRAILER_LEN) as u64
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct IndexSnapshot {
    pub next_segment: u64,
    pub covered: BTreeMap<u64, u64>,
    pub entries: HashMap<String, Location>,
}

pub(crate) fn checksum(parts: &[&[u8]]) -> u32 {
    let mut hasher = crc32fast::Hasher::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize()
}

pub(crate) fn encode_record(key: &str, payload: &[u8]) -> Vec<u8> {
    let key_len = u16::try_from(key.len()).unwrap_or(u16::MAX);
    let payload_len = u32::try_from(payload.len()).unwrap_or(u32::MAX);
    let mut record =
        Vec::with_capacity(RECORD_HEADER_LEN + key.len() + payload.len() + RECORD_TRAILER_LEN);
    record.extend_from_slice(&RECORD_MAGIC.to_le_bytes());
    record.extend_from_slice(&key_len.to_le_bytes());
    record.extend_from_slice(&payload_len.to_le_bytes());
    record.extend_from_slice(key.as_bytes());
    record.extend_from_slice(payload);
    record.extend_from_slice(&checksum(&[key.as_bytes(), payload]).to_le_bytes());
    record
}

/// A record header: key and payload lengths, or `None` if `header` is not
/// the start of a record.
pub(crate) fn decode_header(header: &[u8]) -> Option<(usize, usize)> {
    let magic = u32::from_le_bytes(header.get(0..4)?.try_into().ok()?);
    if magic != RECORD_MAGIC {
        return None;
    }
    let key_len = u16::from_le_bytes(header.get(4..6)?.try_into().ok()?);
    let payload_len = u32::from_le_bytes(header.get(6..10)?.try_into().ok()?);
    Some((usize::from(key_len), payload_len as usize))
}

/// Splits a record body (everything after the header) into key and payload
/// when its checksum holds.
pub(crate) fn decode_body(body: &[u8], key_len: usize) -> Option<(&str, &[u8])> {
    let checksum_at = body.len().checked_sub(RECORD_TRAILER_LEN)?;
    let (key, payload) = body.get(..checksum_at)?.split_at_checked(key_len)?;
    let stored = u32::from_le_bytes(body.get(checksum_at..)?.try_into().ok()?);
    if stored != checksum(&[key, payload]) {
        return None;
    }
    Some((std::str::from_utf8(key).ok()?, payload))
}

pub(crate) fn encode_index(snapshot: &IndexSnapshot) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(&INDEX_MAGIC.to_le_bytes());
    out.extend_from_slice(&INDEX_VERSION.to_le_bytes());
    out.extend_from_slice(&snapshot.next_segment.to_le_bytes());
    out.extend_from_slice(&(snapshot.covered.len() as u32).to_le_bytes());
    for (segment, covered) in &snapshot.covered {
        out.extend_from_slice(&segment.to_le_bytes());
        out.extend_from_slice(&covered.to_le_bytes());
    }
    out.extend_from_slice(&(snapshot.entries.len() as u32).to_le_bytes());
    for (key, location) in &snapshot.entries {
        out.extend_from_slice(&location.segment.to_le_bytes());
        out.extend_from_slice(&location.offset.to_le_bytes());
        out.extend_from_slice(&location.payload_len.to_le_bytes());
        out.extend_from_slice(&(key.len() as u16).to_le_bytes());
        out.extend_from_slice(key.as_bytes());
    }
    let sum = checksum(&[&out]);
    out.extend_from_slice(&sum.to_le_bytes());
    out
}

/// The snapshot in `bytes`, or `None` when it is from another version, cut
/// short or corrupt (the pack then rebuilds from its segments).
pub(crate) fn decode_index(bytes: &[u8]) -> Option<IndexSnapshot> {
    let body_len = bytes.len().checked_sub(4)?;
    let (body, stored) = bytes.split_at(body_len);
    if u32::from_le_bytes(stored.try_into().ok()?) != checksum(&[body]) {
        return None;
    }
    let mut reader = Reader { bytes: body };
    if reader.u32()? != INDEX_MAGIC || reader.u32()? != INDEX_VERSION {
        return None;
    }
    let next_segment = reader.u64()?;
    let covered: BTreeMap<u64, u64> = (0..reader.u32()?)
        .map(|_| Some((reader.u64()?, reader.u64()?)))
        .collect::<Option<_>>()?;
    let entries: HashMap<String, Location> = (0..reader.u32()?)
        .map(|_| {
            let segment = reader.u64()?;
            let offset = reader.u64()?;
            let payload_len = reader.u32()?;
            let key_len = usize::from(reader.u16()?);
            let key = std::str::from_utf8(reader.take(key_len)?).ok()?.to_owned();
            Some((
                key,
                Location {
                    segment,
                    offset,
                    payload_len,
                },
            ))
        })
        .collect::<Option<_>>()?;
    reader.bytes.is_empty().then_some(IndexSnapshot {
        next_segment,
        covered,
        entries,
    })
}

struct Reader<'buf> {
    bytes: &'buf [u8],
}

impl<'buf> Reader<'buf> {
    fn take(&mut self, len: usize) -> Option<&'buf [u8]> {
        let (head, tail) = self.bytes.split_at_checked(len)?;
        self.bytes = tail;
        Some(head)
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
}
