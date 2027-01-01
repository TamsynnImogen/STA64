//! The wave lights an aura or a special effect puts on a craft's hull in the Stock look (#1954).
//!
//! Rule (read from the executables, static; Armada II, with the same routines in Fleet Operations 3.x and 4.x and in
//! Roots; Armada I has neither aura nor the keys):
//!
//! - A craft a weapon enhancer reaches carries the enhancer's wave light while the engine draws it; a craft a sensor
//!   scrambler reaches carries the scrambler's. A craft whose cloak-enhancer timer runs, cloaked or not, carries the
//!   cloak enhancer's ([`CLOAK_ENHANCER`]), an object whose own speed boost runs, a station too, the speed enhancer's
//!   ([`SPEED`]), and a craft a psionic insanity holds the insanity's ([`INSANITY`]), each in its fixed colour. All may
//!   be lit at once; their terms add.
//! - A wave light adds `0.5 x sin(2 pi (p . d) / wavelength + 2 pi x speed x t) x colour` to the lit colour of every
//!   vertex the engine lights, whatever the normal: `p` is the vertex in its mesh's own space, `d` the wave's
//!   direction there, `t` the real time in seconds: the wave runs on while the game is paused and at one pace whatever
//!   the game speed. Half of each cycle darkens. The sum is clamped with the other lights; a lighting material of
//!   model 0 takes none.
//! - The enhancer's wave runs along the model's z axis ([`ENHANCER`]); its colour is the enhancing weapon's
//!   `cycleColorRed`, `cycleColorGreen`, `cycleColorBlue` (absent: [`DEFAULT_CYCLE_COLOUR`]). The engine makes that
//!   light once per run of the game, from the first enhanced craft it draws, and never again: every later enhancer
//!   shows that first colour (bug-compatible, [`FirstEnhancerColour`]).
//! - The scrambler's wave runs along the model's y axis ([`SCRAMBLER`]) in a fixed colour ([`SCRAMBLER_COLOUR`]).
//! - Roots reads the scrambler's colour from `ART_CFG.h`'s `cfgTy2Lit_R`, `cfgTy2Lit_G`, `cfgTy2Lit_B` (absent: the
//!   fixed colour). When a craft carries both lights and `USE_ROACOMBI_LIGHT` (absent: on) is not 0, Roots draws one
//!   combined wave in their place ([`COMBINED`]), coloured by `cfgCombiLit_R`, `cfgCombiLit_G`, `cfgCombiLit_B`
//!   (absent: [`DEFAULT_COMBINED_COLOUR`]). Fleet Operations 3.x and 4.x read none of these names.
//!
//! STA64's own choices: the Native profile reads Roots' config names, with the combined light off unless
//! `USE_ROACOMBI_LIGHT` sets it (a mod opts in); the wave lights only what the hull shader lights per pixel, where the
//! engine lit vertices; the light lasts while the aura reaches the craft (the original keeps it half a second after
//! the last refresh, which the aura's own refresh rate hides; INTERIM for the cloak enhancer, whose timer STA64 ends on
//! the tick the craft leaves, `Specials::cloak_enhanced`); the first colour is the first one STA64 draws in this
//! run of the program. The Refit look draws no wave light.
//!
//! Data keys read: `cycleColorRed`, `cycleColorGreen`, `cycleColorBlue`. Config names read (Roots, Native):
//! `cfgTy2Lit_R`, `cfgTy2Lit_G`, `cfgTy2Lit_B`, `USE_ROACOMBI_LIGHT`, `cfgCombiLit_R`, `cfgCombiLit_G`, `cfgCombiLit_B`.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy::prelude::*;
use sta_content::{ContentDb, ContentKey, Profile};
use sta_sim::view::{AuraKind, AuraRow};

use crate::sim_link::{ContentRes, SimEntities, SimLink};
use crate::shared::mounted::Mounted;

/// Waves one unit carries at once: one of each kind (`hulls.wesl` holds the same number).
pub const MAX_WAVES: usize = 5;

/// A wave light's shape: its direction in the mesh's own space (engine axes), wavelength and speed (cycles a second).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveShape {
    pub dir: Vec3,
    pub wavelength: f32,
    pub speed: f32,
}

/// The weapon enhancer's wave (read from the executable, static).
pub const ENHANCER: WaveShape = WaveShape { dir: Vec3::Z, wavelength: 20.0, speed: 1.0 };
/// The sensor scrambler's wave (read from the executable, static).
pub const SCRAMBLER: WaveShape = WaveShape { dir: Vec3::Y, wavelength: 40.0, speed: 1.0 };
/// The speed enhancer's wave (read from the executables, static).
pub const SPEED: WaveShape = WaveShape { dir: Vec3::Y, wavelength: 40.0, speed: 1.0 };
/// The psionic insanity's wave (read from the executables, static).
pub const INSANITY: WaveShape = WaveShape { dir: Vec3::Y, wavelength: 40.0, speed: 1.0 };
/// The cloak enhancer's wave (read from the executables, static).
pub const CLOAK_ENHANCER: WaveShape = WaveShape { dir: Vec3::Y, wavelength: 10.0, speed: 1.0 };
/// Roots' combined wave (read from the executable, static).
pub const COMBINED: WaveShape = WaveShape { dir: Vec3::Z, wavelength: 20.0, speed: 1.0 };

/// `cycleColorRed`, `cycleColorGreen`, `cycleColorBlue` when absent (read from the executable, static).
pub const DEFAULT_CYCLE_COLOUR: Vec3 = Vec3::new(1.0, 0.2, 0.2);
/// The scrambler's colour, and Roots' `cfgTy2Lit_*` when absent (read from the executables, static).
pub const SCRAMBLER_COLOUR: Vec3 = Vec3::new(0.0, 0.5, 1.0);
/// The speed enhancer's colour (read from the executables, static).
pub const SPEED_COLOUR: Vec3 = Vec3::new(0.2, 0.5, 0.8);
/// The psionic insanity's colour (read from the executables, static).
pub const INSANITY_COLOUR: Vec3 = Vec3::new(0.0, 0.5, 1.0);
/// The cloak enhancer's colour (read from the executables, static).
pub const CLOAK_ENHANCER_COLOUR: Vec3 = Vec3::ONE;
/// Roots' `cfgCombiLit_*` when absent (read from the executable, static).
pub const DEFAULT_COMBINED_COLOUR: Vec3 = Vec3::new(1.0, 0.25, 0.0);

/// One wave light on a unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveLight {
    pub colour: Vec3,
    pub shape: WaveShape,
}

impl WaveLight {
    /// Its two lanes in the hulls' slot buffer (`hulls.wesl`, `unit_waves`): the colour with the angular speed, then the
    /// direction times the wave number.
    pub fn lanes(&self) -> ([f32; 4], [f32; 4]) {
        let tau = std::f32::consts::TAU;
        let k = if self.shape.wavelength > 0.0 { tau / self.shape.wavelength } else { 0.0 };
        (self.colour.extend(tau * self.shape.speed).to_array(), (self.shape.dir * k).extend(0.0).to_array())
    }

    /// What it adds to the lit colour at `p` (mesh space, engine axes) at clock `t`: a CPU copy of the shader's term.
    #[cfg(test)]
    pub fn term(&self, p: Vec3, t: f32) -> Vec3 {
        let (a, d) = self.lanes();
        let phase = p.dot(Vec3::new(d[0], d[1], d[2])) + a[3] * t;
        0.5 * phase.sin() * self.colour
    }
}

/// The wave lights a unit's hull carries this frame (none: no component).
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct UnitWaves(pub Vec<WaveLight>);

/// What lights a unit's hull in waves this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lit {
    /// A cloak enhancer's timer runs on it.
    pub cloak: bool,
    /// A weapon enhancer reaches it, with its light's colour.
    pub weapons: Option<Vec3>,
    /// A sensor scrambler reaches it.
    pub sensors: bool,
    /// Its own speed boost runs.
    pub speed: bool,
    /// A psionic insanity holds it.
    pub insanity: bool,
}

/// How a game draws the aura lights (see the module).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveRules {
    /// Whether the game has the lights at all.
    pub enabled: bool,
    pub scrambler: Vec3,
    /// The colour of the combined light, when a craft with both lights takes it instead.
    pub combined: Option<Vec3>,
}

impl WaveRules {
    /// The rules of `profile`, with `cfg` the mounted `ART_CFG.h` (read only where the game reads it).
    pub fn of(profile: Profile, cfg: Option<&sta_assets::cfg_h::CfgH>) -> WaveRules {
        let stock = WaveRules { enabled: true, scrambler: SCRAMBLER_COLOUR, combined: None };
        let configured = |switch_default: i64| {
            let rgb = |prefix: &str, default: Vec3| {
                let c = |ch: &str, d: f32| cfg.and_then(|c| c.f32(&format!("{prefix}{ch}"))).filter(|v| v.is_finite()).unwrap_or(d);
                Vec3::new(c("R", default.x), c("G", default.y), c("B", default.z))
            };
            let on = cfg.and_then(|c| c.i64("USE_ROACOMBI_LIGHT")).unwrap_or(switch_default) != 0;
            WaveRules { enabled: true, scrambler: rgb("cfgTy2Lit_", SCRAMBLER_COLOUR), combined: on.then(|| rgb("cfgCombiLit_", DEFAULT_COMBINED_COLOUR)) }
        };
        match profile {
            Profile::Sta1Classic => WaveRules { enabled: false, ..stock },
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => stock,
            // Roots: the config names, the combined light on unless the config turns it off.
            Profile::Fo4 => configured(1),
            // STA64's: Roots' names, the combined light only when the config turns it on.
            Profile::Native => configured(0),
        }
    }

    /// The waves of a unit that `lit` lights, at most [`MAX_WAVES`].
    pub fn waves(&self, lit: Lit) -> Vec<WaveLight> {
        let mut out = Vec::new();
        if !self.enabled {
            return out;
        }
        if lit.cloak {
            out.push(WaveLight { colour: CLOAK_ENHANCER_COLOUR, shape: CLOAK_ENHANCER });
        }
        if let (Some(_), true, Some(colour)) = (lit.weapons, lit.sensors, self.combined) {
            out.push(WaveLight { colour, shape: COMBINED });
        } else {
            if let Some(colour) = lit.weapons {
                out.push(WaveLight { colour, shape: ENHANCER });
            }
            if lit.sensors {
                out.push(WaveLight { colour: self.scrambler, shape: SCRAMBLER });
            }
        }
        if lit.speed {
            out.push(WaveLight { colour: SPEED_COLOUR, shape: SPEED });
        }
        if lit.insanity {
            out.push(WaveLight { colour: INSANITY_COLOUR, shape: INSANITY });
        }
        out
    }
}

/// An enhancing weapon's `cycleColor*` (absent: [`DEFAULT_CYCLE_COLOUR`] per channel).
pub fn cycle_colour(db: &ContentDb, weapon: ContentKey) -> Vec3 {
    let odf = db.weapon(weapon).map(|w| w.raw.clone());
    let c = |key: &str, d: f32| odf.as_ref().and_then(|o| o.f32(key)).filter(|v| v.is_finite()).unwrap_or(d);
    Vec3::new(c("cycleColorRed", DEFAULT_CYCLE_COLOUR.x), c("cycleColorGreen", DEFAULT_CYCLE_COLOUR.y), c("cycleColorBlue", DEFAULT_CYCLE_COLOUR.z))
}

/// The enhancer light's colour, fixed by the first enhanced craft drawn in this run of the program (see the module).
/// Never reset: a later match keeps it, as the original's light outlives its game.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct FirstEnhancerColour(pub Option<Vec3>);

/// The rules read for the content in use.
type RulesCache = Option<(Arc<ContentDb>, WaveRules)>;

/// Each frame: the wave lights of the units the auras and effects light and the player sees, as [`UnitWaves`] on their roots.
#[allow(clippy::too_many_arguments)]
pub(crate) fn collect(
    mut commands: Commands,
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    entities: Option<Res<SimEntities>>,
    mounted: Option<Res<Mounted>>,
    mut first: ResMut<FirstEnhancerColour>,
    shown: Query<Option<&InheritedVisibility>>,
    lit: Query<(Entity, &UnitWaves)>,
    mut cache: Local<RulesCache>,
) {
    let mut want: BTreeMap<Entity, Vec<WaveLight>> = BTreeMap::new();
    if let (Some(link), Some(content), Some(entities)) = (link, content, entities) {
        if cache.as_ref().is_none_or(|(db, _)| !Arc::ptr_eq(db, &content.0)) {
            let cfg = mounted.as_deref().and_then(|m| sta_content::layered::cfg_h(&m.0, "ART_CFG.h"));
            *cache = Some((content.0.clone(), WaveRules::of(content.0.profile(), cfg.as_ref())));
        }
        let rules = cache.as_ref().map(|(_, r)| *r).expect("set above");
        if rules.enabled {
            for (unit, (rows, cloak)) in lit_units(&link.curr().aura_rows, &link.curr().a1_specials.cloak_enhanced) {
                let Some(&e) = entities.0.get(&unit) else { continue };
                if shown.get(e).ok().flatten().is_some_and(|v| !v.get()) {
                    continue;
                }
                let weapons = rows.iter().find(|r| r.kind == AuraKind::Weapons)
                    .map(|r| *first.0.get_or_insert_with(|| cycle_colour(&content.0, r.weapon)));
                let has = |kind| rows.iter().any(|r| r.kind == kind);
                let waves = rules.waves(Lit { cloak, weapons, sensors: has(AuraKind::Sensors), speed: has(AuraKind::Speed), insanity: has(AuraKind::Insanity) });
                if !waves.is_empty() {
                    want.insert(e, waves);
                }
            }
        }
    }
    for (e, now) in &lit {
        match want.remove(&e) {
            Some(w) if w == now.0 => {}
            Some(w) => {
                commands.entity(e).try_insert(UnitWaves(w));
            }
            None => {
                commands.entity(e).try_remove::<UnitWaves>();
            }
        }
    }
    for (e, w) in want {
        commands.entity(e).try_insert(UnitWaves(w));
    }
}

/// Each lit unit's aura rows (they come sorted by unit) and whether a cloak enhancer's timer runs on it.
fn lit_units<'a>(rows: &'a [AuraRow], cloak_enhanced: &[sta_core::EntityId]) -> BTreeMap<sta_core::EntityId, (&'a [AuraRow], bool)> {
    let mut out: BTreeMap<_, (&[AuraRow], bool)> = rows.chunk_by(|a, b| a.unit == b.unit).map(|c| (c[0].unit, (c, false))).collect();
    for unit in cloak_enhanced {
        out.entry(*unit).or_default().1 = true;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wave_term_travels_along_its_axis_and_darkens_half_the_cycle() {
        let w = WaveLight { colour: Vec3::new(1.0, 0.5, 0.0), shape: ENHANCER };
        assert!(w.term(Vec3::ZERO, 0.0).length() < 1e-6, "phase 0: nothing");
        // A quarter wavelength along z: the full half amplitude.
        let q = w.term(Vec3::new(0.0, 0.0, ENHANCER.wavelength / 4.0), 0.0);
        assert!((q - Vec3::new(0.5, 0.25, 0.0)).length() < 1e-5, "{q}");
        // Three quarters: the same, darkening.
        let d = w.term(Vec3::new(0.0, 0.0, 0.75 * ENHANCER.wavelength), 0.0);
        assert!((d + Vec3::new(0.5, 0.25, 0.0)).length() < 1e-5, "{d}");
        // Across the axis nothing changes; a quarter second later the band has moved a quarter cycle.
        assert!((w.term(Vec3::new(7.0, 3.0, 0.0), 0.0)).length() < 1e-5);
        assert!((w.term(Vec3::ZERO, 0.25) - Vec3::new(0.5, 0.25, 0.0)).length() < 1e-5);
        // The scrambler's runs along y over its own wavelength.
        let s = WaveLight { colour: Vec3::ONE, shape: SCRAMBLER };
        assert!((s.term(Vec3::new(0.0, SCRAMBLER.wavelength / 4.0, 0.0), 0.0) - Vec3::splat(0.5)).length() < 1e-5);
        assert!(s.term(Vec3::new(0.0, 0.0, 10.0), 0.0).length() < 1e-5);
    }

    fn cfg(text: &str) -> sta_assets::cfg_h::CfgH {
        sta_assets::cfg_h::CfgH::parse(text)
    }

    #[test]
    fn each_game_draws_its_own_lights() {
        let both = |r: WaveRules| r.waves(Lit { weapons: Some(Vec3::X), sensors: true, ..Lit::default() });
        assert!(both(WaveRules::of(Profile::Sta1Classic, None)).is_empty(), "Armada I: none");
        for p in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
            // Invented config: the stock engines read none of it.
            let c = cfg("float cfgTy2Lit_R = 0.3;\nint USE_ROACOMBI_LIGHT = 1;\n");
            let w = both(WaveRules::of(p, Some(&c)));
            assert_eq!(w, vec![WaveLight { colour: Vec3::X, shape: ENHANCER }, WaveLight { colour: SCRAMBLER_COLOUR, shape: SCRAMBLER }], "{p:?}: both add");
        }
        // Roots: the combined light, on without the switch, in its default colour.
        let w = both(WaveRules::of(Profile::Fo4, None));
        assert_eq!(w, vec![WaveLight { colour: DEFAULT_COMBINED_COLOUR, shape: COMBINED }]);
        // Roots, invented config: switched off, the scrambler takes the configured colour.
        let c = cfg("float cfgTy2Lit_R = 0.3;\nfloat cfgTy2Lit_G = 0.1;\nint USE_ROACOMBI_LIGHT = 0;\n");
        let w = both(WaveRules::of(Profile::Fo4, Some(&c)));
        assert_eq!(w[1].colour, Vec3::new(0.3, 0.1, SCRAMBLER_COLOUR.z), "a missing channel keeps its default");
        assert_eq!(w.len(), 2);
        // Roots, invented combined colour.
        let c = cfg("float cfgCombiLit_R = 0.2;\nfloat cfgCombiLit_G = 0.4;\nfloat cfgCombiLit_B = 0.6;\n");
        assert_eq!(both(WaveRules::of(Profile::Fo4, Some(&c)))[0].colour, Vec3::new(0.2, 0.4, 0.6));
        // Native: the names are read, the combined light only when switched on.
        assert_eq!(both(WaveRules::of(Profile::Native, None)).len(), 2);
        let c = cfg("int USE_ROACOMBI_LIGHT = 1;\n");
        assert_eq!(both(WaveRules::of(Profile::Native, Some(&c))).len(), 1);
    }

    #[test]
    fn one_light_alone_is_never_combined() {
        let r = WaveRules::of(Profile::Fo4, None);
        assert_eq!(r.waves(Lit { weapons: Some(Vec3::Y), ..Lit::default() }), vec![WaveLight { colour: Vec3::Y, shape: ENHANCER }]);
        assert_eq!(r.waves(Lit { sensors: true, ..Lit::default() }), vec![WaveLight { colour: SCRAMBLER_COLOUR, shape: SCRAMBLER }]);
        assert!(r.waves(Lit::default()).is_empty());
    }

    fn enhancer_db(odf: &str) -> (ContentDb, ContentKey) {
        let mut w = sta_content::WeaponDef::new("t_enhancer", "weaponenhancer", sta_content::WeaponKind::Beam);
        w.raw = Arc::new(sta_odf::resolve("t_enhancer", &mut |_| Some(odf.into())).unwrap());
        let db = ContentDb::builder().profile(Profile::Sta2Classic).weapon(w).build().unwrap();
        let k = db.key("t_enhancer").unwrap();
        (db, k)
    }

    #[test]
    fn the_cycle_colour_comes_from_the_weapon_with_the_engines_defaults() {
        // Invented values.
        let (db, k) = enhancer_db("cycleColorRed = 0.1\ncycleColorBlue = 0.9\n");
        assert_eq!(cycle_colour(&db, k), Vec3::new(0.1, DEFAULT_CYCLE_COLOUR.y, 0.9));
        let (db, k) = enhancer_db("");
        assert_eq!(cycle_colour(&db, k), DEFAULT_CYCLE_COLOUR);
    }

    #[test]
    fn the_lanes_carry_the_colour_speed_and_wave_number() {
        let w = WaveLight { colour: Vec3::new(0.1, 0.2, 0.3), shape: SCRAMBLER };
        let (a, d) = w.lanes();
        assert_eq!(&a[..3], &[0.1, 0.2, 0.3]);
        assert!((a[3] - std::f32::consts::TAU).abs() < 1e-6);
        assert!((d[1] - std::f32::consts::TAU / SCRAMBLER.wavelength).abs() < 1e-6 && d[0] == 0.0 && d[2] == 0.0);
    }

    /// The cloak enhancer, the speed boost and the insanity each add their own wave in every game of the Armada II
    /// family, next to the other two or to Roots' combined one; Armada I draws none.
    #[test]
    fn the_cloak_speed_and_insanity_lights_add_to_the_aura_lights() {
        let all = Lit { cloak: true, weapons: Some(Vec3::X), sensors: true, speed: true, insanity: true };
        assert!(WaveRules::of(Profile::Sta1Classic, None).waves(all).is_empty());
        let own = [
            WaveLight { colour: Vec3::ONE, shape: CLOAK_ENHANCER },
            WaveLight { colour: SPEED_COLOUR, shape: SPEED },
            WaveLight { colour: INSANITY_COLOUR, shape: INSANITY },
        ];
        for p in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
            let r = WaveRules::of(p, None);
            assert_eq!(r.waves(Lit { cloak: true, ..Lit::default() }), own[..1], "{p:?}");
            assert_eq!(r.waves(Lit { speed: true, ..Lit::default() }), own[1..2], "{p:?}");
            assert_eq!(r.waves(Lit { insanity: true, ..Lit::default() }), own[2..], "{p:?}");
            let w = r.waves(all);
            assert_eq!(w.len(), if p == Profile::Fo4 { 4 } else { MAX_WAVES }, "{p:?}: the hull slot holds them all");
            assert!(own.iter().all(|o| w.contains(o)), "{p:?}: {w:?}");
        }
    }

    #[test]
    fn rows_group_by_craft_and_join_the_cloak_enhanced_ones() {
        let id = sta_core::EntityId;
        let row = |u: u32, kind| AuraRow { unit: id(u), kind, weapon: ContentKey::NONE };
        let rows = [row(1, AuraKind::Weapons), row(1, AuraKind::Sensors), row(4, AuraKind::Speed)];
        let groups: Vec<_> = lit_units(&rows, &[id(1), id(2)]).into_iter().map(|(u, (r, cloak))| (u.0, r.len(), cloak)).collect();
        assert_eq!(groups, vec![(1, 2, true), (2, 0, true), (4, 1, false)]);
    }
}
