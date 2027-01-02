//! The Armada II window's subject choice and framing (#1167): the shot director's rules
//! ([`crate::render::shot_director`]) fed by what happens in the match, in place of the Armada I window's tiers
//! (`action_camera.rs`, unchanged, and used whenever the picture is not Armada II's). Fleet Operations and Roots run the
//! same rules; what differs is in `rules.rs`.
//!
//! Grade: read from the executable, static (see the director's module doc); keys read from data: the class key
//! `hidden` (a class with it is never shown) and `directorRadiusScale` (the framing radius is the unit's bounding
//! radius, its class radius, times it; absent, the scale is one: the original takes the engine's built-in class, which
//! has one). Nothing is measured.
//!
//! - **What qualifies.** Whatever the viewer's team currently sees, whoever owns it (not only the local player's units),
//!   excluding classes with `hidden` (the viewer is the local player, INTERIM: a spectating or allied view is not read).
//!   The camera's place and aim come only from where the viewer saw a unit; a shot's other party out of sight gives
//!   the shot its length, nothing else.
//! - **What makes a shot.** From the sim's events ([`shots`]): a weapon firing, a craft that starts to die, its
//!   explosion, a construction ship that starts, finishes or cancels, a ship finished at a yard, a wormhole that opens or
//!   closes (a craft sent into a closed gate opens it). From the view: a producer's build as it goes on, and ships that
//!   take or leave a dock. Not built: the jumps of a chain pulsar, which no event reports.
//! - **Shots in flight and explosions** are entities the original's camera follows. STA64 has none for them, so ours: a
//!   torpedo's shot is one of its target, and a bullet's looks at the target from the start.
//! - **Not run** while the picture is hidden (the "Cinematic window" setting, #1364) or while the picture is not the
//!   Armada II one: the gates of `action_camera.rs` apply to these systems too.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use sta_content::{ContentDb, ContentKey, UnitDef, WeaponDef};
use sta_sim::combat::dying;
use sta_sim::command::Target;
use sta_sim::event::SimEvent;
use sta_sim::view::UnitFlags;
use sta_sim::world::EntityKind;
use sta_sim::{EntityId, PlayerId, Removal, TICK_HZ, WorldView};

use super::ActionSubject;
use super::rules::shot_director;
use crate::clock::AnimClock;
use crate::render::shot_director::{self as director, Aim, Director, Movement, Ordnance, Shot, ShotKind, Shown, Subject};
use crate::render::units::{SelectRadius, to_bevy};
use crate::shared::local_player::LocalPlayer;
use crate::sim_link::{ContentRes, SimEntities, SimLink, SimMsg};

/// The picture is the Armada II window's: a picture exists and the mounted content runs on Armada II's engine
/// (Armada II, Fleet Operations, Roots). Other content keeps the Armada I window's rules (`action_camera.rs`).
pub fn a2_active(pictures: Query<(), With<super::ActionPicture>>, content: Option<Res<ContentRes>>) -> bool {
    !pictures.is_empty() && content.is_some_and(|c| shot_director(c.0.profile()).is_some())
}

/// Frames a unit stays in the record after it was last seen (for the event that removes it).
const KEEP_FRAMES: u64 = 120;

/// What the director knows of a unit it may show.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    pub def: ContentKey,
    /// Where it was last seen.
    pub pos: Vec3,
    /// Its director radius ([`director_radius`]).
    pub radius: f32,
    /// The bounding radius ([`bounding_radius`]): a weapon-fire shot's flight gap subtracts it.
    pub bounding: f32,
    pub owner: PlayerId,
    pub craft: bool,
    pub station: bool,
    /// It is still in the world, in sight or not.
    pub alive: bool,
    /// The frame it was last in sight.
    pub frame: u64,
}

/// Who holds a station's docks: the transfer berth, the repair berth.
type Docks = [Option<EntityId>; 2];

/// The director, what it may show, the shot shown and the pose it gives.
#[derive(Resource, Default)]
pub struct A2State {
    pub director: Director,
    pub shown: Option<Shown>,
    pub seen: BTreeMap<EntityId, Seen>,
    pub frame: u64,
    pub pose: Option<Transform>,
    /// Per producer with a build in progress: the ticks done and how many shots it has had.
    builds: BTreeMap<EntityId, (u64, u64)>,
    /// The docks taken when last looked at; none before the first look.
    docks: Option<BTreeMap<EntityId, Docks>>,
}

impl A2State {
    /// It is in sight this frame.
    fn sees(&self, id: EntityId) -> bool {
        self.seen.get(&id).is_some_and(|s| s.frame == self.frame)
    }

    /// Add a shot of `entities`, at the middle of those on record (none: no shot).
    fn add(&mut self, now: f32, kind: ShotKind, entities: Vec<EntityId>) {
        let places: Vec<Vec3> = entities.iter().filter_map(|&id| subject_of(&self.seen, id)).map(|s| s.pos).collect();
        if let Some(at) = director::middle(&places) {
            self.add_at(Shot::new(kind, now, entities, at));
        }
    }

    /// Add `shot`; should it start a scene, its first two entities give the line of action.
    fn add_at(&mut self, shot: Shot) {
        let line = match shot.entities.iter().filter_map(|&id| subject_of(&self.seen, id)).map(|s| s.pos).collect::<Vec<_>>()[..] {
            [a, b, ..] => director::line_of_action(a, b),
            _ => None,
        };
        self.director.add(shot, line);
    }
}

/// A unit on record that still lives.
fn subject_of(seen: &BTreeMap<EntityId, Seen>, id: EntityId) -> Option<Subject> {
    seen.get(&id).filter(|s| s.alive).map(|s| Subject { seat: s.owner, pos: s.pos, radius: s.radius })
}

/// The bounding radius of a unit: its class radius (read from the executable, static), or the size it was `drawn` at for
/// a class without one.
fn bounding_radius(def: Option<&UnitDef>, drawn: Option<f32>) -> f32 {
    def.map(|d| d.class_radius().to_f32()).filter(|r| *r > 0.0).or(drawn).unwrap_or(20.0)
}

/// The radius a unit is framed by: `bounding` times the class key `directorRadiusScale`. A craft that turns into its
/// station is framed by `bounding` alone (read from the executable, static).
fn director_radius(def: Option<&UnitDef>, bounding: f32) -> f32 {
    let scale = def.filter(|d| !d.is_evolver()).and_then(|d| d.raw.f32("directorRadiusScale")).filter(|s| s.is_finite() && *s > 0.0);
    bounding * scale.unwrap_or(1.0)
}

/// Record what the viewer's team sees (classes with `hidden` left out), with each unit's director radius.
pub fn track(
    link: Res<SimLink>,
    local: Option<Res<LocalPlayer>>,
    content: Option<Res<ContentRes>>,
    entities: Option<Res<SimEntities>>,
    radii: Query<&SelectRadius>,
    mut state: ResMut<A2State>,
) {
    state.frame += 1;
    let frame = state.frame;
    let player = local.and_then(|l| l.0).unwrap_or(link.player());
    let view = link.curr();
    for u in view.visible_to(player) {
        let def = content.as_ref().and_then(|c| c.0.unit(u.def));
        if def.is_some_and(|d| d.raw.bool("hidden").unwrap_or(false)) {
            continue;
        }
        let drawn = entities.as_ref().and_then(|m| m.0.get(&u.id)).and_then(|e| radii.get(*e).ok()).map(|r| r.0);
        let bounding = bounding_radius(def, drawn);
        let kind = def.map(EntityKind::of_def);
        state.seen.insert(
            u.id,
            Seen {
                def: u.def,
                pos: to_bevy(u.pos.to_f32()),
                radius: director_radius(def, bounding),
                bounding,
                owner: u.owner,
                craft: kind.is_none_or(|k| k == EntityKind::Craft) && !u.flags.contains(UnitFlags::DYING),
                station: kind == Some(EntityKind::Station),
                alive: true,
                frame,
            },
        );
    }
    state.seen.retain(|id, s| {
        s.alive = s.frame == frame || view.unit(*id).is_some();
        frame - s.frame <= KEEP_FRAMES
    });
}

/// The ordnance kind of a weapon's ordnance class: which base class of the engine it derives from (read from the
/// executable and the hooks, static).
fn ordnance_of(class: &str) -> Ordnance {
    match class.to_ascii_lowercase().as_str() {
        "pphaser" | "artillery" | "micro" | "nanitesordnance" | "ionstorm_tp" | "nebulaflux" | "transwarpdrive" | "shieldh" | "rfield" => Ordnance::Bullet,
        "missile" | "photontorpedo" | "polerontorpedo" | "shieldremovingtorpedo" | "unitorpedo" | "plasmacannon" | "chainpulsar" | "colonizerpod"
        | "klingoncommandoteam" | "override" | "myotron" | "manheimeffect" => Ordnance::Missile,
        "phaser" | "beam" | "unibeam" | "utribeam" | "colonybm" | "borgbore" | "psychonicblast" | "remodulation" | "plasmaoverdrive" | "warpcoreoverload"
        | "romulanspy" | "containbreach" | "trans_rift" | "posijammer" | "insanity" | "hologenerator" | "holoemitter" | "psidisrupt" | "cvoyantlink" => {
            Ordnance::Beam
        }
        "beamtoggle" | "tractor_bm" | "holding_bm" | "tech_assim_beam" | "resourceextractionbeam" | "shield_disruptor" | "accelcannon" | "esconverter"
        | "shieldinv" => Ordnance::ToggledBeam,
        sta_content::weapon::MINING_BEAM_CLASS => Ordnance::MiningBeam,
        _ => Ordnance::Other,
    }
}

/// How long a beam of `weapon` lives, seconds: its ordnance's `lifeSpan`, else the time STA64 draws it.
fn beam_life(weapon: &WeaponDef) -> Option<f32> {
    let drawn = (weapon.duration > 0).then(|| weapon.duration as f32 / TICK_HZ as f32);
    weapon.look.life_span.filter(|s| s.is_finite() && *s > 0.0).or(drawn)
}

/// Whether the explosion of a unit of definition `def` starts a shockwave (read from the executable, static): it names
/// one, and the unit's radius is above `shockwaveMinimum`.
fn has_shockwave(db: &ContentDb, def: ContentKey, radius: f32) -> bool {
    let explosion = db.unit(def).and_then(|d| db.explosion_of(d));
    explosion.is_some_and(|x| db.explosions().ring_of(x).is_some() && radius > x.minimum().to_f32())
}

/// Make shots from this frame's events and from what the view says of builds and docks.
pub fn shots(
    mut msgs: MessageReader<SimMsg>,
    clock: Option<Res<AnimClock>>,
    content: Option<Res<ContentRes>>,
    link: Res<SimLink>,
    entities: Option<Res<SimEntities>>,
    radii: Query<&SelectRadius>,
    mut state: ResMut<A2State>,
) {
    let now = clock.as_ref().map_or(0.0, |c| c.now() as f32);
    let state = &mut *state;
    let db = content.as_ref().map(|c| &*c.0);
    let view = link.curr();
    for SimMsg(event) in msgs.read() {
        match event {
            SimEvent::Fired { shooter, weapon, target, .. } => {
                let drawn = |id: EntityId| entities.as_ref().and_then(|m| m.0.get(&id)).and_then(|e| radii.get(*e).ok()).map(|r| r.0);
                fired(state, view, db, &drawn, now, *shooter, db.and_then(|db| db.weapon(*weapon)), *target);
            }
            SimEvent::Dying { id, .. } if state.sees(*id) => {
                let length = view.unit(*id).and_then(|u| Some(dying::phase_length(db?.profile(), u.speed, db?.unit(u.def)?)));
                if let Some(ticks) = length {
                    state.add(now, director::dying_shot(ticks.saturating_sub(dying::DYING_LATE_TICKS) as f32 / TICK_HZ as f32), vec![*id]);
                }
            }
            // Only what goes with an explosion; it was in sight until the frame before.
            SimEvent::Destroyed { id, cause: Removal::Exploded | Removal::Decommissioned | Removal::Detonated { .. }, .. } => {
                if let Some(s) = state.seen.get(id).copied().filter(|s| state.frame - s.frame <= 1) {
                    let kind = director::explosion_shot(db.is_some_and(|db| has_shockwave(db, s.def, s.bounding)));
                    state.add_at(Shot { effect: true, radius: Some(s.bounding), ..Shot::new(kind, now, Vec::new(), s.pos) });
                }
            }
            // A yard's build is told by its progress below.
            SimEvent::BuildStarted { builder, .. } if state.sees(*builder) && state.seen[builder].craft => {
                let site = view.producer(*builder).and_then(|row| row.welding);
                state.add(now, director::CONSTRUCTION_START, [*builder].into_iter().chain(site).collect());
            }
            SimEvent::BuildCancelled { builder, .. } if state.sees(*builder) && state.seen[builder].craft => {
                state.add(now, director::CONSTRUCTION_CANCELLED, vec![*builder]);
            }
            SimEvent::Built { builder, id } if state.sees(*builder) || state.sees(*id) => match (state.seen.get(builder).copied(), state.seen.get(id).copied()) {
                (Some(by), _) if by.craft => state.add(now, director::CONSTRUCTION_FINISH, vec![*builder, *id]),
                (Some(by), Some(new)) if by.station && new.craft => state.add(now, director::SHIP_FINISHED, vec![*id, *builder]),
                _ => {}
            },
            SimEvent::WormholeOpening { gate } if state.sees(*gate) => state.add(now, director::WORMHOLE_OPENS, vec![*gate]),
            SimEvent::WormholeClosing { gate } if state.sees(*gate) => state.add(now, director::WORMHOLE_CLOSES, vec![*gate]),
            _ => {}
        }
    }
    builds_go_on(state, &link, now);
    docks_change(state, view, now);
}

/// The shot of a weapon that fires: when the shooter or the entity it fires at is in the viewer's sight; at a point or at
/// nothing, only when the shooter is. A shooter that is gone or dying makes none.
#[allow(clippy::too_many_arguments)]
fn fired(state: &mut A2State, view: &WorldView, db: Option<&ContentDb>, drawn: &dyn Fn(EntityId) -> Option<f32>, now: f32, shooter: EntityId, weapon: Option<&WeaponDef>, target: Target) {
    let entity = match target {
        Target::Entity(t) => Some(t),
        _ => None,
    };
    let seen = state.sees(shooter) || entity.is_some_and(|t| state.sees(t));
    if !seen || view.unit(shooter).is_none_or(|u| u.flags.contains(UnitFlags::DYING)) {
        return;
    }
    // A unit's place and bounding radius: on record, or else from the view (a shot's other party may be out of sight).
    let info = |id: EntityId| -> Option<(Vec3, f32)> {
        if let Some(s) = state.seen.get(&id) {
            return Some((s.pos, s.bounding));
        }
        let u = view.unit(id)?;
        Some((to_bevy(u.pos.to_f32()), bounding_radius(db.and_then(|db| db.unit(u.def)), drawn(id))))
    };
    let Some((from, own)) = info(shooter) else { return };
    let (aim, gap, point) = match target {
        Target::Entity(t) => (Aim::Entity, info(t).map_or(0.0, |(at, radius)| from.distance(at) - own - radius), None),
        Target::Point(p) => {
            let at = to_bevy(p.to_f32());
            (Aim::Point, from.distance(at), Some(at))
        }
        _ => (Aim::Nothing, 0.0, None),
    };
    let ordnance = weapon.map_or(Ordnance::Other, |w| ordnance_of(&w.class.0));
    let special = weapon.is_some_and(|w| w.base.special == Some(true));
    let kind = director::fire_shot(ordnance, aim, special, gap, weapon.map_or(0.0, |w| w.shot_speed.to_f32()), weapon.and_then(beam_life));
    if let (Some(at), Movement::Fixed) = (point, kind.camera) {
        return state.add_at(Shot::new(kind, now, vec![shooter], at));
    }
    // The original's camera flies with a missile toward its target.
    if let Some(t) = entity.filter(|t| ordnance == Ordnance::Missile && state.sees(*t)) {
        let at = state.seen[&t].pos;
        // The line of action only from where the viewer saw the shooter: its true place would tell where a shot from
        // out of sight came from.
        let line = state.seen.get(&shooter).and_then(|s| director::line_of_action(s.pos, at));
        return state.director.add(Shot { effect: true, ..Shot::new(kind, now, vec![t], at) }, line);
    }
    state.add(now, kind, [shooter].into_iter().chain(entity).collect());
}

/// A producer in sight gives a shot as its build starts and after every [`director::BUILD_STEP_SECS`] of it.
fn builds_go_on(state: &mut A2State, link: &SimLink, now: f32) {
    const STEP: u64 = director::BUILD_STEP_SECS * TICK_HZ as u64;
    let view = link.curr();
    let before = std::mem::take(&mut state.builds);
    for row in &view.producer_rows {
        let Some([done, _]) = row.building else { continue };
        let mut had = match before.get(&row.id) {
            Some(&(last, had)) if last <= done => had,
            Some(_) => 0,
            // Under way when the window first looks: the steps before are past.
            None => done / STEP,
        };
        if done > had * STEP {
            had += 1;
            if state.sees(row.id) {
                let site = row.welding.and_then(|id| view.unit(id)).map(|u| u.pos)
                    .or_else(|| link.production().iter().find(|p| p.builder == row.id).and_then(|p| p.site.as_ref()).map(|s| s.pos));
                let at = site.map_or(state.seen[&row.id].pos, |p| to_bevy(p.to_f32()));
                state.add_at(Shot::new(director::BUILD_GOES_ON, now, [row.id].into_iter().chain(row.welding).collect(), at));
            }
        }
        state.builds.insert(row.id, (done, had));
    }
}

/// A ship that takes or leaves the dock of a station in sight.
fn docks_change(state: &mut A2State, view: &WorldView, now: f32) {
    let taken: BTreeMap<EntityId, Docks> = view.producer_rows.iter().map(|r| (r.id, [r.docked, r.repairing])).filter(|(_, d)| *d != [None, None]).collect();
    let Some(before) = state.docks.replace(taken.clone()) else { return };
    let stations: BTreeSet<EntityId> = before.keys().chain(taken.keys()).copied().collect();
    for station in stations.into_iter().filter(|id| state.sees(*id)).collect::<Vec<_>>() {
        let of = |docks: &BTreeMap<EntityId, Docks>| docks.get(&station).copied().unwrap_or_default();
        let leaves = [director::CARGO_UNDOCKED, director::REPAIR_UNDOCKED];
        for ((was, is), left) in of(&before).into_iter().zip(of(&taken)).zip(leaves).filter(|((was, is), _)| was != is) {
            if let Some(ship) = was {
                state.add(now, left, vec![ship, station]);
            }
            if let Some(ship) = is {
                state.add(now, director::DOCKED, vec![ship, station]);
            }
        }
    }
}

fn splitmix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Choose the shot when the director says it is due, and set the subject and the camera's pose from it.
pub fn choose(clock: Option<Res<AnimClock>>, content: Option<Res<ContentRes>>, mut state: ResMut<A2State>, mut subject: ResMut<ActionSubject>) {
    let Some(rules) = content.and_then(|c| shot_director(c.0.profile())) else { return };
    let now = clock.as_ref().map_or(0.0, |c| c.now() as f32);
    let A2State { director, shown, seen, frame, pose, .. } = &mut *state;
    let who = |id: EntityId| subject_of(seen, id);
    if director.due(now) {
        // A random craft in sight now (a deterministic draw from the clock's seed and tick).
        let craft: Vec<(EntityId, Vec3)> = seen.iter().filter(|(_, s)| s.craft && s.frame == *frame).map(|(id, s)| (*id, s.pos)).collect();
        let fallback = (!craft.is_empty()).then(|| {
            let key = clock.as_ref().map_or(0, |c| c.seed() ^ c.tick());
            craft[(splitmix(key) % craft.len() as u64) as usize]
        });
        *shown = director.choose(now, rules.master_secs, &who, fallback);
    }
    let next = shown.as_ref().and_then(|s| s.shot.entities.iter().copied().find(|&id| who(id).is_some()));
    if subject.0 != next {
        subject.0 = next;
    }
    let Some(shown) = shown else { return };
    let (eye, look) = shown.view(now, &who);
    let next = Transform::from_translation(eye).looking_at(look, Vec3::Y);
    if *pose != Some(next) {
        *pose = Some(next);
    }
}

/// A match ended (its entities are gone): nothing carries into the next one.
pub fn forget(entities: Option<Res<SimEntities>>, mut state: ResMut<A2State>, mut subject: ResMut<ActionSubject>) {
    if entities.is_none_or(|e| e.0.is_empty()) && (state.shown.is_some() || !state.seen.is_empty()) {
        *state = A2State { frame: state.frame, ..A2State::default() };
        subject.0 = None;
    }
}

#[cfg(test)]
#[path = "a2_tests.rs"]
mod tests;
