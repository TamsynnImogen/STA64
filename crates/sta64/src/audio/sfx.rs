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
//!   falling back to shield or hull damage when the hit has no authored cue (Armada I and Native only).
//! - `Destroyed`: the unit's `sounds.explode` (a self-destruct's `selfDestruct` explosion sound instead), at its last
//!   known position, and the `explSound` of the shockwave ring it, a ground impact or an authored impact makes, once
//!   after `shockwaveDelay` (`ring_sound`; under every look).
//! - A craft's warp row turning to entering or leaving: the stock warp sounds (`warp_sfx`).
//! - `Built`, Native only: [`SfxNames::built_ship`] / [`SfxNames::built_facility`] (stock advisor
//!   events) at the new unit, for the local player's own builds only. The original games say their build lines
//!   through `super::voices` (`build_lines`).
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
use crate::shared::local_player::LocalPlayer;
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
    /// Beyond this distance from the listener (map units) a sound is not heard ([`Hearing`]).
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
    /// The sounds that start muted, counted apart: they take no voice from one that is heard (the original's sound
    /// system plays the loudest first, static).
    muted: VoiceLimiter,
    /// Last known position, definition and owner of every unit seen, for events
    /// whose unit is already gone from the view.
    seen: HashMap<EntityId, (SimVec3, ContentKey, PlayerId)>,
    /// The warp phases of the units in view (the stock warp sounds, `warp_sfx`).
    warp: super::warp_sfx::WarpWatch,
    /// Shockwave ring sounds waiting for their `shockwaveDelay`: due time (sim ticks), name, place.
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
            .add_systems(Update, run_sfx.in_set(GameSet::Audio).in_set(crate::app::AudioStep::Play)
                // An event's sound is asked for before the voice that comments on it.
                .before_weak(super::voices::VoiceRun).before(play_sounds));
    }
}

/// Map-space position of the camera (the renderer mirrors Z).
pub(super) fn camera_map_pos(cam: &Query<&GlobalTransform, crate::shared::camera::MainCamera>) -> Option<Vec3> {
    cam.iter().next().map(|t| {
        let p = t.translation();
        Vec3::new(p.x, p.y, -p.z)
    })
}

/// What the local player sees, for who hears a sound: the player's own units, but not one with `clearsFog = 0` that the
/// player does not see (Fleet Operations hooks and executable, static), and those in the player's visible list; with no
/// fog data or no local player, everything.
pub(super) struct Sight {
    visible: Option<HashSet<EntityId>>,
    me: Option<PlayerId>,
    /// Own objects out of the player's sight.
    unseen: HashSet<EntityId>,
}

impl Sight {
    pub(super) fn new(view: &sta_sim::WorldView, content: &sta_content::ContentDb, me: Option<PlayerId>, reveal: bool) -> Self {
        let visible: Option<HashSet<EntityId>> = me.filter(|_| !view.visibility.is_empty()).map(|p| crate::engine::presentation::drawn_units(view, Some(p), reveal).into_iter().map(|u| u.id).collect());
        let unseen = visible.as_ref().map_or_else(HashSet::new, |visible| {
            view.units.iter()
                .filter(|u| Some(u.owner) == me && !visible.contains(&u.id) && content.unit(u.def).is_some_and(|d| !d.clears_fog))
                .map(|u| u.id)
                .collect()
        });
        Sight { visible, me, unseen }
    }

    pub(super) fn sees(&self, id: EntityId, owner: PlayerId) -> bool {
        match (&self.visible, self.me) {
            (Some(v), Some(p)) => v.contains(&id) || owner == p && !self.unseen.contains(&id),
            _ => true,
        }
    }
}

/// Which objects' sounds the local player hears: those of objects in sight, wherever the camera looks, within reach of
/// the listener (sight, camera direction and the silence far away: measured in Roots; the rest of the Armada II family by
/// the same per-frame rule, static).
pub(super) struct Hearing {
    sight: Sight,
    ear: Option<Vec3>,
    reach: f32,
}

impl Hearing {
    /// `eye`: the camera; `max_distance`: `maximumDistance3D`. Fleet Operations 3.x has no silence far away: its sound
    /// system holds the level of the maximum distance beyond it (its documented model, inferred).
    pub(super) fn new(view: &sta_sim::WorldView, content: &sta_content::ContentDb, me: Option<PlayerId>, camera: &super::CameraView, eye: Option<Vec3>, max_distance: f32) -> Self {
        let profile = content.profile();
        Hearing {
            sight: Sight::new(view, content, me, crate::render::units::cinematic_reveal(camera.cine.as_deref())),
            ear: eye.map(|e| Vec3::new(e.x, super::mixer::listener_height(Some(profile), e.y, camera.is_normal()), e.z)),
            reach: if profile == sta_content::Profile::Fo3 { f32::INFINITY } else { max_distance },
        }
    }

    /// The distance from the listener; 0 without a camera.
    pub(super) fn distance(&self, at: &SimVec3) -> f32 {
        self.ear.map_or(0.0, |e| Vec3::from(at.to_f32()).distance(e))
    }

    /// Whether a sound at `at` that carries `range` times as far as `audio.odf` says reaches the listener.
    pub(super) fn in_reach(&self, at: &SimVec3, range: u8) -> bool {
        self.distance(at) <= self.reach * f32::from(range)
    }

    pub(super) fn sees(&self, id: EntityId, owner: PlayerId) -> bool {
        self.sight.sees(id, owner)
    }

    pub(super) fn hears(&self, id: EntityId, owner: PlayerId, at: &SimVec3, range: u8) -> bool {
        self.sees(id, owner) && self.in_reach(at, range)
    }
}

/// Whether an object's sound that is not heard starts and plays on all the same, muted: the Fleet Operations hooks check
/// sight each frame only; stock Armada II starts none then and ends a running one (both read, static). Armada I and
/// Native keep STA64's rule: none starts.
pub(super) fn plays_on_unheard(profile: sta_content::Profile) -> bool {
    profile.has_fo_hook()
}

/// One sound wanted this frame.
struct Want {
    impact: Option<crate::sim_link::ImpactCue>,
    name: String,
    at: SimVec3,
    /// The object it is attached to.
    of: Option<EntityId>,
    /// Whether the player sees that object.
    seen: bool,
    /// How many times `audio.odf`'s distances it carries.
    range: u8,
}

impl Want {
    fn placed(name: String, at: SimVec3) -> Self {
        Want { name, at, of: None, seen: true, impact: None, range: 1 }
    }
}

/// The sound of the shockwave ring `explosion` makes, and the seconds after the explosion it is made: the ring
/// is made once the delay has passed on the game's clock and the craft's radius is above `shockwaveMinimum`, and as an explosion object
/// it plays its own `explSound` then, whatever look draws it (read from the executable, static). INTERIM: the radius
/// is the definition's bounding radius, where the Stock look's ring uses the drawn unit's measured one.
fn ring_sound(db: &sta_content::ContentDb, explosion: &sta_content::ExplosionDef, radius: f32) -> Option<(f32, String)> {
    // An explosion that is a shockwave itself starts no second one: its sound is the explosion's own.
    let wave = db.explosions().ring_of(explosion).filter(|wave| wave.name != explosion.name)?;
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
        w.launcher_in(&["fusingweapon"])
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

/// Why [`impact_cues`] plays an ordnance's own sound, which belongs to the object hit; an explosion's to the explosion.
const ORDNANCE_HIT: &str = "ordnance hitSound";

/// The immediate cues of one hit, each with why it plays (for the debug log); none when a beam's impact explosion
/// will sound from its draw event (`BeamImpactBuilt`) instead.
///
/// Armada II family: the ordnance's `hitSound` plays on every hit, whatever its class, on shields and hull; a beam's
/// lands when the beam ends, which is when its `Hit` comes. A torpedo's impact explosion, when one is built
/// (`explosionHit` on a hull hit, `explosionShieldHit` on a shield hit when it names an existing explosion), plays its
/// own `explSound` as well: two cues, neither standing in for the other (the hit sound measured on stock Armada II and
/// Roots, the explosion's in Roots; FO 3.x and FO4 Evolution: INTERIM, inferred from the same engine and hook, not
/// measured). A drawn beam's
/// hull explosion sounds when its update builds it (`BeamImpactBuilt`).
///
/// Armada I and Native: one cue, a special weapon's `hitSound`, else the impact explosion's `explSound` (not measured).
///
/// A hit with no authored cue is silent in the Armada II family, whose executable and hooks know no general hit sound
/// (read from the executable, static); elsewhere it plays `fallback`.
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
            cues.push((name, ORDNANCE_HIT));
        }
        if beam {
            return cues;
        }
        if let Some(name) = explosion_sound(gun.impact_explosion(raised)) {
            cues.push((name, "impact explSound"));
        }
        return cues;
    }
    if let Some(name) = hit.filter(|_| special_plays_hit_sound(gun)) {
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
    cam: Query<&GlobalTransform, crate::shared::camera::MainCamera>,
    mut msgs: MessageReader<SimMsg>,
    (mut mining, mut beam_impacts, hit_shields, deaths): SfxShotInputs,
    mut st: ResMut<SfxState>,
    camera: super::CameraView,
    script_sounds: Option<Res<crate::ui::presentation::ScriptSounds>>,
    movies: Option<Res<crate::shared::movies::MoviesPlaying>>,
    mut out: MessageWriter<PlaySound>,
    profile: Option<Res<crate::render::profile::RenderProfile>>,
    effects: Option<Res<crate::render::profile::ProfileEffects>>,
) {
    // The advisor lines ("construction complete") are speech: dropped, not replayed, while a
    // cutscene runs, a script's message or music plays or a movie plays. Weapons, hits and
    // explosions are sound effects and play on.
    let reveal = crate::render::units::cinematic_reveal(camera.cine.as_deref());
    let running = camera.cine.as_deref().is_some_and(|c| c.on);
    let cutscene = crate::ui::presentation::event_voices_silenced(running, script_sounds.as_deref(), movies.as_deref());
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
    let hearing = Hearing::new(view, db, me, &camera, camera_map_pos(&cam), cfg.max_distance);
    let sees = |id: EntityId, owner: PlayerId| hearing.sees(id, owner);
    let plays_on = plays_on_unheard(db.profile());
    // A sound of the object `id`, dropped here only where one that is not seen does not start.
    let of = |id: EntityId, owner: PlayerId, name: String, at: SimVec3| {
        let seen = sees(id, owner);
        (seen || plays_on).then(|| Want { of: Some(id), seen, ..Want::placed(name, at) })
    };

    let mut want: Vec<Want> = Vec::new();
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
                out.write(PlaySound { name: "rankup.wav".to_owned(), at: None, bus: Bus::Ui, source: None, impact: None, race: None });
            }
            SimEvent::Fired { shooter, weapon, .. }
            | SimEvent::WeaponFireSound { shooter, weapon }
            | SimEvent::EmptyFireCycle { shooter, weapon } => {
                let (Some(&(pos, _, owner)), Some(name)) = (st.seen.get(shooter), db.weapon(*weapon).and_then(|w| w.fire_sound.clone())) else {
                    continue;
                };
                want.extend(of(*shooter, owner, name, pos));
            }
            // A cloak's `fireSound` as the engage is accepted and its `offSound` as a disengage
            // starts (read from the executable, static), at the craft.
            SimEvent::CloakStarted { id, on, weapon, .. } => {
                let Some(&(pos, _, owner)) = st.seen.get(id) else { continue };
                let name = db.weapon(*weapon).and_then(|w| if *on { w.fire_sound.clone() } else { w.raw.str("offSound").map(str::to_owned) });
                if let Some(name) = name.filter(|n| !n.trim().is_empty()) {
                    want.extend(of(*id, owner, name, pos));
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
                {
                    fused.insert(*new);
                    want.extend(of(*new, owner, name, pos));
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
                    want.push(Want::placed(sound, *at));
                }
            }
            // An explosion ring's hit names no weapon and has no sound of its own; the explosion has.
            SimEvent::Hit { weapon, .. } if *weapon == sta_sim::ContentKey::NONE => {}
            SimEvent::Hit { target, by, weapon, shield, at, .. } => {
                // The impact explosion's sound goes with the explosion: a torpedo's at its hit, by the shields right
                // after it (`HitShields`; Roots: a class whose hit effects see full shields takes the shield one); a
                // drawn beam's when its update builds it (`BeamImpactBuilt`, below).
                let full = st.seen.get(target).and_then(|s| db.unit(s.1)).is_some_and(|d| d.hit_effects_see_full_shields(db.profile()));
                let raised = hit_shields.as_ref().and_then(|h| h.get(msg_id)).unwrap_or(*shield > Fixed::ZERO || full);
                let beam = db.weapon(*weapon).is_some_and(|w| w.kind == sta_content::WeaponKind::Beam);
                let names = &cfg.names;
                let name = if *shield > Fixed::ZERO { &names.shield_hit } else { &names.hull_hit };
                let visible = st.seen.get(target).is_none_or(|s| sees(*target, s.2));
                if visible || plays_on {
                    let gun = db.weapon(*weapon);
                    let cues = match gun {
                        Some(w) => impact_cues(db, w, raised, name),
                        None if !super::rules::general_hit_sound(db.profile()) => Vec::new(),
                        None => vec![(name.as_str(), "unknown weapon")],
                    };
                    debug!("impact source={by:?} unit={:?} target={target:?} shield_damage={} shields_after={raised} weapon={:?} launcher={:?} ordnance={:?} class={:?} hitSound={:?} explosion={:?} cues={:?}",
                        st.seen.get(by).and_then(|s| db.unit(s.1)).map(|u| &u.odf), *shield > Fixed::ZERO,
                        gun.map(|w| &w.odf), gun.and_then(|w| w.raw.class_label()), gun.and_then(|w| w.raw.str("ordName")),
                        gun.map(|w| &w.class), gun.and_then(|w| w.sounds.hit_source.as_ref()),
                        gun.and_then(|w| if beam { w.hull_impact.as_deref() } else { w.impact_explosion(raised) }), cues);
                    // The ordnance's sound moves with the object hit; what the explosion plays stays where that is.
                    // An object this hit destroyed leaves it where it was.
                    let attached = |reason: &str| reason == ORDNANCE_HIT && view.unit(*target).is_some();
                    want.extend(cues.into_iter().filter(|c| visible || attached(c.1)).map(|(sound, reason)| Want {
                        impact: Some(crate::sim_link::ImpactCue {
                            shooter: *by, target: *target, weapon: *weapon,
                            shield_damage: *shield > Fixed::ZERO, reason,
                        }),
                        of: attached(reason).then_some(*target),
                        seen: visible,
                        ..Want::placed(sound.to_owned(), *at)
                    }));
                    if let Some(gun) = db.weapon(*weapon).filter(|_| visible && !beam)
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
                let blast = crate::render::fx::stock_explosions::self_explosion_radius(db, link.prev(), unit, *id, *by, *cause);
                // A mine array's explosion is heard at its target's place.
                let pos = if let sta_sim::Removal::Detonated { at, .. } = cause { *at } else { pos };
                let explosion = db.self_destruct_explosion_of(unit).filter(|_| blast.is_some()).or_else(|| db.explosion_of(unit));
                if let Some((delay, name)) = explosion.and_then(|x| ring_sound(db, x, blast.unwrap_or_else(|| unit.radius.to_f32()))) {
                    rings.push((delay, name, pos));
                }
                let cue = death_sound(db, unit, blast.is_some());
                debug!("destruction id={id:?} unit={} by={by:?} cause={cause:?} self_destruct={} fireball={:?} explSound={cue:?}",
                    unit.odf, blast.is_some(), unit.fx.explosion);
                if let Some(name) = cue {
                    want.push(Want::placed(name, pos));
                }
            }
            // #1481: a gate's own sound as it opens or closes, at the gate (Armada I and the Armada II family); none when its
            // definition names none.
            SimEvent::WormholeOpening { gate } | SimEvent::WormholeClosing { gate } => {
                let Some(&(pos, def, owner)) = st.seen.get(gate) else { continue };
                let key = if matches!(ev, SimEvent::WormholeOpening { .. }) { "openSound" } else { "closeSound" };
                let Some(name) = db.unit(def).and_then(|d| d.raw.str(key)).map(str::trim).filter(|n| !n.is_empty()) else { continue };
                want.extend(of(*gate, owner, name.to_owned(), pos));
            }
            SimEvent::Built { .. } if cutscene || !super::rules::announces_builds_in_place(db.profile()) => {}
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
                want.push(Want::placed(if facility { names.built_facility.clone() } else { names.built_ship.clone() }, pos));
            }
            _ => {}
        }
    }
    // The stock warp sounds: the look is the Stock look and the content's profile plays them (`warp_sfx`).
    let play_warp = super::warp_sfx::profile_plays(db.profile()) && crate::render::fx::warp_flash::stock_warp(profile.as_deref(), effects.as_deref());
    want.extend(st.warp.wanted(view, play_warp).into_iter()
        .filter_map(|w| of(w.craft, w.owner, w.name.to_owned(), w.at))
        .map(|w| Want { range: super::warp_sfx::RANGE, ..w }));
    for built in beam_impacts.read() {
        let Some(&(_, _, owner)) = st.seen.get(&built.target) else { continue };
        let at = built.at;
        if !sees(built.target, owner) {
            continue;
        }
        let Some(gun) = db.weapon(built.weapon) else { continue };
        let Some(definition) = gun.hull_impact.as_deref().and_then(|name| db.explosions().explosion(name)) else { continue };
        if let Some(sound) = definition.sound.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            want.push(Want::placed(sound.to_owned(), at));
        }
        if let Some((delay, ring)) = ring_sound(db, definition, gun.impact_radius()) {
            rings.push((delay, ring, at));
        }
    }
    for shot in mining.read() {
        let (Some(&(pos, _, owner)), Some(name)) = (st.seen.get(&shot.shooter), db.weapon(shot.weapon).and_then(|w| w.fire_sound.clone())) else { continue };
        want.extend(of(shot.shooter, owner, name, pos));
    }
    let now = time.map_or(0.0, |t| t.elapsed_secs_f64());
    // The ring waits with the game: through a pause, and shorter in a faster game.
    let tick = view.tick as f64;
    st.rings.extend(rings.into_iter().map(|(delay, name, at)| (tick + f64::from(delay) * f64::from(sta_core::TICK_HZ), name, at)));
    let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut st.rings).into_iter().partition(|r| r.0 <= tick);
    st.rings = waiting;
    want.extend(due.into_iter().map(|(_, name, at)| Want::placed(name, at)));
    if want.is_empty() {
        return;
    }
    // Nearest first: the voice budget goes to what the player is closest to.
    want.sort_by(|a, b| hearing.distance(&a.at).total_cmp(&hearing.distance(&b.at)));
    let attached = db.profile().is_armada2();
    for w in want {
        let heard = w.seen && hearing.in_reach(&w.at, w.range);
        let of = w.of.filter(|_| attached);
        if !heard && !(plays_on && of.is_some()) {
            continue;
        }
        let voices = if heard { &mut st.limiter } else { &mut st.muted };
        if voices.admit(now, &w.name, &cfg) {
            out.write(PlaySound { name: w.name, at: Some(w.at), bus: Bus::Sfx, source: of.map(|id| crate::sim_link::SoundSource { id, heard, range: w.range }), impact: w.impact, race: None });
        }
    }
    // The unit table only needs what events can still ask about.
    if st.seen.len() > 4096 {
        st.seen.retain(|id, _| link.curr().unit(*id).is_some());
    }
}

#[cfg(test)]
// The ticks an object is seen on are often one range.
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::super::{AudioPlugin, Call, CallLog, Mixer, NullAudio, Resolver, Sound, SoundResolver, Source};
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

    /// An own object with `clearsFog = 0` out of the player's sight is silent; any other own object is heard, listed or not.
    #[test]
    fn an_own_object_the_player_does_not_see_is_silent_only_with_clears_fog_off() {
        for clears in [true, false] {
            let fake = sta_content::fake::db();
            let mut b = sta_content::ContentDb::builder().profile(sta_content::Profile::Fo4);
            for w in fake.weapons() {
                b = b.weapon(w.clone());
            }
            for u in fake.units() {
                let mut u = u.clone();
                u.clears_fog = clears;
                b = b.unit(u);
            }
            let db = b.build().unwrap();
            let text = r#"{ units: [{ id: 1, def: "fx_cruiser", owner: 0, hull: 800, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }] }"#;
            let mut view = (*sta_sim::WorldSource::view(&ScriptedSource::from_json5(text, &db).unwrap())).clone();
            view.visibility = vec![(PlayerId(0), vec![])];
            let sees = |view: &sta_sim::WorldView, id| Sight::new(view, &db, Some(PlayerId(0)), false).sees(EntityId(id), PlayerId(0));
            assert_eq!(sees(&view, 1), clears);
            assert!(sees(&view, 2), "an own object that is gone: its last sound");
            view.visibility = vec![(PlayerId(0), vec![EntityId(1)])];
            assert!(sees(&view, 1), "in sight");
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
        sta_sim::stateless_source!();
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
            let mut fuse = sta_content::WeaponDef::new("fx_fuse", "phaser", sta_content::WeaponKind::Beam);
            fuse.launcher = sta_content::ClassLabel::new("fusingweapon");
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

    #[test]
    fn a_ring_s_sound_waits_through_a_pause() {
        let (mut app, log) = scene_in(ringing(0.5, 10.0, Some("ring.wav")), FIRING, Some(PlayerId(0)));
        app.init_resource::<crate::clock::AnimClock>();
        let ring = |played: Played| played.iter().filter(|p| p.0 == "ring.wav").count();
        // The craft dies in the first half second; its ring is due half a second after that.
        assert_eq!(ring(run(&mut app, &log, 24)), 0);
        app.world_mut().resource_mut::<crate::clock::AnimClock>().set_paused(true);
        assert_eq!(ring(run(&mut app, &log, 120)), 0, "paused");
        app.world_mut().resource_mut::<crate::clock::AnimClock>().set_paused(false);
        assert_eq!(ring(run(&mut app, &log, 120)), 1);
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

    /// A gate (unit 1, another player's) and a cruiser (unit 2) of ours; the gate is in our visible list only on the
    /// given ticks.
    struct GateInSight(ScriptedSource, Vec<std::ops::Range<sta_sim::Tick>>);

    impl sta_sim::WorldSource for GateInSight {
        sta_sim::stateless_source!();
        fn step(&mut self, commands: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
            let mut out = self.0.step(commands);
            out.view = self.view();
            out
        }

        fn view(&self) -> Arc<sta_sim::WorldView> {
            let mut view = self.0.view();
            let mut ids = vec![EntityId(2)];
            if self.1.iter().any(|r| r.contains(&view.tick)) {
                ids.insert(0, EntityId(1));
            }
            Arc::make_mut(&mut view).visibility = vec![(PlayerId(0), ids)];
            view
        }
    }

    /// How the player hears a sound of an object.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Ear {
        Heard,
        Muted,
        Ended,
    }

    /// What the mixer hears of a gate that opens on tick 2, seen on the ticks `seen`: each change, the start first.
    fn gate_heard_changes(profile: sta_content::Profile, seen: &[std::ops::Range<sta_sim::Tick>], eye: Option<Vec3>) -> Vec<Ear> {
        gate_heard_in(profile, seen, eye, false)
    }

    /// [`gate_heard_changes`], in the tactical view when `tactical`.
    fn gate_heard_in(profile: sta_content::Profile, seen: &[std::ops::Range<sta_sim::Tick>], eye: Option<Vec3>, tactical: bool) -> Vec<Ear> {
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
        let source = GateInSight(ScriptedSource::from_json5(tl, &db).unwrap(), seen.to_vec());
        let (mut app, log) = scene_from(db, source, Some(PlayerId(0)));
        if tactical {
            app.insert_resource(crate::shared::camera::TacticalView::active_for_test());
        }
        if let Some(eye) = eye {
            app.world_mut().spawn((Camera3d::default(), GlobalTransform::from_translation(eye)));
        }
        heard_changes(&mut app, &log, 1)
    }

    /// How the sounds of `unit` are heard over the next frames: each change, the start first.
    fn heard_changes(app: &mut App, log: &CallLog, unit: u32) -> Vec<Ear> {
        let ear = |heard| if heard { Ear::Heard } else { Ear::Muted };
        let mut heard = Vec::new();
        for _ in 0..60 {
            app.update();
            for c in log.drain() {
                let now = match c {
                    Call::PlayFrom { source, heard, .. } if source.id == unit => ear(heard),
                    Call::SetSource { source, motion } if source.id == unit => ear(motion.heard),
                    Call::StopSource { source } if source.id == unit => Ear::Ended,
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
        const FAMILY: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
        for profile in FAMILY {
            assert_eq!(gate_heard_changes(profile, &[0..10, 20..1000], None), [Ear::Heard, Ear::Muted, Ear::Heard], "{profile:?}: lost, then seen again");
            assert_eq!(gate_heard_changes(profile, &[8..1000], None), [Ear::Muted, Ear::Heard], "{profile:?}: it starts muted and plays on");
            assert_eq!(gate_heard_changes(profile, &[0..1000], None), [Ear::Heard], "{profile:?}: in sight throughout");
        }
        assert_eq!(gate_heard_changes(Profile::Sta2Classic, &[0..10, 20..1000], None), [Ear::Heard, Ear::Ended], "stock: cut for good");
        assert_eq!(gate_heard_changes(Profile::Sta2Classic, &[8..1000], None), [], "stock starts none out of sight");
        assert_eq!(gate_heard_changes(Profile::Sta2Classic, &[0..1000], None), [Ear::Heard]);
    }

    #[test]
    fn a_gate_sound_needs_the_listener_near_but_the_camera_not_looking() {
        use sta_content::Profile;
        let max = SfxConfig::default().max_distance;
        // A fresh camera looks along -Z; the gate stands behind it, then too far away.
        assert_eq!(gate_heard_changes(Profile::Fo4, &[0..1000], Some(Vec3::new(3.0, 0.0, -100.0))), [Ear::Heard]);
        let far = Some(Vec3::new(3.0, 0.0, -max - 10.0));
        assert_eq!(gate_heard_changes(Profile::Fo3, &[0..1000], far), [Ear::Heard], "3.x holds its level far away");
        assert_eq!(gate_heard_changes(Profile::Fo4, &[0..1000], far), [Ear::Muted]);
        assert_eq!(gate_heard_changes(Profile::Sta2Classic, &[0..1000], far), []);
    }

    #[test]
    fn a_gate_sound_is_heard_from_the_lowered_listener() {
        use sta_content::Profile;
        let max = SfxConfig::default().max_distance;
        // High above the gate the camera is past the maximum distance and the lowered listener is not.
        let above = Some(Vec3::new(3.0, max * 1.5, -4.0));
        assert_eq!(gate_heard_changes(Profile::Fo4, &[0..1000], above), [Ear::Heard]);
        assert_eq!(gate_heard_in(Profile::Fo4, &[0..1000], above, true), [Ear::Muted], "the tactical view does not lower it");
        assert_eq!(gate_heard_changes(Profile::Sta2Classic, &[0..1000], above), []);
    }

    /// A shot of another player's cruiser (unit 1) at tick 3, the shooter seen on the ticks `seen`; `until`: it is gone then.
    fn enemy_shot(profile: sta_content::Profile, seen: &[std::ops::Range<sta_sim::Tick>], until: u32) -> (App, CallLog) {
        let tl = format!(r#"{{ units: [{{ id: 1, def: "fx_cruiser", owner: 1, until: {until}, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}, {{ at: 60, pos: {{ x: 0, y: 0, z: 120 }} }}] }},
                              {{ id: 2, def: "fx_cruiser", owner: 0, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }}],
                      events: [{{ at: 3, event: {{ Fired: {{ shooter: 1, weapon: BEAM, hardpoint: 0, target: "None" }} }} }}] }}"#);
        let db = fake_as(profile, |_| {});
        let tl = tl.replace("BEAM", &db.key("fx_beam").unwrap().0.to_string());
        let source = GateInSight(ScriptedSource::from_json5(&tl, &db).unwrap(), seen.to_vec());
        scene_from(db, source, Some(PlayerId(0)))
    }

    #[test]
    fn a_ship_s_own_sound_is_not_followed_into_the_fog() {
        use sta_content::Profile;
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (mut app, log) = enemy_shot(profile, &[0..10, 20..1000], 1000);
            assert_eq!(heard_changes(&mut app, &log, 1), [Ear::Heard, Ear::Muted, Ear::Heard], "{profile:?}");
        }
        let (mut app, log) = enemy_shot(Profile::Sta2Classic, &[0..10, 20..1000], 1000);
        assert_eq!(heard_changes(&mut app, &log, 1), [Ear::Heard, Ear::Ended], "stock: cut for good");
        // While it is muted nothing says where the ship goes.
        let (mut app, log) = enemy_shot(Profile::Fo4, &[0..10], 1000);
        let mut muted = Vec::new();
        for _ in 0..60 {
            app.update();
            muted.extend(log.drain().into_iter().filter_map(|c| match c {
                Call::SetSource { source: Source { id: 1, .. }, motion } if !motion.heard => Some(motion),
                _ => None,
            }));
        }
        assert_eq!(muted.len(), 1, "{muted:?}");
        assert_eq!(muted[0].velocity, [0.0; 3]);
    }

    /// A hit on another player's moving cruiser (unit 1) at tick 3, seen on the ticks `seen` and gone at `until`: the
    /// ordnance names a hit sound and its explosion a sound of its own.
    fn enemy_hit(profile: sta_content::Profile, seen: &[std::ops::Range<sta_sim::Tick>], until: u32) -> (App, CallLog) {
        let tl = format!(r#"{{ units: [{{ id: 1, def: "fx_cruiser", owner: 1, until: {until}, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}, {{ at: 60, pos: {{ x: 0, y: 0, z: 120 }} }}] }},
                              {{ id: 2, def: "fx_cruiser", owner: 0, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }}],
                      events: [{{ at: 3, event: {{ Hit: {{ target: 1, by: 2, weapon: TORP, facing: 0, shield: 0, hull: 60, at: {{ x: 0, y: 0, z: 5 }} }} }} }}] }}"#);
        let db = fake_as(profile, |w| {
            w.sounds.hit = Some("bolt_hit.wav".into());
            w.hull_impact = Some("burst".into());
        })
        .with_explosions(sta_content::ExplosionTable::from_parts([explosion("burst", Some("burst.wav"))], [], sta_content::ChunkCfg::default()));
        let tl = tl.replace("TORP", &db.key("fx_torpedo").unwrap().0.to_string());
        let source = GateInSight(ScriptedSource::from_json5(&tl, &db).unwrap(), seen.to_vec());
        scene_from(db, source, Some(PlayerId(0)))
    }

    #[test]
    fn a_hit_sound_moves_and_ends_with_the_object_hit_and_the_explosion_s_stays() {
        use sta_content::Profile;
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (mut app, log) = enemy_hit(profile, &[0..1000], 12);
            let (mut followed, mut placed, mut ended) = (Vec::new(), Vec::new(), false);
            for _ in 0..60 {
                app.update();
                for call in log.drain() {
                    match call {
                        Call::PlayFrom { source, name, .. } => followed.push((source.id, name)),
                        Call::Play { name, at: Some(_), .. } => placed.push(name),
                        Call::StopSource { source } => ended |= source.id == 1,
                        _ => {}
                    }
                }
            }
            assert_eq!(followed, [(1, "bolt_hit.wav".to_owned())], "{profile:?}");
            // The second is the cruiser's own, as it goes.
            assert_eq!(placed, ["burst.wav", "fx_explode_large"], "{profile:?}");
            assert!(ended, "{profile:?}");
        }
        // Out of sight the hit sound starts muted under the hooks and not at all in the stock game.
        for (profile, expected) in [(Profile::Fo4, &[Ear::Muted, Ear::Heard][..]), (Profile::Sta2Classic, &[][..])] {
            let (mut app, log) = enemy_hit(profile, &[8..1000], 1000);
            assert_eq!(heard_changes(&mut app, &log, 1), expected, "{profile:?}");
        }
    }

    #[test]
    fn a_sound_ends_with_its_object() {
        for profile in [sta_content::Profile::Fo4, sta_content::Profile::Sta2Classic] {
            let (mut app, log) = enemy_shot(profile, &[0..1000], 12);
            assert_eq!(heard_changes(&mut app, &log, 1), [Ear::Heard, Ear::Ended], "{profile:?}");
        }
    }

    #[test]
    fn an_object_out_of_sight_carries_no_ambient_loop_in_the_armada_two_family() {
        use sta_content::Profile;
        let loops = |profile, seen: &[std::ops::Range<sta_sim::Tick>]| {
            let mut b = sta_content::ContentDb::builder().profile(profile);
            for u in sta_content::fake::db().units() {
                let mut u = u.clone();
                u.hardpoints.clear();
                u.sounds.ambient = (u.odf == "fx_station").then(|| "hum.wav".into());
                b = b.unit(u);
            }
            let db = b.build().unwrap();
            let tl = r#"{ units: [{ id: 1, def: "fx_station", owner: 1, rails: [{ at: 0, pos: { x: 3, y: 0, z: 4 } }] },
                                  { id: 2, def: "fx_cruiser", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }], events: [] }"#;
            let source = GateInSight(ScriptedSource::from_json5(tl, &db).unwrap(), seen.to_vec());
            let (mut app, log) = scene_from(db, source, Some(PlayerId(0)));
            if !app.is_plugin_added::<super::super::ambient::AmbientPlugin>() {
                app.add_plugins(super::super::ambient::AmbientPlugin);
            }
            app.world_mut().spawn((Camera3d::default(), GlobalTransform::from_xyz(0.0, 100.0, 0.0)));
            let mut n = 0;
            for _ in 0..20 {
                app.update();
                n += log.drain().iter().filter(|c| matches!(c, Call::PlayLoop { .. })).count();
            }
            n
        };
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!((loops(profile, &[]), loops(profile, &[0..1000])), (0, 1), "{profile:?}");
        }
        assert_eq!(loops(Profile::Sta1Classic, &[]), 1, "Armada I is not read: unchanged");
    }

    #[test]
    fn sounds_nobody_hears_take_no_voice_from_one_that_is_heard() {
        // Unseen ships close by fire more often than one name may sound; our own, farther off, fires last.
        let shots = SfxConfig::default().max_per_name + 2;
        let unseen: String = (0..shots).map(|i| format!(r#"{{ id: {}, def: "fx_cruiser", owner: 1, rails: [{{ at: 0, pos: {{ x: {i}, y: 0, z: 0 }} }}] }},"#, i + 10)).collect();
        let fired: String = (0..shots).map(|i| format!(r#"{{ at: 3, event: {{ Fired: {{ shooter: {}, weapon: BEAM, hardpoint: 0, target: "None" }} }} }},"#, i + 10)).collect();
        let tl = format!(r#"{{ units: [{unseen} {{ id: 2, def: "fx_cruiser", owner: 0, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 900 }} }}] }}],
            events: [{fired} {{ at: 3, event: {{ Fired: {{ shooter: 2, weapon: BEAM, hardpoint: 0, target: "None" }} }} }}] }}"#);
        let db = fake_as(sta_content::Profile::Fo4, |_| {});
        let tl = tl.replace("BEAM", &db.key("fx_beam").unwrap().0.to_string());
        let source = GateInSight(ScriptedSource::from_json5(&tl, &db).unwrap(), Vec::new());
        let (mut app, log) = scene_from(db, source, Some(PlayerId(0)));
        app.world_mut().spawn((Camera3d::default(), GlobalTransform::default()));
        let mut played = Vec::new();
        for _ in 0..20 {
            app.update();
            played.extend(log.drain().into_iter().filter_map(|c| if let Call::PlayFrom { source, heard, .. } = c { Some((source.id, heard)) } else { None }));
        }
        assert!(played.contains(&(2, true)), "{played:?}");
        assert_eq!(played.iter().filter(|p| !p.1).count(), SfxConfig::default().max_per_name, "{played:?}");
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
                    Call::SetSource { source: Source { id: 1, .. }, motion } => Some(motion),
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
                let Some(&(cue, reason)) = impact_cues(&db, gun, raised, "fallback").first() else { panic!("{stem}: a silent hit") };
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

    /// An explosion ring's hits name no weapon and are silent in every game. Before: each played the plain hit sound.
    #[test]
    fn a_rings_hits_make_no_sound() {
        let ring = FIRING.replace("by: 1, weapon: BEAM", &format!("by: 0, weapon: {}", sta_sim::ContentKey::NONE.0));
        for profile in sta_content::Profile::ALL {
            let count = |timeline: &str| {
                let (mut app, log) = scene_in(fake_as(profile, |_| {}), timeline, Some(PlayerId(0)));
                // Not the voice line that tells the shooter's owner of a hit: a ring has no shooter.
                run(&mut app, &log, 30).into_iter().filter(|p| p.1 == Bus::Sfx).count()
            };
            // The fake weapons name no hit sound: in the Armada II family the beam's hit is silent as well.
            assert_eq!(count(&ring) + usize::from(!profile.is_armada2()), count(FIRING), "{profile:?}: only a beam's hit can sound");
        }
    }

    #[test]
    fn a_missing_impact_carries_the_hit_that_requested_it_to_the_resolver() {
        use std::sync::Mutex;

        struct Missing(Arc<Mutex<Vec<(String, String)>>>);
        impl SoundResolver for Missing {
            fn resolve(&mut self, _: &str) -> Option<Sound> { None }

            fn resolve_with_context(&mut self, name: &str, context: &dyn Fn() -> String) -> Option<Sound> {
                self.0.lock().unwrap().push((name.to_owned(), context()));
                None
            }
        }

        let db = fake_as(sta_content::Profile::Sta1Classic, |gun| {
            gun.sounds.hit = None;
            gun.hull_impact = None;
            gun.shield_impact = None;
        });
        let (mut app, log) = scene_in(db, FIRING, Some(PlayerId(0)));
        let misses = Arc::new(Mutex::new(Vec::new()));
        app.insert_resource(Resolver(Box::new(Missing(Arc::clone(&misses)))));
        run(&mut app, &log, 30);
        let misses = misses.lock().unwrap();
        let defaults = SfxNames::default();
        for (sound, weapon, shield) in [
            (defaults.hull_hit, "fx_torpedo", false),
            (defaults.shield_hit, "fx_beam", true),
        ] {
            let (_, context) = misses.iter().find(|(name, _)| *name == sound).expect("impact requested");
            assert!(context.contains(weapon), "{context}");
            assert!(context.contains(&format!("shield_damage={shield}")), "{context}");
            assert!(context.contains("cue=no authored cue"), "{context}");
            assert!(context.contains("shooter=EntityId(1) target=EntityId(2)"), "{context}");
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
            // Without a hit sound the explosion plays alone; with neither the hit is silent.
            gun.hull_impact = Some("burst".into());
            for value in ["", " NULL "] {
                gun.sounds.hit = Some(value.into());
                assert_eq!(cue_names(&db, &gun, false), ["burst.wav"], "{profile:?}");
            }
            gun.shield_impact = None;
            assert!(cue_names(&db, &gun, true).is_empty(), "{profile:?}");
            // A beam: its hit sound at its hit (when it ends); its hull explosion sounds from its draw event.
            gun.kind = sta_content::WeaponKind::Beam;
            gun.sounds.hit = Some("custom.wav".into());
            assert_eq!(cue_names(&db, &gun, false), ["custom.wav"], "{profile:?}");
            gun.sounds.hit = None;
            assert!(cue_names(&db, &gun, false).is_empty(), "{profile:?}");
            gun.hull_impact = None;
            assert!(cue_names(&db, &gun, false).is_empty(), "{profile:?}");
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
    fn the_originals_say_their_build_lines_as_voices_not_here() {
        let tl = r#"{ units: [{ id: 1, def: "fx_yard", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
                              { id: 5, def: "fx_cruiser", owner: 0, rails: [{ at: 2, pos: { x: 0, y: 0, z: 50 } }] }],
                      events: [{ at: 2, event: { Built: { builder: 1, id: 5 } } }] }"#;
        for profile in sta_content::Profile::ALL {
            let (mut app, log) = scene_in(fake_as(profile, |_| {}), tl, Some(PlayerId(0)));
            let positional: Vec<_> = run(&mut app, &log, 16).into_iter().filter(|p| p.1 == Bus::Sfx).map(|p| p.0).collect();
            let expected: &[&str] = if profile == sta_content::Profile::Native { &["ShipConstructionComplete"] } else { &[] };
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
        app.world_mut().insert_resource(crate::shared::run::CineractiveState { on: true, skippable: false });
        let during = run(&mut app, &log, 16);
        assert!(!during.iter().any(|p| p.0.contains("ConstructionComplete")), "advisor speech is dropped: {during:?}");
        assert!(during.iter().any(|p| p.0 == "fx_beam_fire"), "real sound effects play on: {during:?}");
        app.world_mut().resource_mut::<crate::shared::run::CineractiveState>().on = false;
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
        sta_sim::stateless_source!();
        fn step(&mut self, _: &[sta_sim::command::Command]) -> sta_sim::view::TickOutput {
            self.tick += 1;
            sta_sim::view::TickOutput { view: self.view(), events: Vec::new() }
        }
        fn view(&self) -> Arc<sta_sim::WorldView> {
            self.view()
        }
    }

    /// The sound requests of a craft's warp, under `look` and the content's `profile`.
    fn warp_requests(profile: sta_content::Profile, look: Option<crate::render::profile::RenderProfile>) -> Vec<String> {
        let (mut app, log) = warp_scene(profile, look);
        run(&mut app, &log, 60).into_iter().map(|p| p.0).collect()
    }

    /// A craft that warps, under `look` and the content's `profile`: no audio output, the null mixer.
    fn warp_scene(profile: sta_content::Profile, look: Option<crate::render::profile::RenderProfile>) -> (App, CallLog) {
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
        (app, log)
    }

    /// The craft warps where `audio.odf`'s maximum distance ends well before the listener: twice as far carries.
    #[test]
    fn the_warp_sounds_belong_to_the_craft_and_carry_twice_as_far() {
        let max = SfxConfig::default().max_distance;
        for (distance, expected) in [(max * 1.5, 2), (max * 2.5, 0)] {
            let (mut app, log) = warp_scene(sta_content::Profile::Sta2Classic, Some(crate::render::profile::RenderProfile::Stock));
            app.world_mut().spawn((Camera3d::default(), GlobalTransform::from_xyz(0.0, 0.0, distance)));
            let mut sources = Vec::new();
            for _ in 0..60 {
                app.update();
                sources.extend(log.drain().into_iter().filter_map(|c| if let Call::PlayFrom { source, heard: true, .. } = c { Some(source) } else { None }));
            }
            assert_eq!(sources, vec![Source { id: 1, range: 2 }; expected], "{distance}");
        }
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
