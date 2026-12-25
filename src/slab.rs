//! Slab allocator — fixed-size object caches over byte arenas.
//!
//! Each `Slab` owns one contiguous `Vec<u8>` arena carved into
//! fixed-size slots with a free list and an in-use bitmap (so
//! double-frees are rejected). `SlabCache` groups slabs for one size
//! class; `SlabSet` routes `alloc(size)` to the smallest fitting
//! class. Mechanism only — callers store bytes; typed wrappers can
//! layer on top.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

/// Errors from slab operations.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SlabError {
    /// Object size is zero.
    #[error("object size must be > 0")]
    ZeroSize,
    /// Alignment is not a power of two.
    #[error("alignment must be a power of two")]
    BadAlign,
    /// No slab can satisfy the allocation (cap reached).
    #[error("slab cache exhausted (max_slabs={0})")]
    Exhausted(usize),
    /// Pointer is not a valid slot in this cache.
    #[error("invalid or foreign pointer {0:#x}")]
    BadPointer(u64),
    /// Pointer is already free.
    #[error("pointer {0:#x} already freed")]
    DoubleFree(u64),
    /// Write payload exceeds the slot size.
    #[error("payload {0} bytes exceeds slot size {1}")]
    TooLarge(usize, usize),
}

/// Result alias for slab operations.
pub type SlabResult<T> = Result<T, SlabError>;

/// A pointer into slab-managed memory: slab id + slot index packed
/// into a u64 (`slab_id << 32 | slot`). Callers use it opaquely.
pub type SlabPtr = u64;

const SLOT_SHIFT: u32 = 32;

fn pack(slab: u32, slot: u32) -> SlabPtr {
    ((slab as u64) << SLOT_SHIFT) | slot as u64
}

fn unpack(ptr: SlabPtr) -> (u32, u32) {
    ((ptr >> SLOT_SHIFT) as u32, ptr as u32)
}

/// Configuration for slab caches.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlabConfig {
    /// Bytes per object slot (rounded up to alignment).
    pub object_size: usize,
    /// Slots per slab.
    pub slots_per_slab: usize,
    /// Maximum slabs per size class before `Exhausted`.
    pub max_slabs: usize,
    /// Alignment of each slot (power of two).
    #[serde(default = "default_align")]
    pub align: usize,
}

fn default_align() -> usize {
    8
}

impl Default for SlabConfig {
    fn default() -> Self {
        Self {
            object_size: 64,
            slots_per_slab: 64,
            max_slabs: 16,
            align: 8,
        }
    }
}

/// One slab: a `Vec<u8>` arena + free slot list + in-use bitmap.
#[derive(Debug)]
struct Slab {
    /// Slot size in bytes (aligned).
    slot_size: usize,
    /// Arena bytes: slot_size * slots.
    arena: Vec<u8>,
    /// Free slot indices.
    free: VecDeque<u32>,
    /// In-use flags per slot (double-free detection).
    in_use: Vec<bool>,
    /// Live (allocated) slot count.
    live: usize,
}

impl Slab {
    fn new(slot_size: usize, slots: usize) -> Self {
        Self {
            slot_size,
            arena: vec![0u8; slot_size * slots],
            free: (0..slots as u32).collect(),
            in_use: vec![false; slots],
            live: 0,
        }
    }

    fn alloc(&mut self) -> Option<u32> {
        let slot = self.free.pop_front()?;
        self.in_use[slot as usize] = true;
        self.live += 1;
        Some(slot)
    }

    /// Free a slot; caller guarantees it was allocated.
    fn free_slot(&mut self, slot: u32) {
        self.in_use[slot as usize] = false;
        self.free.push_back(slot);
        self.live -= 1;
    }

    /// Bytes for a slot.
    fn slot_bytes(&mut self, slot: u32) -> &mut [u8] {
        let off = slot as usize * self.slot_size;
        &mut self.arena[off..off + self.slot_size]
    }
}

/// Resolve `(slab_id, slot)` to a slab + slot index, validating bounds.
fn locate(slabs: &mut [Slab], slots_per_slab: usize, ptr: SlabPtr) -> SlabResult<(&mut Slab, u32)> {
    let (slab_id, slot) = unpack(ptr);
    let slab = slabs
        .get_mut(slab_id as usize)
        .ok_or(SlabError::BadPointer(ptr))?;
    if slot as usize >= slots_per_slab {
        return Err(SlabError::BadPointer(ptr));
    }
    Ok((slab, slot))
}

/// A cache of slabs for one size class.
#[derive(Debug)]
pub struct SlabCache {
    cfg: SlabConfig,
    slabs: Vec<Slab>,
    /// Aligned slot size.
    slot_size: usize,
}

impl SlabCache {
    /// Create a cache from config.
    pub fn new(cfg: SlabConfig) -> SlabResult<Self> {
        if cfg.object_size == 0 || cfg.slots_per_slab == 0 {
            return Err(SlabError::ZeroSize);
        }
        if !cfg.align.is_power_of_two() {
            return Err(SlabError::BadAlign);
        }
        let slot_size = cfg.object_size.div_ceil(cfg.align) * cfg.align;
        Ok(Self {
            cfg,
            slabs: Vec::new(),
            slot_size,
        })
    }

    /// Bytes per slot (aligned).
    pub fn slot_size(&self) -> usize {
        self.slot_size
    }

    /// Slabs created so far.
    pub fn slab_count(&self) -> usize {
        self.slabs.len()
    }

    /// Total slots across all slabs.
    pub fn total_slots(&self) -> usize {
        self.slabs.len() * self.cfg.slots_per_slab
    }

    /// Live (allocated) slots.
    pub fn live_slots(&self) -> usize {
        self.slabs.iter().map(|s| s.live).sum()
    }

    /// Arena bytes currently held.
    pub fn arena_bytes(&self) -> usize {
        self.slabs.iter().map(|s| s.arena.len()).sum()
    }

    /// Allocate one object. Returns a `SlabPtr`.
    pub fn alloc(&mut self) -> SlabResult<SlabPtr> {
        for (si, slab) in self.slabs.iter_mut().enumerate() {
            if let Some(slot) = slab.alloc() {
                return Ok(pack(si as u32, slot));
            }
        }
        if self.slabs.len() >= self.cfg.max_slabs {
            return Err(SlabError::Exhausted(self.cfg.max_slabs));
        }
        let mut slab = Slab::new(self.slot_size, self.cfg.slots_per_slab);
        let slot = slab.alloc().expect("fresh slab has free slots");
        let id = self.slabs.len() as u32;
        self.slabs.push(slab);
        Ok(pack(id, slot))
    }

    /// Free a pointer previously returned by `alloc`.
    pub fn free(&mut self, ptr: SlabPtr) -> SlabResult<()> {
        let (slab, slot) = locate(&mut self.slabs, self.cfg.slots_per_slab, ptr)?;
        if !slab.in_use[slot as usize] {
            return Err(SlabError::DoubleFree(ptr));
        }
        slab.free_slot(slot);
        Ok(())
    }

    /// Mutable byte access to an allocated slot.
    pub fn write(&mut self, ptr: SlabPtr, data: &[u8]) -> SlabResult<()> {
        let (slab_id, slot) = unpack(ptr);
        let slab = self
            .slabs
            .get_mut(slab_id as usize)
            .ok_or(SlabError::BadPointer(ptr))?;
        if slot as usize >= self.cfg.slots_per_slab {
            return Err(SlabError::BadPointer(ptr));
        }
        if data.len() > self.slot_size {
            return Err(SlabError::TooLarge(data.len(), self.slot_size));
        }
        let dst = slab.slot_bytes(slot);
        dst[..data.len()].copy_from_slice(data);
        Ok(())
    }

    /// Read back the full slot contents.
    pub fn read(&self, ptr: SlabPtr) -> SlabResult<Vec<u8>> {
        let (slab_id, slot) = unpack(ptr);
        let slab = self
            .slabs
            .get(slab_id as usize)
            .ok_or(SlabError::BadPointer(ptr))?;
        if slot as usize >= self.cfg.slots_per_slab {
            return Err(SlabError::BadPointer(ptr));
        }
        let off = slot as usize * slab.slot_size;
        Ok(slab.arena[off..off + slab.slot_size].to_vec())
    }
}

/// Multi-class slab cache: routes `alloc(size)` to the smallest
/// configured class that fits.
#[derive(Debug)]
pub struct SlabSet {
    /// Classes keyed by aligned object size.
    classes: BTreeMap<usize, SlabCache>,
    /// Config template for auto-created classes.
    template: SlabConfig,
}

impl SlabSet {
    /// Create an empty set with a config template.
    pub fn new(template: SlabConfig) -> Self {
        Self {
            classes: BTreeMap::new(),
            template,
        }
    }

    /// Register an explicit size class.
    pub fn add_class(&mut self, object_size: usize) -> SlabResult<()> {
        let key = Self::class_key(object_size, self.template.align);
        if !self.classes.contains_key(&key) {
            let mut cfg = self.template.clone();
            cfg.object_size = key;
            self.classes.insert(key, SlabCache::new(cfg)?);
        }
        Ok(())
    }

    fn class_key(size: usize, align: usize) -> usize {
        size.div_ceil(align) * align
    }

    /// Allocate `size` bytes; returns ptr + the class key used.
    pub fn alloc(&mut self, size: usize) -> SlabResult<(SlabPtr, usize)> {
        if size == 0 {
            return Err(SlabError::ZeroSize);
        }
        let key = Self::class_key(size, self.template.align);
        if !self.classes.contains_key(&key) {
            self.add_class(key)?;
        }
        let cache = self.classes.get_mut(&key).expect("class just ensured");
        let ptr = cache.alloc()?;
        Ok((ptr, key))
    }

    /// Free a pointer. Class is recovered by scanning classes —
    /// O(number of classes); callers on hot paths should keep the key
    /// returned by `alloc` and use a typed wrapper instead.
    pub fn free_any(&mut self, ptr: SlabPtr) -> SlabResult<()> {
        let mut first_err = None;
        for cache in self.classes.values_mut() {
            match cache.free(ptr) {
                Ok(()) => return Ok(()),
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
            }
        }
        Err(first_err.unwrap_or(SlabError::BadPointer(ptr)))
    }

    /// Write payload bytes to a pointer in a known class.
    pub fn write(&mut self, ptr: SlabPtr, class: usize, data: &[u8]) -> SlabResult<()> {
        let cache = self
            .classes
            .get_mut(&class)
            .ok_or(SlabError::BadPointer(ptr))?;
        cache.write(ptr, data)
    }

    /// Read a full slot from a pointer in a known class.
    pub fn read(&self, ptr: SlabPtr, class: usize) -> SlabResult<Vec<u8>> {
        let cache = self.classes.get(&class).ok_or(SlabError::BadPointer(ptr))?;
        cache.read(ptr)
    }

    /// Stats: (class_key, live, total_slots, slabs) per class.
    pub fn stats(&self) -> Vec<(usize, usize, usize, usize)> {
        self.classes
            .iter()
            .map(|(&k, c)| (k, c.live_slots(), c.total_slots(), c.slab_count()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(size: usize, slots: usize, max: usize) -> SlabConfig {
        SlabConfig {
            object_size: size,
            slots_per_slab: slots,
            max_slabs: max,
            align: 8,
        }
    }

    #[test]
    fn alloc_write_read_free() {
        let mut c = SlabCache::new(cfg(16, 4, 2)).unwrap();
        let p = c.alloc().unwrap();
        c.write(p, b"hello").unwrap();
        let back = c.read(p).unwrap();
        assert_eq!(&back[..5], b"hello");
        assert_eq!(c.live_slots(), 1);
        c.free(p).unwrap();
        assert_eq!(c.live_slots(), 0);
    }

    #[test]
    fn slots_align_size() {
        let c = SlabCache::new(cfg(13, 4, 1)).unwrap();
        assert_eq!(c.slot_size(), 16); // 13 → 16 with align 8
    }

    #[test]
    fn new_slab_on_exhaustion() {
        let mut c = SlabCache::new(cfg(8, 2, 2)).unwrap();
        let p1 = c.alloc().unwrap();
        let p2 = c.alloc().unwrap();
        let p3 = c.alloc().unwrap(); // second slab
        assert_eq!(c.slab_count(), 2);
        assert_ne!(p1, p3);
        c.free(p1).unwrap();
        c.free(p2).unwrap();
        c.free(p3).unwrap();
        assert_eq!(c.live_slots(), 0);
    }

    #[test]
    fn max_slabs_enforced() {
        let mut c = SlabCache::new(cfg(8, 1, 1)).unwrap();
        c.alloc().unwrap();
        assert!(matches!(c.alloc(), Err(SlabError::Exhausted(1))));
    }

    #[test]
    fn bad_and_double_free_rejected() {
        let mut c = SlabCache::new(cfg(8, 4, 1)).unwrap();
        assert!(matches!(c.free(pack(9, 0)), Err(SlabError::BadPointer(_))));
        let p = c.alloc().unwrap();
        c.free(p).unwrap();
        assert!(matches!(c.free(p), Err(SlabError::DoubleFree(_))));
    }

    #[test]
    fn oversize_write_rejected() {
        let mut c = SlabCache::new(cfg(8, 4, 1)).unwrap();
        let p = c.alloc().unwrap();
        assert!(matches!(
            c.write(p, &[0u8; 16]),
            Err(SlabError::TooLarge(_, _))
        ));
    }

    #[test]
    fn slabset_routes_by_size() {
        let mut set = SlabSet::new(cfg(8, 8, 4));
        let (p8, k8) = set.alloc(8).unwrap();
        let (p20, k20) = set.alloc(20).unwrap();
        assert_eq!(k8, 8);
        assert_eq!(k20, 24); // 20 → 24 with align 8
        set.write(p8, k8, b"abcdefgh").unwrap();
        assert!(set.free_any(p8).is_ok());
        assert!(set.free_any(p20).is_ok());
        let stats = set.stats();
        assert_eq!(stats.len(), 2);
    }

    #[test]
    fn zero_and_bad_align_rejected() {
        assert!(SlabCache::new(cfg(0, 4, 1)).is_err());
        let mut bad = cfg(8, 4, 1);
        bad.align = 3;
        assert!(matches!(SlabCache::new(bad), Err(SlabError::BadAlign)));
        let mut set = SlabSet::new(cfg(8, 8, 4));
        assert!(set.alloc(0).is_err());
    }
}
