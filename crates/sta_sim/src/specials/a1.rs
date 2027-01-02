//! Armada I's Federation specials. ODF class pairs choose the payload; the same
//! dispatch also covers the stock campaign variants and inherited definitions.

use serde::{Deserialize, Serialize};
use sta_content::{A1SpecialDef, A1SpecialKind as Kind, A2Target, ContentDb, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use super::Specials;
use super::nodes::{Line, Mounted, Start};
use super::ordnance_effects::Shooter;
use super::weapon_rules::MineFlight;
use crate::Sim;
use crate::combat::weapons::facing;
use crate::command::Target;
use crate::event::SimEvent;
use crate::relations::Diplomacy;
use crate::view::{Relation, UnitFlags, WorldView};
use crate::world::{Entities, Entity, EntityKind, Fnv, Table};

mod mines;
pub(crate) use mines::MineMotion;
pub(super) use mines::stock_gravity_mine;

#[derive(Debug, Clone, Default)]
pub(crate) struct State {
    holds: Table<Hold>,
    ready: Vec<(EntityId, u8, Tick)>,
    ordnance: Vec<Flight>,
    mines: std::collections::BTreeMap<u64, MineMotion>,
    fields: Vec<Field>,
    next_effect: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
struct Hold {
    engines: Tick,
    shields: Tick,
    stasis: Tick,
    clone_until: Tick,
    reflector: Option<(u8, ContentKey)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Flight {
    id: u64,
    caster: EntityId,
    owner: PlayerId,
    weapon: ContentKey,
    at: Vec3,
    target: Option<EntityId>,
    until: Tick,
    visited: Vec<EntityId>,
}

/// Persistent render pose of a stasis field or tracked special ordnance.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EffectView {
    pub id: u64,
    pub owner: PlayerId,
    pub weapon: ContentKey,
    pub at: Vec3,
    pub target: Option<EntityId>,
    pub radius: Option<Fixed>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Field {
    effect: EffectView,
    until: Tick,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Record {
    holds: Vec<(EntityId, Hold)>,
    ready: Vec<(EntityId, u8, Tick)>,
    ordnance: Vec<Flight>,
    fields: Vec<Field>,
    next_effect: u64,
}

/// Readiness and persistent effects for UI and rendering.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SpecialView {
    pub active: Vec<(EntityId, u8)>,
    pub cooling: Vec<(EntityId, u8)>,
    /// The tick each cooling Armada II family special is ready again, by unit and slot (the rows of
    /// [`Self::cooling`] with their end; view only, for the Fleet Operations hooks' recharge fill).
    #[serde(default)]
    pub ready_at: Vec<(EntityId, u8, Tick)>,
    pub stasis: Vec<EntityId>,
    pub copies: Vec<EntityId>,
    pub effects: Vec<EffectView>,
    #[serde(default)]
    pub assimilated: Vec<(EntityId, ContentKey)>,
    #[serde(default)]
    pub scrambled: Vec<ScrambleView>,
    #[serde(default)]
    pub romulan_spies: Vec<EntityId>,
    /// Units carrying a line-of-sight effect (a spy, a clairvoyance target or a clairvoyant
    /// link's target), in entity order: the Armada II `IsThereARomulanSpyOnShip` answer.
    #[serde(default)]
    pub line_of_sight: Vec<EntityId>,
    /// Craft whose weapons are held only by their own cloak, in entity order.
    #[serde(default)]
    pub cloak_weapon_holds: Vec<EntityId>,
    /// Craft whose cloak-enhancer timer runs, ascending: allied craft inside a cloak enhancer's
    /// range that are able to cloak, cloaked or not (`Specials::cloak_enhanced`). Their fire
    /// gates are open and the renderer lights them.
    #[serde(default)]
    pub cloak_enhanced: Vec<EntityId>,
    /// Craft whose Fleet Operations cloak leaves the weapons on (`disableWeapons = 0`),
    /// ascending: the hooks' cloak tests treat them as uncloaked.
    #[serde(default)]
    pub cloak_fire_open: Vec<EntityId>,
    /// Active transwarp gate exits, indexed by the station that opened them.
    #[serde(default)]
    pub transwarp_exits: Vec<(EntityId, EntityId)>,
    /// The near end of each active transwarp gate, indexed by the station that opened it: the wormhole a
    /// right-click on a transwarp gate sensor array sends craft into (`context::context_order`).
    #[serde(default)]
    pub transwarp_entries: Vec<(EntityId, EntityId)>,
    /// What the specials hold on each unit, for drawing (view only: derived from the holds and the Armada II family's
    /// effects and channels, not saved or digested), by unit then kind.
    #[serde(default)]
    pub statuses: Vec<StatusView>,
}

/// A nanite hit scrambling a player's HUD: whose, until when, and the weapon whose ordnance says how.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScrambleView {
    pub player: PlayerId,
    pub until: Tick,
    pub weapon: ContentKey,
}

/// What a special holds on a unit, for drawing: the Armada I specials' holds, the Armada II family's shield bubbles
/// and the chants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum StatusKind {
    /// A Shield Disruptor hit: the shields are off.
    ShieldsDisabled,
    /// An Engine Overload or a stasis field: the engines are off.
    EnginesDisabled,
    /// Paused by a stasis field.
    Stasis,
    /// A gemini clone, removed at the end.
    Clone,
    /// The reflector is on, until switched off or out of energy.
    Reflector,
    /// Armada II family: a shield remodulation's timed invulnerability, one row per unit for the oldest running
    /// remodulation on it, until that one ends (the renderer's shield bubble; view only).
    Remodulated,
    /// Armada II family: the target of a running clairvoyant link (the renderer's shield bubble; view only).
    ClairvoyantLink,
    /// A chant on the unit, one row per chant however many overlap (the renderer's glow; view only). `ends` is on the
    /// sim's clock, which stands while a script pauses the match, so it names the chant for as long as it runs.
    Chant { weapon: ContentKey, ends: Tick },
    /// The unit a micro-organism drain or a psionic disruption beam of `weapon`, fired by `source`, works on, while
    /// it does (the renderer's `particleArt` model; view only).
    Held { weapon: ContentKey, source: EntityId },
    /// The drones `source` sent to the unit, one row per firing, the first sent first (the renderer's drones; view
    /// only). `source` may be gone.
    Drones { source: EntityId, weapon: ContentKey },
}

/// One unit's [`StatusKind`] and the tick it ends (`None`: while it is switched on).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusView {
    pub unit: EntityId,
    pub kind: StatusKind,
    pub until: Option<Tick>,
}

impl SpecialView {
    /// End tick of a nanite interface disruption for this player.
    pub fn scrambled_until(&self, owner: PlayerId) -> Option<Tick> {
        self.scramble(owner).map(|s| s.until)
    }

    /// The nanite scramble on this player's HUD that ends last.
    pub fn scramble(&self, owner: PlayerId) -> Option<ScrambleView> {
        self.scrambled.iter().filter(|s| s.player == owner).max_by_key(|s| s.until).copied()
    }

    pub(super) fn assimilated_for(&self, id: EntityId) -> impl Iterator<Item = ContentKey> + '_ {
        self.assimilated.iter().filter_map(move |&(carrier, weapon)| (carrier == id).then_some(weapon))
    }
}

fn special<'a>(
    db: &'a ContentDb,
    def: &'a UnitDef,
    slot: u8,
    extra: impl Iterator<Item = ContentKey>,
) -> Option<(usize, &'a WeaponDef, A1SpecialDef)> {
    let (mount, _, w) = super::with_assimilated(db, def, extra).nth(usize::from(slot))?;
    Some((mount, w, w.a1_special?))
}

/// How far a stasis cast at a point may land from its caster.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    /// Within the weapon's `range` of the caster's centre ([`in_range`]): a player's or a script's
    /// order.
    Range,
    /// Anywhere on the map: an automatic cast of the Armada II family, a
    /// computer's or a human player's ship alike, which fires at its point
    /// with no distance test (read from the executable, static; the same in stock and Roots).
    Any,
}

pub(crate) fn in_range(from: Vec3, to: Vec3, radius: Fixed) -> bool {
    // Widen before squaring. Stock Temporal weapons have a 99,999 unit
    // cast range, and a point received over the wire can be much farther.
    if radius < Fixed::ZERO {
        return false;
    }
    let r = i128::from(radius.to_bits());
    let dx = i128::from(from.x.to_bits()) - i128::from(to.x.to_bits());
    let dz = i128::from(from.z.to_bits()) - i128::from(to.z.to_bits());
    dx.abs() <= r && dz.abs() <= r && dx * dx <= r * r - dz * dz
}

/// Which units an area pick or a seeking special may take, by the caster's
/// relation to each unit's owner.
#[derive(Debug, Clone, Copy)]
enum Pick<'a> {
    Enemy,
    /// Armada I and native mines: every owner except a mutual ally, so neutral owners
    /// and one-sided allies too (read from the executable, static; measured).
    NotConfirmedAlly,
    /// By an area launcher's `hitCondition` ([`crate::combat::hit_condition`]); where it leaves a
    /// target open, neutrals pass too (read from the executable, static).
    Launcher(&'a WeaponDef, u32),
}

/// What an order aims a special of `kind` at; `None` for one that is not aimed.
pub(crate) fn aim(kind: Kind) -> Option<A2Target> {
    match kind {
        Kind::Gemini | Kind::EngineeringTeam => Some(A2Target::Entity),
        Kind::Stasis => Some(A2Target::Point),
        Kind::Mines | Kind::ChainPulsar | Kind::EngineOverload | Kind::Reflector | Kind::DetectCloak
        | Kind::ShieldDisruptor | Kind::PointDefense => None,
    }
}

pub(super) fn target_allowed(w: &WeaponDef, kind: Kind, craft: bool, relation: Relation) -> bool {
    match (kind, relation, craft) {
        (Kind::Gemini, Relation::Ally, true) => w.base.targets.allied_craft.unwrap_or(true),
        (Kind::EngineeringTeam, Relation::Ally, true) => {
            w.base.targets.allied_craft.unwrap_or(true)
        }
        (Kind::EngineeringTeam, Relation::Ally, false) => {
            w.base.targets.allied_buildings.unwrap_or(true)
        }
        _ => false,
    }
}

fn eligible(u: &Entity, db: &ContentDb) -> bool {
    matches!(u.kind, EntityKind::Craft | EntityKind::Station)
        && u.hull[0] > Fixed::ZERO
        && !u.is_unfinished()
        && !db.unit(u.def).is_some_and(|d| d.invalid_as_target)
}

pub(crate) fn pd_enabled(db: &ContentDb, w: &WeaponDef) -> bool {
    let f = db.weapon_features(w);
    w.a1_special.is_some_and(|s| s.kind == Kind::PointDefense)
        || f.pd_energy && f.point_defense_cycles
}

fn active_enough(db: &ContentDb, w: &WeaponDef, data: A1SpecialDef, energy: Fixed) -> bool {
    match data.kind {
        Kind::PointDefense if super::rules::special_gate(db.profile()).point_defence_full_cost => energy >= w.energy_cost,
        Kind::Reflector | Kind::PointDefense => {
            energy >= w.energy_cost / Fixed::from_int(TICK_HZ as i32)
        }
        _ => energy >= w.energy_cost,
    }
}

fn researched(db: &ContentDb, w: &WeaponDef, state: &dyn sta_content::TechState) -> bool {
    // No Specials and Science Ships Only omit unavailable weapons from
    // their trees. Ships can carry the unlisted and listed versions together.
    db.tech_tree().is_none_or(|t| {
        t.availability(&w.odf, state).is_available()
            || w.campaign_transwarp() && t.entry(&w.odf).is_none()
    })
}

pub(crate) fn researched_in_world(
    db: &ContentDb,
    units: &Entities,
    dip: Diplomacy<'_>,
    u: &Entity,
    w: &WeaponDef,
) -> bool {
    let race = db.unit(u.def).map_or("", |d| d.race.as_str());
    researched(
        db,
        w,
        &crate::tech::Owned::with_diplomacy(db, units, dip, u.owner, race),
    )
}

struct ViewTech<'a> {
    db: &'a ContentDb,
    view: &'a WorldView,
    player: PlayerId,
    race: &'a str,
}

impl sta_content::TechState for ViewTech<'_> {
    fn count(&self, odf: &str) -> u32 {
        let Some(key) = self.db.key(odf) else {
            return 0;
        };
        self.view
            .units
            .iter()
            .filter(|u| {
                u.owner == self.player
                    && u.progress.is_none_or(|p| p >= Fixed::ONE)
                    && self.db.research_satisfies(u.def, key)
            })
            .count() as u32
    }

    fn race(&self) -> &str {
        self.race
    }

    fn has_ally(&self, race: &str) -> bool {
        let own = self.view.player(self.player).map(|p| p.team);
        self.view.units.iter().any(|u| {
            u.owner != self.player
                && self
                    .view
                    .player(u.owner)
                    .is_some_and(|p| Some(p.team) == own)
                && u.progress.is_none_or(|p| p >= Fixed::ONE)
                && self
                    .db
                    .unit(u.def)
                    .is_some_and(|d| d.race.eq_ignore_ascii_case(race))
        })
    }

    fn has_other_team(&self, requirement: &sta_content::techtree::TeamRequirement) -> bool {
        crate::tech::other_team_in_view(self.db, self.view, self.player, requirement)
    }
}

pub fn a1_special_researched(view: &WorldView, db: &ContentDb, unit: EntityId, slot: u8) -> bool {
    let Some(u) = view.unit(unit) else {
        return false;
    };
    let Some(def) = db.unit(u.def) else {
        return false;
    };
    let Some((_, w, _)) = special(db, def, slot, view.a1_specials.assimilated_for(unit)) else {
        return false;
    };
    view.a1_specials.assimilated_for(unit).any(|key| key == w.key)
        || researched_in_view(view, db, unit, w)
}

pub fn researched_in_view(view: &WorldView, db: &ContentDb, unit: EntityId, w: &WeaponDef) -> bool {
    let Some(u) = view.unit(unit) else { return false };
    let Some(def) = db.unit(u.def) else { return false };
    researched(db, w, &ViewTech { db, view, player: u.owner, race: &def.race })
}

pub fn a1_special_active(view: &WorldView, unit: EntityId, slot: u8) -> bool {
    view.point_defence_on(unit, slot)
        || view.a1_specials.active.binary_search(&(unit, slot)).is_ok()
}

pub fn a1_special_ready(view: &WorldView, db: &ContentDb, unit: EntityId, slot: u8) -> bool {
    let Some(u) = view.unit(unit) else {
        return false;
    };
    let Some(def) = db.unit(u.def) else {
        return false;
    };
    let Some((_, w, data)) = special(db, def, slot, view.a1_specials.assimilated_for(unit)) else {
        return false;
    };
    a1_special_active(view, unit, slot)
        || data.kind != Kind::DetectCloak
            && u.hull[0] > Fixed::ZERO
            && u.progress.is_none_or(|p| p >= Fixed::ONE)
            && if super::rules::special_gate(db.profile()).one_trigger {
                super::a2::trigger_allows_in_view(view, db, u, w)
            } else {
                !u.flags.contains(UnitFlags::WEAPONS_OFF) || super::weapon_hold::overrides(w)
            }
            && view.a1_specials.stasis.binary_search(&unit).is_err()
            && view.a1_specials.copies.binary_search(&unit).is_err()
            && view
                .a1_specials
                .cooling
                .binary_search(&(unit, slot))
                .is_err()
            && a1_special_researched(view, db, unit, slot)
            && active_enough(db, w, data, u.energy.map_or(def.special_energy_max, |e| e[0]))
}

pub fn a1_special_target_ok(
    view: &WorldView,
    db: &ContentDb,
    unit: EntityId,
    slot: u8,
    target: Target,
) -> bool {
    let Some(u) = view.unit(unit) else {
        return false;
    };
    let Some((mount, w, data)) = db.unit(u.def).and_then(|d| special(db, d, slot, view.a1_specials.assimilated_for(unit))) else {
        return false;
    };
    let reaches = |at, from_centre: &dyn Fn() -> bool| super::nodes::reaches_in_view(db, u, mount, w, at, from_centre);
    match (data.kind, target) {
        (Kind::Stasis, Target::Point(at)) => super::a2::closes_in(db, u, w.range) || reaches(at, &|| in_range(u.pos, at, w.range)),
        (Kind::Gemini | Kind::EngineeringTeam, Target::Entity(id)) => {
            view.unit(id).is_some_and(|t| {
                let relation = if u.owner == t.owner {
                    Relation::Ally
                } else {
                    view.player(u.owner)
                        .and_then(|p| p.relations.iter().find(|r| r.0 == t.owner))
                        .map_or(Relation::Neutral, |r| r.1)
                };
                t.hull[0] > Fixed::ZERO
                    && t.progress.is_none_or(|p| p >= Fixed::ONE)
                    && db.unit(t.def).is_some_and(|d| {
                        let kind = EntityKind::of(&d.class, &d.movement);
                        matches!(kind, EntityKind::Craft | EntityKind::Station)
                            && !d.invalid_as_target
                            && target_allowed(w, data.kind, kind == EntityKind::Craft, relation)
                    })
                    && (super::a2::closes_in(db, u, w.range) || reaches(t.pos, &|| super::a2::view_in_reach(db, u, t, w.range)))
                    && (data.kind != Kind::Gemini
                        || view.a1_specials.copies.binary_search(&id).is_err())
            })
        }
        (
            Kind::Mines
            | Kind::ChainPulsar
            | Kind::EngineOverload
            | Kind::ShieldDisruptor
            | Kind::Reflector
            | Kind::PointDefense,
            Target::None,
        ) => true,
        _ => false,
    }
}

impl State {
    pub(super) fn is_empty(&self) -> bool {
        self.holds.is_empty()
            && self.ready.is_empty()
            && self.ordnance.is_empty()
            && self.fields.is_empty()
            && self.next_effect == 0
    }

    pub(super) fn to_rec(&self) -> Record {
        let State { holds, ready, ordnance, mines: _ /* `mine_rows` */, fields, next_effect } = self;
        Record {
            holds: holds.iter().map(|(id, hold)| (id, *hold)).collect(),
            ready: ready.clone(),
            ordnance: ordnance.clone(),
            fields: fields.clone(),
            next_effect: *next_effect,
        }
    }

    pub(super) fn from_rec(r: Record) -> Option<Self> {
        if r.ready
            .windows(2)
            .any(|p| (p[0].0, p[0].1) >= (p[1].0, p[1].1))
        {
            return None;
        }
        Some(Self {
            holds: Table::from_rows(r.holds)?,
            ready: r.ready,
            ordnance: r.ordnance,
            mines: Default::default(),
            fields: r.fields,
            next_effect: r.next_effect,
        })
    }

    pub(super) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() {
            return;
        }
        h.str("a1-specials-v1");
        let bytes = postcard::to_allocvec(&self.to_rec()).expect("A1 special state serializes");
        h.u64(bytes.len() as u64);
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            h.u64(u64::from_le_bytes(word));
        }
        self.hash_mines(h);
    }

    pub(crate) fn valid(&self, now: Tick, units: &Entities, db: Option<&ContentDb>, specials: &Specials) -> bool {
        let active_weapon = |id, slot| {
            let db = db?;
            let def = db.unit(units.get(id)?.def)?;
            special(db, def, slot, specials.assimilated(id))
        };
        let timer = |until| until == 0 || until >= now;
        let mut ids: Vec<_> = self
            .ordnance
            .iter()
            .map(|f| f.id)
            .chain(self.fields.iter().map(|f| f.effect.id))
            .collect();
        ids.sort_unstable();
        self.next_effect < 1_u64 << 63
            && ids.iter().all(|&id| id != 0 && id <= self.next_effect)
            && ids.windows(2).all(|pair| pair[0] < pair[1])
            && self.holds.iter().all(|(id, h)| {
                units.contains(id)
                    && *h != Hold::default()
                    && timer(h.engines)
                    && timer(h.shields)
                    && timer(h.stasis)
                    && timer(h.clone_until)
                    && h.reflector.is_none_or(|(slot, key)| {
                        active_weapon(id, slot)
                            .is_some_and(|(_, w, d)| w.key == key && d.kind == Kind::Reflector)
                    })
            })
            && self.ready.iter().all(|&(id, slot, until)| {
                timer(until) && until != 0 && active_weapon(id, slot).is_some()
            })
            && self.ordnance.iter().all(|f| {
                timer(f.until)
                    && f.until != 0
                    && db.is_some_and(|db| db.weapon(f.weapon).is_some_and(|w| {
                        mines::stock_mine(db, w) || w.a1_special.is_some_and(|d| matches!(d.kind,
                            Kind::Mines | Kind::ChainPulsar | Kind::ShieldDisruptor | Kind::Gemini))
                    }))
            })
            && self.fields.iter().all(|f| {
                timer(f.until)
                    && f.until != 0
                    && db
                        .and_then(|db| db.weapon(f.effect.weapon))
                        .and_then(|w| w.a1_special)
                        .is_some_and(|d| {
                            d.kind == Kind::Stasis && f.effect.radius == Some(d.radius)
                        })
            })
    }

    fn allocate_effect(&mut self) -> u64 {
        self.next_effect = self.next_effect.saturating_add(1);
        self.next_effect
    }

    fn launch(&mut self, mut flight: Flight) {
        flight.id = self.allocate_effect();
        self.ordnance.push(flight);
    }

    pub(crate) fn remove_entity(&mut self, id: EntityId) {
        self.holds.remove(id);
        self.ready.retain(|r| r.0 != id);
    }

    /// Forgets the wait of `id`'s special in slot `gone` and switches it off; later slots move along.
    pub(super) fn vacate_slot(&mut self, id: EntityId, gone: u8) {
        self.ready.retain_mut(|r| r.0 != id || super::a2::close_gap(&mut r.1, gone));
        if self.reflector_of(id).is_some() {
            self.edit_hold(id, |hold| {
                hold.reflector = hold.reflector.and_then(|(slot, key)| Some((super::a2::slot_without(slot, gone)?, key)));
            });
        }
    }

    pub(crate) fn disabled_units(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.holds.iter().map(|(id, _)| id)
    }

    /// `transferStats`: a stasis hold on `old` holds `new` for the time it has left.
    pub(super) fn copy_stasis(&mut self, old: EntityId, new: EntityId, now: Tick) {
        if let Some(until) = self.holds.get(old).map(|h| h.stasis).filter(|&until| until > now) {
            self.edit_hold(new, |h| h.stasis = h.stasis.max(until));
        }
    }

    /// The engine and shield holds of `old` run on `new`, each for a system in `present` ([`Specials::copy_timed_disables`]).
    pub(super) fn copy_system_holds(&mut self, old: EntityId, new: EntityId, present: u8, now: Tick) {
        use crate::{combat::damage::system, command::Subsystem};
        let Some(&Hold { engines, shields, .. }) = self.holds.get(old) else { return };
        let left = |sub, until: Tick| if until > now && present & (1 << system(sub)) != 0 { until } else { 0 };
        self.edit_hold(new, |h| {
            h.engines = h.engines.max(left(Subsystem::Engines, engines));
            h.shields = h.shields.max(left(Subsystem::Shields, shields));
        });
    }

    /// A stasis hold on `id` until `until` (tests).
    #[cfg(test)]
    pub(super) fn hold_stasis_for_test(&mut self, id: EntityId, until: Tick) {
        self.edit_hold(id, |h| h.stasis = until);
    }

    /// Switch off `id`'s reflect weapon ([`crate::Sim::toggle_off_for_cloak`]).
    pub(super) fn drop_reflector(&mut self, id: EntityId) {
        if self.reflector_of(id).is_some() {
            self.edit_hold(id, |hold| hold.reflector = None);
        }
    }

    /// The weapon of the reflect special `id` has switched on.
    pub(super) fn reflector_of(&self, id: EntityId) -> Option<ContentKey> {
        self.holds.get(id)?.reflector.map(|(_, key)| key)
    }

    /// Switch off `id`'s reflect weapon when it sets `overrideSubSystem` ([`super::weapon_hold`]).
    pub(super) fn drop_override_reflector(&mut self, db: &ContentDb, id: EntityId) {
        let on = self.holds.get(id).and_then(|hold| hold.reflector);
        if on.and_then(|(_, key)| db.weapon(key)).is_some_and(super::weapon_hold::overrides) {
            self.edit_hold(id, |hold| hold.reflector = None);
        }
    }

    #[cfg(test)]
    pub(super) fn hold_shields_for_test(&mut self, id: EntityId, until: Tick) {
        self.edit_hold(id, |h| h.shields = until);
    }

    #[cfg(test)]
    pub(super) fn hold_engines_for_test(&mut self, id: EntityId, until: Tick) {
        self.edit_hold(id, |h| h.engines = until);
    }

    fn edit_hold(&mut self, id: EntityId, edit: impl FnOnce(&mut Hold)) {
        let mut hold = self.holds.get(id).copied().unwrap_or_default();
        edit(&mut hold);
        if hold == Hold::default() {
            self.holds.remove(id);
        } else {
            self.holds.insert(id, hold);
        }
    }

    /// `id` is a clone that goes at tick `until` (tests).
    #[cfg(test)]
    pub(super) fn clone_until_for_test(&mut self, id: EntityId, until: Tick) {
        self.edit_hold(id, |h| h.clone_until = until);
    }

    /// `clearEffects` of a nebula: what holds the engines or the shields of `id`, and its stasis, ends.
    pub(in crate::specials) fn clear_holds(&mut self, id: EntityId) {
        if self.holds.get(id).is_some() {
            self.edit_hold(id, |h| (h.engines, h.shields, h.stasis) = (0, 0, 0));
        }
    }

    /// Hold `id` in stasis until `until`, or longer where it already is.
    pub(super) fn pause(&mut self, id: EntityId, until: Tick) {
        self.edit_hold(id, |h| h.stasis = h.stasis.max(until));
    }

    pub(super) fn cooling(&self, id: EntityId, slot: u8, now: Tick) -> bool {
        self.ready
            .binary_search_by_key(&(id, slot), |r| (r.0, r.1))
            .is_ok_and(|i| self.ready[i].2 > now)
    }

    /// Put the first use of a new special off to `until`; a wait it already has is kept.
    pub(super) fn seed_wait(&mut self, id: EntityId, slot: u8, until: Tick) {
        if let Err(i) = self.ready.binary_search_by_key(&(id, slot), |r| (r.0, r.1)) {
            self.ready.insert(i, (id, slot, until));
        }
    }

    /// `preserveStatus`: the wait of `old`'s special `from` replaces that of `new`'s special `to`.
    pub(super) fn copy_wait(&mut self, old: EntityId, new: EntityId, from: u8, to: u8) {
        let until = self.ready.binary_search_by_key(&(old, from), |r| (r.0, r.1)).ok().map(|i| self.ready[i].2);
        match until {
            Some(until) => self.cooldown(new, to, until),
            None => self.ready.retain(|r| (r.0, r.1) != (new, to)),
        }
    }

    fn cooldown(&mut self, id: EntityId, slot: u8, until: Tick) {
        match self.ready.binary_search_by_key(&(id, slot), |r| (r.0, r.1)) {
            Ok(i) => self.ready[i].2 = until,
            Err(i) => self.ready.insert(i, (id, slot, until)),
        }
    }

    pub(crate) fn view(&self, now: Tick, units: &Entities, db: Option<&ContentDb>) -> SpecialView {
        // A reflector that is only a switch ([`super::weapon_rules::a_zero_reflector_is_a_switch`]) stays in `active`
        // so its button shows the on state, but gets no status and no effect row, which the renderer draws. Else it is
        // drawn as any reflector.
        let switches = db.is_some_and(|db| super::weapon_rules::a_zero_reflector_is_a_switch(db.profile()));
        let draws = |key: ContentKey| !switches || !db.and_then(|db| db.weapon(key)).and_then(|w| w.a1_special).and_then(|s| s.reflect_chance).is_some_and(|(reflect, _)| reflect == Fixed::ZERO);
        SpecialView {
            assimilated: Vec::new(),
            scrambled: Vec::new(),
            romulan_spies: Vec::new(),
            line_of_sight: Vec::new(),
            cloak_weapon_holds: Vec::new(),
            cloak_enhanced: Vec::new(),
            cloak_fire_open: Vec::new(),
            transwarp_exits: Vec::new(),
            transwarp_entries: Vec::new(),
            statuses: self
                .holds
                .iter()
                .flat_map(|(unit, h)| {
                    let timed = |kind, until: Tick| (until > now).then_some(StatusView { unit, kind, until: Some(until) });
                    [
                        timed(StatusKind::ShieldsDisabled, h.shields),
                        timed(StatusKind::EnginesDisabled, h.engines),
                        timed(StatusKind::Stasis, h.stasis),
                        (h.clone_until != 0).then_some(StatusView { unit, kind: StatusKind::Clone, until: Some(h.clone_until) }),
                        h.reflector.filter(|&(_, key)| draws(key)).map(|_| StatusView { unit, kind: StatusKind::Reflector, until: None }),
                    ]
                })
                .flatten()
                .collect(),
            active: self
                .holds
                .iter()
                .filter_map(|(id, h)| h.reflector.map(|(slot, _)| (id, slot)))
                .collect(),
            cooling: self
                .ready
                .iter()
                .filter(|r| r.2 > now)
                .map(|r| (r.0, r.1))
                .collect(),
            ready_at: self.ready.iter().filter(|r| r.2 > now).copied().collect(),
            stasis: self
                .holds
                .iter()
                .filter(|(_, h)| h.stasis > now)
                .map(|(id, _)| id)
                .collect(),
            copies: self
                .holds
                .iter()
                .filter(|(_, h)| h.clone_until != 0)
                .map(|(id, _)| id)
                .collect(),
            effects: self
                .fields
                .iter()
                .filter(|f| f.until > now)
                .map(|f| f.effect)
                .chain(
                    self.ordnance
                        .iter()
                        .filter(|f| f.until > now)
                        .map(|f| EffectView {
                            id: f.id,
                            owner: f.owner,
                            weapon: f.weapon,
                            at: f.at,
                            target: f.target,
                            radius: None,
                        }),
                )
                .chain(self.holds.iter().filter_map(|(id, hold)| {
                    let (_, weapon) = hold.reflector.filter(|&(_, key)| draws(key))?;
                    let u = units.get(id)?;
                    let radius = db?.unit(u.def)?.radius;
                    Some(EffectView {
                        id: (1_u64 << 63) | u64::from(id.0),
                        owner: u.owner,
                        weapon,
                        at: u.pos,
                        target: Some(id),
                        radius: Some(radius),
                    })
                }))
                .collect(),
        }
    }
}

impl Specials {
    /// A live missile reflector on the yard `id` that is only a switch repeats its build
    /// ([`super::weapon_rules::a_zero_reflector_is_a_switch`]).
    pub(crate) fn repeat_build_active(&self, db: &ContentDb, id: EntityId) -> bool {
        super::weapon_rules::a_zero_reflector_is_a_switch(db.profile())
            && self.a1.holds.get(id).and_then(|held| held.reflector)
                .and_then(|(_, weapon)| db.weapon(weapon)?.a1_special)
                .is_some_and(|rule| rule.reflect_missile && rule.reflect_chance.is_some_and(|(ratio, _)| ratio == Fixed::ZERO))
    }

    pub(crate) fn stasis(&self, id: EntityId, now: Tick) -> bool {
        self.a1.holds.get(id).is_some_and(|h| h.stasis > now)
    }

    /// Whether the update of `id` is skipped this tick ([`rules::pause_skips_update`]). Every step that is part of a
    /// craft's own update asks this. Orders and their waits, script timers, the objects around it and shots in flight
    /// are not part of it and run on.
    ///
    /// [`rules::pause_skips_update`]: super::rules::pause_skips_update
    pub(crate) fn update_skipped(&self, profile: Profile, id: EntityId, now: Tick) -> bool {
        super::rules::pause_skips_update(profile) && self.stasis(id, now)
    }

    /// Every craft whose update is skipped this tick, ascending.
    pub(crate) fn skipped_updates(&self, profile: Profile, now: Tick) -> Vec<EntityId> {
        self.a1.holds.iter().map(|(id, _)| id).filter(|&id| self.update_skipped(profile, id, now)).collect()
    }

    /// Every wait of a special weapon or a granted one, by its owner: the tick it ends.
    pub(super) fn weapon_waits(&mut self) -> impl Iterator<Item = (EntityId, &mut Tick)> {
        self.a1.ready.iter_mut().map(|r| (r.0, &mut r.2)).chain(self.a2.weapon_waits())
    }

    pub(crate) fn engines_held(&self, id: EntityId, now: Tick) -> bool {
        self.a1
            .holds
            .get(id)
            .is_some_and(|h| h.engines > now || h.stasis > now)
            || self.a2_held(id, crate::command::Subsystem::Engines, now)
    }

    /// Whether a timed effect has the shield generator disabled.
    pub(crate) fn shields_held(&self, id: EntityId, now: Tick) -> bool {
        self.a1.holds.get(id).is_some_and(|h| h.shields > now)
            || self.a2_held(id, crate::command::Subsystem::Shields, now)
    }

    pub(crate) fn is_gemini(&self, id: EntityId) -> bool {
        self.a1.holds.get(id).is_some_and(|h| h.clone_until != 0)
    }

    pub(crate) fn a1_detector(
        db: &ContentDb,
        units: &Entities,
        dip: Diplomacy<'_>,
        u: &Entity,
    ) -> bool {
        u.hull[0] > Fixed::ZERO
            && !u.is_unfinished()
            && db.unit(u.def).is_some_and(|def| {
                def.hardpoints.iter().any(|hp| {
                    db.weapon(hp.weapon.key).is_some_and(|w| {
                        w.a1_special
                            .is_some_and(|s| s.kind == Kind::DetectCloak && s.detect_class == 3)
                            && researched_in_world(db, units, dip, u, w)
                    })
                })
            })
    }
}

impl Sim {
    /// Whether `weapon` may be used now: researched, and ready ([`Sim::a1_weapon_ready`]).
    fn ready_a1_cast(&self, db: &ContentDb, caster: &Entity, def: &UnitDef, weapon: &WeaponDef, data: A1SpecialDef, slot: u8) -> bool {
        self.a1_kind_researched(db, caster, weapon) && self.a1_weapon_ready(db, caster, def, weapon, data, slot)
    }

    fn a1_kind_researched(&self, db: &ContentDb, caster: &Entity, weapon: &WeaponDef) -> bool {
        self.specials.assimilated(caster.id).any(|key| key == weapon.key)
            || researched_in_world(db, &self.units, self.diplomacy(), caster, weapon)
    }

    /// Whether `weapon` may fire now, its research aside.
    pub(super) fn a1_weapon_ready(&self, db: &ContentDb, caster: &Entity, def: &UnitDef, weapon: &WeaponDef, data: A1SpecialDef, slot: u8) -> bool {
        let id = caster.id;
        let dip = self.diplomacy();
        let trigger = if super::rules::special_gate(db.profile()).one_trigger {
            self.trigger_allows(db, caster, def, weapon, dip)
        } else {
            super::weapon_hold::overrides(weapon)
                || !caster.flags.contains(UnitFlags::WEAPONS_OFF)
                    && !self.specials.a2_held(id, crate::command::Subsystem::Weapons, self.clock)
        };
        trigger
            && !self.specials.stasis(id, self.clock)
            && !self.specials.is_gemini(id)
            && !self.specials.a1.cooling(id, slot, self.clock)
            && active_enough(db, weapon, data, self.specials.energy_of(id).unwrap_or(def.special_energy_max))
    }

    /// Whether the unit-aimed special `w` of `u` takes `t`, its reach and its `validTargets` aside.
    pub(super) fn a1_target_ok(&self, db: &ContentDb, w: &WeaponDef, data: A1SpecialDef, u: &Entity, t: &Entity) -> bool {
        let dip = self.diplomacy();
        eligible(t, db)
            && target_allowed(w, data.kind, t.kind == EntityKind::Craft, dip.view(u.owner, t.owner))
            && (data.kind != Kind::Gemini || !self.specials.is_gemini(t.id))
    }

    pub(super) fn ready_automatic_a1(&self, db: &ContentDb, caster: &Entity, def: &UnitDef, weapon: &WeaponDef, data: A1SpecialDef, slot: u8) -> bool {
        !self.specials.a1.holds.get(caster.id).is_some_and(|hold| hold.reflector.is_some_and(|(active, _)| active == slot))
            && self.ready_a1_cast(db, caster, def, weapon, data, slot)
            && self.weapons.ammunition.affordable(caster, def, weapon.ammunition_cost) > 0
            && self.computer_cloak_allows(db, caster.id, weapon)
    }

    pub(crate) fn order_a1_special(
        &mut self,
        db: &ContentDb,
        player: PlayerId,
        id: EntityId,
        slot: u8,
        target: Target,
    ) -> Option<bool> {
        self.order_a1_special_within(db, player, id, slot, target, Reach::Range)
    }

    /// [`Self::order_a1_special`] with the reach a stasis cast at a point takes.
    pub(crate) fn order_a1_special_within(
        &mut self,
        db: &ContentDb,
        player: PlayerId,
        id: EntityId,
        slot: u8,
        target: Target,
        reach: Reach,
    ) -> Option<bool> {
        self.use_a1_special(db, player, id, slot, target, reach, true)
    }

    /// [`Self::order_a1_special`] for a special a mission script commands ([`Sim::commanded_a2_special`]).
    pub(crate) fn commanded_a1_special(&mut self, db: &ContentDb, player: PlayerId, id: EntityId, slot: u8, target: Target) -> Option<bool> {
        let asks = super::rules::a_commanded_special_asks_research(db.profile());
        self.use_a1_special(db, player, id, slot, target, Reach::Range, asks)
    }

    #[allow(clippy::too_many_arguments)]
    fn use_a1_special(
        &mut self,
        db: &ContentDb,
        player: PlayerId,
        id: EntityId,
        slot: u8,
        target: Target,
        reach: Reach,
        asks_research: bool,
    ) -> Option<bool> {
        let unit = self.units.get(id)?;
        let def = db.unit(unit.def)?;
        let (_, weapon, _) = special(db, def, slot, self.specials.assimilated(id))?;
        self.with_infestation(db, id, target, weapon.key, |sim| sim.use_a1_special_native(db, player, id, slot, target, reach, asks_research))
    }

    #[allow(clippy::too_many_arguments)] // Mirrors the native cast parameters of use_a1_special.
    fn use_a1_special_native(
        &mut self,
        db: &ContentDb,
        player: PlayerId,
        id: EntityId,
        slot: u8,
        target: Target,
        reach: Reach,
        asks_research: bool,
    ) -> Option<bool> {
        let u = self.units.get(id)?;
        let def = db.unit(u.def)?;
        let (mount, w, data) = special(db, def, slot, self.specials.assimilated(id))?;
        if (player.is_player() && u.owner != player)
            || u.hull[0] <= Fixed::ZERO
            || u.is_unfinished()
        {
            return Some(false);
        }
        let caster = u.clone();
        self.make_first_waits(db, id);
        if data.kind == Kind::Reflector
            && self
                .specials
                .a1
                .holds
                .get(id)
                .is_some_and(|h| h.reflector.is_some())
        {
            self.specials.a1.edit_hold(id, |h| h.reflector = None);
            return Some(true);
        }
        let pd_on = data.kind == Kind::PointDefense && self.weapons.pd_is_on(id, mount);
        if !pd_on && !(self.a1_weapon_ready(db, &caster, def, w, data, slot) && (!asks_research || self.a1_kind_researched(db, &caster, w))) {
            return Some(false);
        }
        if data.kind == Kind::PointDefense {
            return Some(
                target == Target::None
                    && self.weapons.order_special(
                        self.clock,
                        db,
                        &self.units,
                        &mut self.specials,
                        &mut self.rng,
                        &mut self.events,
                        player,
                        &[id],
                        slot,
                    ),
            );
        }
        let out_of_reach = reach == Reach::Range && data.kind == Kind::Stasis
            && matches!(target, Target::Point(at) if !super::nodes::reaches(db, &caster, def, mount, w, at, || in_range(caster.pos, at, w.range)));
        let at = match target {
            Target::Entity(t) => self.units.get(t).map_or(caster.pos, |t| t.pos),
            _ => caster.pos,
        };
        let start = super::nodes::start(db, &caster, def, mount, w, target, at);
        if out_of_reach || start == Start::Refused || self.weapons.ammunition.affordable(&caster, def, w.ammunition_cost) == 0 {
            return Some(false);
        }
        let target = if start == Start::Nothing {
            target
        } else {
            let Some(target) = self.cast_a1(db, &caster, Mounted { def, mount, weapon: w }, data, slot, Line { from: start.at(&caster), to: target }) else { return Some(false) };
            target
        };
        if self.units.contains(id) {
            self.weapons.ammunition.spend(&caster, def, w.ammunition_cost);
        }
        self.specials.ensure_pool(id, def);
        if data.kind != Kind::Reflector
            && let Some(energy) = self.specials.energy_mut(id)
        {
            *energy = *energy - w.energy_cost;
        }
        if w.refire > 0 {
            self.specials
                .a1
                .cooldown(id, slot, self.clock.saturating_add(w.refire));
        }
        self.hold_regular_weapons(db, &caster, def, w);
        self.events.push(SimEvent::Fired {
            shooter: id,
            weapon: w.key,
            hardpoint: mount as u8,
            target,
        });
        self.events.extend(match (target, start.node()) {
            (Target::Entity(target), Some(node)) => Some(SimEvent::ShotNodes {
                shooter: id, weapon: w.key, hardpoint: mount as u8, target, firing: Some(node), aim: None,
            }),
            (_, node) => SimEvent::node_of_a_shot_at_a_point(id, w.key, mount as u8, node),
        });
        Some(true)
    }

    /// The effect of a cast by `u`. Where its shot goes, or `None` for a cast that is refused.
    fn cast_a1(
        &mut self,
        db: &ContentDb,
        u: &Entity,
        Mounted { def, mount, weapon: w }: Mounted<'_>,
        data: A1SpecialDef,
        slot: u8,
        Line { from, to: target }: Line,
    ) -> Option<Target> {
        let until = self
            .clock
            .saturating_add(u64::from(data.duration_ticks.max(1)));
        let launch_until = self
            .clock
            .saturating_add(u64::from(data.flight_ticks.max(1)));
        let new_flight = |target, until| Flight {
            id: 0,
            caster: u.id,
            owner: u.owner,
            weapon: w.key,
            at: from,
            target,
            until,
            visited: Vec::new(),
        };
        match (data.kind, target) {
            (Kind::Reflector, Target::None) => self
                .specials
                .a1
                .edit_hold(u.id, |h| h.reflector = Some((slot, w.key))),
            (Kind::Mines, Target::None) => {
                if mines::stock_mine(db, w) {
                    self.specials.a1.launch_mine(u, from, w.key, self.clock, launch_until);
                } else {
                    self.specials.a1.launch(new_flight(None, launch_until));
                }
            }
            (Kind::ChainPulsar, Target::None) => {
                let first = self
                    .a1_area_targets(db, u.owner, u.id, u.pos, w.range, Pick::Enemy)
                    .first()
                    .copied();
                self.specials.a1.launch(new_flight(first, launch_until));
            }
            (Kind::EngineOverload | Kind::ShieldDisruptor, Target::None) => {
                let targets =
                    self.a1_area_targets(db, u.owner, u.id, u.pos, w.range, Pick::Launcher(w, data.hit_condition));
                // Each target is asked of the nodes; one that none reaches is passed over.
                let reached = targets.into_iter().take(data.limit as usize).filter_map(|target| {
                    let at = self.units.get(target)?.pos;
                    match super::nodes::start(db, u, def, mount, w, Target::Entity(target), at) {
                        Start::From(muzzle) => Some((target, muzzle.at(u))),
                        Start::Nothing | Start::Refused => None,
                    }
                }).collect::<Vec<_>>();
                for (target, from) in reached {
                    if data.kind == Kind::EngineOverload {
                        self.specials
                            .a1
                            .edit_hold(target, |h| h.engines = h.engines.max(until));
                        self.a1_hit(w.key, target, u.id, u.pos, Fixed::ZERO, None);
                    } else {
                        self.specials
                            .a1
                            .launch(Flight { at: from, ..new_flight(Some(target), launch_until) });
                    }
                }
            }
            (Kind::Gemini | Kind::EngineeringTeam, Target::Entity(id)) => {
                if !self.units.get(id).is_some_and(|t| {
                    self.a1_target_ok(db, w, data, u, t)
                        && crate::combat::hit_roll::valid_target(db, w, t)
                        && super::nodes::reaches(db, u, def, mount, w, t.pos, || super::a2::special_in_reach(db, u, t, w.range))
                }) {
                    return None;
                }
                // The Armada II family's launchers of these two ask the hit roll. A miss costs what a hit does.
                if self.special_misses(db, u, w, target) {
                    return Some(self.past(u, w, id).map_or(target, Target::Point));
                }
                if data.kind == Kind::EngineeringTeam {
                    self.a1_engineering(db, id, data.shields_returned);
                } else {
                    self.specials.a1.launch(new_flight(Some(id), launch_until));
                }
            }
            (Kind::Stasis, Target::Point(at))
                if self.bounds.is_none_or(|(min, max)| at.x >= min.x && at.x <= max.x && at.z >= min.z && at.z <= max.z) =>
            {
                if super::rules::pause_skips_update(db.profile()) {
                    self.pause_craft_around(Shooter { id: u.id, owner: u.owner }, w.key, at, data.radius, until);
                } else {
                    for id in self.a1_area_targets(db, u.owner, u.id, at, data.radius, Pick::Enemy) {
                        self.specials.a1.pause(id, until);
                    }
                }
                let id = self.specials.a1.allocate_effect();
                self.specials.a1.fields.push(Field {
                    effect: EffectView {
                        id,
                        owner: u.owner,
                        weapon: w.key,
                        at,
                        target: None,
                        radius: Some(data.radius),
                    },
                    until,
                });
            }
            _ => return None,
        }
        Some(target)
    }

    fn a1_area_targets(
        &self,
        db: &ContentDb,
        owner: PlayerId,
        caster: EntityId,
        at: Vec3,
        radius: Fixed,
        pick: Pick<'_>,
    ) -> Vec<EntityId> {
        use crate::combat::hit_condition::{Condition, hit_condition, passes_over};
        let dip = self.diplomacy();
        let cloaked = |t: &Entity| t.flags.contains(UnitFlags::CLOAKED);
        let mut targets: Vec<_> = self
            .units
            .iter()
            .filter(|t| {
                t.id != caster
                    && eligible(t, db)
                    && match pick {
                        Pick::Enemy => !cloaked(t) && dip.is_enemy(owner, t.owner),
                        Pick::NotConfirmedAlly => !cloaked(t) && !dip.confirmed_ally(owner, t.owner),
                        Pick::Launcher(w, mode) => {
                            let relation = dip.view(owner, t.owner);
                            crate::combat::hit_roll::valid_target(db, w, t)
                                && !passes_over(db.profile(), w, mode, relation, self.specials.cloak_state(t.id), self.invalid_targets.marked(t.id, owner))
                                && match hit_condition(db, w, mode, relation, t) {
                                    Condition::Skip => false,
                                    Condition::Take => true,
                                    Condition::Open => !cloaked(t),
                                }
                        }
                    }
                    && in_range(at, t.pos, radius)
            })
            .map(|t| (crate::combat::weapons::flat(at, t.pos).1, t.id))
            .collect();
        targets.sort_unstable();
        targets.into_iter().map(|(_, id)| id).collect()
    }

    /// Armada II family: a paused craft's weapons do not count their waits down. Their own update does that, and the
    /// engine skips it (read from the executables, static). Every wait is kept as the tick it ends, so each tick of the
    /// pause puts it off by one here, right after the weapons step that skipped the craft. The replacement weapons have
    /// their steps at the start of the tick and put their waits off there ([`Sim::step_replacement_holds`],
    /// [`Sim::step_start_effects`]).
    pub(crate) fn hold_weapon_waits(&mut self, profile: Profile) {
        let now = self.clock;
        let held = self.specials.skipped_updates(profile, now);
        if held.is_empty() {
            return;
        }
        let put_off = |(id, until): (EntityId, &mut Tick)| {
            // One that ends on this very tick would have ended in the update that was skipped.
            if *until >= now && held.binary_search(&id).is_ok() {
                *until = until.saturating_add(1);
            }
        };
        self.weapons.waits().chain(self.specials.weapon_waits()).chain(self.economy.beam_waits()).for_each(put_off);
    }

    /// [`Specials::skipped_updates`] of this tick.
    pub(crate) fn paused_updates(&self) -> Vec<EntityId> {
        self.content.as_ref().map_or_else(Vec::new, |db| self.specials.skipped_updates(db.profile(), self.clock))
    }

    pub(crate) fn step_a1_timers(&mut self, db: &ContentDb) {
        if self.specials.a1.is_empty() {
            return;
        }
        let tick = self.clock;
        self.specials
            .a1
            .ready
            .retain(|r| r.2 > tick && self.units.contains(r.0));
        self.specials.a1.fields.retain(|f| f.until > tick);
        let ids: Vec<_> = self.specials.a1.holds.iter().map(|(id, _)| id).collect();
        for id in ids {
            let Some(u) = self.units.get(id) else {
                self.specials.a1.holds.remove(id);
                continue;
            };
            // A clone's lifetime, and how long its engines or shields are down, are counted by its own update.
            if self.specials.update_skipped(db.profile(), id, tick) {
                self.specials.a1.edit_hold(id, |h| for until in [&mut h.clone_until, &mut h.engines, &mut h.shields] {
                    if *until != 0 { *until = until.saturating_add(1); }
                });
            }
            let hold = *self.specials.a1.holds.get(id).expect("listed hold");
            if hold.clone_until != 0 && hold.clone_until <= tick {
                self.specials.a1.holds.remove(id);
                self.retire(id);
                continue;
            }
            let mut reflector = hold.reflector;
            if let Some((_, key)) = reflector {
                // With `overrideSubSystem` it goes off once when the weapons go down
                // ([`super::weapon_hold`]), not on every tick they are. The cloak's own hold does not
                // switch it off either (Armada II family): the engage did so once
                // ([`Sim::toggle_off_for_cloak`]), and it may be switched on again after that.
                let held = u.flags.contains(UnitFlags::WEAPONS_OFF)
                    && !db.weapon(key).is_some_and(|w| super::weapon_hold::overrides(w)
                        || super::rules::special_gate(db.profile()).one_trigger
                            && db.unit(u.def).is_some_and(|def| self.specials.cloak_only_weapon_hold(db, id, def, &self.subsystems)));
                let drain = db.weapon(key).map_or(Fixed::ZERO, |w| {
                    w.energy_cost / Fixed::from_int(TICK_HZ as i32)
                });
                let energy = self.specials.energy_of(id).unwrap_or(Fixed::ZERO);
                if energy < drain || held {
                    reflector = None;
                } else if hold.stasis <= tick
                    && let Some(e) = self.specials.energy_mut(id)
                {
                    *e = *e - drain;
                }
            }
            self.specials.a1.edit_hold(id, |h| {
                if h.engines <= tick {
                    h.engines = 0;
                }
                if h.shields <= tick {
                    h.shields = 0;
                }
                if h.stasis <= tick {
                    h.stasis = 0;
                }
                h.reflector = reflector;
            });
        }
    }

    pub(crate) fn step_a1_ordnance(&mut self, db: &ContentDb) {
        if self.specials.a1.ordnance.is_empty() {
            return;
        }
        for mut flight in std::mem::take(&mut self.specials.a1.ordnance) {
            let mine = self.specials.a1.mines.remove(&flight.id);
            if flight.until <= self.clock {
                continue;
            }
            let Some(w) = db.weapon(flight.weapon) else {
                continue;
            };
            if mines::stock_mine(db, w) {
                let mut motion = mine.unwrap_or_else(|| MineMotion::restored_without_motion(self.units.get(flight.caster), self.clock));
                if self.step_stock_mine(db, &mut flight, w, &mut motion) {
                    self.specials.a1.mines.insert(flight.id, motion);
                    self.specials.a1.ordnance.push(flight);
                }
                continue;
            }
            if let Some(data) = w.a1_special && self.step_a1_flight(db, &mut flight, w, data) {
                self.specials.a1.ordnance.push(flight);
            }
        }
    }

    fn step_a1_flight(
        &mut self,
        db: &ContentDb,
        f: &mut Flight,
        w: &WeaponDef,
        data: A1SpecialDef,
    ) -> bool {
        if f.target.is_none() && matches!(data.kind, Kind::Mines | Kind::ChainPulsar) {
            let (radius, pick) = if data.kind == Kind::Mines {
                (data.radius, Pick::NotConfirmedAlly)
            } else if !f.visited.is_empty() {
                (data.radius, Pick::Enemy)
            } else {
                (w.range, Pick::Enemy)
            };
            f.target = if data.kind == Kind::Mines && super::rules::mine_picks_enemies(db.profile()) {
                self.mine_takes(db, w, (f.caster, f.owner), f.at, radius)
            } else {
                self.a1_area_targets(db, f.owner, f.caster, f.at, radius, pick).into_iter().find(|id| !f.visited.contains(id))
            };
        }
        let Some(id) = f.target else {
            return f.visited.is_empty();
        };
        let family_mine = data.kind == Kind::Mines && super::rules::mine_picks_enemies(db.profile());
        let Some(target) = self.units.get(id).filter(|t| if family_mine { t.hull[0] > Fixed::ZERO } else { eligible(t, db) }) else {
            // A mine whose target is gone is spent; it does not look for
            // another (read from the executable, static).
            f.target = None;
            return data.kind == Kind::ChainPulsar;
        };
        let goal = if data.kind == Kind::Mines && MineFlight::of(db.profile()) == MineFlight::PlainToALocation {
            let local = mines::aim_offset(db, f.id, target, &self.subsystems, Some(self.system_holds()));
            Vec3 { x: target.pos.x + local.x, y: target.pos.y + local.y, z: target.pos.z + local.z }
        } else {
            target.pos
        };
        let (dir, distance) = crate::combat::weapons::flat(f.at, goal);
        let speed = w.shot_speed / Fixed::from_int(TICK_HZ as i32);
        if speed > Fixed::ZERO && distance > speed {
            f.at.x = f.at.x + dir.0 * speed;
            f.at.z = f.at.z + dir.1 * speed;
            return true;
        }
        let at = target.pos;
        let until = self
            .clock
            .saturating_add(u64::from(data.duration_ticks.max(1)));
        match data.kind {
            Kind::Mines | Kind::ChainPulsar => {
                // A mine hurts only the unit it acquired: the ordnance's `radius` is the
                // shot's size, not a blast (read from the executable, static; measured).
                // The original adds n times the modifier after hit n.
                let n = f.visited.len() as i128;
                let steps = n * (n + 1) / 2;
                let bits = i128::from(w.damage.to_bits())
                    .saturating_add(i128::from(data.bonus_damage.to_bits()).saturating_mul(steps));
                let damage = Fixed::from_bits(bits.clamp(0, i128::from(i64::MAX)) as i64);
                self.a1_hit(w.key, id, f.caster, f.at, damage, None);
                if data.kind == Kind::ChainPulsar && f.visited.len() + 1 < data.limit as usize {
                    f.visited.push(id);
                    f.at = at;
                    f.target = None;
                    return true;
                }
            }
            Kind::ShieldDisruptor => {
                self.specials
                    .a1
                    .edit_hold(id, |h| h.shields = h.shields.max(until));
                self.a1_hit(w.key, id, f.caster, f.at, Fixed::ZERO, None);
            }
            Kind::Gemini => {
                let dip = self.diplomacy();
                if dip.view(f.owner, target.owner) == Relation::Ally
                    && !self.specials.is_gemini(id)
                    && let Some(copy) = self.a1_gemini(db, f.caster, id)
                {
                    self.specials.a1.edit_hold(copy, |h| h.clone_until = until);
                    self.a1_hit(w.key, id, f.caster, f.at, Fixed::ZERO, None);
                }
            }
            _ => {}
        }
        false
    }

    fn a1_hit(
        &mut self,
        weapon: ContentKey,
        id: EntityId,
        caster: EntityId,
        from: Vec3,
        damage: Fixed,
        impact: Option<Vec3>,
    ) {
        if let Some(t) = self.units.get(id) {
            self.events.push(SimEvent::Hit {
                target: id,
                by: caster,
                weapon,
                facing: facing(t.heading, t.pos, from),
                shield: Fixed::ZERO,
                hull: damage,
                at: impact.unwrap_or(t.pos),
            });
        }
    }

    /// Turns the hits in `events[from..]` that a reflector sends back onto their shooter. A shot or beam that rolled
    /// its hit location when it was made (`impact_rules`; the Armada II family) keeps it and lands on that location's
    /// node on the shooter, the one nearest the point it had reached on the reflector (read from the executable,
    /// static). Armada I rolls at the hit, so on the shooter (read from the executable, static).
    pub(crate) fn reflect_special_hits(&mut self, db: &ContentDb, from: usize, impact_rules: &[(usize, crate::combat::damage::ImpactRule)]) {
        if self.specials.a1.holds.is_empty() {
            return;
        }
        let dip = Diplomacy::new(&self.players, &self.relations);
        for (index, event) in (from..).zip(&mut self.events[from..]) {
            let SimEvent::Hit {
                target,
                by,
                weapon,
                facing: face,
                hull,
                at,
                ..
            } = event
            else {
                continue;
            };
            let Some((_, key)) = self
                .specials
                .a1
                .holds
                .get(*target)
                .and_then(|h| h.reflector)
            else {
                continue;
            };
            if *hull <= Fixed::ZERO || self.specials.stasis(*target, self.clock) {
                continue;
            }
            let Some(rule) = db.weapon(key).and_then(|w| w.a1_special) else {
                continue;
            };
            let Some(incoming) = db.weapon(*weapon) else {
                continue;
            };
            let reflects = match incoming.kind {
                WeaponKind::Projectile => rule.reflect_missile,
                WeaponKind::Beam => rule.reflect_beam,
                _ => false,
            };
            if !reflects {
                continue;
            }
            let Some(source) = self.units.get(*by) else {
                continue;
            };
            let Some(defender) = self.units.get(*target) else {
                continue;
            };
            if !dip.is_enemy(defender.owner, source.owner) {
                continue;
            }
            if let Some((reflect, return_to_source)) = rule.reflect_chance {
                let roll = |rng: &mut crate::Rng| Fixed::from_bits((rng.next_u64() >> 32) as i64);
                if roll(&mut self.rng) >= reflect {
                    continue;
                }
                let return_it = roll(&mut self.rng) < return_to_source;
                // Missiles can be thrown off course; beams are aimed back at
                // the source after a successful reflection.
                if incoming.kind == WeaponKind::Projectile && !return_it {
                    *weapon = key;
                    *hull = Fixed::ZERO;
                    continue;
                }
            }
            (*target, *by) = (*by, *target);
            *face = facing(source.heading, source.pos, defender.pos);
            let location = impact_rules.binary_search_by_key(&index, |row| row.0).ok().and_then(|i| impact_rules[i].1.location());
            *at = match location.zip(db.unit(source.def)) {
                Some((location, class)) => {
                    let node = crate::combat::casualty::aim_node(class, location, source, *at);
                    let offset = crate::combat::casualty::aim_offset(db, location, node, source);
                    Vec3 { x: source.pos.x + offset.x, y: source.pos.y + offset.y, z: source.pos.z + offset.z }
                }
                None => source.pos,
            };
        }
    }
}
