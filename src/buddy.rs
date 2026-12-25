//! Buddy allocator — power-of-two frame-block allocator.
//!
//! Classic kernel buddy system: a contiguous range of `2^max_order`
//! frames is managed as free lists per order. Allocation finds the
//! smallest order that can satisfy the request, splits larger blocks
//! down, and deallocation merges with a free buddy recursively.
//!
//! Frame indices are `usize` offsets into the managed range; callers
//! map them to real memory themselves (this crate is mechanism, not
//! policy — it never touches actual RAM).

use std::collections::BTreeSet;

/// Errors from buddy allocator operations.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BuddyError {
    /// Total frames is not a power of two (or is zero).
    #[error("total frames must be a non-zero power of two, got {0}")]
    BadTotal(usize),
    /// Requested order exceeds the maximum order.
    #[error("order {0} exceeds max order {1}")]
    OrderTooLarge(usize, usize),
    /// No free block can satisfy the request.
    #[error("out of memory: no free block for order {0}")]
    OutOfMemory(usize),
    /// The frame index is outside the managed range or misaligned.
    #[error("invalid frame index {0} for order {1}")]
    BadIndex(usize, usize),
    /// The block at `index`/`order` is not currently allocated.
    #[error("block at index {0} order {1} is not allocated")]
    NotAllocated(usize, usize),
    /// The block at `index`/`order` is already allocated.
    #[error("block at index {0} order {1} is already allocated")]
    AlreadyAllocated(usize, usize),
}

/// Result alias for buddy operations.
pub type BuddyResult<T> = Result<T, BuddyError>;

/// A buddy allocator over `2^max_order` frames.
#[derive(Debug)]
pub struct BuddyAllocator {
    /// Total frames managed (always a power of two).
    total: usize,
    /// Maximum order = log2(total).
    max_order: usize,
    /// Free block start-indices per order.
    free: Vec<BTreeSet<usize>>,
    /// Allocated blocks as (start_index, order) — for validation and
    /// stats. Kept sorted by start index.
    allocated: Vec<(usize, usize)>,
}

impl BuddyAllocator {
    /// Create an allocator managing `total_frames` frames. Must be a
    /// non-zero power of two.
    pub fn new(total_frames: usize) -> BuddyResult<Self> {
        if total_frames == 0 || !total_frames.is_power_of_two() {
            return Err(BuddyError::BadTotal(total_frames));
        }
        let max_order = total_frames.trailing_zeros() as usize;
        let mut free = vec![BTreeSet::new(); max_order + 1];
        free[max_order].insert(0);
        Ok(Self {
            total: total_frames,
            max_order,
            free,
            allocated: Vec::new(),
        })
    }

    /// Total managed frames.
    pub fn total_frames(&self) -> usize {
        self.total
    }

    /// Maximum allocation order (one block = `1 << max_order` frames).
    pub fn max_order(&self) -> usize {
        self.max_order
    }

    /// Number of free frames across all orders.
    pub fn free_frames(&self) -> usize {
        self.free
            .iter()
            .enumerate()
            .map(|(o, s)| s.len() * (1usize << o))
            .sum()
    }

    /// Number of allocated frames.
    pub fn allocated_frames(&self) -> usize {
        self.allocated.iter().map(|&(_, o)| 1usize << o).sum()
    }

    /// Free block count per order (index = order).
    pub fn free_counts(&self) -> Vec<usize> {
        self.free.iter().map(BTreeSet::len).collect()
    }

    /// Whether `(index, order)` is currently allocated.
    pub fn is_allocated(&self, index: usize, order: usize) -> bool {
        self.allocated
            .iter()
            .any(|&(i, o)| i == index && o == order)
    }

    /// Validate that a block lies inside the managed range and is
    /// aligned to its order.
    fn check_block(&self, index: usize, order: usize) -> BuddyResult<()> {
        if order > self.max_order {
            return Err(BuddyError::OrderTooLarge(order, self.max_order));
        }
        let size = 1usize << order;
        if index >= self.total || index % size != 0 {
            return Err(BuddyError::BadIndex(index, order));
        }
        Ok(())
    }

    /// Allocate a block of `1 << order` frames. Returns the start
    /// index. `Err(OutOfMemory)` when no block is available.
    pub fn alloc(&mut self, order: usize) -> BuddyResult<usize> {
        if order > self.max_order {
            return Err(BuddyError::OrderTooLarge(order, self.max_order));
        }
        // Find smallest order >= requested with a free block.
        let mut src = order;
        while src <= self.max_order && self.free[src].is_empty() {
            src += 1;
        }
        if src > self.max_order {
            return Err(BuddyError::OutOfMemory(order));
        }
        let idx = *self.free[src].iter().next().unwrap();
        self.free[src].remove(&idx);
        // Split down to the requested order, inserting buddies.
        while src > order {
            src -= 1;
            let buddy = idx + (1usize << src);
            self.free[src].insert(buddy);
        }
        self.check_block(idx, order)?;
        self.allocated.push((idx, order));
        Ok(idx)
    }

    /// Free a previously allocated block. Merges with its buddy while
    /// the buddy is free.
    pub fn dealloc(&mut self, index: usize, order: usize) -> BuddyResult<()> {
        self.check_block(index, order)?;
        if !self.is_allocated(index, order) {
            return Err(BuddyError::NotAllocated(index, order));
        }
        self.allocated.retain(|&(i, o)| !(i == index && o == order));
        let mut idx = index;
        let mut ord = order;
        loop {
            let buddy = idx ^ (1usize << ord);
            if self.free[ord].remove(&buddy) {
                // Buddy was free: merge into the parent block.
                idx = idx.min(buddy);
                ord += 1;
                if ord > self.max_order {
                    break;
                }
            } else {
                self.free[ord].insert(idx);
                break;
            }
        }
        Ok(())
    }

    /// Allocate the smallest order that fits `frames` requested.
    pub fn alloc_frames(&mut self, frames: usize) -> BuddyResult<(usize, usize)> {
        if frames == 0 {
            return Err(BuddyError::BadTotal(0));
        }
        // ceil(log2(frames)) via leading zeros of frames-1.
        let ord = (usize::BITS - (frames - 1).leading_zeros()) as usize;
        let idx = self.alloc(ord)?;
        Ok((idx, ord))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_requires_power_of_two() {
        assert!(BuddyAllocator::new(0).is_err());
        assert!(BuddyAllocator::new(1000).is_err());
        assert!(BuddyAllocator::new(1024).is_ok());
    }

    #[test]
    fn alloc_dealloc_roundtrip() {
        let mut a = BuddyAllocator::new(1024).unwrap();
        let i0 = a.alloc(0).unwrap();
        let i1 = a.alloc(0).unwrap();
        assert_ne!(i0, i1);
        assert_eq!(a.allocated_frames(), 2);
        assert_eq!(a.free_frames(), 1022);
        a.dealloc(i0, 0).unwrap();
        a.dealloc(i1, 0).unwrap();
        assert_eq!(a.free_frames(), 1024);
        assert_eq!(a.free_counts()[10], 1); // fully merged back to one block
    }

    #[test]
    fn split_and_merge() {
        let mut a = BuddyAllocator::new(16).unwrap();
        let big = a.alloc(4).unwrap(); // whole space
        assert_eq!(big, 0);
        assert_eq!(a.free_frames(), 0);
        a.dealloc(0, 4).unwrap();
        // allocate two order-3 blocks: 0-7 and 8-15
        let x = a.alloc(3).unwrap();
        let y = a.alloc(3).unwrap();
        assert_eq!((x, y), (0, 8));
        a.dealloc(x, 3).unwrap();
        a.dealloc(y, 3).unwrap();
        assert_eq!(a.free_counts()[4], 1); // merged back
    }

    #[test]
    fn out_of_memory() {
        let mut a = BuddyAllocator::new(4).unwrap();
        a.alloc(2).unwrap();
        assert!(matches!(a.alloc(0), Err(BuddyError::OutOfMemory(0))));
        assert!(matches!(a.alloc(3), Err(BuddyError::OrderTooLarge(3, 2))));
    }

    #[test]
    fn double_free_rejected() {
        let mut a = BuddyAllocator::new(8).unwrap();
        let i = a.alloc(0).unwrap();
        a.dealloc(i, 0).unwrap();
        assert!(matches!(
            a.dealloc(i, 0),
            Err(BuddyError::NotAllocated(_, _))
        ));
    }

    #[test]
    fn misaligned_rejected() {
        let mut a = BuddyAllocator::new(16).unwrap();
        a.alloc(2).unwrap(); // takes 0..4
        assert!(matches!(a.dealloc(2, 2), Err(BuddyError::BadIndex(2, 2))));
    }

    #[test]
    fn alloc_frames_rounds_up() {
        let mut a = BuddyAllocator::new(64).unwrap();
        let (i, o) = a.alloc_frames(5).unwrap(); // needs order 3 (8 frames)
        assert_eq!(o, 3);
        assert_eq!(i % 8, 0);
    }

    #[test]
    fn fragmentation_eventually_recovers() {
        // Allocate odd-order blocks, free alternates, ensure merge works.
        let mut a = BuddyAllocator::new(1024).unwrap();
        let mut held = Vec::new();
        for _ in 0..64 {
            held.push(a.alloc(4).unwrap()); // 16-frame blocks
        }
        assert_eq!(a.free_frames(), 0);
        for (k, &i) in held.iter().enumerate() {
            if k % 2 == 0 {
                a.dealloc(i, 4).unwrap();
            }
        }
        assert_eq!(a.free_frames(), 512);
        for &i in held.iter().skip(1).step_by(2) {
            a.dealloc(i, 4).unwrap();
        }
        assert_eq!(a.free_frames(), 1024);
        assert_eq!(a.free_counts()[10], 1);
    }
}
