//! Grid loading that every Maple shell shares (#6463).
//!
//! - [`wanted::WantedQueue`]: what to load next, ordered by what the view
//!   wants this frame; queued work nobody wants any more is dropped before it
//!   starts.
//! - [`loader::Loader`]: worker threads driven by a [`wanted::WantedQueue`].
//! - [`budget::DecodedBudget`]: decoded images under a byte budget, never
//!   evicting what a view has pinned.
//! - [`thumb_pack::ThumbPack`]: small thumbnails packed into a few segment
//!   files, the per-device hot tier in front of `.maple/thumbs`.

pub mod budget;
pub mod loader;
pub mod query;
pub mod thumb_pack;
mod thumb_pack_format;
pub mod wanted;

#[cfg(test)]
mod budget_tests;
#[cfg(test)]
mod loader_tests;
#[cfg(test)]
mod query_tests;
#[cfg(test)]
mod thumb_pack_tests;
#[cfg(test)]
mod wanted_tests;
