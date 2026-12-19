//! Times `Sim::step` headless, on a playtest capture's snapshot or a scene.
//!
//! ```sh
//! cargo run --release -p sta_bench --example sim_ticks -- capture <folder> <ticks> [digests.txt]
//! cargo run --release -p sta_bench --example sim_ticks -- scene <scene.ini> <ticks> [digests.txt] --install <root>
//! ```
//!
//! A capture steps its snapshot with no commands; a scene steps through
//! [`Bench::advance`], so its times include the bench's own small per-tick work.
//! Prints the mean, median, 95th percentile and maximum milliseconds per tick.
//! With a digest file, writes `tick digest` for every tick stepped, so two
//! builds can be compared tick by tick (`cmp a.txt b.txt`). See docs/TESTBENCH.md, "Sim ticks".
//!
//! Cold start and steady state are reported apart: `load` is the time from reading the
//! scene or capture to a ready simulation, `first tick` the first step on its own (it builds
//! the navigation grid and other caches). Every tick's heap allocations are counted by a
//! counting global allocator, and on Linux the process's peak resident memory is read from
//! `/proc/self/status`. In scene mode the peak includes the bench's own history: `Bench`
//! keeps every tick's view for its checks (`Bench::view_at`), so it grows with the tick
//! count; the game client keeps no such history. `--json <file>` writes all of it as one object, so runs of two builds
//! can be compared by a script. `--mod <name>` mounts a mod of the install in scene mode
//! (a capture names its own).

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use sta_bench::capture::{Capture, load_for_capture};
use sta_bench::parse::SceneFile;
use sta_bench::run::Bench;
use sta_sim::WorldSource;

/// The system allocator, counting allocation calls and bytes requested. Counting is two
/// relaxed atomic adds per allocation: cheap, but it does cost a little, so compare
/// timings only between runs of this same harness.
struct Counting;

static ALLOCS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);

// SAFETY: forwards every call to `System` unchanged; the counters have no effect on the
// memory handed out.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        // SAFETY: the caller's contract for `alloc` is passed on as it is.
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        // SAFETY: as for `alloc`.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        // SAFETY: as for `alloc`; `ptr` and `layout` come from this allocator.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` and `layout` come from this allocator.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Allocation calls and bytes so far.
fn allocated() -> (u64, u64) {
    (ALLOCS.load(Ordering::Relaxed), BYTES.load(Ordering::Relaxed))
}

/// Peak resident memory in KiB (`VmHWM`), where the platform reports it.
fn peak_rss_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmHWM:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

/// Removes `flag <value>` from `args`, returning the value.
fn take_flag(args: &mut Vec<String>, flag: &str) -> Option<String> {
    let i = args.iter().position(|a| a == flag)?;
    let v = args.remove(i + 1);
    args.remove(i);
    Some(v)
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let install = take_flag(&mut args, "--install").map(PathBuf::from);
    let mod_name = take_flag(&mut args, "--mod");
    let json = take_flag(&mut args, "--json").map(PathBuf::from);
    let [mode, path, ticks, rest @ ..] = args.as_slice() else {
        eprintln!("usage: sim_ticks capture|scene <path> <ticks> [digests.txt] [--install <root>] [--mod <name>] [--json <file>]");
        std::process::exit(2);
    };
    let ticks: usize = ticks.parse().expect("ticks");
    let out = rest.first().map(PathBuf::from);
    let path = Path::new(path);
    let mut times = Vec::with_capacity(ticks);
    let mut digests = Vec::with_capacity(ticks);
    let mut allocs = Vec::with_capacity(ticks);
    let load_start = Instant::now();
    let load_ms;
    match mode.as_str() {
        "capture" => {
            let cap = Capture::load(path).expect("capture");
            let root = install.or_else(|| cap.index.mount.install_root.as_ref().map(PathBuf::from)).expect("--install <root>");
            let (db, _) = load_for_capture(&root, cap.index.mount.active_mod.as_deref(), &cap.index).expect("install");
            let mut sim = cap.sim_from_snapshot(db).expect("snapshot").expect("no snapshot");
            load_ms = load_start.elapsed().as_secs_f64() * 1e3;
            for _ in 0..ticks {
                let before = allocated();
                let t = Instant::now();
                let out = sim.step(&[]);
                times.push(t.elapsed().as_secs_f64() * 1e3);
                let after = allocated();
                allocs.push((after.0 - before.0, after.1 - before.1));
                digests.push((out.view.tick, out.view.digest));
            }
        }
        "scene" => {
            let text = std::fs::read_to_string(path).expect("scene file");
            let scene = SceneFile::parse(&text).expect("scene");
            let root = install.expect("--install <root>");
            let maps: Vec<String> = scene.scene.map.iter().cloned().collect();
            let cfg = sta_bench::pair::install_config(&root, mod_name.as_deref(), &maps).expect("install");
            let mut bench = Bench::build(Arc::new(cfg), &scene).expect("build");
            load_ms = load_start.elapsed().as_secs_f64() * 1e3;
            for _ in 0..ticks {
                let before = allocated();
                let t = Instant::now();
                bench.advance();
                times.push(t.elapsed().as_secs_f64() * 1e3);
                let after = allocated();
                allocs.push((after.0 - before.0, after.1 - before.1));
                let v = bench.view();
                digests.push((v.tick, v.digest));
            }
        }
        _ => panic!("mode: capture or scene"),
    }
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    let mut sorted = times.clone();
    sorted.sort_by(f64::total_cmp);
    let at = |q: f64| sorted[((sorted.len() - 1) as f64 * q) as usize];
    println!("ticks {} mean {mean:.3} ms median {:.3} p95 {:.3} max {:.3}", times.len(), at(0.5), at(0.95), at(1.0));
    let thirds = times.len() / 3;
    if thirds > 0 {
        let part = |s: &[f64]| s.iter().sum::<f64>() / s.len() as f64;
        println!("by third: {:.3} {:.3} {:.3}", part(&times[..thirds]), part(&times[thirds..2 * thirds]), part(&times[2 * thirds..]));
    }
    // Steady state leaves the first tick out: it pays for the caches the run then reuses.
    let steady = allocs.get(1..).filter(|s| !s.is_empty()).unwrap_or(&allocs);
    let alloc_mean = steady.iter().map(|a| a.0).sum::<u64>() as f64 / steady.len().max(1) as f64;
    let bytes_mean = steady.iter().map(|a| a.1).sum::<u64>() as f64 / steady.len().max(1) as f64;
    let first = times.first().copied().unwrap_or(0.0);
    let peak = peak_rss_kib();
    println!("load {load_ms:.1} ms, first tick {first:.3} ms");
    println!("steady allocations per tick {alloc_mean:.1} ({bytes_mean:.0} bytes)");
    if let Some(kib) = peak {
        println!("peak resident {kib} KiB");
    }
    if let Some(json) = json {
        let doc = serde_json::json!({
            "mode": mode,
            "input": path.display().to_string(),
            "ticks": times.len(),
            "load_ms": load_ms,
            "first_tick_ms": first,
            "mean_ms": mean,
            "median_ms": at(0.5),
            "p95_ms": at(0.95),
            "max_ms": at(1.0),
            "steady_allocs_per_tick": alloc_mean,
            "steady_alloc_bytes_per_tick": bytes_mean,
            "peak_rss_kib": peak,
            "final_digest": digests.last().map(|d| format!("{:016x}", d.1)),
        });
        std::fs::write(json, serde_json::to_string_pretty(&doc).unwrap()).expect("json file");
    }
    if let Some(out) = out {
        let mut f = std::io::BufWriter::new(std::fs::File::create(out).expect("digest file"));
        for (t, d) in digests {
            writeln!(f, "{t} {d:016x}").unwrap();
        }
    }
}
