//! Maple's photo grid drawn as a GPU surface (#6556, #6557).
//!
//! [`grid::GridModel`] owns layout, scroll position, selection and what to
//! load next; it has no GPU or platform code, so every shell runs the same
//! logic. [`render::GridRenderer`] draws the model's tiles with wgpu into
//! whatever surface the host attached: a browser canvas, a `CAMetalLayer`,
//! an `ANativeWindow` or a texture shared with GPUI.
//!
//! The surface never opens files. The host reads bytes however its platform
//! allows (File System Access, security-scoped URLs, SAF, `fetch`) and hands
//! back decoded tiles through [`grid::GridModel::deliver`].

pub mod atlas;
#[path = "generated/grid_contract.rs"]
mod contract;
pub mod grid;
pub mod labels;
pub mod layout;
pub mod marks;
#[cfg(not(target_arch = "wasm32"))]
pub mod picture;
pub mod places;
pub mod render;
pub mod theme;
pub mod wholes;
pub mod zoom;
