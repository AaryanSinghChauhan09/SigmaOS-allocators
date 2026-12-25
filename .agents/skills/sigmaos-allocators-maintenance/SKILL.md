---
name: sigmaos-allocators-maintenance
description: Maintenance rules, current status, competitor gap analysis, and verification gates for SigmaOS-allocators.
---

# SigmaOS-allocators — Component Maintenance Skill

Use this skill whenever modifying `SigmaOS-allocators` code, tests, manifests, or documentation.

## 1. Component Identity

| Field | Value |
|-------|-------|
| **Name** | `SigmaOS-allocators` |
| **Kebab** | `allocators` |
| **Description** | Low-level Rust memory allocation primitives: buddy frame allocator + slab object caches |
| **Version** | 0.1.0 |
| **Kind** | component |
| **Category** | Developer Tools |
| **Language** | rust |
| **License** | GPL-3.0-or-later |
| **Tier** | Tier 2 |
| **Provides** | "buddy-allocator", "slab-allocator", "memory-primitives" |
| **Depends on** | None declared |

## 2. Current Status

- **Working State:** Working — CLI verified end-to-end
- **Maturity:** Beta
- **Test Evidence:** 16 tests green (buddy: power-of-two validation, alloc/dealloc roundtrip, split/merge, OOM, double-free, misaligned reject, alloc_frames roundup, 64-block fragmentation recovery; slab: write/read/free, size alignment, slab growth, max_slabs exhaustion, bad/double-free reject, oversize write, SlabSet routing, zero/bad-align reject); e2e: `buddy --frames 1024` → 256 order-0 allocs, interleaved frees, 48 order-4 blocks fit under fragmentation, full merge back to 1 block; `slab --size 48 --count 300` → 5 slabs/320 slots, pattern write+read-back verified, all freed; exhaustion path exits 2 honestly.
- **Next Milestone:** typed slab wrappers, per-CPU slab caches, NUMA/zone-aware frame ranges, `#[global_allocator]` integration shim
- **CI Workflows:** scaffold workflows present; candidate for `cargo test` matrix
- **Git State:** Local commit; GitHub repo creation pending (rate limit)

## 3. Rules & Guidelines

### 3.1 Non-Negotiable Directives (all SigmaOS repos)

- **SigmaOS Identity Only:** No upstream distro names, trademarks, or project references in shipped code, CLI output, comments, or UI strings. Internal skills and gap matrices may name competitors for benchmarking only.
- **No Demo, No Stub:** Every scaffold, `todo!()`, `unimplemented!()`, or dummy output must be real, tested, production-ready code before the work is considered done.
- **No Unsafe Code:** Rust crates enforce `#![forbid(unsafe_code)]` at the crate root. Exceptions only for kernel/driver/FFI crates with explicit, justified, reviewed `unsafe` blocks.
- **GPL-3.0-or-later:** All SigmaOS components carry `GPL-3.0-or-later`. Never introduce an incompatible license or strip license headers.
- **Zero Hardcoded Secrets:** No API keys, tokens, passwords, or private keys in source, configuration files, or logs. Use environment variables or `SigmaOS-secret-manager`.

### 3.2 Component-Specific Rules

### Component-Specific Rules
- Keep `COMPONENT.toml` truthful (`description`, `provides`, `depends_on`) and run `make verify` in `sigmaos-work/SigmaOS/` when `[contract]` fields change.
- Load the domain skill matching this component's area (see §7) and treat the gates in `STATUS.md` §4.1/§4.1a as the definition of done.
- On the Debian edition, prefer apt/dpkg semantics, `--dry-run`-first destructive ops, UEFI+BIOS coverage, and preseed parity; on the Arch track, pacman/libalpm equivalents.


### 3.3 Build & Test Commands

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test
```

## 4. Competitor Gap Analysis

Compare this component against open-source operating system equivalents. Never surface competitor names in shipped code or UI — use them only in internal skills, gap matrices, and wiki benchmarks.

| Competitor OS | Equivalent Feature | SigmaOS Status | Gap | Action |
|---------------|-------------------|----------------|-----|--------|
| git / cargo / make | Developer toolchain helpers | SigmaOS-dev-tools exists | Shell completions, man pages | Add clap_complete & clap_mangen |
| ripgrep / fd | Parallel traversal, zero-alloc streaming | Partial | Streaming I/O for large directories | Add incremental streaming without unbounded buffers |

## 5. Verification Gate (before any commit)

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test
```

For `[contract]` (`provides` / `depends_on`) changes, also run:
```sh
make verify   # in sigmaos-work/SigmaOS/
```

## 6. Fleet Sync Requirements

- Keep `COMPONENT.toml` truthful: `description` must not be a placeholder, `provides` and `depends_on` must be accurate.
- Keep `AGENTS.md` current — must reference this skill and build/test commands.
- Keep `tools-sigmaos.sh` functional (`info`, `test`, `build`, `check`, `status` commands).
- Keep `wiki/` free of `$comp` placeholders; sync to GitHub Wiki (`SigmaOS.wiki.git`).
- Keep `STATUS.md` dated and accurate.
- Run `make verify` in `sigmaos-work/SigmaOS/` when `[contract]` fields change.

## 7. How to Apply This Skill

AI agents must load this skill before modifying `SigmaOS-allocators`:

```
Load: ~/.agents/skills/sigmaos-universal-component-maintenance/SKILL.md
Load: ~/.agents/skills/sigmaos-engineering-principles-extended/SKILL.md
Load: .agents/skills/sigmaos-allocators-maintenance/SKILL.md
Load: skills/sigmaos-allocators-maintenance/SKILL.md   (alternate path)
```

For domain-specific rules (Debian packaging, kernel development, desktop GUI, network protocols, security/auth, storage/filesystem), also load the matching domain skill from `~/.agents/skills/`.
