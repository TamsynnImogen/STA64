//! Prints one JSON line per converted mission: how far it got in N headless
//! ticks (`sta_mission::progress`). Driven by `tools/campaign_readiness.py --converted`.
//!
//! `converted_progress --install <dir> --converted <dir> [--ticks N] [--standin] [--only a2_fed01] [--journal FILE]`
//! `--converted` is the output directory of `tools/dsl_to_lua.py`; it is
//! mounted as a layer over the install, so its `missions/<map>.lua` resolve.

use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::Arc;

use sta_mission::campaign::{CampaignBook, VfsHost};

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut install, mut converted, mut ticks, mut standin, mut only) = (None, None, 9000u64, false, None::<String>);
    let mut journal = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--standin" => standin = true,
            "--install" => install = args.next(),
            "--converted" => converted = args.next(),
            "--ticks" => ticks = args.next().and_then(|v| v.parse().ok()).expect("--ticks N"),
            "--only" => only = args.next(),
            "--journal" => journal = Some(args.next().expect("--journal FILE")),
            other => panic!("unknown argument {other}"),
        }
    }
    let (install, converted) = (install.expect("--install DIR"), converted.expect("--converted DIR"));
    let mut vfs = sta_vfs::Vfs::mount_install(Path::new(&install), None).expect("mount install");
    vfs.push_dir("converted".into(), converted.into()).expect("mount converted");
    let book = CampaignBook::load_vfs(&vfs);
    let host = VfsHost::load(Arc::new(vfs)).expect("content loads");
    let mut journal = journal.map(|path| BufWriter::new(std::fs::File::create(path).expect("create journal")));
    let mut journal_error = None;
    let mut observe = |map: &str, tick: sta_mission::campaign::MissionTick<'_>| {
        if let Some(out) = &mut journal && journal_error.is_none() {
            journal_error = writeln!(out, "{} {} {:016x} {:?} {:?}", map, tick.tick, tick.digest, tick.commands, tick.ai_requests).err();
        }
    };
    for p in sta_mission::progress::probe_book_observed(&host, &book, ticks, standin, only.as_deref(), &mut observe) {
        println!("{}", p.to_json());
    }
    if let Some(err) = journal_error {
        panic!("write journal: {err}");
    }
    if let Some(out) = &mut journal {
        out.flush().expect("flush journal");
    }
}
