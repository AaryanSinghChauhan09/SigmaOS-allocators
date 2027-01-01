# SigmaOS-allocators — Status

> **Last Inspected:** 2026-12-25 | **Component ID:** `sigmaos-allocators` | **License:** `GPL-3.0-or-later`

## 1. Current Working Status

- **Description:** Low-level Rust memory allocation primitives — buddy frame allocator + slab object caches
- **Working State**: Working — CLI verified end-to-end
- **Declared Maturity**: Beta
- **Test Evidence**: 16 tests green (buddy: power-of-two validation, alloc/dealloc roundtrip, split/merge, OOM, double-free, misaligned reject, alloc_frames roundup, 64-block fragmentation recovery; slab: write/read/free, size alignment, slab growth, max_slabs exhaustion, bad/double-free reject, oversize write, SlabSet routing, zero/bad-align reject); e2e: `buddy --frames 1024` → 256 order-0 allocs, interleaved frees, 48 order-4 blocks fit under fragmentation, full merge back to 1 block; `slab --size 48 --count 300` → 5 slabs/320 slots, pattern write+read-back verified, all freed; exhaustion path exits 2 honestly.
- **Next Milestone**: typed slab wrappers, per-CPU slab caches, NUMA/zone-aware frame ranges, `#[global_allocator]` integration shim
- **CI Workflows**: scaffold workflows present; candidate for `cargo test` matrix
- **Git State**: Local commit; GitHub repo creation pending (rate limit)

## 2. What's implemented

`buddy` (BuddyAllocator: per-order BTreeSet free lists, split-on-alloc, recursive buddy merge, allocated-block ledger, alloc_frames roundup) · `slab` (SlabCache per-class arenas w/ free list + in_use bitmap; SlabSet multi-class router w/ auto class creation, packed u64 pointers, write/read/free_any) · CLI `buddy`/`slab` verification commands with `--json` stats.

## 3. Architecture

Two mechanism-only modules behind one lib; no unsafe, no real-RAM access — indices/pointers are the interface. Slab double-free safety via per-slot `in_use` bitmap.

## 4. Honest limits & scope split

No `#[global_allocator]`, no NUMA/zones, no concurrency (callers wrap in locks). Absorbs `SigmaOS-buddy-allocator` scope (consolidated — its registry entry now points here). Slab payloads are bytes; typed object wrappers are caller-side.

<!-- sigmaos-whats-next:begin -->

## What's next

- **Declared maturity:** `Beta`
- **Next milestone:** Typed slab wrappers, per-CPU caches, NUMA zones, global_allocator shim
- **Test evidence:** 16 tests green; CLI e2e verified (buddy full-merge after fragmentation, slab write/read-back/all-free, honest exhaustion errors)
- Declared next milestone: Typed slab wrappers, per-CPU caches, NUMA zones, global_allocator shim
- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

<!-- sigmaos-whats-next:end -->
