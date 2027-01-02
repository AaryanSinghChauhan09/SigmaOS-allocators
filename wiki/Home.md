# SigmaOS-allocators

Low-level Rust memory allocation primitives: buddy frame allocator + slab object caches

**Status:** Beta · stability `beta` · rust · GPL-3.0-or-later

## Component Contract

- **Provides:** `buddy-allocator`, `slab-allocator`, `memory-primitives`
- **Depends on:** none declared
- **Test evidence:** `16 tests green; CLI e2e verified (buddy full-merge after fragmentation, slab write/read-back/all-free, honest exhaustion errors)`
- **Next milestone:** Typed slab wrappers, per-CPU caches, NUMA zones, global_allocator shim

## Modules

- `buddy`
- `slab`

## Overview

Low-level Rust memory allocation primitives for SigmaOS: a buddy
frame allocator and slab object caches. Mechanism only — callers map
frame indices / slab pointers to real memory.

- **Category:** Developer Tools
- **Engine:** allocators
- **Tier:** 2
- **Language:** Rust
- **Provides:** buddy allocator, slab caches

## Buddy allocator

`BuddyAllocator` manages a contiguous range of `2^max_order` frames:

- Free lists per order (`BTreeSet` of block start indices).
- `alloc(order)` finds the smallest order that fits, splits larger
  blocks down, and records the allocation.
- `dealloc(index, order)` validates alignment/ownership, then merges
  with a free buddy recursively — fully defragmented state returns to
  a single max-order block.
- `alloc_frames(n)` rounds up to `ceil(log2(n))`.
- Errors: `BadTotal` (non-power-of-two size), `OrderTooLarge`,
  `OutOfMemory`, `BadIndex` (misaligned/out-of-range),
  `NotAllocated`/`AlreadyAllocated`-class double-free protection via
  an allocated-block ledger.

## Slab allocator

- `SlabCache`: one size class — `Vec<u8>` arena carved into aligned
  slots, free list + in-use bitmap (double-frees rejected with
  `SlabError::DoubleFree`), `max_slabs` cap → `Exhausted`.
- `SlabSet`: multi-class router — `alloc(size)` picks the smallest
  aligned class, auto-creates classes on demand, `write`/`read`/
  `free_any` payload helpers. Pointers are opaque packed `u64`s
  (`slab_id << 32 | slot`).

## CLI

```sh
sigmaos-allocators buddy --frames 1024 --json   # deterministic
    # alloc/free workload; exits 1 unless space fully merges back
sigmaos-allocators slab --size 48 --count 300 --json
    # alloc → write pattern → read-back verify → free all
```

Both emit JSON stats for CI gates and exit non-zero on allocator
errors or verification failure.

## Honest limits

- No real RAM mapping, no `#[global_allocator]` hook, no NUMA/zone
  awareness — frame indices and slab pointers are the interface.
- Slab arenas are zero-initialized `Vec<u8>`; objects are byte
  payloads (typed wrappers belong to callers).
- Buddy allocator is single-threaded; callers needing concurrency
  wrap it in a mutex (mechanism vs policy).

## Build & Test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Part of the [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS)
multi-repository component ecosystem.

## License

GPL-3.0-or-later — see [LICENSE](../LICENSE).

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector & registry
- [SigmaOS-meta](https://github.com/AaryanSinghChauhan09/SigmaOS-meta) — fleet status & agent guide
- [SigmaOS-ISO](https://github.com/AaryanSinghChauhan09/SigmaOS-ISO) — bootable images + installers

## Links

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-allocators)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
