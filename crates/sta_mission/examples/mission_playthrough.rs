//! Plays one campaign mission headless with a scripted player and prints its
//! timeline as JSON lines (`sta_mission::playthrough`, LUA-17). Driven by
//! `tools/mission_playthrough.py`.
//!
//! `mission_playthrough --install <dir> [--mod NAME] [--converted <dir>] --mission <bzn stem>
//!  [--plan FILE.lua] [--ticks N] [--seed N] [--expect win|running]`
//! `--converted` is a directory holding `missions/<map>.lua` (the converter's output), mounted
//! over the install. No window, no audio. Prints names, numbers and the script's requests only.

use std::path::Path;
use std::sync::Arc;

use sta_mission::campaign::{CampaignBook, VfsHost};
use sta_mission::playthrough::{Config, Playthrough, play};

// Only opt-in acceptance runs enforce outcomes. Other callers use the
// timeline to investigate stalled missions and partial conversions.
fn verify(run: &Playthrough, expected: &str, ticks: u64) -> Result<(), String> {
    if let Some(e) = run.events.iter().find(|e| matches!(e.kind, "error" | "unsupported" | "plan-error")) {
        return Err(format!("{} at tick {}: {}", e.kind, e.tick, e.what));
    }
    match expected {
        "win" if run.outcome.is_some_and(|o| o.won) => Ok(()),
        "running" if run.outcome.is_none() && run.of("end").next().is_none() && run.ticks == ticks => Ok(()),
        "win" | "running" => {
            let end = run.of("end").next().map_or("no outcome", |e| e.what.as_str());
            Err(format!("expected {expected}, got {end} at tick {}", run.ticks))
        }
        _ => Err("expected win or running".into()),
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut install, mut modname, mut converted, mut mission, mut plan) = (None, None, None, None::<String>, None);
    let mut expect = None;
    let mut cfg = Config { ticks: 30 * 60 * 30, plan: None, seed: 1 };
    while let Some(a) = args.next() {
        let v = args.next().unwrap_or_default();
        match a.as_str() {
            "--install" => install = Some(v),
            "--mod" => modname = Some(v),
            "--converted" => converted = Some(v),
            "--mission" => mission = Some(v),
            "--plan" => plan = Some(v),
            "--expect" => expect = Some(v),
            "--ticks" => cfg.ticks = v.parse().expect("--ticks N"),
            "--seed" => cfg.seed = v.parse().expect("--seed N"),
            other => panic!("unknown argument {other}"),
        }
    }
    let mut vfs = sta_vfs::Vfs::mount_install(Path::new(&install.expect("--install DIR")), modname.as_deref()).expect("mount install");
    if let Some(c) = converted {
        vfs.push_dir("converted".into(), c.into()).expect("mount converted");
    }
    cfg.plan = plan.map(|p| std::fs::read_to_string(p).expect("plan file"));
    let book = CampaignBook::load_vfs(&vfs);
    let mission = mission.expect("--mission STEM").to_ascii_lowercase();
    let (campaign, index) = book
        .campaigns
        .iter()
        .flat_map(|c| c.missions.iter().map(move |m| (c, m)))
        .find(|(_, m)| m.stem().to_ascii_lowercase() == mission)
        .map(|(c, m)| (c.id.clone(), m.index))
        .unwrap_or_else(|| panic!("no campaign mission {mission}"));
    let host = VfsHost::load(Arc::new(vfs)).expect("content loads");
    match play(&host, &book, &campaign, index, &cfg) {
        Ok(p) => {
            for e in &p.events {
                println!("{}", e.to_json());
            }
            if let Some(expected) = expect {
                if let Err(e) = verify(&p, &expected, cfg.ticks) {
                    eprintln!("{mission}: {e}");
                    std::process::exit(1);
                }
                eprintln!("verified {mission} {expected} tick={}", p.ticks);
            }
        }
        Err(e) => {
            eprintln!("cannot start {mission}: {e}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_mission::campaign::MissionOutcome;
    use sta_mission::playthrough::Event;

    #[test]
    fn require_actual_win_and_clean_script() {
        let mut run = Playthrough::default();
        assert!(verify(&run, "win", 8).is_err());
        for won in [false, true] {
            run.outcome = Some(MissionOutcome { won, delay: 0.0, tick: 4 });
            assert_eq!(verify(&run, "win", 8).is_ok(), won);
            assert!(verify(&run, "running", 8).is_err());
        }
        for kind in ["error", "plan-error", "unsupported"] {
            run.events = vec![Event { tick: 2, kind, what: "synthetic".into() }];
            assert!(verify(&run, "win", 8).is_err());
        }
    }

    #[test]
    fn require_running_session_through_limit_without_blocked_or_held_end() {
        let mut run = Playthrough { ticks: 7, ..Default::default() };
        assert!(verify(&run, "running", 8).is_err());
        run.ticks = 8;
        assert!(verify(&run, "running", 8).is_ok());
        for what in ["blocked", "won, held back"] {
            run.events = vec![Event { tick: 8, kind: "end", what: what.into() }];
            assert!(verify(&run, "running", 8).is_err());
            assert!(verify(&run, "win", 8).is_err());
        }
    }
}
