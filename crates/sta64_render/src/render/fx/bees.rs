//! The construction ship's worker bees (RND-11 follow-up): how many, which model,
//! and the presentation-only flight phases from its home hardpoint to the next
//! unrevealed station edge and back.
//!
//! The rig supplies the count, model, weld sprite and beam width. Resolve
//! those from mounted content. Flight follows simulation time and the
//! current edge target.

use bevy::prelude::*;
use sta_content::Profile;
use sta_odf::Odf;

// Legacy construction rigs select this model when workerBeeName is absent (both host readers, static).
const RIG_BEE_MODEL: &str = "fbee";
/// `numberOfWorkerBees` of a legacy construction rig whose ODF has none (every game; read from the executables, static).
const RIG_BEE_COUNT: i64 = 6;
/// `timeUntilTakeoff` and `timeUntilClosure` of a legacy construction rig whose ODF has none (every game; read from the
/// executables, static).
const RIG_TAKEOFF: f32 = 1.0;
const RIG_CLOSURE: f32 = 1.0;
/// `timeWelding` and `weldingBeamWidth` when the ODF has none (every game; read from the executables, static).
const RIG_WELDING: f32 = 0.5;
const RIG_BEAM_WIDTH: f32 = 1.0;
/// `numDrones` when the ODF has none (Armada II family; read from the executable, static).
const DRONE_COUNT: i64 = 5;
/// The seconds a drone works at one place, which no key sets (Armada II family; read from the executable, static).
const DRONE_WELDING: f32 = 1.0;
/// STA64's own timing defaults for a Native construction ship that leaves them out.
const NATIVE_TAKEOFF: f32 = 2.0;
const NATIVE_CLOSURE: f32 = 2.0;

/// Most bees a site draws, whatever the ODF says.
pub const MAX_BEES: u8 = 24;
/// `weldingBeamWidth` the beam's own width is tuned for.
pub const REF_BEAM_WIDTH: f32 = 2.0;

/// What a construction ship's ODF says about its bees.
#[derive(Debug, Clone, PartialEq)]
pub struct BeeSpec {
    /// Bees at a site; zero for a ship that builds with none.
    pub count: u8,
    /// SOD of one bee; `None`: the ODF has none (`empty`).
    pub model: Option<String>,
    /// Whether the model's own animation plays (`animateBees`).
    pub animated: bool,
    /// Constructor model nodes where bees wait and return, in ODF order.
    pub hardpoints: Vec<String>,
    /// `weldingBeamSprite`; stock class default is `phaser`.
    pub sprite: Option<String>,
    /// `weldingBeamWidth`; absent defaults to one, explicit zero disables the beam.
    pub width: f32,
    /// STA64 presentation stand-off from the station edge, in world units.
    pub stand_off: f32,
    pub takeoff: f32,
    pub welding: f32,
    pub closure: f32,
}

impl BeeSpec {
    /// The beam's width relative to the one the look is tuned for.
    pub fn width_scale(&self) -> f32 {
        if self.width > 0.0 {
            self.width / REF_BEAM_WIDTH
        } else {
            1.0
        }
    }
}

/// The bees of a unit's resolved ODF; `None` for a unit that has none.
///
/// The original engines read the bee keys on the construction rig class only, with their own defaults where the ODF
/// is silent (read from the executables, static): any other class has no bees, whatever its ODF says (an evolver's
/// bee keys are read by no one). Native draws bees for any class whose ODF has a `numberOfWorkerBees`.
pub fn bee_spec(odf: &Odf, profile: Profile, class: &str) -> Option<BeeSpec> {
    let legacy = profile.is_original_game();
    if legacy && class != "constructionrig" {
        return None;
    }
    let count = match odf.i64("numberofworkerbees") {
        Some(count) => count,
        None if legacy => RIG_BEE_COUNT,
        None => return None,
    };
    let count = count.clamp(0, MAX_BEES as i64) as u8;
    let (model, sprite) = bee_look(odf, legacy);
    // A bee with no model and no beam is not drawn at all.
    let count = if model.is_none() && sprite.is_none() {
        0
    } else {
        count
    };
    let timing = |key, fallback| timing(odf, key, fallback);
    Some(BeeSpec {
        count,
        model,
        animated: match profile {
            // The bee's animation is only started with the key (read from the executables, static).
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => odf.i64("animatebees").is_some_and(|v| v != 0),
            // Armada I has no such key; whether its bees move is not read.
            Profile::Sta1Classic => true,
            Profile::Native => true, // ours
        },
        hardpoints: odf.raw("workerbeehardpoints").into_iter().flat_map(str::split_whitespace)
            .map(|name| name.trim_matches('"')).filter(|name| !name.is_empty())
            .map(str::to_owned).collect(),
        sprite,
        width: timing("weldingbeamwidth", RIG_BEAM_WIDTH),
        stand_off: timing("sta64_workerbeestandoff", 15.0),
        takeoff: timing("timeuntiltakeoff", if legacy { RIG_TAKEOFF } else { NATIVE_TAKEOFF }),
        welding: timing("timewelding", RIG_WELDING),
        closure: timing("timeuntilclosure", if legacy { RIG_CLOSURE } else { NATIVE_CLOSURE }),
    })
}

/// The model and the beam sprite the ODF names; without the key the engines' own, the model's only where
/// `default_model` says so.
fn bee_look(odf: &Odf, default_model: bool) -> (Option<String>, Option<String>) {
    let named = |key: &str| {
        odf.str(key).map(str::trim).filter(|s| {
            !s.is_empty() && !s.eq_ignore_ascii_case("empty") && !s.eq_ignore_ascii_case("none")
        })
    };
    let model = if default_model && odf.raw("workerbeename").is_none() {
        Some(RIG_BEE_MODEL.to_owned())
    } else {
        named("workerbeename").map(str::to_owned)
    };
    let sprite = if odf.raw("weldingbeamsprite").is_some() {
        named("weldingbeamsprite").map(str::to_owned)
    } else {
        Some("phaser".into())
    };
    (model, sprite)
}

fn timing(odf: &Odf, key: &str, fallback: f32) -> f32 {
    odf.f32(key).filter(|v| v.is_finite()).map_or(fallback, |v| v.max(0.0))
}

/// The drones of a `drones_weapon` from its resolved ODF. The class reads the rigs' model and beam keys with the rigs'
/// defaults and has a count of its own; its model's animation never plays, and there is no wait at either end of the
/// flight (Armada II family, the only games with the class; read from the executable, static).
pub fn drone_spec(odf: &Odf) -> BeeSpec {
    let (model, sprite) = bee_look(odf, true);
    // The engine sends as many as the key says, without a limit of its own (read from the executable, static); the
    // rigs' limit does not hold for them. STA64 counts them in a byte.
    let count = odf.i64("numdrones").unwrap_or(DRONE_COUNT).clamp(0, i64::from(u8::MAX)) as u8;
    BeeSpec {
        count: if model.is_none() && sprite.is_none() { 0 } else { count },
        model,
        animated: false,
        hardpoints: Vec::new(),
        sprite,
        width: timing(odf, "weldingbeamwidth", RIG_BEAM_WIDTH),
        stand_off: 0.0,
        takeoff: 0.0,
        welding: DRONE_WELDING,
        closure: 0.0,
    }
}

/// Presentation-only flight state. All deadlines are in `AnimClock::now` seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeePhase {
    Waiting,
    Traveling,
    Welding,
    Returning,
    Closing,
    Done,
}

#[derive(Debug, Clone, Copy)]
pub struct BeeMotion {
    pub phase: BeePhase,
    pub at: Vec3,
    pub edge: Vec3,
    pub cycle: usize,
    ever_left: bool,
    blocked_on_edge: bool,
    since: f64,
    from: Vec3,
    destination: Vec3,
}

impl BeeMotion {
    pub fn new(now: f64, home: Vec3) -> Self {
        Self {
            phase: BeePhase::Waiting,
            at: home,
            edge: home,
            cycle: 0,
            ever_left: false,
            blocked_on_edge: false,
            since: now,
            from: home,
            destination: home,
        }
    }

    pub fn forward(&self) -> Vec3 {
        (self.destination - self.at).normalize_or(Vec3::Z)
    }

    /// Advance toward a pending chunk edge, or return from the actual last position.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        now: f64,
        home: Vec3,
        site_center: Vec3,
        edges: &[Vec3],
        bee: u8,
        spec: &BeeSpec,
        returning: bool,
    ) {
        const SPEED: f32 = 80.0;
        const RETARGET_TOLERANCE: f32 = 3.0;
        let hover = |edge: Vec3| edge + (edge - site_center).normalize_or((edge - home).normalize_or(Vec3::Y)) * spec.stand_off;
        if !now.is_finite() {
            return;
        }
        if returning
            && !matches!(
                self.phase,
                BeePhase::Returning | BeePhase::Closing | BeePhase::Done
            )
        {
            self.phase = BeePhase::Returning;
            self.from = self.at;
            self.since = now;
        }
        if !returning && matches!(self.phase, BeePhase::Traveling | BeePhase::Welding) {
            // The edge seam carries positions but no stable IDs. Treat small
            // movement of an animated edge as the same target; a larger jump
            // starts travel again with welding off.
            let nearby = edges.iter().copied().min_by(|a, b| {
                a.distance_squared(self.edge)
                    .total_cmp(&b.distance_squared(self.edge))
            });
            if nearby.is_none() {
                self.phase = BeePhase::Waiting;
                self.blocked_on_edge = true;
                return;
            }
            if let Some(next) =
                nearby.filter(|next| next.distance_squared(self.edge) <= RETARGET_TOLERANCE * RETARGET_TOLERANCE)
            {
                self.edge = next;
                if self.phase == BeePhase::Traveling {
                    self.destination = hover(next);
                }
            } else {
                self.edge = edges[(bee as usize + self.cycle) % edges.len()];
                self.from = self.at;
                self.destination = hover(self.edge);
                self.since = now;
                self.phase = BeePhase::Traveling;
                return;
            }
        }
        // At most a few transitions in one frame; zero authored durations do not spin.
        for _ in 0..6 {
            match self.phase {
                BeePhase::Waiting => {
                    if !self.ever_left {
                        self.at = home;
                    }
                    if now < self.since + f64::from(spec.takeoff) {
                        break;
                    }
                    if edges.is_empty() { self.blocked_on_edge = true; break; }
                    self.edge = edges[(bee as usize + self.cycle) % edges.len()];
                    self.from = self.at;
                    self.destination = hover(self.edge);
                    self.since = if self.blocked_on_edge { now } else { self.since + f64::from(spec.takeoff) };
                    self.blocked_on_edge = false;
                    self.phase = BeePhase::Traveling;
                    self.ever_left = true;
                }
                BeePhase::Traveling => {
                    let travel = f64::from(self.from.distance(self.destination) / SPEED);
                    let fraction = if travel > 0.0 {
                        ((now - self.since) / travel).clamp(0.0, 1.0) as f32
                    } else {
                        1.0
                    };
                    self.at = self.from.lerp(self.destination, fraction);
                    if fraction < 1.0 {
                        break;
                    }
                    self.since += travel;
                    self.phase = BeePhase::Welding;
                }
                BeePhase::Welding => {
                    if now < self.since + f64::from(spec.welding) {
                        break;
                    }
                    self.since += f64::from(spec.welding);
                    self.cycle += 1;
                    self.from = self.at;
                    self.edge = edges[(bee as usize + self.cycle) % edges.len()];
                    self.destination = hover(self.edge);
                    self.phase = BeePhase::Traveling;
                }
                BeePhase::Returning => {
                    self.destination = home;
                    let travel = f64::from(self.from.distance(home) / SPEED);
                    let fraction = if travel > 0.0 {
                        ((now - self.since) / travel).clamp(0.0, 1.0) as f32
                    } else {
                        1.0
                    };
                    self.at = self.from.lerp(home, fraction);
                    if fraction < 1.0 {
                        break;
                    }
                    self.at = home;
                    self.since += travel;
                    self.phase = BeePhase::Closing;
                }
                BeePhase::Closing => {
                    self.at = home;
                    break;
                }
                BeePhase::Done => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn odf(text: &str) -> Odf {
        sta_odf::resolve("rig", &mut |_| Some(text.to_owned())).unwrap()
    }

    fn native_spec(raw: &Odf) -> Option<BeeSpec> {
        bee_spec(raw, Profile::Native, "constructionrig")
    }

    #[test]
    fn only_legacy_rigs_default_the_model_and_only_when_absent() {
        for profile in Profile::ALL {
            let rig = |key: &str| {
                let raw = odf(&format!(
                    "numberOfWorkerBees = 7\nweldingBeamSprite = none\n{key}"
                ));
                bee_spec(&raw, profile, "constructionrig").unwrap()
            };
            let implicit = rig("");
            if profile == Profile::Native {
                assert_eq!((implicit.count, implicit.model), (0, None));
            } else {
                assert_eq!(
                    (implicit.count, implicit.model.as_deref()),
                    (7, Some(RIG_BEE_MODEL))
                );
            }
            for key in [
                "workerBeeName = empty",
                "workerBeeName = NONE",
                "workerBeeName = \"\"",
            ] {
                let off = rig(key);
                assert_eq!((off.count, off.model), (0, None));
            }
            assert_eq!(
                rig("workerBeeName = sample_wisp").model.as_deref(),
                Some("sample_wisp")
            );
            let plain = odf("numberOfWorkerBees = 7\n");
            if profile == Profile::Native {
                assert_eq!(bee_spec(&plain, profile, "shipyard").unwrap().model, None);
                assert!(bee_spec(&odf(""), profile, "constructionrig").is_none());
            } else {
                assert!(bee_spec(&plain, profile, "shipyard").is_none(), "{profile:?}: only the rig class reads the keys");
                assert!(bee_spec(&plain, profile, "evolver").is_none(), "{profile:?}");
            }
        }
    }

    /// The Armada II family's bees keep still unless the rig's `animateBees`, inherited, is set; Armada I has no key.
    #[test]
    fn bees_animate_only_with_the_key_in_the_armada_two_family() {
        for profile in Profile::ALL {
            let animated = |text: &str| bee_spec(&odf(&format!("numberOfWorkerBees = 2\nworkerBeeName = \"bee\"\n{text}")), profile, "constructionrig").unwrap().animated;
            let always = matches!(profile, Profile::Sta1Classic | Profile::Native);
            assert_eq!((animated(""), animated("animateBees = 0\n"), animated("animateBees = 1\n")), (always, always, true), "{profile:?}");
        }
    }

    /// A legacy rig that leaves the keys out gets the engine's own count, model, sprite, beam width and timings.
    #[test]
    fn a_legacy_rig_without_the_keys_takes_the_engine_defaults() {
        for profile in Profile::ALL.into_iter().filter(|p| *p != Profile::Native) {
            let spec = bee_spec(&odf("unitName = \"x\"\n"), profile, "constructionrig").unwrap();
            assert_eq!(i64::from(spec.count), RIG_BEE_COUNT, "{profile:?}");
            assert_eq!((spec.model.as_deref(), spec.sprite.as_deref()), (Some(RIG_BEE_MODEL), Some("phaser")));
            assert_eq!((spec.width, spec.takeoff, spec.welding, spec.closure), (RIG_BEAM_WIDTH, RIG_TAKEOFF, RIG_WELDING, RIG_CLOSURE), "{profile:?}");
            assert_ne!((spec.takeoff, spec.closure), (NATIVE_TAKEOFF, NATIVE_CLOSURE), "differs from STA64's own defaults");
        }
    }

    #[test]
    fn a_drones_weapon_reads_the_rigs_look_keys_and_its_own_count() {
        let plain = drone_spec(&odf("wpnName = \"x\"\nnumberOfWorkerBees = 9\nanimateBees = 1\n"));
        assert_eq!((plain.count, plain.model.as_deref(), plain.sprite.as_deref()), (DRONE_COUNT as u8, Some(RIG_BEE_MODEL), Some("phaser")));
        assert_eq!((plain.width, plain.animated, plain.welding), (RIG_BEAM_WIDTH, false, DRONE_WELDING));
        let set = drone_spec(&odf("numDrones = 3\nworkerBeeName = \"wisp\"\nweldingBeamSprite = \"arc\"\nweldingBeamWidth = 4\n"));
        assert_eq!((set.count, set.model.as_deref(), set.sprite.as_deref(), set.width), (3, Some("wisp"), Some("arc"), 4.0));
        assert_eq!(drone_spec(&odf("numDrones = 0\n")).count, 0);
        assert_eq!(drone_spec(&odf("numDrones = 40\n")).count, 40, "the rigs' limit is not theirs");
        assert_eq!(drone_spec(&odf("numDrones = 900\n")).count, u8::MAX);
    }

    #[test]
    fn inherited_model_wins_over_the_rig_default() {
        let raw = sta_odf::resolve("rig", &mut |name| {
            Some(
                match name {
                    "base.odf" => "workerBeeName = sample_needle\n",
                    _ => "#include \"base.odf\"\nnumberOfWorkerBees = 9\n",
                }
                .to_owned(),
            )
        })
        .unwrap();
        for profile in Profile::ALL {
            let spec = bee_spec(&raw, profile, "constructionrig").unwrap();
            assert_eq!(spec.model.as_deref(), Some("sample_needle"));
        }
    }

    #[test]
    fn count_model_and_width_come_from_the_odf() {
        let small = native_spec(&odf("[X]\nnumberOfWorkerBees = 3\nworkerBeeName = sample_wisp\nweldingBeamSprite = sample_arc\nweldingBeamWidth = 1.5\n")).unwrap();
        assert_eq!(
            (small.count, small.model.as_deref(), small.width),
            (3, Some("sample_wisp"), 1.5)
        );
        let large = native_spec(&odf("numberOfWorkerBees = 11\nworkerBeeName = sample_moth\nweldingBeamSprite = sample_arc\nweldingBeamWidth = 7.5\n")).unwrap();
        assert_eq!(
            (large.count, large.model.as_deref()),
            (11, Some("sample_moth"))
        );
        assert_eq!(large.width_scale(), 3.75);
        // A base's ship with no bees to draw.
        let none = native_spec(&odf("numberOfWorkerBees = 1\nworkerBeeName = \"empty\"\nweldingBeamSprite = \"empty\"\nweldingBeamWidth = 0\n")).unwrap();
        assert_eq!((none.count, none.model), (0, None));
        // Not a construction ship, or content that never says.
        assert_eq!(native_spec(&odf("unitName = \"x\"\n")), None);
        // A mod's absurd count is capped.
        assert_eq!(
            native_spec(&odf("numberOfWorkerBees = 900\nworkerBeeName = \"b\"\n"))
                .unwrap()
                .count,
            MAX_BEES
        );
    }

    #[test]
    fn authored_hardpoints_sprite_and_timings_keep_zero_overrides() {
        let spec = native_spec(&odf("numberOfWorkerBees = 6\nworkerBeeName = \"bee\"\nworkerBeeHardpoints = \"bot1\" \"bot2\" \"bot3\" \"bot4\" \"bot5\" \"bot6\"\nweldingBeamSprite = \"weldbeam\"\nweldingBeamWidth = 0\ntimeUntilTakeoff = 0\ntimeWelding = 0\ntimeUntilClosure = 0\n")).unwrap();
        assert_eq!(
            spec.hardpoints,
            ["bot1", "bot2", "bot3", "bot4", "bot5", "bot6"]
        );
        assert_eq!(spec.sprite.as_deref(), Some("weldbeam"));
        assert_eq!(
            (spec.width, spec.takeoff, spec.welding, spec.closure),
            (0.0, 0.0, 0.0, 0.0)
        );
        let defaults = native_spec(&odf("numberOfWorkerBees = 2\nworkerBeeName = \"bee\"\n")).unwrap();
        assert_eq!(defaults.sprite.as_deref(), Some("phaser"));
        assert_eq!(defaults.stand_off, 15.0);
        assert_eq!(
            (
                defaults.width,
                defaults.takeoff,
                defaults.welding,
                defaults.closure
            ),
            (1.0, 2.0, 0.5, 2.0)
        );
        let clamped = native_spec(&odf("numberOfWorkerBees = 1\nworkerBeeName = \"bee\"\ntimeUntilTakeoff = -3\ntimeWelding = -1\ntimeUntilClosure = -2\n")).unwrap();
        assert_eq!(
            (clamped.takeoff, clamped.welding, clamped.closure),
            (0.0, 0.0, 0.0)
        );
        let hover = native_spec(&odf("numberOfWorkerBees = 1\nworkerBeeName = \"bee\"\nSTA64_workerBeeStandOff = 0\n")).unwrap();
        assert_eq!(hover.stand_off, 0.0);
        let mut motion = BeeMotion::new(0.0, Vec3::ZERO);
        let edge = Vec3::new(10.0, 0.0, 0.0);
        let mut immediate = hover.clone();
        immediate.takeoff = 0.0;
        motion.update(0.2, Vec3::ZERO, Vec3::ZERO, &[edge], 0, &immediate, false);
        assert_eq!(motion.phase, BeePhase::Welding);
        assert_eq!(motion.at, edge, "zero stand-off is an exact edge override");
    }

    #[test]
    fn phase_is_sim_timed_and_edge_changes_stop_welding() {
        let spec = native_spec(&odf("numberOfWorkerBees = 1\nworkerBeeName = \"bee\"\n")).unwrap();
        let home = Vec3::ZERO;
        let edge = Vec3::new(40.0, 0.0, 0.0);
        let mut regular = BeeMotion::new(0.0, home);
        let mut irregular = regular;
        for now in [0.0, 1.0, 2.0, 2.5, 3.1] {
            regular.update(now, home, Vec3::ZERO, &[edge], 0, &spec, false);
        }
        for now in [0.0, 0.17, 1.23, 2.25, 2.75, 3.1] {
            irregular.update(now, home, Vec3::ZERO, &[edge], 0, &spec, false);
        }
        assert_eq!(regular.phase, BeePhase::Welding);
        assert_eq!(irregular.phase, regular.phase);
        assert_eq!(irregular.at, regular.at);
        assert_eq!(regular.edge, edge);
        assert!(regular.at.distance(edge) >= 15.0, "default beam length");
        let paused = regular.at;
        regular.update(3.1, home, Vec3::ZERO, &[edge], 0, &spec, false);
        assert_eq!(regular.at, paused);
        let next = Vec3::new(0.0, 40.0, 0.0);
        regular.update(3.2, home, Vec3::ZERO, &[next], 0, &spec, false);
        assert_eq!(regular.phase, BeePhase::Traveling);
        assert_eq!(regular.edge, next);
        assert_eq!(regular.at, paused);
        regular.update(3.3, home, Vec3::ZERO, &[], 0, &spec, false);
        assert_eq!(regular.phase, BeePhase::Waiting);
        assert_eq!(
            regular.at, paused,
            "missing edge must not snap the bee home"
        );
        regular.update(3.4, home, Vec3::ZERO, &[], 0, &spec, true);
        assert_eq!(regular.phase, BeePhase::Returning);
        assert_eq!(regular.at, paused);
        regular.update(4.5, home, Vec3::ZERO, &[], 0, &spec, true);
        assert_eq!(regular.phase, BeePhase::Closing);
        assert_eq!(regular.at, home);
    }

    #[test]
    fn late_or_reappearing_edges_start_travel_at_current_time() {
        let spec = native_spec(&odf("numberOfWorkerBees = 1\nworkerBeeName = \"bee\"\n")).unwrap();
        let home = Vec3::ZERO;
        let edge = Vec3::new(80.0, 0.0, 0.0);
        let mut bee = BeeMotion::new(0.0, home);
        bee.update(8.0, home, Vec3::ZERO, &[], 0, &spec, false);
        assert_eq!(bee.phase, BeePhase::Waiting);
        bee.update(8.0, home, Vec3::ZERO, &[edge], 0, &spec, false);
        assert_eq!(bee.phase, BeePhase::Traveling);
        assert_eq!(bee.at, home, "late geometry must not fast-forward flight");
        bee.update(8.25, home, Vec3::ZERO, &[edge], 0, &spec, false);
        let partway = bee.at;
        assert!(partway.x > 0.0 && partway.x < edge.x);
        bee.update(8.3, home, Vec3::ZERO, &[], 0, &spec, false);
        assert_eq!(bee.at, partway);
        bee.update(20.0, home, Vec3::ZERO, &[edge], 0, &spec, false);
        assert_eq!(bee.phase, BeePhase::Traveling);
        assert_eq!(bee.at, partway, "reappearing edge must not teleport bee");
    }

}
