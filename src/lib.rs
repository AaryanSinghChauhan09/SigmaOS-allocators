//! SigmaOS-allocators — low-level Rust memory allocation primitives.
//!
//! - [`buddy`]: power-of-two buddy frame allocator — free lists per
//!   order, split-on-alloc, recursive merge-on-free over a contiguous
//!   frame range.
//! - [`slab`]: fixed-size slab caches — per-class arenas with free
//!   lists and in-use bitmaps (double-free safe), plus a multi-class
//!   [`slab::SlabSet`] router.
//!
//! Both are mechanism-only: the buddy allocator hands out frame
//! indices and the slab allocator hands out packed pointers into
//! byte arenas. Neither touches real RAM — callers map indices to
//! memory themselves.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod buddy;
pub mod slab;

pub use buddy::{BuddyAllocator, BuddyError, BuddyResult};
pub use slab::{SlabCache, SlabConfig, SlabError, SlabPtr, SlabResult, SlabSet};
