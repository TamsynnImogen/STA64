//! The `sta-bench` command line (docs/TESTBENCH.md, "Architecture").
//!
//! ```text
//! sta-bench list [scenarios|scenes]
//! sta-bench run <scenario...> [--tier 2] [--frames 0,100] [--repeat 2]
//! sta-bench check
//! sta-bench session start --scene <name> [Key=Value...] | stop | list
//! sta-bench drive --session ID "<command>"...
//! sta-bench diff <report-a> <report-b>
//! sta-bench parity <refit-out> <ours-out> [--tol time=0.1,pos=1,hull=1] | --names
//! sta-bench perf <map|scene.ini> --install <root> [--mod <name>] [--profile refit,stock] [--sizes WxH,..]
//! sta-bench perf --capture <folder|latest> [--install <root> [--mod <name>]] [--profile ..] [--sizes WxH,..]
//! sta-bench pair <pair> --game a2|roots [--refit-out DIR] [--install DIR] [--fake] [--out DIR]
//! sta-bench capture list | check <folder|latest> [--install <root> [--mod <name>]] [--fake]
//! sta-bench golden --install <root> [--mod <name>] [map...] [--ticks N] [--seed S] [--json <file|->] [--record <file>] [--against <file>]
//! sta-bench desync <a.star> <b.star> [--install <root> [--mod <name>]] [--fake] [--json <file|->]
//! sta-bench <command> ... --allow-other-build   (any command: load another development build's files)
//! ```
//!
//! The logic is a library so `sta64`'s own tests can drive it with the binary
//! they were built with; `src/bin/sta-bench.rs` is a shell around [`main`].

mod capture;
mod clone;
mod desync;
mod diff;
pub mod golden;
mod jobs;
mod pair;
mod parity;
mod perf;
mod session;
mod tier2;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::run::{
    self, CaseResult, RunConfig, Status, StepOutcome, default_report_dir, discover, load_scenario,
    tier,
};

pub const USAGE: &str = "\
Usage: sta-bench <command> [options]

  list [scenarios|scenes]          what there is to run
  run <scenario...>                run scenarios (a name in bench/scenarios, or a path)
      --tier 2                     run in a headless sta64 process (frames), after the in-process run
      --frames 0,100               ticks to save frames at (default: 0 and the last tick)
      --frame-size WxH             frame size
      --repeat N                   run the process N times and require identical frames
      --jobs N                     cases at once (default 2; the report is the same at any N)
      --gpu-jobs N                 tier-2 sta64 processes at once (default 1; they run at low priority)
  check                            run every tier-1 scenario in-process; exit 1 on a failure
  session start --scene <name> [Key=Value...]   start a headless sta64 and print its ID
      --render [--frame-size WxH]  give the session a renderer: `drive \"frame NAME\"` saves <session>/frames/NAME.png
                                   (needs a GPU; the frame equals the same tick's `--frames` frame)
      --install <root> [--mod <name>]  mount a private clone of this install (do not write its large linked files; stop checks the source)
  session list | session stop --session ID
  drive --session ID \"<command>\"...  send bench commands to a session, print the answers
  capture list                     playtest captures, newest first (default: $XDG_DATA_HOME/sta64/captures)
  capture check <folder|latest>    replay a capture headless to its tick; exit 1 when the digest differs,
                                   3 when it could not be replayed here (other content, mod or build)
      --install <root> --mod <name>  mount this install (default: the one the capture recorded)
      --fake                       the capture is of the bench's fake content
  desync <a.star> <b.star>         two peers' desync replays (and the .desync.txt beside each): re-simulate both
                                   and print the first differing tick, the sections and entity fields that
                                   differ there, and the commands before it. Exit 0 no divergence, 1 diverged,
                                   3 an input is unreadable or does not reproduce (not a verdict)
      --install <root> [--mod <name>]  the content both peers ran on (or --fake for the bench's fake content)
      --json <file|->              also write the machine-readable report (`-`: only JSON, to stdout)
      --history N                  turns of commands to list before the tick (default 3)
      --max-rows N                 differing rows listed per section (default 64)
      --turn-ticks N               ticks per turn (default: read from the replays' digest spacing)
  perf <map|scene.ini>             performance run of the install's map view (headless sta64 per profile and size):
                                   frame, CPU and GPU times and the cost of what a variant leaves out, as a table
      --install <root> [--mod <name>]  the content drawn (required)
      --camera \"orbit x y z yaw pitch distance\"  the view of a map name (a scene .ini carries its own)
      --profile refit,stock        render profiles (default both); --sizes 1920x1080,3440x1440 (default both)
      --measure N --warmup N --reps N  frames measured, frames to settle, interleaved rounds (300, 90, 3)
      --variants base,no-rocks,a+b  what to compare (default the attribution set; names in docs/TESTBENCH.md)
      --perf-camera still|sweep    a fixed camera, or one swinging about its target; --systems per-system CPU times
      --label NAME                 results in $XDG_DATA_HOME/sta64/bench/perf/<label>/ (or --out DIR)
  perf --capture <folder|latest>   the same, from a playtest capture instead of a map: its map, mount, camera, window size and
                                   snapshot, with the content hash check on (a mismatch fails; nothing is skipped). The capture
                                   gives --install/--mod/--sizes unless you pass them; variants default to base
  golden --install <root> [map...]  an install's content identity and sim digests per skirmish start, as JSON (D5):
                                   each map stepped twice; exit 1 on a panic, a non-repeatable digest or --against differences
      --mod <name>                 the mod to mount over the install's Data
      --ticks N, --seed S          ticks per run (default 300), setup seed
      --json <file|->              write the report (`-`: only JSON, to stdout)
      --record <file>              write the report as a golden (keep it outside the repository: it derives from the install)
      --against <file>             compare with a recorded golden; exit 1 on any difference
  diff <report-a> <report-b>       compare report directories; exit 1 when they differ
  parity <refit-out> <ours-out>    Refit's Scene.marks/Scene.objects.jsonl against our marks/objects.jsonl
                                   (run directories, or their logs/): objects by name, marks in sim seconds
      --tol time=0.1,pos=1,hull=1,slope=0.5  tolerances (seconds, world units, points, special energy per second)
      --names                      print the Refit-to-ours mark-name table
  pair <pair> --game a2|roots      one scene description (bench/pairs/<pair>.ini) on the original game
                                   (Refit's bench, tools/pair/refit_side.py) and on STA64; report.md/.json
                                   with events, state series and frames side by side, in sim seconds.
                                   Exit 1 when something is beyond the pair's tolerances
      --refit-out DIR              reuse an original-side run (refit.json ...) instead of starting one
      --refit ROOT                 the Refit checkout the driver uses (default $REFIT_ROOT, else ~/Projects/armada2-refit)
      --install DIR, --mod NAME    STA64's content (default $STA64_TEST_INSTALL; the mod from Mod=)
      --fake                       STA64 on the bench's fake content instead (tests)
      --no-frames                  no sta64 --headless frame run
      --out DIR                    where the pair's report goes (default $XDG_DATA_HOME/sta64/bench/pairs/<pair>-<game>)

Common options:
  --bench-dir <dir>                directory holding scenes/ and scenarios/ (default: the repository's bench/)
  --out <dir>                      report root (default: $XDG_DATA_HOME/sta64/bench/results)
  --no-report                      do not write a report directory
  --sta64 <path>                   sta64 binary (default: $STA64_BIN, next to sta-bench, then PATH)
  --session <id>                   session for drive and stop (default: $STA64_BENCH_SESSION)
  --timeout <secs>                 per command or process (default 60)
  --allow-other-build              debugging: load replays, snapshots and saves another development build made
                                   (sim fingerprint differs), with a warning naming both; they may diverge.
                                   The file must still be in this build's format. Also STA64_ALLOW_OTHER_BUILD=1
";

#[derive(Default)]
pub(crate) struct Opts {
    pub bench_dir: Option<PathBuf>,
    pub out: Option<PathBuf>,
    pub no_report: bool,
    pub sta64: Option<PathBuf>,
    pub session: Option<String>,
    pub scene: Option<String>,
    pub tier: Option<u8>,
    pub frames: Option<Vec<u64>>,
    pub frame_size: Option<String>,
    pub repeat: u32,
    pub tol: Option<String>,
    pub names: bool,
    pub game: Option<String>,
    pub refit_out: Option<PathBuf>,
    pub refit: Option<PathBuf>,
    pub install: Option<PathBuf>,
    pub mod_name: Option<String>,
    pub fake: bool,
    pub no_frames: bool,
    pub render: bool,
    pub timeout: u64,
    pub jobs: Option<usize>,
    pub gpu_jobs: Option<usize>,
    pub json: Option<PathBuf>,
    pub history: Option<u32>,
    pub max_rows: Option<usize>,
    pub turn_ticks: Option<u32>,
    pub camera: Option<String>,
    pub profile: Option<String>,
    pub sizes: Option<String>,
    pub measure: Option<u32>,
    pub warmup: Option<u32>,
    pub reps: Option<u32>,
    pub variants: Option<String>,
    pub perf_camera: Option<String>,
    pub systems: bool,
    pub label: Option<String>,
    pub capture: Option<String>,
    pub ticks: Option<u64>,
    pub seed: Option<u64>,
    pub record: Option<PathBuf>,
    pub against: Option<PathBuf>,
    pub rest: Vec<String>,
}

fn parse(args: Vec<String>) -> Result<Opts, String> {
    let mut o = Opts { repeat: 1, timeout: 60, ..Opts::default() };
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let mut val = |flag: &str| it.next().ok_or(format!("{flag} needs a value"));
        match a.as_str() {
            "--bench-dir" => o.bench_dir = Some(val(&a)?.into()),
            "--out" => o.out = Some(val(&a)?.into()),
            "--no-report" => o.no_report = true,
            "--sta64" => o.sta64 = Some(val(&a)?.into()),
            "--session" => o.session = Some(val(&a)?),
            "--scene" => o.scene = Some(val(&a)?),
            "--tier" => o.tier = Some(val(&a)?.parse().map_err(|_| "--tier: 1 or 2")?),
            "--frames" => {
                let v = val(&a)?;
                o.frames = Some(
                    v.split(',')
                        .map(|t| t.trim().parse())
                        .collect::<Result<_, _>>()
                        .map_err(|_| "--frames: ticks like 0,100".to_string())?,
                );
            }
            "--tol" => o.tol = Some(val(&a)?),
            "--names" => o.names = true,
            "--game" => o.game = Some(val(&a)?),
            "--refit-out" => o.refit_out = Some(val(&a)?.into()),
            "--refit" => o.refit = Some(val(&a)?.into()),
            "--install" => o.install = Some(val(&a)?.into()),
            "--mod" => o.mod_name = Some(val(&a)?).filter(|m| !m.is_empty()),
            "--fake" => o.fake = true,
            "--no-frames" => o.no_frames = true,
            "--render" => o.render = true,
            "--frame-size" => o.frame_size = Some(val(&a)?),
            "--repeat" => o.repeat = val(&a)?.parse().map_err(|_| "--repeat: a number")?,
            "--jobs" => o.jobs = Some(val(&a)?.parse().map_err(|_| "--jobs: a number")?),
            "--gpu-jobs" => o.gpu_jobs = Some(val(&a)?.parse().map_err(|_| "--gpu-jobs: a number")?),
            "--json" => o.json = Some(val(&a)?.into()),
            "--history" => o.history = Some(val(&a)?.parse().map_err(|_| "--history: a number of turns")?),
            "--max-rows" => o.max_rows = Some(val(&a)?.parse().map_err(|_| "--max-rows: a number")?),
            "--turn-ticks" => o.turn_ticks = Some(val(&a)?.parse().map_err(|_| "--turn-ticks: a number of ticks")?),
            "--camera" => o.camera = Some(val(&a)?),
            "--profile" => o.profile = Some(val(&a)?),
            "--sizes" => o.sizes = Some(val(&a)?),
            "--measure" => o.measure = Some(val(&a)?.parse().map_err(|_| "--measure: a number of frames")?),
            "--warmup" => o.warmup = Some(val(&a)?.parse().map_err(|_| "--warmup: a number of frames")?),
            "--reps" => o.reps = Some(val(&a)?.parse().map_err(|_| "--reps: a number")?),
            "--variants" => o.variants = Some(val(&a)?),
            "--perf-camera" => o.perf_camera = Some(val(&a)?),
            "--systems" => o.systems = true,
            "--label" => o.label = Some(val(&a)?),
            "--capture" => o.capture = Some(val(&a)?),
            "--ticks" => o.ticks = Some(val(&a)?.parse().map_err(|_| "--ticks: a number")?),
            "--seed" => o.seed = Some(val(&a)?.parse().map_err(|_| "--seed: a number")?),
            "--record" => o.record = Some(val(&a)?.into()),
            "--against" => o.against = Some(val(&a)?.into()),
            "--timeout" => o.timeout = val(&a)?.parse().map_err(|_| "--timeout: seconds")?,
            _ if a.starts_with("--") => return Err(format!("unknown option {a}")),
            _ => o.rest.push(a),
        }
    }
    Ok(o)
}

/// The runner's content and directories, with `--bench-dir` applied.
pub(crate) fn config(o: &Opts) -> Arc<RunConfig> {
    let mut cfg = RunConfig::fake();
    if let Some(d) = &o.bench_dir {
        cfg.scene_dir = d.join("scenes");
        cfg.scenario_dir = d.join("scenarios");
    }
    Arc::new(cfg)
}

fn report_root(o: &Opts) -> PathBuf {
    o.out.clone().unwrap_or_else(default_report_dir)
}

/// Run the command line; returns the process exit code (0 ok, 1 a check or
/// diff failed, 2 usage).
pub fn main(mut args: Vec<String>) -> i32 {
    sta_sim::fingerprint::allow_other_build_from(take_allow_other_build(&mut args));
    let Some((cmd, rest)) = args.split_first() else {
        eprint!("{USAGE}");
        return 2;
    };
    if matches!(cmd.as_str(), "help" | "--help" | "-h") {
        print!("{USAGE}");
        return 0;
    }
    let o = match parse(rest.to_vec()) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("sta-bench: {e}");
            return 2;
        }
    };
    let result = match cmd.as_str() {
        "list" => list(&o),
        "run" => run_cmd(&o),
        "check" => check(&o),
        "session" => session::session(&o),
        "drive" => session::drive(&o),
        "diff" => diff::diff(&o),
        "parity" => parity::parity(&o),
        "pair" => pair::pair(&o),
        "perf" => perf::perf(&o),
        "capture" => capture::capture_cmd(&o),
        "desync" => desync::desync(&o),
        "golden" => golden::golden(&o),
        other => Err(Fail::Usage(format!("unknown command `{other}`"))),
    };
    match result {
        Ok(code) => code,
        Err(Fail::Usage(e)) => {
            eprintln!("sta-bench: {e}\n(sta-bench --help)");
            2
        }
        Err(Fail::Error(e)) => {
            eprintln!("sta-bench: {e}");
            1
        }
    }
}

/// Takes `--allow-other-build` out of `args`, wherever it stands; whether it was there.
fn take_allow_other_build(args: &mut Vec<String>) -> bool {
    let before = args.len();
    args.retain(|a| a != sta_sim::fingerprint::ALLOW_FLAG);
    args.len() != before
}

pub(crate) enum Fail {
    Usage(String),
    Error(String),
}

pub(crate) type Outcome = Result<i32, Fail>;

fn list(o: &Opts) -> Outcome {
    let cfg = config(o);
    let what = o.rest.first().map_or("", String::as_str);
    if !matches!(what, "" | "scenarios" | "scenes") {
        return Err(Fail::Usage(format!("list: scenarios or scenes, not `{what}`")));
    }
    if what != "scenes" {
        println!("scenarios ({}):", cfg.scenario_dir.display());
        for p in discover(&cfg.scenario_dir) {
            let name = p.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
            match load_scenario(&cfg, &p) {
                Ok(sc) => println!("  {name:<20} tier {}  {}", tier(&sc).unwrap_or(1), sc.title),
                Err(e) => println!("  {name:<20} unreadable: {e}"),
            }
        }
    }
    if what != "scenarios" {
        println!("scenes ({}):", cfg.scene_dir.display());
        let mut scenes: Vec<String> = std::fs::read_dir(&cfg.scene_dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                (p.extension()? == "ini").then(|| p.file_stem().unwrap().to_string_lossy().into_owned())
            })
            .collect();
        scenes.sort();
        for s in scenes {
            println!("  {s}");
        }
    }
    Ok(0)
}

/// A scenario named on the command line: a path, or a name in `scenario_dir`.
fn scenario_path(cfg: &RunConfig, arg: &str) -> PathBuf {
    let p = Path::new(arg);
    if p.extension().is_some_and(|e| e == "md") || p.exists() {
        p.to_owned()
    } else {
        cfg.scenario_dir.join(format!("{arg}.md"))
    }
}

fn failed_case(name: &str, error: String) -> CaseResult {
    CaseResult {
        name: name.to_owned(),
        title: String::new(),
        passed: false,
        error: Some(error),
        steps: Vec::new(),
        log: Vec::new(),
        digests: Vec::new(),
        ticks: 0,
        artifacts: Default::default(),
        shots: Vec::new(),
        shot_checks: Vec::new(),
    }
}

fn print_case(c: &CaseResult) {
    let n = |s| c.steps.iter().filter(|x| x.status == s).count();
    println!(
        "{:<5} {}  ({} ticks; steps {} pass, {} fail, {} skip)",
        if c.passed { "PASS" } else { "FAIL" },
        c.name,
        c.ticks,
        n(Status::Pass),
        n(Status::Fail),
        n(Status::Skip)
    );
    if !c.passed {
        print!("{}", c.summary());
    }
}

fn finish(o: &Opts, done: Vec<(CaseResult, std::time::Duration)>, staged: Option<&Path>, wall: std::time::Duration) -> Outcome {
    let timing = run::Timing {
        cases_ms: done.iter().map(|(c, d)| (c.name.clone(), d.as_millis() as u64)).collect(),
        total_ms: wall.as_millis() as u64,
        jobs: jobs::jobs(o),
        gpu_jobs: jobs::gpu_jobs(o),
    };
    let cases: Vec<CaseResult> = done.into_iter().map(|(c, _)| c).collect();
    for c in &cases {
        print_case(c);
    }
    let bad = cases.iter().filter(|c| !c.passed).count();
    println!("{} cases, {} passed, {} failed; wall {:.1} s, jobs {}", cases.len(), cases.len() - bad, bad, wall.as_secs_f64(), timing.jobs);
    if !o.no_report {
        match run::write_report_timed(&report_root(o), &cases, &timing) {
            Ok(dir) => {
                if let Some(s) = staged {
                    tier2::adopt_frames(s, &dir, &cases);
                }
                println!("report: {}", dir.display());
            }
            Err(e) => eprintln!("sta-bench: could not write the report: {e}"),
        }
    }
    if let Some(s) = staged {
        let _ = std::fs::remove_dir_all(s);
    }
    Ok(i32::from(bad > 0))
}

fn run_cmd(o: &Opts) -> Outcome {
    if o.rest.is_empty() {
        return Err(Fail::Usage("run: name a scenario (sta-bench list)".into()));
    }
    let cfg = config(o);
    let staged = report_root(o).join(format!(".staging-{}", std::process::id()));
    let list: Vec<jobs::Job> = o
        .rest
        .iter()
        .map(|arg| {
            let path = scenario_path(&cfg, arg);
            let name = path.file_stem().map_or_else(|| arg.clone(), |s| s.to_string_lossy().into_owned());
            jobs::Job { path, name }
        })
        .collect();
    let t0 = std::time::Instant::now();
    let done = jobs::run_all(&cfg, o, &list, &staged, true);
    cfg.remove_data_dir();
    finish(o, done, Some(&staged), t0.elapsed())
}

fn check(o: &Opts) -> Outcome {
    let cfg = config(o);
    let files = discover(&cfg.scenario_dir);
    if files.is_empty() {
        return Err(Fail::Error(format!("no scenarios in {}", cfg.scenario_dir.display())));
    }
    let mut list = Vec::new();
    let mut early = Vec::new();
    for p in files {
        let name = p.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        match load_scenario(&cfg, &p) {
            Ok(sc) if tier(&sc) == Some(2) => println!("skip  {name} (tier 2: sta-bench run {name})"),
            Ok(_) => list.push(jobs::Job { path: p, name }),
            Err(e) => early.push((failed_case(&name, e), std::time::Duration::ZERO)),
        }
    }
    let t0 = std::time::Instant::now();
    let mut done = jobs::run_all(&cfg, o, &list, Path::new(""), false);
    cfg.remove_data_dir();
    done.extend(early);
    finish(o, done, None, t0.elapsed())
}

/// A step the CLI adds to a case (line 0: not from the scenario file).
pub(crate) fn step(status: Status, text: &str, detail: impl Into<String>) -> StepOutcome {
    StepOutcome { line: 0, text: text.to_owned(), status, detail: detail.into() }
}

#[cfg(test)]
mod allow_other_build_tests {
    #[test]
    fn the_flag_is_taken_out_wherever_it_stands() {
        let mut args: Vec<String> = ["capture", "check", "--allow-other-build", "latest"].map(String::from).to_vec();
        assert!(super::take_allow_other_build(&mut args));
        assert_eq!(args, ["capture", "check", "latest"]);
        assert!(!super::take_allow_other_build(&mut args), "absent: the files of other builds stay refused");
    }
}
