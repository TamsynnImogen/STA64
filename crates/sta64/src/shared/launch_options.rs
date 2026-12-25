//! What the command line asks of single parts of the client, as `app::LaunchConfig` holds it.

use std::path::PathBuf;

/// What `--wireframe` draws (module docs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WireframeMode {
    /// Lines over the filled models.
    #[default]
    Overlay,
    /// Lines only, background as usual.
    Lines,
    /// Lines only, on black, everything else hidden.
    Only,
}

impl WireframeMode {
    /// The value after `--wireframe`: `overlay`, `lines` or `only`.
    pub fn parse(s: &str) -> Option<WireframeMode> {
        match s {
            "overlay" => Some(WireframeMode::Overlay),
            "lines" => Some(WireframeMode::Lines),
            "only" => Some(WireframeMode::Only),
            _ => None,
        }
    }
}

/// A `--reveal` value: a comma separated list of `fog`, `shroud` and `all`, as `(fog, shroud)`.
pub fn parse_reveal(v: &str) -> Option<(bool, bool)> {
    let (mut fog, mut shroud) = (false, false);
    for part in v.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        match part {
            "fog" => fog = true,
            "shroud" => shroud = true,
            "all" => (fog, shroud) = (true, true),
            _ => return None,
        }
    }
    (fog || shroud).then_some((fog, shroud))
}

/// The `--perf*` options.
#[derive(Debug, Clone, PartialEq)]
pub struct PerfOpts {
    pub out: Option<PathBuf>,
    pub frames: u32,
    pub warmup: u32,
    pub reps: u32,
    pub variants: Vec<String>,
    /// `still` (the scene's camera) or `sweep` (it swings about the point it looks at).
    pub camera: String,
    pub systems: bool,
    pub sync: bool,
}

impl Default for PerfOpts {
    fn default() -> Self {
        PerfOpts { out: None, frames: 300, warmup: 90, reps: 3, variants: vec!["base".into()], camera: "still".into(), systems: false, sync: true }
    }
}

impl PerfOpts {
    pub fn set(&mut self, flag: &str, v: Option<&str>) -> Result<(), String> {
        let num = |v: Option<&str>| v.and_then(|v| v.parse::<u32>().ok()).filter(|n| *n > 0).ok_or_else(|| format!("{flag} (needs a number)"));
        match flag {
            "--perf" => self.out = v.map(PathBuf::from),
            "--perf-frames" => self.frames = num(v)?,
            "--perf-warmup" => self.warmup = num(v)?,
            "--perf-reps" => self.reps = num(v)?,
            "--perf-variants" => {
                self.variants = v.unwrap_or("").split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
                if self.variants.is_empty() {
                    return Err("--perf-variants (needs at least one, e.g. base)".into());
                }
            }
            "--perf-camera" => match v {
                Some(c @ ("still" | "sweep")) => self.camera = c.into(),
                _ => return Err("--perf-camera (still or sweep)".into()),
            },
            "--perf-systems" => self.systems = true,
            "--perf-no-sync" => self.sync = false,
            _ => return Err(flag.into()),
        }
        Ok(())
    }
}

/// The kinds of presentation events that dump a frame (`--dump-on`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Triggers {
    pub shot: bool,
    pub cineractive: bool,
    pub bridge: bool,
    pub movie: bool,
    pub fade: bool,
    pub title: bool,
}

impl Triggers {
    pub fn parse(list: &str) -> Result<Triggers, String> {
        let mut t = Triggers::default();
        for w in list.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            match w {
                "shot" => t.shot = true,
                "cineractive" => t.cineractive = true,
                "bridge" => t.bridge = true,
                "movie" => t.movie = true,
                "fade" => t.fade = true,
                "title" => t.title = true,
                "all" => t = Triggers { shot: true, cineractive: true, bridge: true, movie: true, fade: true, title: true },
                other => return Err(format!("--dump-on {other} (shot, cineractive, bridge, movie, fade, title or all)")),
            }
        }
        Ok(t)
    }
}

/// `--mission-render` and its options.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MissionRenderOpts {
    /// The mission's map stem, as the campaign lists it.
    pub mission: String,
    /// The scripted player (a playthrough plan file).
    pub plan: Option<PathBuf>,
    pub dump_on: Triggers,
    /// Sim seconds to dump at.
    pub dump_at: Vec<f64>,
    pub dump_every: Option<u32>,
    /// Sim seconds run at `FAST_TICKS` a frame.
    pub fast_until: f64,
    /// Sim seconds after which the run ends (default: when the mission has ended).
    pub stop_at: Option<f64>,
    /// `--keep-alive <label,..>`: a test aid, not play. These labelled units of the map are made
    /// immortal (they keep one hull point) when the mission is in game, for a plan that plays the
    /// script's steps but cannot win its fights. The aid is logged in `plan.jsonl`.
    pub keep_alive: Vec<String>,
}

/// The flags [`MissionRenderOpts::set`] reads; each takes a value.
pub const MISSION_RENDER_FLAGS: [&str; 8] = ["--mission-render", "--plan", "--dump-on", "--dump-at", "--dump-every", "--fast-until", "--stop-at", "--keep-alive"];

impl MissionRenderOpts {
    /// One flag and its value.
    pub fn set(&mut self, flag: &str, value: Option<&str>) -> Result<(), String> {
        let v = value.ok_or_else(|| format!("{flag} needs a value"))?;
        let secs = |v: &str| v.parse::<f64>().ok().filter(|s| s.is_finite() && *s >= 0.0).ok_or_else(|| format!("{flag} {v} (needs seconds)"));
        match flag {
            "--mission-render" => self.mission = v.to_ascii_lowercase(),
            "--plan" => self.plan = Some(PathBuf::from(v)),
            "--dump-on" => self.dump_on = Triggers::parse(v)?,
            "--dump-at" => {
                self.dump_at = v.split(',').map(|s| secs(s.trim())).collect::<Result<_, _>>()?;
                self.dump_at.sort_by(f64::total_cmp);
            }
            "--dump-every" => self.dump_every = Some(v.parse().ok().filter(|n| *n > 0).ok_or_else(|| format!("{flag} {v} (needs a frame count)"))?),
            "--fast-until" => self.fast_until = secs(v)?,
            "--stop-at" => self.stop_at = Some(secs(v)?),
            "--keep-alive" => self.keep_alive = v.split(',').map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect(),
            other => return Err(format!("{other} is not a mission render flag")),
        }
        Ok(())
    }
}
