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

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use sta_bench::capture::{Capture, load_install_for_map};
use sta_bench::parse::SceneFile;
use sta_bench::run::Bench;
use sta_sim::WorldSource;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let install = match args.iter().position(|a| a == "--install") {
        Some(i) => {
            let v = args.remove(i + 1);
            args.remove(i);
            Some(PathBuf::from(v))
        }
        None => None,
    };
    let [mode, path, ticks, rest @ ..] = args.as_slice() else {
        eprintln!("usage: sim_ticks capture|scene <path> <ticks> [digests.txt] [--install <root>]");
        std::process::exit(2);
    };
    let ticks: usize = ticks.parse().expect("ticks");
    let out = rest.first().map(PathBuf::from);
    let path = Path::new(path);
    let mut times = Vec::with_capacity(ticks);
    let mut digests = Vec::with_capacity(ticks);
    match mode.as_str() {
        "capture" => {
            let cap = Capture::load(path).expect("capture");
            let root = install.or_else(|| cap.index.mount.install_root.as_ref().map(PathBuf::from)).expect("--install <root>");
            let (db, _) = load_install_for_map(&root, cap.index.mount.active_mod.as_deref(), &cap.index.map).expect("install");
            let mut sim = cap.sim_from_snapshot(db).expect("snapshot").expect("no snapshot");
            for _ in 0..ticks {
                let t = Instant::now();
                let out = sim.step(&[]);
                times.push(t.elapsed().as_secs_f64() * 1e3);
                digests.push((out.view.tick, out.view.digest));
            }
        }
        "scene" => {
            let text = std::fs::read_to_string(path).expect("scene file");
            let scene = SceneFile::parse(&text).expect("scene");
            let root = install.expect("--install <root>");
            let maps: Vec<String> = scene.scene.map.iter().cloned().collect();
            let cfg = sta_bench::pair::install_config(&root, None, &maps).expect("install");
            let mut bench = Bench::build(Arc::new(cfg), &scene).expect("build");
            for _ in 0..ticks {
                let t = Instant::now();
                bench.advance();
                times.push(t.elapsed().as_secs_f64() * 1e3);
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
    if let Some(out) = out {
        let mut f = std::io::BufWriter::new(std::fs::File::create(out).expect("digest file"));
        for (t, d) in digests {
            writeln!(f, "{t} {d:016x}").unwrap();
        }
    }
}
