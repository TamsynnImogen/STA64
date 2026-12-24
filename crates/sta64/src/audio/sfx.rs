//! Positional sound effects from sim events (AUD-02).
//!
//! [`SfxPlugin`] turns [`SimMsg`] into [`PlaySound`] requests on [`Bus::Sfx`], placed
//! in map space:
//!
//! - `Fired`: the weapon's `fireSound` at the shooter.
//! - [`MiningShot`] (a freighter's or an orbital station's mining beam, which is a client-side
//!   shot and not a `Fired`): the mining weapon's `fireSound` at the miner, once per shot, as for any
//!   weapon. A weapon whose definition names no `fireSound` is silent. Rule: the weapon fires through
//!   the same path as every weapon and plays its `fireSound` once per shot (read from the executable,
//!   static; the key from data). Whether a long clip is cut at the next shot or at the end of the
//!   beam is not established: each shot starts its own clip (INTERIM, see TODO.md).
//! - `CloakStarted`: the cloaking device's `fireSound` on an engage, its `offSound` when a disengage starts.
//! - `Replaced` by a fusion (Armada II family): the fusing weapon's `offSound` at the fused ship, once
//!   ([`fusion_off_sound`]).
//! - `Hit`: the ordnance's `hitSound` and the impact explosion's `explSound`, each where it plays ([`impact_cues`]),
//!   falling back to shield or hull damage when the hit has no authored cue.
//! - `Destroyed`: the unit's `sounds.explode` (a self-destruct's `selfDestruct` explosion sound instead), at its last
//!   known position, and the `explSound` of the shockwave ring it, a ground impact or an authored impact makes, once
//!   after `shockwaveDelay` (`ring_sound`; under every look).
//! - A craft's warp row turning to entering or leaving: the stock warp sounds (`warp_sfx`).
//! - `Built`, Armada I and Native only: [`SfxNames::built_ship`] / [`SfxNames::built_facility`] (stock advisor
//!   events) at the new unit, for the local player's own builds only. The Armada II family says its build lines
//!   through `super::voices` (`construction_line`).
//!
//! Only things the local player can see make sound. Distance attenuation and panning
//! are the backend's (it knows the listener, see `sync_listener`); this module adds
//! what the backend cannot: [`SfxConfig::max_distance`] culls what could not be
//! heard anyway, and [`VoiceLimiter`] caps how many voices start, per sound name and
//! overall, nearest to the camera first. A big battle fires hundreds of beams a second;
//! without a cap the mix clips and the device queue grows.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use bevy::time::Real;
use sta_assets::audio::AudioParams;
use sta_sim::event::SimEvent;
use sta_sim::{ContentKey, EntityId, Fixed, PlayerId, Vec3 as SimVec3};

use super::play_sounds;
use crate::app::GameSet;
use crate::render::units::LocalPlayer;
use crate::sim_link::{Bus, ContentRes, PlaySound, SimLink, SimMsg};

/// Sound names the sim events do not carry themselves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SfxNames {
    pub shield_hit: String,
    pub hull_hit: String,
    pub built_ship: String,
    pub built_facility: String,
}

impl Default for SfxNames {
    fn default() -> Self {
        Self {
            shield_hit: "xhit_pulse1.wav".into(),
            hull_hit: "xhit_pulse2.wav".into(),
            built_ship: "ShipConstructionComplete".into(),
            built_facility: "FacilityConstructionComplete".into(),
        }
    }
}

/// Tunables of the SFX layer.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct SfxConfig {
    pub names: SfxNames,
    /// Beyond this distance from the camera (map units) a sound is not started.
    pub max_distance: f32,
    /// Most voices started in any [`SfxConfig::window`] seconds.
    pub max_voices: usize,
    /// Most voices of one sound name started in any window.
    pub max_per_name: usize,
    /// Length of the limiter's window, seconds.
    pub window: f64,
}

impl Default for SfxConfig {
    fn default() -> Self {
        Self { names: SfxNames::default(), max_distance: 3000.0, max_voices: 24, max_per_name: 3, window: 0.25 }
    }
}

impl SfxConfig {
    /// `audio.odf`'s `maximumDistance3D` as the cull distance.
    pub fn from_params(p: &AudioParams) -> Self {
        Self { max_distance: p.maximum_distance_3d, ..Self::default() }
    }
}

/// Admits or refuses voices: at most `max_per_name` of a name and `max_voices` in all
/// within `window` seconds. Pure, so tests need no clock.
#[derive(Debug, Default)]
pub struct VoiceLimiter {
    started: Vec<(f64, String)>,
}

impl VoiceLimiter {
    /// Whether a voice named `name` may start at `now`; records it if so.
    pub fn admit(&mut self, now: f64, name: &str, cfg: &SfxConfig) -> bool {
        self.started.retain(|(t, _)| now - t < cfg.window);
        if self.started.len() >= cfg.max_voices {
            return false;
        }
        if self.started.iter().filter(|(_, n)| n.eq_ignore_ascii_case(name)).count() >= cfg.max_per_name {
            return false;
        }
        self.started.push((now, name.to_owned()));
        true
    }

    pub fn active(&self) -> usize {
        self.started.len()
    }
}

/// A new sim's ids begin again: nothing seen of the last one may answer for them.
fn forget_units(mut st: ResMut<SfxState>) {
    st.seen.clear();
    st.warp = Default::default();
    st.rings.clear();
}

#[derive(Resource, Default)]
struct SfxState {
    limiter: VoiceLimiter,
    /// Last known position, definition and owner of every unit seen, for events
    /// whose unit is already gone from the view.
    seen: HashMap<EntityId, (SimVec3, ContentKey, PlayerId)>,
    /// The warp phases of the units in view (the stock warp sounds, `warp_sfx`).
    warp: super::warp_sfx::WarpWatch,
    /// Shockwave ring sounds waiting for their `shockwaveDelay`: due time (real seconds), name, place.
    rings: Vec<(f64, String, SimVec3)>,
}

/// Adds the sim-event to [`PlaySound`] mapping with its config and voice limits.
pub struct SfxPlugin;

impl Plugin for SfxPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SimMsg>()
            .add_message::<PlaySound>()
            .add_message::<crate::render::mining::MiningShot>()
            .add_message::<crate::render::fx::stock_explosions::BeamImpactBuilt>()
            .init_resource::<SfxConfig>()
            .init_resource::<SfxState>()
            .add_systems(OnEnter(crate::app::AppState::Loading), forget_units)
            .add_systems(OnExit(crate::app::AppState::InGame), forget_units)
            .add_systems(Update, run_sfx.in_set(GameSet::Audio).before(play_sounds));
    }
}

/// Map-space position of the camera (the renderer mirrors Z).
pub(super) fn camera_map_pos(cam: &Query<&GlobalTransform, crate::map::MainCamera>) -> Option<Vec3> {
    cam.iter().next().map(|t| {
        let p = t.translation();
        Vec3::new(p.x, p.y, -p.z)
    })
}

/// What the local player sees, for who hears a sound: the player's own units and those in the player's visible list;
/// with no fog data or no local player, everything.
pub(super) struct Sight {
    visible: Option<HashSet<EntityId>>,
    me: Option<PlayerId>,
}

impl Sight {
    pub(super) fn new(view: &sta_sim::WorldView, me: Option<PlayerId>, reveal: bool) -> Self {
        let visible = me.filter(|_| !view.visibility.is_empty()).map(|p| crate::engine::presentation::drawn_units(view, Some(p), reveal).into_iter().map(|u| u.id).collect());
        Sight { visible, me }
    }

    pub(super) fn sees(&self, id: EntityId, owner: PlayerId) -> bool {
        match (&self.visible, self.me) {
            (Some(v), Some(p)) => v.contains(&id) || owner == p,
            _ => true,
        }
    }
}

/// Whether `def` is a gate with a sound of its own.
pub(super) fn is_gate(def: &sta_content::UnitDef) -> bool {
    def.raw.str("openSound").is_some() || def.raw.str("closeSound").is_some()
}

/// Whether a running gate sound is heard: while the player sees the gate, wherever the camera looks, and within the
/// maximum distance (sight, camera direction and the silence far away: measured in Roots; the rest of the Armada II
/// family by the same per-frame rule, static).
pub(super) fn gate_heard(seen: bool, distance: Option<f32>, reach: f32) -> bool {
    seen && distance.is_none_or(|d| d <= reach)
}

/// Whether a gate sound the player does not hear yet starts all the same, muted: the Fleet Operations hooks check sight
/// and distance each frame only; stock Armada II starts none then (both read, static). Armada I keeps STA64's rule.
fn starts_unheard(profile: sta_content::Profile) -> bool {
    matches!(profile, sta_content::Profile::Fo3 | sta_content::Profile::FleetOps4 | sta_content::Profile::Fo4)
}

/// One sound wanted this frame: its name, its place and the object it comes from.
type Want = (String, SimVec3, Option<EntityId>);

/// The sound of the shockwave ring `explosion` makes, and the seconds after the explosion it is made: the ring
/// is made once the delay has passed and the craft's radius is above `shockwaveMinimum`, and as an explosion object
/// it plays its own `explSound` then, whatever look draws it (read from the executable, static). INTERIM: the radius
/// is the definition's bounding radius, where the Stock look's ring uses the drawn unit's measured one; the delay runs
/// in real time.
fn ring_sound(db: &sta_content::ContentDb, explosion: &sta_content::ExplosionDef, radius: f32) -> Option<(f32, String)> {
    let wave = explosion.shockwave.as_deref().filter(|w| !w.trim().is_empty() && !w.trim().eq_ignore_ascii_case("null")).and_then(|w| db.explosions().shockwave(w))?;
    let name = wave.sound.as_deref().map(str::trim).filter(|n| !n.is_empty())?;
    (radius > explosion.minimum().to_f32()).then(|| (explosion.delay().to_f32(), name.to_owned()))
}

/// The `offSound` of the fusing weapon of `old` whose fused class is `new` (Armada II family; read from the
/// executables, static): a fusion plays it once the fused ship is built and its parts are gone, at the new ship.
/// A fusion that breaks up before that plays nothing, and no other replacement plays it.
fn fusion_off_sound(db: &sta_content::ContentDb, old: &sta_content::UnitDef, new: &sta_content::UnitDef) -> Option<String> {
    if !db.profile().is_armada2() {
        return None;
    }
    old.hardpoints.iter().filter_map(|h| db.weapon(h.weapon.key)).find(|w| {
        w.class.0 == "fusingweapon"
            && (w.stock_object.as_deref().is_some_and(|fused| fused.eq_ignore_ascii_case(&new.odf))
                || matches!(&w.federation, Some(sta_content::def::FederationWeaponDef::Integrate { combined, .. })
                    if combined.eq_ignore_ascii_case(&new.odf)))
    })
    .and_then(|w| w.sounds.off.clone())
    .filter(|name| !name.trim().is_empty())
}

/// Whether `gun`'s hit plays its ordnance's `hitSound` outside the Armada II family: a special weapon's does, in Armada I
/// and Native (INTERIM for Armada I: not measured).
fn special_plays_hit_sound(gun: &sta_content::WeaponDef) -> bool {
    gun.a1_special.is_some() || gun.a2_special.is_some() || gun.base.special == Some(true)
}

/// The immediate cues of one hit, each with why it plays (for the debug log); none when a beam's impact explosion
/// will sound from its draw event (`BeamImpactBuilt`) instead.
///
/// Armada II family: the ordnance's `hitSound` plays on every hit, whatever its class, on shields and hull; a beam's
/// lands when the beam ends, which is when its `Hit` comes. A torpedo's impact explosion, when one is built
/// (`explosionHit` on a hull hit, `explosionShieldHit` on a shield hit when it names an existing explosion), plays its
/// own `explSound` as well: two cues, neither standing in for the other (stock Armada II and Roots: measured, bench
/// 2026-12-23; FO 3.x and FO4 Evolution: INTERIM, inferred from the same engine and hook, not measured). A drawn beam's
/// hull explosion sounds when its update builds it (`BeamImpactBuilt`).
///
/// Armada I and Native: one cue, a special weapon's `hitSound`, else the impact explosion's `explSound` (not measured).
///
/// A hit with no authored cue at all plays `fallback`.
fn impact_cues<'a>(db: &'a sta_content::ContentDb, gun: &'a sta_content::WeaponDef, raised: bool, fallback: &'a str) -> Vec<(&'a str, &'static str)> {
    let named = |n: Option<&'a str>| n.map(str::trim).filter(|n| !n.is_empty() && !n.eq_ignore_ascii_case("null"));
    let hit = named(gun.sounds.hit.as_deref());
    let explosion_sound = |key: Option<&'a str>| {
        key.and_then(|key| db.explosions().explosion(key)).and_then(|x| x.sound.as_deref()).map(str::trim).filter(|n| !n.is_empty())
    };
    let beam = gun.kind == sta_content::WeaponKind::Beam;
    let mut cues = Vec::new();
    if db.profile().is_armada2() {
        if let Some(name) = hit {
            cues.push((name, "ordnance hitSound"));
        }
        if beam {
            if cues.is_empty() && explosion_sound(gun.hull_impact.as_deref()).is_some() {
                return cues;
            }
        } else if let Some(name) = explosion_sound(gun.impact_explosion(raised)) {
            cues.push((name, "impact explSound"));
        }
    } else if let Some(name) = hit.filter(|_| special_plays_hit_sound(gun)) {
        cues.push((name, "special hitSound"));
    } else if let Some(name) = explosion_sound(gun.impact_explosion(raised)).filter(|_| !beam) {
        cues.push((name, "impact explSound"));
    }
    if cues.is_empty() {
        cues.push((fallback, if hit.is_some() { "profile fallback" } else { "no authored cue" }));
    }
    cues
}

/// The sound a unit's destruction plays: its fireball's `explSound`. A self-destruct spawns the unit's `selfDestruct`
/// explosion object instead when it names one, and that object's `explSound` is the sound, none when it has none (every
/// explosion class plays its own once on its first simulate; read from the executable, static).
fn death_sound(db: &sta_content::ContentDb, unit: &sta_content::UnitDef, self_destructed: bool) -> Option<String> {
    match db.self_destruct_explosion_of(unit).filter(|_| self_destructed) {
        Some(explosion) => explosion.sound.as_deref().map(str::trim).filter(|n| !n.is_empty()).map(str::to_owned),
        None => unit.sounds.explode.clone(),
    }
}

/// The shot, impact and death-sound inputs of `run_sfx`, grouped to stay under the system parameter limit.
type SfxShotInputs<'w, 's> = (
    MessageReader<'w, 's, crate::render::mining::MiningShot>,
    MessageReader<'w, 's, crate::render::fx::stock_explosions::BeamImpactBuilt>,
    Option<Res<'w, crate::sim_link::HitShields>>,
    Option<Res<'w, crate::sim_link::DeathSounds>>,
);

#[allow(clippy::too_many_arguments)]
fn run_sfx(
    time: Option<Res<Time<Real>>>,
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    local: Option<Res<LocalPlayer>>,
    cfg: Res<SfxConfig>,
    cam: Query<&GlobalTransform, crate::map::MainCamera>,
    mut msgs: MessageReader<SimMsg>,
    (mut mining, mut beam_impacts, hit_shields, deaths): SfxShotInputs,
    mut st: ResMut<SfxState>,
    cine: Option<Res<crate::ui::presentation::CineractiveState>>,
    script_sounds: Option<Res<crate::ui::presentation::ScriptSounds>>,
    movies: Option<Res<crate::media::Movies>>,
    mut out: MessageWriter<PlaySound>,
    profile: Option<Res<crate::render::profile::RenderProfile>>,
    effects: Option<Res<crate::render::profile::ProfileEffects>>,
) {
    // The advisor lines ("construction complete") are speech: dropped, not replayed, while a
    // cutscene runs, a script's message or music plays or a movie plays. Weapons, hits and
    // explosions are sound effects and play on.
    let reveal = crate::render::units::cinematic_reveal(cine.as_deref());
    let cutscene = crate::ui::presentation::event_voices_silenced(crate::ui::presentation::cutscene_running(cine), script_sounds.as_deref(), movies.as_deref());
    let (Some(link), Some(content)) = (link, content) else {
        msgs.clear();
        mining.clear();
        beam_impacts.clear();
        return;
    };
    let st = &mut *st;
    // Remember where things were: a destroyed unit is already gone from `curr`.
    for u in link.prev().units.iter().chain(link.curr().units.iter()) {
        st.seen.insert(u.id, (u.pos, u.def, u.owner));
    }
    let db = &content.0;
    let me = local.and_then(|l| l.0);
    let view = link.curr();
    let sight = Sight::new(view, me, reveal);
    let sees = |id: EntityId, owner: PlayerId| sight.sees(id, owner);
    let cam_pos = camera_map_pos(&cam);
    let dist = |p: &SimVec3| cam_pos.map_or(0.0, |c| Vec3::from(p.to_f32()).distance(c));

    let mut want: Vec<Want> = Vec::new();
    // Gate sounds that start muted: they take no part in the distance cull.
    let mut muted: Vec<Want> = Vec::new();
    let mut rings: Vec<(f32, String, SimVec3)> = Vec::new();
    let mut promoted = false;
    let mut fused: HashSet<EntityId> = HashSet::new();
    for (SimMsg(ev), msg_id) in msgs.read_with_id() {
        match ev {
            SimEvent::RankPromoted { owner, .. } if me == Some(*owner) && !promoted => {
                // Requests in one audio update start on the same sample. A group promotion
                // must not multiply the gain of the non-spatial cue (STA64 mixer policy).
                promoted = true;
                // The clean Fleet Ops hook plays its promotion cue for the local team (static).
                out.write(PlaySound { name: "rankup.wav".to_owned(), at: None, bus: Bus::Ui, source: None });
            }
            SimEvent::Fired { shooter, weapon, .. } | SimEvent::WeaponFireSound { shooter, weapon } => {
                let (Some(&(pos, _, owner)), Some(name)) = (st.seen.get(shooter), db.weapon(*weapon).and_then(|w| w.fire_sound.clone())) else {
                    continue;
                };
                if sees(*shooter, owner) {
                    want.push((name, pos, Some(*shooter)));
                }
            }
            // A cloak's `fireSound` as the engage is accepted and its `offSound` as a disengage
            // starts (read from the executable, static), at the craft.
            SimEvent::CloakStarted { id, on, weapon, .. } => {
                let Some(&(pos, _, owner)) = st.seen.get(id) else { continue };
                let name = db.weapon(*weapon).and_then(|w| if *on { w.fire_sound.clone() } else { w.raw.str("offSound").map(str::to_owned) });
                if let Some(name) = name.filter(|n| !n.trim().is_empty())
                    && sees(*id, owner)
                {
                    want.push((name, pos, Some(*id)));
                }
            }
            // A fusion's parts each report the fused ship; its sound plays once.
            SimEvent::Replaced { old, new, .. } => {
                let (Some(&(_, old_def, _)), Some(&(pos, new_def, owner))) = (st.seen.get(old), st.seen.get(new)) else { continue };
                if fused.contains(new) {
                    continue;
                }
                if let (Some(old_def), Some(new_def)) = (db.unit(old_def), db.unit(new_def))
                    && let Some(name) = fusion_off_sound(db, old_def, new_def)
                    && sees(*new, owner)
                {
                    fused.insert(*new);
                    want.push((name, pos, Some(*new)));
                }
            }
            SimEvent::GroundImpact { weapon, at } => {
                if let Some(ground) = db.weapon(*weapon).and_then(|w| w.ground_ordnance.as_ref())
                    && let Some((delay, name)) = db.explosions().explosion(&ground.explosion).and_then(|x| ring_sound(db, x, ground.radius.to_f32()))
                {
                    rings.push((delay, name, *at));
                }
                if let Some(sound) = db.weapon(*weapon).and_then(|w| w.ground_ordnance.as_ref())
                    .and_then(|ground| db.explosions().explosion(&ground.explosion))
                    .and_then(|definition| definition.sound.clone())
                {
                    want.push((sound, *at, None));
                }
            }
            SimEvent::Hit { target, by, weapon, shield, at, .. } => {
                // The impact explosion's sound goes with the explosion: a torpedo's at its hit, by the shields right
                // after it (`HitShields`; Roots: a class whose hit effects see full shields takes the shield one); a
                // drawn beam's when its update builds it (`BeamImpactBuilt`, below).
                let full = st.seen.get(target).and_then(|s| db.unit(s.1)).is_some_and(|d| d.hit_effects_see_full_shields(db.profile()));
                let raised = hit_shields.as_ref().and_then(|h| h.get(msg_id)).unwrap_or(*shield > Fixed::ZERO || full);
                let beam = db.weapon(*weapon).is_some_and(|w| w.kind == sta_content::WeaponKind::Beam);
                let names = &cfg.names;
                let name = if *shield > Fixed::ZERO { &names.shield_hit } else { &names.hull_hit };
                if st.seen.get(target).is_none_or(|s| sees(*target, s.2)) {
                    let gun = db.weapon(*weapon);
                    let cues = match gun {
                        Some(w) => impact_cues(db, w, raised, name),
                        None => vec![(name.as_str(), "unknown weapon")],
                    };
                    debug!("impact source={by:?} unit={:?} target={target:?} shield_damage={} shields_after={raised} weapon={:?} launcher={:?} ordnance={:?} class={:?} hitSound={:?} explosion={:?} cues={:?}",
                        st.seen.get(by).and_then(|s| db.unit(s.1)).map(|u| &u.odf), *shield > Fixed::ZERO,
                        gun.map(|w| &w.odf), gun.and_then(|w| w.raw.class_label()), gun.and_then(|w| w.raw.str("ordName")),
                        gun.map(|w| &w.class), gun.and_then(|w| w.sounds.hit_source.as_ref()),
                        gun.and_then(|w| if beam { w.hull_impact.as_deref() } else { w.impact_explosion(raised) }), cues);
                    want.extend(cues.into_iter().map(|(sound, _)| (sound.to_owned(), *at, None)));
                    if let Some(gun) = db.weapon(*weapon).filter(|_| !beam)
                        && let Some(impact) = gun.impact_explosion(raised)
                        && let Some((delay, ring)) = db.explosions().explosion(impact).and_then(|x| ring_sound(db, x, gun.impact_radius()))
                    {
                        rings.push((delay, ring, *at));
                    }
                }
            }
            SimEvent::Destroyed { id, by, cause } if !matches!(cause, sta_sim::Removal::BlackHole { .. }) => {
                // Destroyed enemies have already left the current visibility list.
                // A hidden removal must never borrow an older sighting (#1791).
                let (pos, def) = if let Some(sample) = deaths.as_ref().and_then(|d| d.0.get(id)) {
                    if !sample.visible && (!reveal || sample.cloaked) { continue; }
                    (sample.pos, sample.def)
                } else {
                    let Some(&(pos, def, owner)) = st.seen.get(id) else { continue };
                    if !sees(*id, owner) { continue; }
                    (pos, def)
                };
                let Some(unit) = db.unit(def) else { continue };
                let blast = crate::render::fx::stock_explosions::self_destruct_radius(db, link.prev(), unit, *id, *by);
                let explosion = db.self_destruct_explosion_of(unit).filter(|_| blast.is_some()).or_else(|| db.explosion_of(unit));
                if let Some((delay, name)) = explosion.and_then(|x| ring_sound(db, x, blast.unwrap_or_else(|| unit.radius.to_f32()))) {
                    rings.push((delay, name, pos));
                }
                let cue = death_sound(db, unit, blast.is_some());
                debug!("destruction id={id:?} unit={} by={by:?} cause={cause:?} self_destruct={} fireball={:?} explSound={cue:?}",
                    unit.odf, blast.is_some(), unit.fx.explosion);
                if let Some(name) = cue {
                    want.push((name, pos, None));
                }
            }
            // #1481: a gate's own sound as it opens or closes, at the gate (Armada I and the Armada II family); none when its
            // definition names none.
            SimEvent::WormholeOpening { gate } | SimEvent::WormholeClosing { gate } => {
                let Some(&(pos, def, owner)) = st.seen.get(gate) else { continue };
                let key = if matches!(ev, SimEvent::WormholeOpening { .. }) { "openSound" } else { "closeSound" };
                let Some(name) = db.unit(def).and_then(|d| d.raw.str(key)).map(str::trim).filter(|n| !n.is_empty()) else { continue };
                let sound = (name.to_owned(), pos, Some(*gate));
                if gate_heard(sees(*gate, owner), Some(dist(&pos)), cfg.max_distance) {
                    want.push(sound);
                } else if starts_unheard(db.profile()) {
                    muted.push(sound);
                }
            }
            SimEvent::Built { .. } if cutscene || db.profile().is_armada2() => {}
            SimEvent::Built { id, .. } => {
                // The built object's own kind decides (never the builder's: a rig builds stations,
                // a yard builds ships); a def that cannot be looked up says nothing.
                let Some(&(pos, def, owner)) = st.seen.get(id) else { continue };
                if me.is_some_and(|p| p != owner) {
                    continue;
                }
                let Some(def) = db.unit(def) else { continue };
                let facility = sta_sim::world::EntityKind::of_def(def) == sta_sim::world::EntityKind::Station;
                let names = &cfg.names;
                want.push((if facility { names.built_facility.clone() } else { names.built_ship.clone() }, pos, None));
            }
            _ => {}
        }
    }
    // The stock warp sounds: the look is the Stock look and the content's profile plays them (`warp_sfx`).
    let play_warp = super::warp_sfx::profile_plays(db.profile()) && crate::render::fx::warp_flash::stock_warp(profile.as_deref(), effects.as_deref());
    want.extend(st.warp.wanted(view, play_warp, &sees).into_iter().map(|(name, at)| (name, at, None)));
    for built in beam_impacts.read() {
        let Some(&(_, _, owner)) = st.seen.get(&built.target) else { continue };
        let at = built.at;
        if !sees(built.target, owner) {
            continue;
        }
        let Some(gun) = db.weapon(built.weapon) else { continue };
        let Some(definition) = gun.hull_impact.as_deref().and_then(|name| db.explosions().explosion(name)) else { continue };
        if let Some(sound) = definition.sound.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            want.push((sound.to_owned(), at, None));
        }
        if let Some((delay, ring)) = ring_sound(db, definition, gun.impact_radius()) {
            rings.push((delay, ring, at));
        }
    }
    for shot in mining.read() {
        let (Some(&(pos, _, owner)), Some(name)) = (st.seen.get(&shot.shooter), db.weapon(shot.weapon).and_then(|w| w.fire_sound.clone())) else { continue };
        if sees(shot.shooter, owner) {
            want.push((name, pos, Some(shot.shooter)));
        }
    }
    let now = time.map_or(0.0, |t| t.elapsed_secs_f64());
    st.rings.extend(rings.into_iter().map(|(delay, name, at)| (now + f64::from(delay), name, at)));
    let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut st.rings).into_iter().partition(|r| r.0 <= now);
    st.rings = waiting;
    want.extend(due.into_iter().map(|(_, name, at)| (name, at, None)));
    if want.is_empty() && muted.is_empty() {
        return;
    }
    // Nearest first: the voice budget goes to what the player is closest to.
    want.sort_by(|a, b| dist(&a.1).total_cmp(&dist(&b.1)));
    let attached = db.profile().is_armada2();
    let source = |id: Option<EntityId>, heard| id.filter(|_| attached).map(|id| crate::sim_link::SoundSource { id, heard });
    for (name, at, id) in muted {
        if st.limiter.admit(now, &name, &cfg) {
            out.write(PlaySound { name, at: Some(at), bus: Bus::Sfx, source: source(id, false) });
        }
    }
    for (name, at, id) in want {
        if dist(&at) > cfg.max_distance || !st.limiter.admit(now, &name, &cfg) {
            continue;
        }
        out.write(PlaySound { name, at: Some(at), bus: Bus::Sfx, source: source(id, true) });
    }
    // The unit table only needs what events can still ask about.
    if st.seen.len() > 4096 {
        st.seen.retain(|id, _| link.curr().unit(*id).is_some());
    }
}

#[cfg(test)]
mod tests {
    use super::super::{AudioPlugin, Call, CallLog, Mixer, NullAudio, Resolver, Sound, SoundResolver};
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use sta_sim::command::LocalRouter;
    use sta_sim::fake::ScriptedSource;
    use std::sync::Arc;
    use std::time::Duration;

    /// Resolves every name to a 1-frame sound named after the request.
    struct Any;
    impl SoundResolver for Any {
        fn resolve(&mut self, name: &str) -> Option<Sound> {
            Some(Sound { name: name.to_owned(), sample_rate: 8000, frames: Arc::from(vec![[0.0, 0.0]]) })
        }
    }

    /// `firing`: a cruiser at the origin shoots a frigate 600 units off (+Z) with a beam
    /// at tick 3 and a torpedo at tick 4; hits at 5 and 6; the frigate dies at 8.
    const FIRING: &str = r#"{
        units: [
          { id: 1, def: "fx_cruiser", owner: 0, hull: 800, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
          { id: 2, def: "fx_frigate", owner: 1, hull: 300, until: 8, rails: [{ at: 0, pos: { x: 0, y: 0, z: 600 } }] },
        ],
        events: [
          { at: 3, event: { Fired: { shooter: 1, weapon: BEAM, hardpoint: 0, target: { Entity: 2 } } } },
          { at: 4, event: { Fired: { shooter: 1, weapon: TORP, hardpoint: 1, target: { Entity: 2 } } } },
          { at: 5, event: { Hit: { target: 2, by: 1, weapon: BEAM, facing: 0, shield: 10, hull: 0, at: { x: 0, y: 0, z: 590 } } } },
          { at: 6, event: { Hit: { target: 2, by: 1, weapon: TORP, facing: 0, shield: 0, hull: 60, at: { x: 0, y: 0, z: 590 } } } },
        ],
    }"#;

    type Played = Vec<(String, Bus, Option<[f32; 3]>)>;

    fn scene(timeline: &str, local: Option<PlayerId>) -> (App, CallLog) {
        scene_in(sta_content::fake::db(), timeline, local)
    }

    fn scene_in(db: sta_content::ContentDb, timeline: &str, local: Option<PlayerId>) -> (App, CallLog) {
        let text = timeline.replace("BEAM", &db.key("fx_beam").unwrap().0.to_string()).replace("TORP", &db.key("fx_torpedo").unwrap().0.to_string());
        let source = ScriptedSource::from_json5(&text, &db).unwrap();
        scene_from(db, source, local)
    }

    fn scene_from(db: sta_content::ContentDb, source: impl sta_sim::WorldSource + 'static, local: Option<PlayerId>) -> (App, CallLog) {
        let (null, log) = NullAudio::new();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .configure_sets(Update, (GameSet::SimLink, GameSet::Audio).chain())
            .insert_non_send(Mixer::new(Box::new(null)))
            .add_plugins((crate::sim_link::SimLinkPlugin, AudioPlugin::default()))
            .insert_resource(Resolver(Box::new(Any)))
            .insert_resource(ContentRes(Arc::new(db)))
            .insert_resource(LocalPlayer(local))
            .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)));
        app.update();
        log.drain();
        (app, log)
    }

    fn run(app: &mut App, log: &CallLog, frames: usize) -> Played {
        let mut all = Vec::new();
        for _ in 0..frames {
            app.update();
            for c in log.drain() {
                match c {
                    Call::Play { name, bus, at } => all.push((name, bus, at)),
                    Call::PlayFrom { name, bus, at, .. } => all.push((name, bus, Some(at))),
                    _ => {}
                }
            }
        }
        all
    }

    /// The opponent leaves the view on tick eight. Its final visible tick
    /// matters even when both ticks fall in a single rendered frame.
    struct FoggedDeath(ScriptedSource, sta_sim::Tick);

    impl sta_sim::WorldSource for FoggedDeath {
        fn step(&mut self, commands: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
            let mut out = self.0.step(commands);
            out.view = self.view();
            out
        }

        fn view(&self) -> Arc<sta_sim::WorldView> {
            let mut view = self.0.view();
            let mut ids = vec![EntityId(1)];
            if view.tick <= self.1 && view.unit(EntityId(2)).is_some() {
                ids.push(EntityId(2));
            }
            Arc::make_mut(&mut view).visibility = vec![(PlayerId(0), ids)];
            view
        }
    }

    #[test]
    fn enemy_explosions_need_sight_at_removal_for_ships_and_stations() {
        for target in ["fx_frigate", "fx_station"] {
            for last_seen in [0, 6, 7] {
                let db = sta_content::fake::db();
                let mut builder = sta_content::ContentDb::builder().features(db.features().clone());
                for w in db.weapons() { builder = builder.weapon(w.clone()); }
                for u in db.units() {
                    let mut u = u.clone();
                    if u.odf == target { u.sounds.explode = Some("blast.wav".into()); }
                    builder = builder.unit(u);
                }
                let db = builder.build().unwrap();
                let text = FIRING.replace("fx_frigate", target).replace("BEAM", "0").replace("TORP", "1");
                let source = FoggedDeath(ScriptedSource::from_json5(&text, &db).unwrap(), last_seen);
                let (mut app, log) = scene_from(db, source, Some(PlayerId(0)));
                app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(200)));
                let blasts: Vec<_> = run(&mut app, &log, 12).into_iter().filter(|p| p.0 == "blast.wav").collect();
                assert_eq!(blasts.len(), usize::from(last_seen == 7), "{target}, last seen {last_seen}");
                if let Some(blast) = blasts.first() {
                    assert_eq!(blast.2, Some([0.0, 0.0, 600.0]));
                }
            }
        }
    }

    #[test]
    fn fleet_promotions_share_one_cue_per_mix_and_leave_the_station_blast_spatial() {
        let timeline = FIRING.replace("fx_frigate", "fx_station");
        let db = sta_content::fake::db();
        let mut b = sta_content::ContentDb::builder().profile(sta_content::Profile::Fo4).features(db.features().clone());
        for weapon in db.weapons() { b = b.weapon(weapon.clone()); }
        for unit in db.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_station" { unit.sounds.explode = Some("station_blast".into()); }
            b = b.unit(unit);
        }
        let (mut app, log) = scene_in(b.build().unwrap(), &timeline, Some(PlayerId(0)));
        for owner in [0, 0, 1] {
            app.world_mut().write_message(SimMsg(SimEvent::RankPromoted { id: EntityId(1), owner: PlayerId(owner) }));
        }
        let played = run(&mut app, &log, 30);
        assert_eq!(played.iter().filter(|(name, _, _)| name == "station_blast").count(), 1, "{played:?}");
        assert!(played.contains(&("station_blast".into(), Bus::Sfx, Some([0.0, 0.0, 600.0]))));
        assert_eq!(played.iter().filter(|(_, bus, pos)| *bus == Bus::Ui && pos.is_none()).count(), 1, "{played:?}");
        app.world_mut().write_message(SimMsg(SimEvent::RankPromoted { id: EntityId(2), owner: PlayerId(1) }));
        assert!(run(&mut app, &log, 2).is_empty());
        app.world_mut().write_message(SimMsg(SimEvent::RankPromoted { id: EntityId(1), owner: PlayerId(0) }));
        assert_eq!(run(&mut app, &log, 2).len(), 1);
    }

    #[test]
    fn scripted_firing_produces_the_expected_log() {
        let (mut app, log) = scene(FIRING, Some(PlayerId(0)));
        let got = run(&mut app, &log, 30);
        let sfx = |n: &str, z: f32| (n.to_owned(), Bus::Sfx, Some([0.0, 0.0, z]));
        assert_eq!(
            got,
            vec![
                sfx("fx_beam_fire", 0.0),
                sfx("fx_torpedo_fire", 0.0),
                sfx("xhit_pulse1.wav", 590.0),
                sfx("xhit_pulse2.wav", 590.0),
                sfx("fx_explode_small", 600.0),
            ]
        );
    }

    /// A mining shot of `weapon` (a fake definition's name) by unit 1 at the unit 2 node.
    fn mining_shot(app: &mut App, weapon: &str) {
        let key = sta_content::fake::db().key(weapon).unwrap();
        app.world_mut().write_message(crate::render::mining::MiningShot { shooter: EntityId(1), weapon: key, node: EntityId(2) });
    }

    const MINER_ONLY: &str = r#"{ units: [{ id: 1, def: "fx_cruiser", owner: 0, hull: 800, rails: [{ at: 0, pos: { x: 5, y: 0, z: 7 } }] }], events: [] }"#;

    #[test]
    fn a_mining_shot_plays_the_weapons_fire_sound_at_the_miner_once() {
        let (mut app, log) = scene(MINER_ONLY, Some(PlayerId(0)));
        mining_shot(&mut app, "fx_beam");
        let got = run(&mut app, &log, 4);
        assert_eq!(got, vec![("fx_beam_fire".to_owned(), Bus::Sfx, Some([5.0, 0.0, 7.0]))]);
        assert!(run(&mut app, &log, 30).is_empty(), "no shot, no sound: nothing keeps playing after the beam ends");
    }

    #[test]
    fn a_mining_weapon_that_names_no_sound_is_silent() {
        let (mut app, log) = scene(MINER_ONLY, Some(PlayerId(0)));
        assert!(sta_content::fake::db().weapon(sta_content::fake::db().key("fx_pd").unwrap()).unwrap().fire_sound.is_none());
        mining_shot(&mut app, "fx_pd");
        assert!(run(&mut app, &log, 4).is_empty());
    }

    #[test]
    fn a_cloak_plays_its_fire_sound_on_engage_and_its_off_sound_when_the_disengage_starts() {
        let fake = sta_content::fake::db();
        let key = fake.key("fx_beam").unwrap().0;
        let mut b = sta_content::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for w in fake.weapons() {
            let mut w = w.clone();
            if w.odf == "fx_beam" {
                w.raw = std::sync::Arc::new(sta_odf::resolve("fx_beam", &mut |_| Some("offSound = \"cloak_off.wav\"\n".to_owned())).unwrap());
            }
            b = b.weapon(w);
        }
        for u in fake.units() {
            b = b.unit(u.clone());
        }
        let tl = format!(
            r#"{{ units: [{{ id: 1, def: "fx_cruiser", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 5, y: 0, z: 7 }} }}] }}],
              events: [
                {{ at: 10, event: {{ CloakStarted: {{ id: 1, on: true, weapon: {key}, ticks: 30 }} }} }},
                {{ at: 40, event: {{ CloakChanged: {{ id: 1, on: true }} }} }},
                {{ at: 70, event: {{ CloakStarted: {{ id: 1, on: false, weapon: {key}, ticks: 30 }} }} }},
              ] }}"#
        );
        let (mut app, log) = scene_in(b.build().unwrap(), &tl, Some(PlayerId(0)));
        let got: Vec<_> = run(&mut app, &log, 400).into_iter().map(|(name, bus, _)| (name, bus)).collect();
        assert_eq!(got, [("fx_beam_fire".to_owned(), Bus::Sfx), ("cloak_off.wav".to_owned(), Bus::Sfx)]);
    }

    /// A fusion plays its fusing weapon's `offSound` once at the fused ship in the Armada II family; Native and
    /// Armada I play nothing, and a replacement by another weapon plays nothing.
    #[test]
    fn a_fusion_plays_the_fusing_weapons_off_sound_once_at_the_fused_ship() {
        let played = |profile: sta_content::Profile, fused: &str| {
            let fake = sta_content::fake::db();
            let mut b = sta_content::ContentDb::builder().profile(profile).features(fake.features().clone());
            for w in fake.weapons() {
                b = b.weapon(w.clone());
            }
            let mut fuse = sta_content::WeaponDef::new("fx_fuse", "fusingweapon", sta_content::WeaponKind::Beam);
            fuse.stock_object = Some(fused.to_owned());
            fuse.sounds.off = Some("fuse_off.wav".to_owned());
            b = b.weapon(fuse);
            for u in fake.units() {
                let mut u = u.clone();
                if u.odf == "fx_cruiser" {
                    u.hardpoints.push(sta_content::def::Hardpoint { weapon: sta_content::def::DefRef::new("fx_fuse"), node: "hp_fuse".into(), arc: None });
                }
                b = b.unit(u);
            }
            let tl = r#"{ units: [
                  { id: 1, def: "fx_cruiser", owner: 0, hull: 800, rails: [{ at: 0, pos: { x: 5, y: 0, z: 7 } }] },
                  { id: 2, def: "fx_cruiser", owner: 0, hull: 800, rails: [{ at: 0, pos: { x: 6, y: 0, z: 7 } }] },
                  { id: 3, def: "fx_frigate", owner: 0, hull: 800, rails: [{ at: 0, pos: { x: 9, y: 0, z: 7 } }] },
                ],
                events: [
                  { at: 10, event: { Replaced: { old: 1, new: 3, select: true } } },
                  { at: 10, event: { Replaced: { old: 2, new: 3, select: false } } },
                ] }"#;
            let (mut app, log) = scene_in(b.build().unwrap(), tl, Some(PlayerId(0)));
            run(&mut app, &log, 400).into_iter().map(|(name, bus, _)| (name, bus)).collect::<Vec<_>>()
        };
        for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
            assert_eq!(played(profile, "fx_frigate"), [("fuse_off.wav".to_owned(), Bus::Sfx)], "{profile:?}");
            assert_eq!(played(profile, "fx_station"), [], "{profile:?}: not this weapon's fused class");
        }
        assert_eq!(played(sta_content::Profile::Native, "fx_frigate"), []);
    }

    fn explosion(name: &str, sound: Option<&str>) -> sta_content::ExplosionDef {
        sta_content::ExplosionDef {
            name: name.into(), class: "fireballexplode".into(), sound: sound.map(str::to_owned), model: None, length: None,
            shockwave: None, shockwave_delay: None, shockwave_minimum: None, rumble: None,
        }
    }

    /// The fake content with the frigate's fireball naming a ring that plays `ring.wav`, made after `delay` seconds
    /// for craft above `minimum`; the frigate's radius is 40.
    fn ringing(delay: f64, minimum: f64, ring_sound: Option<&str>) -> sta_content::ContentDb {
        let fx = Fixed::from_f64;
        let wave = sta_content::ShockwaveDef {
            name: "ring".into(), class: "shockwavexplode".into(), rays: None, color: None, texture: None, radius_factor: None,
            fade_factor: None, rate: None, sound: ring_sound.map(str::to_owned), ..Default::default()
        };
        let mut boom = explosion("boom", Some("fireball.wav"));
        (boom.shockwave, boom.shockwave_delay, boom.shockwave_minimum) = (Some("ring".into()), Some(fx(delay)), Some(fx(minimum)));
        let db = sta_content::fake::db();
        let mut b = sta_content::ContentDb::builder().profile(db.profile()).features(db.features().clone());
        for w in db.weapons() {
            b = b.weapon(w.clone());
        }
        for u in db.units() {
            let mut u = u.clone();
            if u.odf == "fx_frigate" {
                u.fx.explosion = Some("boom".into());
                u.sounds.explode = Some("fireball.wav".into());
                u.radius = Fixed::from_int(40);
            }
            b = b.unit(u);
        }
        b.build().unwrap().with_explosions(sta_content::ExplosionTable::from_parts([boom], [wave], sta_content::ChunkCfg::default()))
    }

    #[test]
    fn a_shockwave_rings_its_explsound_once_after_its_delay_under_any_look() {
        // No render profile resources are present: not the Stock look.
        let (mut app, log) = scene_in(ringing(0.1, 10.0, Some("ring.wav")), FIRING, Some(PlayerId(0)));
        let got: Vec<_> = run(&mut app, &log, 60).into_iter().map(|(name, _, at)| (name, at)).collect();
        let rings: Vec<_> = got.iter().filter(|(n, _)| n == "ring.wav").collect();
        assert_eq!(rings.len(), 1, "once, got {got:?}");
        assert_eq!(rings[0].1, Some([0.0, 0.0, 600.0]), "at the explosion");
        let dies = got.iter().position(|(n, _)| n == "fireball.wav").expect("the fireball sound");
        assert!(got.iter().position(|(n, _)| n == "ring.wav") > Some(dies), "the ring sounds after the delay, behind the death sound");
    }

    /// Under the Fleet Operations hooks a rumble explosion is built on the fireball class and plays its `explSound`
    /// once (read from the hooks, static): the frigate dying with a rumble fireball sounds it exactly once.
    #[test]
    fn a_rumble_explosion_sounds_its_explsound_once_under_the_fleet_operations_hooks() {
        for profile in [sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
            let mut boom = explosion("rumble", Some("rumble.wav"));
            boom.class = "rumbleexplode".into();
            boom.rumble = Some(sta_content::explosion::RumbleDef::default());
            let db = sta_content::fake::db();
            let mut b = sta_content::ContentDb::builder().profile(profile).features(db.features().clone());
            for w in db.weapons() {
                b = b.weapon(w.clone());
            }
            for u in db.units() {
                let mut u = u.clone();
                if u.odf == "fx_frigate" {
                    u.fx.explosion = Some("rumble".into());
                    u.sounds.explode = boom.sound.clone();
                }
                b = b.unit(u);
            }
            let db = b.build().unwrap().with_explosions(sta_content::ExplosionTable::from_parts([boom], [], sta_content::ChunkCfg::default()));
            let (mut app, log) = scene_in(db, FIRING, Some(PlayerId(0)));
            let got = run(&mut app, &log, 60);
            let rumbles: Vec<_> = got.iter().filter(|(n, _, _)| n == "rumble.wav").collect();
            assert_eq!(rumbles.len(), 1, "{profile:?}: {got:?}");
            assert_eq!(rumbles[0].2, Some([0.0, 0.0, 600.0]), "{profile:?}: at the explosion");
        }
    }

    #[test]
    fn a_ring_below_the_minimum_or_without_a_sound_is_silent() {
        for db in [ringing(0.0, 50.0, Some("ring.wav")), ringing(0.0, 10.0, None)] {
            let (mut app, log) = scene_in(db, FIRING, Some(PlayerId(0)));
            let got = run(&mut app, &log, 60);
            assert!(got.iter().all(|(n, _, _)| n != "ring.wav"), "{got:?}");
        }
    }

    #[test]
    fn a_self_destruct_sounds_its_own_explosion_object_and_a_plain_death_the_fireball() {
        let mut ship = sta_content::UnitDef::new("sd_ship", "cruiser");
        ship.sounds.explode = Some("fireball.wav".into());
        ship.stats.self_destruct = Some("selfboom".into());
        let table = |own: Option<&str>| sta_content::ExplosionTable::from_parts([explosion("selfboom", own)], [], sta_content::ChunkCfg::default());
        let db = |own| sta_content::fake::db().with_explosions(table(own));
        assert_eq!(death_sound(&db(Some("self.wav")), &ship, true).as_deref(), Some("self.wav"));
        assert_eq!(death_sound(&db(Some("self.wav")), &ship, false).as_deref(), Some("fireball.wav"), "a plain death is the fireball's");
        assert_eq!(death_sound(&db(None), &ship, true), None, "the self-destruct object names none: silent");
        ship.stats.self_destruct = None;
        assert_eq!(death_sound(&db(None), &ship, true).as_deref(), Some("fireball.wav"), "no selfDestruct object: the fireball's");
    }

    #[test]
    fn far_sounds_are_culled() {
        let (mut app, log) = scene(FIRING, Some(PlayerId(0)));
        app.world_mut().resource_mut::<SfxConfig>().max_distance = 0.5;
        app.world_mut().spawn((Camera3d::default(), GlobalTransform::from(Transform::from_xyz(5000.0, 0.0, 0.0))));
        assert!(run(&mut app, &log, 30).is_empty());
    }

    #[test]
    fn limiter_caps_per_name_and_overall_then_recovers() {
        let cfg = SfxConfig { max_voices: 4, max_per_name: 2, window: 1.0, ..Default::default() };
        let mut l = VoiceLimiter::default();
        assert!(l.admit(0.0, "a", &cfg));
        assert!(l.admit(0.1, "A", &cfg), "names compare without case");
        assert!(!l.admit(0.2, "a", &cfg), "third of one name");
        assert!(l.admit(0.2, "b", &cfg));
        assert!(l.admit(0.2, "c", &cfg));
        assert!(!l.admit(0.3, "d", &cfg), "fifth voice overall");
        assert_eq!(l.active(), 4);
        assert!(l.admit(1.05, "a", &cfg), "the window moved on");
    }

    #[test]
    fn a_barrage_is_thinned_in_the_log() {
        let mut events = String::new();
        for _ in 0..10 {
            events += "{ at: 3, event: { Fired: { shooter: 1, weapon: BEAM, hardpoint: 0, target: { Entity: 2 } } } },";
        }
        let tl = format!(
            "{{ units: [{{ id: 1, def: \"fx_cruiser\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }}], events: [{events}] }}"
        );
        let (mut app, log) = scene(&tl, Some(PlayerId(0)));
        let n = run(&mut app, &log, 16).len();
        assert_eq!(n, SfxConfig::default().max_per_name);
    }

    /// #1552: an Armada I gate, and a Fleet Operations one (Roots) now that those games run the
    /// stock gate cycle, sounds its definition's `openSound` and `closeSound` where it stands, and
    /// nothing for a key it does not have.
    #[test]
    fn a_wormhole_gate_sounds_its_own_open_and_close_sounds() {
        for profile in [sta_content::fake::db().profile(), sta_content::Profile::Fo4] {
            gate_sounds_under(profile);
        }
    }

    fn gate_sounds_under(profile: sta_content::Profile) {
        let tl = r#"{ units: [{ id: 1, def: "fx_station", owner: 0, rails: [{ at: 0, pos: { x: 3, y: 0, z: 4 } }] }],
                      events: [{ at: 2, event: { WormholeOpening: { gate: 1 } } }, { at: 8, event: { WormholeClosing: { gate: 1 } } }] }"#;
        let gate = |keys: &str| {
            let db = sta_content::fake::db();
            let mut b = sta_content::ContentDb::builder().profile(profile).features(db.features().clone());
            for w in db.weapons() {
                b = b.weapon(w.clone());
            }
            for u in db.units() {
                let mut u = u.clone();
                if u.odf == "fx_station" {
                    u.raw = Arc::new(sta_odf::resolve("gate.odf", &mut |_| Some(keys.to_owned())).unwrap());
                }
                b = b.unit(u);
            }
            b.build().unwrap()
        };
        let at = Some([3.0, 0.0, 4.0]);
        let (mut app, log) = scene_in(gate("openSound = \"fx_open\"\ncloseSound = \"fx_close\"\n"), tl, Some(PlayerId(0)));
        assert_eq!(run(&mut app, &log, 30), vec![("fx_open".to_owned(), Bus::Sfx, at), ("fx_close".to_owned(), Bus::Sfx, at)], "{profile:?}");
        let (mut app, log) = scene_in(gate("openSound = \"fx_open\"\n"), tl, Some(PlayerId(0)));
        assert_eq!(run(&mut app, &log, 30), vec![("fx_open".to_owned(), Bus::Sfx, at)], "closing is silent without the key ({profile:?})");
    }

    /// A gate (unit 1, another player's) and a cruiser (unit 2) of ours; the gate is in our visible list only from `from`
    /// up to `until`.
    struct GateInSight(ScriptedSource, std::ops::Range<sta_sim::Tick>);

    impl sta_sim::WorldSource for GateInSight {
        fn step(&mut self, commands: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
            let mut out = self.0.step(commands);
            out.view = self.view();
            out
        }

        fn view(&self) -> Arc<sta_sim::WorldView> {
            let mut view = self.0.view();
            let mut ids = vec![EntityId(2)];
            if self.1.contains(&view.tick) {
                ids.insert(0, EntityId(1));
            }
            Arc::make_mut(&mut view).visibility = vec![(PlayerId(0), ids)];
            view
        }
    }

    /// What the mixer hears of a gate that opens on tick 2, seen on the ticks `seen`: each change of "heard", the start
    /// first.
    fn gate_heard_changes(profile: sta_content::Profile, seen: std::ops::Range<sta_sim::Tick>, eye: Option<Vec3>) -> Vec<bool> {
        let tl = r#"{ units: [{ id: 1, def: "fx_station", owner: 1, rails: [{ at: 0, pos: { x: 3, y: 0, z: 4 } }] },
                              { id: 2, def: "fx_cruiser", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }],
                      events: [{ at: 2, event: { WormholeOpening: { gate: 1 } } }] }"#;
        let mut b = sta_content::ContentDb::builder().profile(profile);
        for u in sta_content::fake::db().units() {
            let mut u = u.clone();
            u.hardpoints.clear();
            if u.odf == "fx_station" {
                u.raw = Arc::new(sta_odf::resolve("gate.odf", &mut |_| Some("openSound = \"fx_open\"\n".to_owned())).unwrap());
            }
            b = b.unit(u);
        }
        let db = b.build().unwrap();
        let source = GateInSight(ScriptedSource::from_json5(tl, &db).unwrap(), seen);
        let (mut app, log) = scene_from(db, source, Some(PlayerId(0)));
        if let Some(eye) = eye {
            app.world_mut().spawn((Camera3d::default(), GlobalTransform::from_translation(eye)));
        }
        let mut heard = Vec::new();
        for _ in 0..60 {
            app.update();
            for c in log.drain() {
                let now = match c {
                    Call::PlayFrom { source: 1, heard, .. } => heard,
                    Call::SetSource { source: 1, motion } => motion.heard,
                    _ => continue,
                };
                if heard.last() != Some(&now) {
                    heard.push(now);
                }
            }
        }
        heard
    }

    #[test]
    fn a_gate_sound_is_cut_when_the_gate_is_lost_from_sight_and_comes_back_with_it() {
        use sta_content::Profile;
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(gate_heard_changes(profile, 0..10, None), [true, false], "{profile:?}: lost from sight");
            assert_eq!(gate_heard_changes(profile, 0..1000, None), [true], "{profile:?}: in sight throughout");
        }
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(gate_heard_changes(profile, 8..1000, None), [false, true], "{profile:?}: it starts muted and plays on");
        }
        assert_eq!(gate_heard_changes(Profile::Sta2Classic, 8..1000, None), [] as [bool; 0], "stock starts none out of sight");
    }

    #[test]
    fn a_gate_sound_needs_the_camera_near_but_not_looking() {
        use sta_content::Profile;
        let far = SfxConfig::default().max_distance + 10.0;
        // A fresh camera looks along -Z; the gate stands behind it, then too far away.
        assert_eq!(gate_heard_changes(Profile::Fo4, 0..1000, Some(Vec3::new(3.0, 0.0, -100.0))), [true]);
        assert_eq!(gate_heard_changes(Profile::Fo4, 0..1000, Some(Vec3::new(3.0, 0.0, -far))), [false]);
        assert!(gate_heard(true, Some(5.0), 5.0) && !gate_heard(true, Some(5.1), 5.0) && !gate_heard(false, Some(1.0), 5.0));
    }

    #[test]
    fn a_shot_s_sound_moves_with_the_shooter_in_the_armada_two_family() {
        let tl = r#"{ units: [{ id: 1, def: "fx_cruiser", owner: 0, hull: 800, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }, { at: 60, pos: { x: 0, y: 0, z: 120 } }] }],
                      events: [{ at: 3, event: { Fired: { shooter: 1, weapon: BEAM, hardpoint: 0, target: "None" } } }] }"#;
        for (profile, follows) in [(sta_content::Profile::Fo4, true), (sta_content::Profile::Sta2Classic, true), (sta_content::Profile::Sta1Classic, false)] {
            let (mut app, log) = scene_in(fake_as(profile, |_| {}), tl, Some(PlayerId(0)));
            let mut places = Vec::new();
            for _ in 0..40 {
                app.update();
                places.extend(log.drain().into_iter().filter_map(|c| match c {
                    Call::SetSource { source: 1, motion } => Some(motion),
                    _ => None,
                }));
            }
            assert_eq!(!places.is_empty(), follows, "{profile:?}");
            if follows {
                let (first, last) = (places[0], places[places.len() - 1]);
                assert!(last.at[2] > first.at[2] + 5.0, "{first:?} {last:?}");
                assert!(last.velocity[2] > 0.0 && last.heard, "{last:?}");
            }
        }
    }

    /// The fake content under `profile`, `tweak` applied to every weapon.
    fn fake_as(profile: sta_content::Profile, tweak: impl Fn(&mut sta_content::WeaponDef)) -> sta_content::ContentDb {
        let db = sta_content::fake::db();
        let mut b = sta_content::ContentDb::builder().profile(profile).features(db.features().clone());
        for w in db.weapons() {
            let mut w = w.clone();
            tweak(&mut w);
            b = b.weapon(w);
        }
        for u in db.units() {
            b = b.unit(u.clone());
        }
        b.build().unwrap()
    }

    /// Optional read-only probe. Supply a mounted mod and a comma-separated list of
    /// launcher stems expected to use their own ordnance cues.
    #[test]
    #[ignore = "requires STA64_IMPACT_ROOT, STA64_IMPACT_MOD and STA64_IMPACT_LAUNCHERS"]
    fn installed_ordnance_cues_decode_from_the_selected_mount() {
        let root = std::path::PathBuf::from(std::env::var_os("STA64_IMPACT_ROOT").unwrap());
        let active = std::env::var("STA64_IMPACT_MOD").unwrap();
        let (vfs, profile) = sta_content::profile::mount_install(&root, Some(&active)).unwrap();
        let index = sta_content::OdfIndex::build(&vfs).0;
        let db = sta_content::ContentDb::load(&vfs, &index).unwrap().0;
        let mut bank = super::super::BankResolver::mount(&root, Some(&active)).unwrap();
        for stem in std::env::var("STA64_IMPACT_LAUNCHERS").unwrap().split(',') {
            let gun = db.weapon(db.key(stem.trim()).expect("launcher key")).expect("weapon");
            for raised in [true, false] {
                let (cue, reason) = impact_cues(&db, gun, raised, "fallback")[0];
                assert_eq!(Some(cue), gun.sounds.hit.as_deref(), "{stem} {reason}");
                let sound = bank.resolve(cue).expect("authored WAV");
                assert!(!sound.frames.is_empty());
                eprintln!("{profile:?} {stem} {:?} shields={raised} {reason} {cue} frames={}", gun.class, sound.frames.len());
            }
        }
    }

    /// The names of `impact_cues`.
    fn cue_names<'a>(db: &'a sta_content::ContentDb, gun: &'a sta_content::WeaponDef, raised: bool) -> Vec<&'a str> {
        impact_cues(db, gun, raised, "default").into_iter().map(|c| c.0).collect()
    }

    #[test]
    fn every_ordnance_class_plays_its_hit_sound_in_the_armada_two_family_and_only_specials_elsewhere() {
        for profile in sta_content::Profile::ALL {
            // Both shots name a hit sound in a class of no special standing; only the torpedo is a special weapon.
            let db = fake_as(profile, |w| {
                w.class.0 = "test_ordnance".into();
                w.sounds.hit = Some(format!(" {}_hit.wav ", w.odf));
                w.base.special = Some(w.odf == "fx_torpedo");
            });
            let (mut app, log) = scene_in(db, FIRING, Some(PlayerId(0)));
            let names: Vec<String> = run(&mut app, &log, 30).into_iter().map(|p| p.0).filter(|n| n.contains("hit")).collect();
            let expected = if profile.is_armada2() { ["fx_beam_hit.wav", "fx_torpedo_hit.wav"] } else { ["xhit_pulse1.wav", "fx_torpedo_hit.wav"] };
            assert_eq!(names, expected, "{profile:?}");
        }
    }

    #[test]
    fn the_hit_sound_and_the_impact_explosion_sound_both_reach_the_mixer() {
        for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
            let db = fake_as(profile, |w| {
                w.class.0 = "test_ordnance".into();
                w.sounds.hit = Some("bolt_hit.wav".into());
                w.hull_impact = Some("burst".into());
                w.shield_impact = None;
            })
            .with_explosions(sta_content::ExplosionTable::from_parts([explosion("burst", Some("burst.wav"))], [], sta_content::ChunkCfg::default()));
            let (mut app, log) = scene_in(db, FIRING, Some(PlayerId(0)));
            let names: Vec<String> = run(&mut app, &log, 30).into_iter().map(|p| p.0).filter(|n| n == "bolt_hit.wav" || n == "burst.wav").collect();
            // The beam on shields: its hit sound only (its hull explosion sounds from the draw, not here); the torpedo
            // on the hull: its hit sound and its explosion's, together.
            assert_eq!(names, ["bolt_hit.wav", "bolt_hit.wav", "burst.wav"], "{profile:?}");
        }
    }

    #[test]
    fn the_two_cues_are_independent_in_the_armada_two_family() {
        let explosions = || sta_content::ExplosionTable::from_parts(
            [explosion("burst", Some("burst.wav")), explosion("quiet", None)], [], sta_content::ChunkCfg::default());
        for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
            let db = fake_as(profile, |_| {}).with_explosions(explosions());
            let mut gun = db.weapon(db.key("fx_torpedo").unwrap()).unwrap().clone();
            gun.class.0 = "test_ordnance".into();
            gun.hull_impact = Some("burst".into());
            gun.shield_impact = None;
            gun.sounds.hit = Some("custom.wav".into());
            assert_eq!(cue_names(&db, &gun, true), ["custom.wav"], "no shield explosion is built ({profile:?})");
            assert_eq!(cue_names(&db, &gun, false), ["custom.wav", "burst.wav"], "{profile:?}");
            gun.shield_impact = Some("missing".into());
            assert_eq!(cue_names(&db, &gun, true), ["custom.wav"], "a shield explosion that does not exist ({profile:?})");
            gun.shield_impact = Some("burst".into());
            assert_eq!(cue_names(&db, &gun, true), ["custom.wav", "burst.wav"], "{profile:?}");
            gun.hull_impact = Some("quiet".into());
            assert_eq!(cue_names(&db, &gun, false), ["custom.wav"], "a silent explosion adds nothing ({profile:?})");
            // Without a hit sound the explosion plays alone; with neither, the hit's fallback.
            gun.hull_impact = Some("burst".into());
            for value in ["", " NULL "] {
                gun.sounds.hit = Some(value.into());
                assert_eq!(cue_names(&db, &gun, false), ["burst.wav"], "{profile:?}");
            }
            gun.shield_impact = None;
            assert_eq!(cue_names(&db, &gun, true), ["default"], "{profile:?}");
            // A beam: its hit sound at its hit (when it ends); its hull explosion sounds from its draw event.
            gun.kind = sta_content::WeaponKind::Beam;
            gun.sounds.hit = Some("custom.wav".into());
            assert_eq!(cue_names(&db, &gun, false), ["custom.wav"], "{profile:?}");
            gun.sounds.hit = None;
            assert!(cue_names(&db, &gun, false).is_empty(), "{profile:?}");
            gun.hull_impact = None;
            assert_eq!(cue_names(&db, &gun, false), ["default"], "{profile:?}");
        }
    }

    #[test]
    fn outside_the_armada_two_family_one_cue_plays_a_specials_hit_sound_first() {
        for profile in [sta_content::Profile::Sta1Classic, sta_content::Profile::Native] {
            let db = fake_as(profile, |_| {}).with_explosions(sta_content::ExplosionTable::from_parts(
                [explosion("burst", Some("burst.wav"))], [], sta_content::ChunkCfg::default()));
            let mut gun = db.weapon(db.key("fx_torpedo").unwrap()).unwrap().clone();
            gun.hull_impact = Some("burst".into());
            gun.shield_impact = None;
            gun.sounds.hit = Some("custom.wav".into());
            gun.a1_special = None;
            gun.a2_special = None;
            gun.base.special = Some(false);
            assert_eq!(cue_names(&db, &gun, false), ["burst.wav"], "{profile:?}");
            assert_eq!(cue_names(&db, &gun, true), ["default"], "{profile:?}");
            gun.base.special = Some(true);
            assert_eq!(cue_names(&db, &gun, false), ["custom.wav"], "{profile:?}");
        }
    }

    #[test]
    fn the_armada_two_family_says_its_build_lines_as_voices_not_here() {
        let tl = r#"{ units: [{ id: 1, def: "fx_yard", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
                              { id: 5, def: "fx_cruiser", owner: 0, rails: [{ at: 2, pos: { x: 0, y: 0, z: 50 } }] }],
                      events: [{ at: 2, event: { Built: { builder: 1, id: 5 } } }] }"#;
        for profile in sta_content::Profile::ALL {
            let (mut app, log) = scene_in(fake_as(profile, |_| {}), tl, Some(PlayerId(0)));
            let positional: Vec<_> = run(&mut app, &log, 16).into_iter().filter(|p| p.1 == Bus::Sfx).map(|p| p.0).collect();
            let expected: &[&str] = if profile.is_armada2() { &[] } else { &["ShipConstructionComplete"] };
            assert_eq!(positional, expected, "{profile:?}");
        }
    }

    #[test]
    fn built_plays_only_for_the_local_player() {
        let tl = r#"{ units: [{ id: 1, def: "fx_yard", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
                              { id: 5, def: "fx_cruiser", owner: 0, rails: [{ at: 2, pos: { x: 0, y: 0, z: 50 } }] }],
                      events: [{ at: 2, event: { Built: { builder: 1, id: 5 } } }] }"#;
        let (mut app, log) = scene(tl, Some(PlayerId(0)));
        let got = run(&mut app, &log, 16);
        assert_eq!(got, vec![("ShipConstructionComplete".to_owned(), Bus::Sfx, Some([0.0, 0.0, 50.0]))]);
        let (mut app, log) = scene(tl, Some(PlayerId(1)));
        assert!(run(&mut app, &log, 16).is_empty());
    }

    /// The fake content with `moving` (a station class) given a top speed and `still` (a craft
    /// class) none: the class decides what was built, not the speed.
    fn swapped_speeds(moving: &str, still: &str) -> sta_content::ContentDb {
        let db = sta_content::fake::db();
        let mut b = sta_content::ContentDb::builder().profile(db.profile()).features(db.features().clone());
        for w in db.weapons() {
            b = b.weapon(w.clone());
        }
        for u in db.units() {
            let mut u = u.clone();
            if u.odf == moving {
                u.movement = sta_content::MoveStats::from_f32(90.0, 0.8, 0.8, 0.8, 0.2);
            } else if u.odf == still {
                u.movement = sta_content::MoveStats::from_f32(0.0, 0.8, 0.8, 0.8, 0.2);
            }
            b = b.unit(u);
        }
        b.build().unwrap()
    }

    fn built_names(tl: &str) -> Vec<String> {
        let (mut app, log) = scene_in(swapped_speeds("fx_station", "fx_cruiser"), tl, Some(PlayerId(0)));
        run(&mut app, &log, 16).into_iter().map(|p| p.0).collect()
    }

    #[test]
    fn a_station_with_a_top_speed_is_announced_as_a_facility() {
        // The builder is a mobile freighter: neither its speed nor its def may decide.
        let tl = r#"{ units: [{ id: 1, def: "fx_miner", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
                              { id: 5, def: "fx_station", owner: 0, rails: [{ at: 2, pos: { x: 0, y: 0, z: 50 } }] }],
                      events: [{ at: 2, event: { Built: { builder: 1, id: 5 } } }] }"#;
        assert_eq!(built_names(tl), vec!["FacilityConstructionComplete".to_owned()]);
    }

    #[test]
    fn an_immobile_craft_built_by_a_yard_is_announced_as_a_ship() {
        let tl = r#"{ units: [{ id: 1, def: "fx_yard", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
                              { id: 5, def: "fx_cruiser", owner: 0, rails: [{ at: 2, pos: { x: 0, y: 0, z: 50 } }] }],
                      events: [{ at: 2, event: { Built: { builder: 1, id: 5 } } }] }"#;
        assert_eq!(built_names(tl), vec!["ShipConstructionComplete".to_owned()]);
    }

    #[test]
    fn construction_complete_is_not_announced_over_a_cutscene_and_not_replayed() {
        let tl = r#"{ units: [{ id: 1, def: "fx_yard", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
                              { id: 5, def: "fx_cruiser", owner: 0, rails: [{ at: 2, pos: { x: 0, y: 0, z: 50 } }] },
                              { id: 6, def: "fx_cruiser", owner: 0, rails: [{ at: 30, pos: { x: 0, y: 0, z: 60 } }] }],
                      events: [{ at: 2, event: { Built: { builder: 1, id: 5 } } },
                               { at: 30, event: { Built: { builder: 1, id: 6 } } },
                               { at: 3, event: { Fired: { shooter: 1, weapon: BEAM, hardpoint: 0, target: { Entity: 5 } } } }] }"#;
        let (mut app, log) = scene(tl, Some(PlayerId(0)));
        app.world_mut().insert_resource(crate::ui::presentation::CineractiveState { on: true, skippable: false });
        let during = run(&mut app, &log, 16);
        assert!(!during.iter().any(|p| p.0.contains("ConstructionComplete")), "advisor speech is dropped: {during:?}");
        assert!(during.iter().any(|p| p.0 == "fx_beam_fire"), "real sound effects play on: {during:?}");
        app.world_mut().resource_mut::<crate::ui::presentation::CineractiveState>().on = false;
        let after = run(&mut app, &log, 500);
        let said: Vec<_> = after.iter().filter(|p| p.0.contains("ConstructionComplete")).collect();
        assert_eq!(said.len(), 1, "only the later one: {after:?}");
        assert_eq!(said[0].2, Some([0.0, 0.0, 60.0]));
    }

    /// A source whose views carry one craft and its warp row from tick `at` on: entering, then at warp, then leaving.
    struct WarpSource {
        tick: sta_sim::Tick,
        def: ContentKey,
    }

    impl WarpSource {
        fn view(&self) -> Arc<sta_sim::WorldView> {
            use sta_sim::view::{WarpPhase, WarpRow};
            let mut unit = sta_sim::world::Entity::new(sta_sim::world::EntityKind::Craft, self.def, PlayerId(0), SimVec3::ZERO, (Fixed::ZERO, Fixed::ONE), sta_content::MoveStats::default()).view();
            unit.id = EntityId(1);
            let phase = match self.tick {
                3..=4 => Some(WarpPhase::Entering),
                5..=7 => Some(WarpPhase::AtWarp),
                8..=9 => Some(WarpPhase::Leaving),
                _ => None,
            };
            let rows = phase.map(|phase| WarpRow { id: EntityId(1), phase, ramp_start: 3, ramp_len: 2, stretch: Fixed::from_int(2) }).into_iter().collect();
            Arc::new(sta_sim::WorldView { tick: self.tick, units: vec![unit], warp_rows: rows, ..Default::default() })
        }
    }

    impl sta_sim::WorldSource for WarpSource {
        fn step(&mut self, _: &[sta_sim::command::Command]) -> sta_sim::view::TickOutput {
            self.tick += 1;
            sta_sim::view::TickOutput { view: self.view(), events: Vec::new() }
        }
        fn view(&self) -> Arc<sta_sim::WorldView> {
            self.view()
        }
    }

    /// The sound requests of a craft's warp, under `look` and the content's `profile`: no audio output, the null mixer.
    fn warp_requests(profile: sta_content::Profile, look: Option<crate::render::profile::RenderProfile>) -> Vec<String> {
        use crate::render::profile::{Effect, ProfileEffects};
        let db = sta_content::ContentDb::builder().profile(profile).unit(sta_content::UnitDef::new("warper", "craft")).build().unwrap();
        let def = db.key("warper").unwrap();
        let (null, log) = NullAudio::new();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .configure_sets(Update, (GameSet::SimLink, GameSet::Audio).chain())
            .insert_non_send(Mixer::new(Box::new(null)))
            .add_plugins((crate::sim_link::SimLinkPlugin, AudioPlugin::default()))
            .insert_resource(Resolver(Box::new(Any)))
            .insert_resource(ContentRes(Arc::new(db)))
            .insert_resource(LocalPlayer(Some(PlayerId(0))))
            .insert_resource(SimLink::new(Box::new(WarpSource { tick: 0, def }), Box::new(LocalRouter::new()), PlayerId(0)));
        let mut effects = ProfileEffects::default();
        effects.register_stock(Effect::Warp);
        app.insert_resource(effects);
        if let Some(look) = look {
            app.insert_resource(look);
        }
        app.update();
        log.drain();
        run(&mut app, &log, 60).into_iter().map(|p| p.0).collect()
    }

    #[test]
    fn the_stock_look_asks_for_the_entry_and_the_exit_sound_once_each_and_other_looks_and_armada_i_none() {
        use crate::render::profile::RenderProfile;
        use super::super::warp_sfx::{STOCK_A2_WARP_ENTRY, STOCK_A2_WARP_EXIT};
        let both = vec![STOCK_A2_WARP_ENTRY.to_owned(), STOCK_A2_WARP_EXIT.to_owned()];
        assert_eq!(warp_requests(sta_content::Profile::Sta2Classic, Some(RenderProfile::Stock)), both);
        // The mod family follows the stock reading (INTERIM, not read for the profile; a later reading changes this on purpose).
        assert_eq!(warp_requests(sta_content::Profile::Fo4, Some(RenderProfile::Stock)), both);
        assert!(warp_requests(sta_content::Profile::Sta1Classic, Some(RenderProfile::Stock)).is_empty(), "Armada I: none");
        assert!(warp_requests(sta_content::Profile::Sta2Classic, Some(RenderProfile::Refit)).is_empty(), "the Remaster look: none");
        assert!(warp_requests(sta_content::Profile::Sta2Classic, None).is_empty(), "no profile resources: none");
    }
}
