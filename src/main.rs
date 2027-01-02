#![forbid(unsafe_code)]

//! sigmaos-allocators — allocator smoke/verification CLI.
//!
//!   buddy --frames N [--ops N] [--json]   run a deterministic
//!       alloc/free workload over an N-frame buddy space and print stats
//!   slab --size N --count N [--slots N] [--json]
//!       allocate/write/read/free N objects of N bytes through a slab
//!       cache and print stats
//!
//! These commands exercise the real allocators end-to-end (not mocks)
//! and emit machine-readable stats for CI gates.

use sigmaos_allocators_lib::buddy::BuddyAllocator;
use sigmaos_allocators_lib::slab::{SlabConfig, SlabSet};
use std::env;
use std::process::ExitCode;

const USAGE: &str = "\
sigmaos-allocators — allocator verification CLI

USAGE:
    sigmaos-allocators <command> [options]

COMMANDS:
    buddy --frames N [--ops N] [--json]
        Deterministic buddy workload: alloc order-0 blocks, free every
        other one, alloc again, free all. Prints frame stats.
    slab --size N --count N [--slots N] [--max-slabs N] [--json]
        Allocate N objects of N bytes, write a pattern, read back,
        verify, free. Prints slab stats.

All commands exit non-zero on allocator errors.";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("buddy") => cmd_buddy(&args[1..]),
        Some("slab") => cmd_slab(&args[1..]),
        Some("-h") | Some("--help") | Some("help") | None => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("unknown command: {other}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn opt(args: &[String], key: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == key).map(|w| w[1].clone())
}

fn has(args: &[String], key: &str) -> bool {
    args.iter().any(|a| a == key)
}

fn num(args: &[String], key: &str, default: usize) -> Result<usize, String> {
    match opt(args, key) {
        Some(v) => v.parse().map_err(|_| format!("bad {key}: {v}")),
        None => Ok(default),
    }
}

fn cmd_buddy(args: &[String]) -> ExitCode {
    let frames = match num(args, "--frames", 1024) {
        Ok(v) => v,
        Err(e) => return fail(&e),
    };
    let ops = match opt(args, "--ops") {
        Some(v) => match v.parse() {
            Ok(n) => n,
            Err(_) => return fail(&format!("bad --ops: {v}")),
        },
        None => frames / 4,
    };
    let json = has(args, "--json");
    let mut a = match BuddyAllocator::new(frames) {
        Ok(a) => a,
        Err(e) => return fail(&e.to_string()),
    };

    // Phase 1: allocate `ops` order-0 blocks.
    let mut held = Vec::with_capacity(ops);
    for _ in 0..ops {
        match a.alloc(0) {
            Ok(i) => held.push(i),
            Err(e) => return fail(&format!("phase1 alloc: {e}")),
        }
    }
    // Phase 2: free every other block (fragment the space).
    let kept: Vec<usize> = held.iter().copied().step_by(2).collect();
    for &i in held.iter().skip(1).step_by(2) {
        if let Err(e) = a.dealloc(i, 0) {
            return fail(&format!("phase2 dealloc {i}: {e}"));
        }
    }
    // Phase 3: allocate order-4 blocks — record how many fit under
    // fragmentation (interleaved frees break most 16-frame runs).
    let mut big_idx = Vec::new();
    while big_idx.len() <= frames / 16 {
        match a.alloc(4) {
            Ok(i) => big_idx.push(i),
            Err(_) => break,
        }
    }
    let big = big_idx.len();
    // Phase 4: free everything still held (order-0 keeps + order-4).
    for &i in &kept {
        let _ = a.dealloc(i, 0);
    }
    for &i in &big_idx {
        let _ = a.dealloc(i, 4);
    }
    // Phase 5: after freeing all, whole space must be one max-order block.
    let merged = a.free_counts().last().copied().unwrap_or(0);
    let ok = merged == 1 && a.free_frames() == frames;

    if json {
        println!(
            "{}",
            serde_json::json!({
                "frames": frames,
                "order0_allocated": ops,
                "order4_blocks": big,
                "free_frames": a.free_frames(),
                "merged": ok,
            })
        );
    } else {
        println!(
            "frames={frames} order0={ops} order4_blocks={big} free={} merged={ok}",
            a.free_frames()
        );
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn cmd_slab(args: &[String]) -> ExitCode {
    let size = match num(args, "--size", 64) {
        Ok(v) => v,
        Err(e) => return fail(&e),
    };
    let count = match num(args, "--count", 256) {
        Ok(v) => v,
        Err(e) => return fail(&e),
    };
    let slots = match num(args, "--slots", 64) {
        Ok(v) => v,
        Err(e) => return fail(&e),
    };
    let max_slabs = match num(args, "--max-slabs", 64) {
        Ok(v) => v,
        Err(e) => return fail(&e),
    };
    let json = has(args, "--json");

    let cfg = SlabConfig {
        object_size: size,
        slots_per_slab: slots,
        max_slabs,
        align: 8,
    };
    let mut set = SlabSet::new(cfg);
    let mut held: Vec<(u64, usize)> = Vec::with_capacity(count);
    for i in 0..count {
        match set.alloc(size) {
            Ok((ptr, class)) => {
                // Write a verifiable nonzero pattern derived from i.
                let byte = ((i % 250) + 1) as u8;
                let payload = vec![byte; size.min(4096)];
                if let Err(e) = set.write(ptr, class, &payload) {
                    return fail(&format!("write {i}: {e}"));
                }
                held.push((ptr, class));
            }
            Err(e) => return fail(&format!("alloc {i}: {e}")),
        }
    }
    // Spot-check reads on a sample.
    let sample = held.len().min(8);
    for &(ptr, class) in held.iter().take(sample) {
        let back = match set.read(ptr, class) {
            Ok(b) => b,
            Err(e) => return fail(&format!("read: {e}")),
        };
        if back[..size.min(back.len())].iter().all(|&b| b == 0) {
            return fail("read-back returned zeros — write did not land");
        }
    }
    for (ptr, _class) in held.drain(..) {
        if let Err(e) = set.free_any(ptr) {
            return fail(&format!("free {ptr:#x}: {e}"));
        }
    }
    let stats = set.stats();
    let live_total: usize = stats.iter().map(|s| s.1).sum();
    let ok = live_total == 0;

    if json {
        println!(
            "{}",
            serde_json::json!({
                "size": size,
                "count": count,
                "classes": stats.iter().map(|(k, live, total, slabs)| {
                    serde_json::json!({"class": k, "live": live, "slots": total, "slabs": slabs})
                }).collect::<Vec<_>>(),
                "all_freed": ok,
            })
        );
    } else {
        println!(
            "size={size} count={count} classes={} all_freed={ok}",
            stats.len()
        );
        for (k, live, total, slabs) in &stats {
            println!("  class={k} live={live} slots={total} slabs={slabs}");
        }
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn fail(msg: &str) -> ExitCode {
    eprintln!("error: {msg}");
    ExitCode::from(2)
}
