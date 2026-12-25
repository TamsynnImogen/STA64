//! Shared Armada I and II special ordnance and timed effects. Casts, impacts and status
//! durations are deterministic sim state, separate from ordinary gun fire.

use serde::{Deserialize, Serialize};
use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, Profile, UnitDef, WeaponDef};
use sta_content::stock_special::StockSpecial;
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use super::{SpecialKind, Specials, a1, specials_indexed};
use crate::Sim;
use crate::combat::hit_condition::{Condition, hit_condition, passes_over, wanted_side};
use crate::combat::weapons::{flat, shield_facing, shot_reload};
use crate::command::{Subsystem, Target};
use crate::event::SimEvent;
use crate::relations::Diplomacy;
use crate::view::{Relation, UnitFlags, WorldView};
use crate::world::{Entities, Entity, EntityKind, Fnv};

#[path = "a2_channel.rs"]
mod channel;
#[path = "a2_federation.rs"]
mod federation;
pub use federation::galaxy_separation_product;
#[path = "stock.rs"]
pub(crate) mod stock;
pub use stock::affector_pulse_period;
#[cfg(test)]
pub(super) use {channel::ROOTS_HOLDING_BEAM_PARTY_FLIGHT_SECONDS, stock::AURA_AUTO_OFF_MODE, stock::AURA_AUTO_OFF_WINDOW_SECONDS};
#[path = "field_time.rs"]
mod field_time;
#[path = "fleet_ops4.rs"]
mod fleet_ops4;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct State {
    cooling: Vec<(EntityId, u8, Tick)>,
    shots: Vec<Shot>,
    effects: Vec<Effect>,
    blasts: Vec<Blast>,
    channels: Vec<channel::Channel>,
    pub(crate) federation: federation::Federation,
    /// This tick's blast hits: the event index of each, its shockwave's crew law and who a kill
    /// is credited to, for the damage step ([`crate::combat::damage::ImpactRule::Blast`]). Empty
    /// between ticks.
    #[serde(skip)]
    pub(crate) blast_hits: Vec<(usize, sta_content::OrdnanceCrewLoss, Option<EntityId>)>,
    /// Roots: the flight of each artillery round in `shots`, in their order, for its ordnance defence
    /// ([`State::artillery`]). A snapshot record of its own; empty in every other game.
    #[serde(skip)]
    rounds: Vec<Round>,
}

/// Where and when an artillery round was fired: its craft moves on, so the way it flies cannot be told from the round's
/// end alone.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct Round {
    /// Numbered with the torpedoes (`Weapons::next_shot`), so a point defence remembers either kind it missed.
    pub(crate) id: u32,
    pub(crate) from: Vec3,
    pub(crate) launched: Tick,
}

/// An artillery round in flight, as the ordnance defence and the view see it.
pub(crate) struct Artillery {
    pub(crate) id: u32,
    pub(crate) source: EntityId,
    pub(crate) owner: PlayerId,
    pub(crate) weapon: ContentKey,
    pub(crate) pos: Vec3,
    /// The unit direction of the flight.
    pub(crate) dir: Vec3,
}

/// Whether the sim follows artillery rounds in flight: only Roots' ordnance defence takes them (read from the hooks,
/// static).
pub fn follows_artillery(profile: Profile) -> bool {
    profile == Profile::Fo4
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Shot {
    source: EntityId,
    owner: PlayerId,
    target: EntityId,
    weapon: ContentKey,
    // A transwarp drive targets its caster. Its point and completion tick
    // occupy the same fields as a travelling shot's position and expiry.
    at: Vec3,
    expires: Tick,
    /// A transwarp drive launched at an object that the caster follows to the jump
    /// ([`drive_follows_object`]); `EntityId::NONE` for every other shot.
    aim: EntityId,
}

/// A transwarp drive launched at an object (its launcher's `targetLocation` clear): under the Fleet Operations hooks
/// the caster jumps to that object's place at the jump, re-read then; with the object gone it stops where it is (the
/// hooks fall back to the weapon's target, else the caster's own place; read from the hooks, static). Native follows
/// the hooks (ours).
fn drive_follows_object(profile: Profile) -> bool {
    profile.has_fo_hook() || profile == Profile::Native
}

/// Stock Armada II's drive reads only its target point, which an object launch leaves at the zero vector: the caster
/// jumps to the world origin, forced onto the map (read from the executable, static; an engine defect kept
/// bug-compatible). Armada I is not measured and keeps refusing the object launch.
fn drive_jumps_to_origin(profile: Profile) -> bool {
    profile == Profile::Sta2Classic
}

/// A self-destruct shockwave: its ring grows at twice the shockwave's `rate` and, on every tick
/// until it reaches `radius`, hurts each craft and station whose centre it has reached by
/// `damageBase x (1 - d / ring) / TICK_HZ` (read from the executable, static, the same in both
/// games; the integrated losses at several distances measured on Armada I).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "BlastRec", into = "BlastRec")]
struct Blast {
    source: EntityId,
    def: ContentKey,
    weapon: ContentKey,
    at: Vec3,
    radius: Fixed,
    reached: Fixed,
}

/// The saved shape of [`Blast`]. `struck` is the list of units hit once each by the blast rule
/// before #1475; it is kept as an empty slot so earlier snapshots still decode, and what such a
/// snapshot holds there is dropped at load.
#[derive(Serialize, Deserialize)]
struct BlastRec {
    source: EntityId,
    def: ContentKey,
    weapon: ContentKey,
    at: Vec3,
    radius: Fixed,
    reached: Fixed,
    struck: Vec<EntityId>,
}

impl From<BlastRec> for Blast {
    fn from(r: BlastRec) -> Blast {
        Blast { source: r.source, def: r.def, weapon: r.weapon, at: r.at, radius: r.radius, reached: r.reached }
    }
}

impl From<Blast> for BlastRec {
    fn from(b: Blast) -> BlastRec {
        BlastRec { source: b.source, def: b.def, weapon: b.weapon, at: b.at, radius: b.radius, reached: b.reached, struck: Vec::new() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Status {
    Disable(Subsystem),
    Remodulate,
    Drain,
    Destruct(u8),
    Regenerate(u8),
    Chant,
    Stock(stock::Status),
    Fleet(fleet_ops4::Status),
    /// A commando team on its way aboard: it boards when the effect ends, `timeDelay` after the hit
    /// (read from the executable, static), and is lost with its target.
    Boarding { size: Fixed, team: PlayerId },
    /// A starbase taken by fighting boarders (the effect's target): seat `team`, which took it,
    /// sees what seat `from`, its owner before, sees, while the station stays `team`'s (read from
    /// the executable, static; [`Specials::capture_views`]).
    GiveView { team: PlayerId, from: PlayerId },
}

impl Status {
    /// The special slot of an effect a repeated order can switch off: a self-destruct countdown,
    /// a regeneration, a speed boost or an area effect running from that slot.
    fn toggled_slot(self) -> Option<u8> {
        match self {
            Status::Destruct(slot) | Status::Regenerate(slot) => Some(slot),
            Status::Stock(status) => status.slot(),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Effect {
    target: EntityId,
    source: EntityId,
    weapon: ContentKey,
    status: Status,
    until: Tick,
}

const SYSTEMS: [Subsystem; 5] = [
    Subsystem::Engines,
    Subsystem::Weapons,
    Subsystem::Shields,
    Subsystem::LifeSupport,
    Subsystem::Sensors,
];

fn weapon_at<'a>(
    db: &'a ContentDb,
    def: &'a UnitDef,
    slot: u8,
) -> Option<(usize, &'a WeaponDef, A2SpecialDef)> {
    let (mount, _, w) = specials_indexed(db, def).nth(usize::from(slot))?;
    Some((mount, w, w.a2_special?))
}

fn weapon_at_with<'a>(
    db: &'a ContentDb, def: &'a UnitDef, slot: u8,
    extra: impl Iterator<Item = ContentKey>,
) -> Option<(usize, &'a WeaponDef, A2SpecialDef)> {
    let (mount, _, w) = super::with_assimilated(db, def, extra).nth(usize::from(slot))?;
    Some((mount, w, w.a2_special?))
}

/// How many ticks a special's shot lives from its launch: its `flight`, at least one tick. In the Armada II family a
/// micro drain whose `lifeSpan` gives no tick expires at its first update, before it moves or hits (read from the
/// executable, static; the Fleet Operations engines and hooks leave it alone).
fn shot_life(profile: Profile, rule: A2SpecialDef) -> Tick {
    if profile.is_armada2() && matches!(rule.effect, A2Effect::MicroDrain { .. }) && rule.flight == 0 {
        return 0;
    }
    rule.flight.max(1)
}

/// Whether a shot of `rule` flies as the Armada II family's micro drain: it turns to its target led by the target's
/// velocity every tick and flies on along its front once the target is lost (read from the executable, static; Roots'
/// engine and the Fleet Operations engines leave the routines alone). Armada I and Native keep the plain chase.
fn micro_drain_seeks(profile: Profile, rule: A2SpecialDef) -> bool {
    profile.is_armada2() && rule.projectile && matches!(rule.effect, A2Effect::MicroDrain { .. })
}

fn terrain_artillery(weapon: &WeaponDef, rule: A2SpecialDef) -> bool {
    weapon.fleet_policy.terrain_only && matches!(rule.effect, A2Effect::FleetOps(ability)
        if ability.kind == sta_content::def::FleetSpecialKind::TerrainArtillery)
}

/// A CannonImp terrain weapon accepts either an aim point or a live entity.
pub fn a2_special_can_snap_to_entity(view: &WorldView, db: &ContentDb, unit: EntityId, slot: u8) -> bool {
    view.unit(unit).and_then(|u| db.unit(u.def))
        .and_then(|def| weapon_at_with(db, def, slot, view.a1_specials.assimilated_for(unit)))
        .is_some_and(|(_, weapon, rule)| terrain_artillery(weapon, rule))
}

/// Whether the special takes a target of `def` seen as `relation`, after an area launcher's `hitCondition` said
/// `condition` of it (`None` for any other weapon, and for the unit clicked to start one).
fn allowed(w: &WeaponDef, rule: A2SpecialDef, def: &UnitDef, relation: Relation, condition: Option<Condition>) -> bool {
    use sta_content::stock_special::Beam;
    if let A2Effect::Stock(StockSpecial::Beam { effect, .. }) = rule.effect {
        match effect {
            Beam::PlasmaCannon { .. } => return def.planet_role == Some(sta_content::PlanetRole::Producer) && relation == Relation::Enemy,
            Beam::Colony { .. } => return def.planet_role == Some(sta_content::PlanetRole::Producer) && relation == Relation::Ally,
            _ => {}
        }
    }
    if rule.effect == A2Effect::HoloGenerator {
        return relation == Relation::Enemy && EntityKind::of_def(def) == EntityKind::Craft;
    }
    if matches!(rule.effect, A2Effect::TractorBeam(_)) {
        return if matches!(w.federation, Some(sta_content::FederationWeaponDef::OmegaTractor)) {
            def.odf.eq_ignore_ascii_case("momega")
        } else {
            !def.odf.eq_ignore_ascii_case("momega") && EntityKind::of_def(def) == EntityKind::Craft
                && match relation {
                    Relation::Enemy => w.base.targets.enemy_craft.unwrap_or(true),
                    Relation::Ally => w.base.targets.allied_craft.unwrap_or(true),
                    Relation::Neutral => false,
                }
        };
    }
    let mask = &w.base.targets;
    let defaults_ally = matches!(
        rule.effect,
        A2Effect::RestoreShields(_)
            | A2Effect::RestoreEnergy(_)
            | A2Effect::Remodulate
            | A2Effect::DeathChant { .. }
            | A2Effect::ShieldProjector(_)
    );
    if condition == Some(Condition::Skip) {
        return false;
    }
    let decided = condition == Some(Condition::Take);
    let cannon = w.class.0 != "areamissile";
    if def.planet_role.is_some() {
        // The area cannon takes a planet only with both planet keys, and then no ship (read from the executable, static).
        if decided && cannon {
            return mask.enemy_planets == Some(true) && mask.enemy_planets_only == Some(true);
        }
        return relation == Relation::Enemy
            && (mask.enemy_planets == Some(true) || mask.enemy_planets_only == Some(true));
    }
    if mask.enemy_planets_only == Some(true) && !(decided && !cannon) {
        return false;
    }
    if decided {
        return matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station);
    }
    match (relation, EntityKind::of_def(def)) {
        (Relation::Enemy, EntityKind::Craft) => mask.enemy_craft.unwrap_or(!defaults_ally),
        (Relation::Enemy, EntityKind::Station) => mask.enemy_buildings.unwrap_or(!defaults_ally),
        (Relation::Ally, EntityKind::Craft) => mask.allied_craft.unwrap_or(defaults_ally),
        (Relation::Ally, EntityKind::Station) => mask.allied_buildings.unwrap_or(defaults_ally),
        // Neutrals pass an area launcher that leaves them open (read from the executables, static).
        (Relation::Neutral, EntityKind::Craft | EntityKind::Station) => condition.is_some(),
        _ => false,
    }
}

/// A converted Mine attack's special (`economy::ships`) also takes a neutral craft or station:
/// the engine's generic fire test checks allies and enemies only, so a target that is neither
/// passes on to the weapon's own test (the stock extraction beam: a craft that is no planet; read
/// from the executables, static). Every other special order keeps [`allowed`].
fn neutral_passes(def: &UnitDef, relation: Relation) -> bool {
    relation == Relation::Neutral && def.planet_role.is_none()
        && matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station)
}

fn valid_def(w: &WeaponDef, def: &UnitDef) -> bool {
    !def.hidden && (!def.invalid_as_target || w.base.ignore_valid_as_target == Some(true)
        || matches!(w.federation, Some(sta_content::FederationWeaponDef::OmegaTractor)))
}

/// Does this special look for its targets around its caster by `hitCondition`? One that needs a target does too,
/// where the click only starts it ([`super::rules::area_launcher_searches_itself`]).
fn area_search(db: &ContentDb, w: &WeaponDef, rule: A2SpecialDef) -> bool {
    w.area_launcher && match rule.target {
        A2Target::Immediate => true,
        A2Target::Entity => super::rules::area_launcher_searches_itself(db.profile()),
        A2Target::Point => false,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn target_ok(
    db: &ContentDb,
    w: &WeaponDef,
    rule: A2SpecialDef,
    caster: &Entity,
    target: &Entity,
    dip: Diplomacy<'_>,
    reach: Option<Fixed>,
    // The owner the target of a converted Mine attack shows: the engine asks that one.
    mine: Option<PlayerId>,
) -> bool {
    let relation = dip.view(caster.owner, mine.unwrap_or(target.owner));
    // The unit clicked to start an area launcher is judged by the weapon's target masks.
    let condition = (w.area_launcher && rule.target == A2Target::Immediate)
        .then(|| hit_condition(db, w, rule.hit_condition, relation, target));
    judged(db, w, rule, caster, target, relation, condition, mine.is_some())
        && (rule.effect.is_ram() || reach.is_none_or(|reach| a1::in_range(caster.pos, target.pos, reach)))
}

/// [`target_ok`] but for the reach, after `condition` ([`allowed`]).
#[allow(clippy::too_many_arguments)]
fn judged(
    db: &ContentDb, w: &WeaponDef, rule: A2SpecialDef, caster: &Entity, target: &Entity, relation: Relation,
    condition: Option<Condition>, mine: bool,
) -> bool {
    target.hull[0] > Fixed::ZERO
        && !target.is_unfinished()
        && db.unit(target.def).is_some_and(|def| {
            valid_def(w, def) && (allowed(w, rule, def, relation, condition) || mine && neutral_passes(def, relation)
                || (matches!(rule.effect, A2Effect::TractorBeam(_)) && target.kind == EntityKind::Craft
                    && crate::ferengi::has_role(db, caster, sta_content::def::FerengiRole::Scavenger)))
        })
        // A condition that decides alone has asked for the cloak where it matters.
        && (condition == Some(Condition::Take) || target.owner == caster.owner || !target.flags.contains(UnitFlags::CLOAKED))
}

/// [`target_ok`] with the reach of [`special_in_reach`] (a ram needs none): the test for an
/// ordered special, the automatic picks and the units a special's area takes.
pub(crate) fn target_in_reach(db: &ContentDb, w: &WeaponDef, rule: A2SpecialDef, caster: &Entity, t: &Entity, dip: Diplomacy<'_>, range: Fixed) -> bool {
    target_ok(db, w, rule, caster, t, dip, None, None) && (rule.effect.is_ram() || special_in_reach(db, caster, t, range))
}

/// Whether unit `t` is within the special's `range` of `caster` for an order to take: the
/// weapons' reach under `fire_reach_radii` (the engine's special shot runs the same test,
/// read from the executables, static; acceptance beyond bare range seen on the stock Armada II
/// bench), otherwise centre to centre on the map plane.
pub(crate) fn special_in_reach(db: &ContentDb, caster: &Entity, t: &Entity, range: Fixed) -> bool {
    if db.features().fire_reach_radii {
        crate::combat::weapons::in_fire_reach(db, caster, t, range)
    } else {
        a1::in_range(caster.pos, t.pos, range)
    }
}

/// The tech-assimilation beam is offered only while the craft's extra weapons number fewer than
/// its class's `maxExtraWeapons` (absent: zero, never; read from the executable, static).
fn tech_beam_full(weapon: &WeaponDef, def: &UnitDef, extras: usize) -> bool {
    matches!(weapon.a2_special, Some(A2SpecialDef { effect: A2Effect::Stock(StockSpecial::Beam {
        effect: sta_content::stock_special::Beam::TechAssimilation { .. }, .. }), .. }))
        && extras >= stock::extra_weapon_cap(def)
}

/// Whether the mounted Armada II special meets its current tech requirement.
pub fn a2_special_researched(view: &WorldView, db: &ContentDb, unit: EntityId, slot: u8) -> bool {
    view.unit(unit).and_then(|u| db.unit(u.def))
        .and_then(|def| weapon_at_with(db, def, slot, view.a1_specials.assimilated_for(unit)))
        .is_some_and(|(_, weapon, _)| view.a1_specials.assimilated_for(unit).any(|key| key == weapon.key)
            || a1::researched_in_view(view, db, unit, weapon))
}

/// Ticks until the unit's Armada II family special at `slot` is ready again after its last use (zero when it is
/// not waiting): what the Fleet Operations hooks' recharge fill measures against the weapon's `shotDelay`.
pub fn a2_special_wait_left(view: &WorldView, unit: EntityId, slot: u8) -> Tick {
    view.a1_specials.ready_at.binary_search_by_key(&(unit, slot), |r| (r.0, r.1))
        .map_or(0, |i| view.a1_specials.ready_at[i].2.saturating_sub(view.clock))
}

/// Whether a palette press orders this craft's special: the original's test for the craft a special button orders
/// asks only the technology (and whether the craft is a copy that may not use the weapon). Recharge, special
/// energy, switched-off weapons and a cloak are not asked: the order is given all the same (Armada II family; read
/// from the executables, static; what the order then does: [`Sim::take_unready_a2_special`]). A weapon that is on
/// always passes. STA64 also leaves out a craft held in stasis, whose orders in the original are not read.
pub fn a2_special_takes_order(view: &WorldView, db: &ContentDb, unit: EntityId, slot: u8) -> bool {
    let Some(u) = view.unit(unit) else {
        return false;
    };
    let Some(def) = db.unit(u.def) else {
        return false;
    };
    let Some((_, w, _)) = weapon_at_with(db, def, slot, view.a1_specials.assimilated_for(unit)) else {
        return false;
    };
    u.hull[0] > Fixed::ZERO
        && (view.clock >= view.cease_fire_until || w.fleet_policy.override_cease_fire)
        && u.progress.is_none_or(|p| p >= Fixed::ONE)
        && (a1::a1_special_active(view, unit, slot)
            || view.a1_specials.stasis.binary_search(&unit).is_err()
                && view.a1_specials.copies.binary_search(&unit).is_err()
                && a2_special_researched(view, db, unit, slot)
                && !tech_beam_full(w, def, view.a1_specials.assimilated_for(unit).count()))
}

/// [`Sim::trigger_allows`] as far as the view shows it.
pub(super) fn trigger_allows_in_view(view: &WorldView, db: &ContentDb, u: &crate::view::UnitView, w: &WeaponDef) -> bool {
    let listed = |ids: &[EntityId]| ids.binary_search(&u.id).is_ok();
    let a1 = &view.a1_specials;
    (!u.flags.contains(UnitFlags::WEAPONS_OFF) || super::weapon_hold::overrides(w)
            || super::passes_cloak_hold(db, w) && listed(&a1.cloak_weapon_holds))
        && super::cloak_lets_special(u.flags, w, || listed(&a1.cloak_enhanced) || listed(&a1.cloak_fire_open))
}

/// Whether the selected ship can arm or activate this special now.
pub fn a2_special_ready(view: &WorldView, db: &ContentDb, unit: EntityId, slot: u8) -> bool {
    if !a2_special_takes_order(view, db, unit, slot) {
        return false;
    }
    let Some(u) = view.unit(unit) else {
        return false;
    };
    let Some(def) = db.unit(u.def) else {
        return false;
    };
    let Some((_, w, _)) = weapon_at_with(db, def, slot, view.a1_specials.assimilated_for(unit)) else {
        return false;
    };
    a1::a1_special_active(view, unit, slot)
        || trigger_allows_in_view(view, db, u, w)
            && view.a1_specials.cooling.binary_search(&(unit, slot)).is_err()
            && u.energy.map_or(def.special_energy_max, |e| e[0]) >= w.energy_cost
}

/// Check the local cursor pick against the same target masks and range as the sim.
pub fn a2_special_target_ok(
    view: &WorldView,
    db: &ContentDb,
    unit: EntityId,
    slot: u8,
    target: Target,
) -> bool {
    let Some(u) = view.unit(unit) else {
        return false;
    };
    let Some((_, w, rule)) = db.unit(u.def).and_then(|def| weapon_at_with(db, def, slot, view.a1_specials.assimilated_for(unit))) else {
        return false;
    };
    let target = if terrain_artillery(w, rule) && let Target::Entity(id) = target {
        let Some(target) = view.unit(id).filter(|t| t.hull[0] > Fixed::ZERO && !t.flags.contains(UnitFlags::DYING)) else {
            return false;
        };
        if !view.visibility.is_empty() && !view.visible_to(u.owner).iter().any(|t| t.id == id) {
            return false;
        }
        Target::Point(target.pos)
    } else {
        target
    };
    // `special_order_approach`: a mobile craft closes in on a target out of reach.
    let closes_in = db.features().special_order_approach
        && db.unit(u.def).is_some_and(|def| EntityKind::of_def(def) == EntityKind::Craft && def.movement.max_speed > Fixed::ZERO)
        && !u.flags.contains(UnitFlags::ENGINES_OFF);
    match (rule.target, target) {
        (A2Target::Immediate, Target::None) => true,
        (A2Target::Point, Target::Point(at)) => closes_in || a1::in_range(u.pos, at, w.range),
        (A2Target::Entity, Target::Entity(id)) => view.unit(id).is_some_and(|t| {
            let relation = if u.owner == t.owner {
                Relation::Ally
            } else {
                view.player(u.owner)
                    .and_then(|p| p.relations.iter().find(|r| r.0 == t.owner))
                    .map_or(Relation::Neutral, |r| r.1)
            };
            t.hull[0] > Fixed::ZERO
                && t.progress.is_none_or(|p| p >= Fixed::ONE)
                && (!matches!(rule.effect, A2Effect::TractorBeam(_)) || (u.id != id
                    && (matches!(w.federation, Some(sta_content::FederationWeaponDef::OmegaTractor))
                        || t.flags.contains(UnitFlags::ENGINES_OFF)
                        || view.appearance.systems(id).and_then(|systems| systems[0]).is_some_and(|engines| !engines.enabled))))
                && (t.owner == u.owner || !t.flags.contains(UnitFlags::CLOAKED))
                && (view.visibility.is_empty()
                    || view
                        .visibility
                        .binary_search_by_key(&u.owner, |row| row.0)
                        .is_ok_and(|i| view.visibility[i].1.binary_search(&id).is_ok()))
                && db
                    .unit(t.def)
                    .is_some_and(|def| valid_def(w, def) && allowed(w, rule, def, relation, None))
                && (rule.effect.is_ram() || closes_in || if db.features().fire_reach_radii {
                    crate::combat::weapons::within_3d(u.pos, t.pos, w.range + crate::combat::weapons::reach_radii(db, u.def, t.def))
                } else {
                    a1::in_range(u.pos, t.pos, w.range)
                })
        }),
        _ => false,
    }
}

impl State {
    /// The rounds `follows_artillery` covers, ascending by number, at their place on tick `now`: straight from where they
    /// were fired to their point at the weapon's speed (read from the executable, static).
    pub(crate) fn artillery<'a>(&'a self, db: &'a ContentDb, now: Tick) -> impl Iterator<Item = Artillery> + 'a {
        self.shots.iter().filter_map(|shot| Some((shot, db.weapon(shot.weapon).filter(|w| w.ground_ordnance.is_some())?)))
            .zip(&self.rounds)
            .map(move |((shot, w), round)| {
                let way = Vec3 { x: shot.at.x - round.from.x, y: shot.at.y - round.from.y, z: shot.at.z - round.from.z };
                let length = (way.x * way.x + way.y * way.y + way.z * way.z).sqrt();
                let dir = if length > Fixed::ZERO {
                    Vec3 { x: way.x / length, y: way.y / length, z: way.z / length }
                } else {
                    Vec3::ZERO
                };
                let age = Fixed::from_int(now.saturating_sub(round.launched).min(i32::MAX as u64) as i32);
                let gone = (w.shot_speed / Fixed::from_int(TICK_HZ as i32) * age).min(length);
                let pos = Vec3 { x: round.from.x + dir.x * gone, y: round.from.y + dir.y * gone, z: round.from.z + dir.z * gone };
                Artillery { id: round.id, source: shot.source, owner: shot.owner, weapon: shot.weapon, pos, dir }
            })
    }

    /// The round `id` was shot down: it is gone without an explosion (read from the executable, static).
    pub(crate) fn intercept_artillery(&mut self, db: &ContentDb, id: u32) {
        let Ok(at) = self.rounds.binary_search_by_key(&id, |round| round.id) else { return };
        self.rounds.remove(at);
        if let Some((index, _)) = self.shots.iter().enumerate()
            .filter(|(_, shot)| db.weapon(shot.weapon).is_some_and(|w| w.ground_ordnance.is_some())).nth(at)
        {
            self.shots.remove(index);
        }
    }

    pub(crate) fn rounds(&self) -> &[Round] {
        &self.rounds
    }

    /// Takes the saved rounds: one for each artillery round in flight where the game follows them, ascending, numbered
    /// apart from the torpedoes `taken` up to `last`, and none fired after `now`.
    pub(crate) fn restore_rounds(&mut self, rounds: Vec<Round>, db: Option<&ContentDb>, now: Tick, last: u32, taken: impl Fn(u32) -> bool) -> Option<()> {
        let flying = db.filter(|db| follows_artillery(db.profile())).map_or(0, |db| {
            self.shots.iter().filter(|shot| db.weapon(shot.weapon).is_some_and(|w| w.ground_ordnance.is_some())).count()
        });
        let good = rounds.len() == flying && rounds.windows(2).all(|pair| pair[0].id < pair[1].id)
            && rounds.iter().all(|round| round.id != 0 && round.id <= last && round.launched <= now && !taken(round.id));
        good.then(|| self.rounds = rounds)
    }

    /// Set the cooldown of `id`'s special in `slot` to run until `until` (tests).
    #[cfg(test)]
    pub(crate) fn set_cooldown_for_test(&mut self, id: EntityId, slot: u8, until: Tick) {
        match self.cooling.binary_search_by_key(&(id, slot), |r| (r.0, r.1)) {
            Ok(i) => self.cooling[i].2 = until,
            Err(i) => self.cooling.insert(i, (id, slot, until)),
        }
    }

    /// Whether `id` runs a sustained beam from its special in `slot`.
    pub(crate) fn channel_running(&self, id: EntityId, slot: u8) -> bool {
        self.channels.iter().any(|c| c.source == id && c.slot == slot)
    }

    /// The specials switched on or running, as (unit, special slot): a self-destruct countdown, a
    /// regeneration, a speed boost or an area effect, a switched-on resource button, a sustained
    /// beam and a gate, projection or fusion. The special button shows them lit, and the
    /// computer's special-weapon choice reads them as specials in use
    /// ([`crate::Sim::special_in_use`]). A unit may be listed more than once.
    pub(crate) fn active_slots(&self, tick: Tick) -> impl Iterator<Item = (EntityId, u8)> + '_ {
        self.effects.iter().filter_map(move |e| match e.status {
            Status::Destruct(slot) | Status::Regenerate(slot) if e.until > tick => Some((e.target, slot)),
            Status::Stock(status) if e.until > tick => status.slot().map(|slot| (e.target, slot)),
            Status::Fleet(fleet_ops4::Status::ResourceOn(slot)) => Some((e.target, slot)),
            _ => None,
        })
        .chain(self.channels.iter().filter(move |c| c.until > tick).map(|c| (c.source, c.slot)))
        .chain(self.federation.active(tick))
    }

    /// Switch off the sustained beam `id` runs from its special in `slot`, if any.
    pub(crate) fn end_channel(&mut self, id: EntityId, slot: u8) {
        self.channels.retain(|c| c.source != id || c.slot != slot);
    }

    /// End the toggled-on specials of `id`: its switched-on auras and boosts and its sustained
    /// beams ([`crate::Sim::toggle_off_for_cloak`]).
    pub(crate) fn end_toggles(&mut self, id: EntityId) {
        self.effects.retain(|e| e.source != id || !matches!(e.status, Status::Stock(stock::Status::Aura(_) | stock::Status::Boost(_))));
        self.channels.retain(|c| c.source != id);
    }

    /// End the switched-on specials of `id` whose weapon sets `overrideSubSystem`: its boosts,
    /// auras and regeneration ([`super::weapon_hold`]).
    pub(super) fn drop_override_toggles(&mut self, db: &ContentDb, id: EntityId) {
        self.effects.retain(|e| e.source != id || e.target != id
            || !matches!(e.status, Status::Regenerate(_) | Status::Stock(stock::Status::Aura(_) | stock::Status::Boost(_)))
            || !db.weapon(e.weapon).is_some_and(super::weapon_hold::overrides));
    }

    /// The units some timed effect runs on, in the list's order; a unit may be listed twice.
    pub(super) fn affected(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.effects.iter().map(|e| e.target)
    }

    /// How many switched-on auras and boosts `id` runs ([`State::end_toggles`]' tests).
    #[cfg(test)]
    pub(crate) fn toggles_of(&self, id: EntityId) -> usize {
        self.effects.iter().filter(|e| e.source == id && matches!(e.status, Status::Stock(stock::Status::Aura(_) | stock::Status::Boost(_)))).count()
    }

    /// Self-destruct shockwaves still growing.
    #[cfg(test)]
    pub(crate) fn growing_blasts(&self) -> usize {
        self.blasts.len()
    }

    pub(super) fn assimilated(&self, id: EntityId) -> impl Iterator<Item = ContentKey> + '_ {
        self.effects.iter().filter_map(move |e| match e.status {
            Status::Stock(stock::Status::Assimilated(key)) | Status::Fleet(fleet_ops4::Status::ExtraWeapon(key))
                if e.target == id => Some(key),
            _ => None,
        })
    }

    pub(super) fn is_empty(&self) -> bool {
        self.cooling.is_empty()
            && self.shots.is_empty()
            && self.effects.is_empty()
            && self.blasts.is_empty()
            && self.channels.is_empty()
            && self.federation.is_empty()
    }

    pub(super) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() {
            return;
        }
        h.str("a2-specials-v2");
        let bytes = postcard::to_allocvec(self).expect("special state serializes");
        h.u64(bytes.len() as u64);
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            h.u64(u64::from_le_bytes(word));
        }
        // Absent without a round, so digests without any stay as they were.
        if !self.rounds.is_empty() {
            h.str("a2-artillery-rounds");
            h.u64(self.rounds.len() as u64);
            for round in &self.rounds {
                h.u64(u64::from(round.id));
                for part in [round.from.x, round.from.y, round.from.z] {
                    h.fixed(part);
                }
                h.u64(round.launched);
            }
        }
    }

    pub(crate) fn valid(&self, tick: Tick, units: &Entities, db: Option<&ContentDb>) -> bool {
        let by_slot = |id, slot| {
            let db = db?;
            weapon_at_with(db, db.unit(units.get(id)?.def)?, slot, self.assimilated(id))
        };
        let by_key = |weapon| db?.weapon(weapon)?.a2_special;
        self.federation.valid(tick, units, db) && self.cooling
            .windows(2)
            .all(|p| (p[0].0, p[0].1) < (p[1].0, p[1].1))
            && self
                .cooling
                .iter()
                .all(|&(id, slot, until)| until >= tick && by_slot(id, slot).is_some())
            && self.shots.iter().all(|s| {
                let artillery = db.and_then(|db| db.weapon(s.weapon)).is_some_and(crate::combat::weapons::regular_artillery);
                s.expires >= tick
                    && (artillery && s.target == EntityId::NONE || by_key(s.weapon)
                        .is_some_and(|w| match w.effect {
                            A2Effect::SelfDestruct(_) => false,
                            A2Effect::TranswarpDrive { .. } => s.source == s.target && units.contains(s.target),
                            A2Effect::FleetOps(rule) if matches!(rule.kind, sta_content::def::FleetSpecialKind::TerrainArtillery) =>
                                s.target == EntityId::NONE && db.and_then(|db| db.weapon(s.weapon)).is_some_and(|w| w.ground_ordnance.is_some()),
                            A2Effect::Stock(StockSpecial::GravityMine { .. } | StockSpecial::Field { .. }
                                | StockSpecial::Singularity { .. } | StockSpecial::NebulaFlux { .. } | StockSpecial::FluxWave { .. })
                                if s.target == EntityId(0) => true,
                            _ => units.contains(s.target),
                        }))
            })
            && self.channels.iter().all(|c| {
                c.until >= tick
                    && units.contains(c.target)
                    && c.source != c.target
                    && by_slot(c.source, c.slot).is_some_and(|(_, w, data)| {
                        w.key == c.weapon
                            && data.effect.sustained_beam()
                            && c.holding == matches!(data.effect, A2Effect::HoldingBeam { .. })
                    })
            })
            && self.blasts.iter().all(|blast| {
                blast.source != EntityId(0)
                    && (blast.def == ContentKey::NONE || !units.contains(blast.source))
                    && blast.reached >= Fixed::ZERO
                    && blast.radius > blast.reached
                    && db.is_some_and(|db| {
                        if blast.def == ContentKey::NONE {
                            db.weapon(blast.weapon).and_then(|w| w.ground_ordnance.as_ref()?.blast).is_some()
                        } else {
                            // A latinum freighter's or a mine array's blast has no weapon.
                            db.unit(blast.def).and_then(|def| def.self_destruct_blast).is_some()
                                && (blast.weapon == ContentKey::NONE
                                    || by_key(blast.weapon).is_some_and(|w| matches!(w.effect, A2Effect::SelfDestruct(_))))
                        }
                    })
            })
            && self.effects.iter().all(|e| {
                if let Status::Fleet(status) = e.status {
                    return units.contains(e.target) && e.until >= tick && fleet_ops4::valid(db, e.weapon, status)
                        && match status { fleet_ops4::Status::Ramming(target) => units.contains(target) && target != e.target, _ => true };
                }
                if e.source == EntityId::NONE && e.status == Status::Disable(Subsystem::Sensors)
                    && db.is_some_and(|db| db.nebula_sensor_holds() && db.unit(e.weapon).is_some_and(|unit| {
                        unit.nebula_effects.is_some_and(|effects| effects.disable_sensors)
                    }))
                {
                    return units.contains(e.target) && (tick..=tick.saturating_add(u64::from(TICK_HZ))).contains(&e.until);
                }
                if matches!(e.status, Status::Disable(_)) && db.and_then(|db| db.weapon(e.weapon)).is_some_and(|w| w.uni_ordnance.is_some()) {
                    return units.contains(e.target) && e.until >= tick;
                }
                // A Fleet Operations boarding party's capture invulnerability names the party's weapon.
                if e.status == Status::Remodulate && db.and_then(|db| db.weapon(e.weapon)).is_some_and(|w| w.uni_ordnance.is_some()) {
                    return units.contains(e.target) && e.until >= tick
                        && e.until <= tick.saturating_add(crate::combat::boarding::CAPTURE_INVULNERABLE);
                }
                if let Status::GiveView { team, from } = e.status {
                    return units.contains(e.target) && e.until >= tick && team != from && e.weapon == ContentKey::NONE
                        && e.until <= tick.saturating_add(crate::combat::boarding::CAPTURE_VIEW);
                }
                let Some(w) = by_key(e.weapon) else {
                    return false;
                };
                units.contains(e.target)
                    && e.until >= tick
                    && match (e.status, w.effect) {
                        (Status::Destruct(slot), A2Effect::SelfDestruct(_)) => {
                            by_slot(e.target, slot).is_some_and(|(_, w, _)| w.key == e.weapon)
                                && (e.until < Tick::MAX || e.source == e.target && units.get(e.target)
                                    .is_some_and(|u| u.flags.contains(UnitFlags::DYING)))
                        }
                        (Status::Regenerate(slot), A2Effect::Regeneration(_)) => {
                            by_slot(e.target, slot).is_some_and(|(_, w, _)| w.key == e.weapon)
                        }
                        (Status::Disable(Subsystem::Weapons), A2Effect::Myotron)
                        | (Status::Disable(Subsystem::Sensors), A2Effect::SensorJammer)
                        | (Status::Disable(Subsystem::LifeSupport), A2Effect::ContainmentBreach)
                        | (Status::Disable(_), A2Effect::Polaron)
                        | (Status::Drain, A2Effect::MicroDrain { .. })
                        | (Status::Remodulate, A2Effect::Remodulate)
                        | (Status::Chant, A2Effect::DeathChant { .. })
                        | (Status::Boarding { .. }, A2Effect::Commando(_)) => true,
                        (Status::Disable(Subsystem::Engines | Subsystem::Shields), A2Effect::FleetOps(sta_content::def::FleetSpecial {
                            kind: sta_content::def::FleetSpecialKind::Ram { .. }, ..
                        })) => true,
                        (Status::Disable(_), A2Effect::Stock(StockSpecial::FluxWave { .. }
                            | StockSpecial::Beam { effect: sta_content::stock_special::Beam::ShieldDisruptor
                                | sta_content::stock_special::Beam::PsionicDisruption
                                | sta_content::stock_special::Beam::TechAssimilation { .. }, .. })) => true,
                        (Status::Disable(Subsystem::Engines), A2Effect::Stock(StockSpecial::Field {
                            kind: sta_content::stock_special::FieldKind::Nebula, ..
                        })) => e.target == e.source,
                        (Status::Stock(status), A2Effect::Stock(effect)) => {
                            status.matches(effect)
                                && status.slot().is_none_or(|slot| by_slot(e.target, slot).is_some_and(|(_, w, _)| w.key == e.weapon))
                                && match status {
                                    stock::Status::Assimilated(key) => db.and_then(|db| db.weapon(key))
                                        .is_some_and(|w| w.assimilatable.is_some() && (w.a2_special.is_some() || w.a1_special.is_some())),
                                    stock::Status::Field { started } => started <= tick && e.until > started,
                                    _ => true,
                                }
                        }
                        _ => false,
                    }
            })
    }

    pub(crate) fn remove_entity(&mut self, id: EntityId) {
        self.cooling.retain(|r| r.0 != id);
        self.effects.retain(|e| e.target != id && e.status != Status::Fleet(fleet_ops4::Status::Ramming(id)));
        self.shots.retain(|s| s.target != id);
        self.channels.retain(|c| c.source != id && c.target != id);
    }

    /// Ends the drones' damage over time on `id` (`nebulaType` 3, #1740): the original's
    /// `KillTimedDamageEffects` flags every timed damage effect on the craft as finished.
    /// Returns whether one was ended.
    pub(crate) fn end_timed_damage(&mut self, id: EntityId) -> bool {
        let before = self.effects.len();
        self.effects.retain(|e| e.target != id || !matches!(e.status, Status::Stock(stock::Status::Drones)));
        self.effects.len() != before
    }

    fn record_effect(&mut self, effect: Effect) {
        if let Some(e) = self.effects.iter_mut().find(|e| {
            e.target == effect.target && e.status == effect.status && e.weapon == effect.weapon
        }) {
            e.until = e.until.max(effect.until);
        } else {
            self.effects.push(effect);
        }
    }

    pub(super) fn merge_view(&self, view: &mut a1::SpecialView, tick: Tick, db: Option<&ContentDb>) {
        if self.is_empty() {
            return;
        }
        view.cooling.extend(
            self.cooling
                .iter()
                .filter(|r| r.2 > tick)
                .map(|r| (r.0, r.1)),
        );
        view.cooling.sort_unstable();
        view.ready_at.extend(self.cooling.iter().filter(|r| r.2 > tick).copied());
        view.ready_at.sort_unstable();
        view.active.extend(self.active_slots(tick));
        view.assimilated.extend(self.effects.iter().filter_map(|e| match e.status {
            Status::Stock(stock::Status::Assimilated(key)) => Some((e.target, key)),
            Status::Fleet(fleet_ops4::Status::ExtraWeapon(key)) if e.until > tick => Some((e.target, key)),
            _ => None,
        }));
        view.scrambled.extend(self.effects.iter().filter_map(|e| match e.status {
            Status::Stock(stock::Status::Nanites(player)) if e.until > tick => {
                Some(super::a1::ScrambleView { player, until: e.until, weapon: e.weapon })
            }
            _ => None,
        }));
        if let Some(db) = db {
            view.romulan_spies.extend(self.effects.iter().filter_map(|e| {
                if e.until <= tick { return None; }
                match e.status {
                    Status::Fleet(fleet_ops4::Status::Spy(_)) => Some(e.target),
                    Status::Stock(stock::Status::Intel { .. })
                        if db.weapon(e.weapon)?.a2_special?.effect == A2Effect::Stock(StockSpecial::RomulanSpy) => Some(e.target),
                    _ => None,
                }
            }));
            view.romulan_spies.sort_unstable();
            view.romulan_spies.dedup();
            // The original's spy, clairvoyance and clairvoyant link all attach the same
            // line-of-sight effect (read from the executable, static).
            view.line_of_sight.extend(self.effects.iter().filter_map(|e| {
                (e.until > tick && matches!(e.status, Status::Fleet(fleet_ops4::Status::Spy(_)) | Status::Stock(stock::Status::Intel { .. })))
                    .then_some(e.target)
            }));
            view.line_of_sight.sort_unstable();
            view.line_of_sight.dedup();
            // A clairvoyant link's shield bubble shows on its target while the link runs (read from the executable,
            // static).
            view.statuses.extend(self.channels.iter().filter(|c| c.until > tick).filter(|c| {
                db.weapon(c.weapon).and_then(|w| w.a2_special).is_some_and(|s| matches!(s.effect,
                    A2Effect::Stock(StockSpecial::Beam { effect: sta_content::stock_special::Beam::ClairvoyantLink, .. })))
            }).map(|c| a1::StatusView { unit: c.target, kind: a1::StatusKind::ClairvoyantLink, until: None }));
        }
        // A remodulation's shield bubble: the original starts it only when no other remodulation runs on the object
        // and stops it with the effect that started it (read from the executable, static). Effects keep the order
        // they were recorded in, so the first running one per target is the oldest.
        let mut remodulated = std::collections::BTreeSet::new();
        view.statuses.extend(self.effects.iter()
            .filter(|e| e.status == Status::Remodulate && e.until > tick && remodulated.insert(e.target))
            .map(|e| a1::StatusView { unit: e.target, kind: a1::StatusKind::Remodulated, until: Some(e.until) }));
        view.statuses.sort_by_key(|s| (s.unit, s.kind));
        view.statuses.dedup();
        view.active.sort_unstable();
    }
}

impl Specials {
    pub(crate) fn holographic_team(&self, id: EntityId, now: Tick) -> Option<PlayerId> {
        self.a2.effects.iter().find_map(|effect| match effect.status {
            Status::Stock(stock::Status::Disguise { as_owner, .. }) if effect.target == id && effect.until > now => Some(as_owner),
            _ => None,
        })
    }

    #[cfg(test)]
    pub(crate) fn disguise_for_test(&mut self, id: EntityId, shown: PlayerId) {
        self.a2.record_effect(Effect {
            target: id, source: id, weapon: ContentKey(0), until: Tick::MAX,
            status: Status::Stock(stock::Status::Disguise { previous: shown, as_owner: shown }),
        });
    }

    #[cfg(test)]
    pub(crate) fn a2_cooling_rows(&mut self) -> &mut Vec<(EntityId, u8, Tick)> {
        &mut self.a2.cooling
    }

    /// [`Self::copy_preserved_a2`] for the specials Armada II shares with Armada I.
    pub(crate) fn copy_preserved_a1(&mut self, old: EntityId, new: EntityId, from: u8, to: u8) {
        self.a1.copy_wait(old, new, from, to);
    }

    /// Carries a special's recharge; an old special that is ready makes the new one ready.
    pub(crate) fn copy_preserved_a2(&mut self, old: EntityId, new: EntityId, from: u8, to: u8) {
        let until = self.a2.cooling.binary_search_by_key(&(old, from), |row| (row.0, row.1)).ok().map(|index| self.a2.cooling[index].2);
        match (self.a2.cooling.binary_search_by_key(&(new, to), |r| (r.0, r.1)), until) {
            (Ok(index), Some(until)) => self.a2.cooling[index].2 = until,
            (Err(index), Some(until)) => self.a2.cooling.insert(index, (new, to, until)),
            (Ok(index), None) => { self.a2.cooling.remove(index); }
            (Err(_), None) => {}
        }
    }
    /// The view's rows of the followed artillery rounds, whose target is [`EntityId::NONE`].
    pub(crate) fn artillery_rows(&self, db: &ContentDb, now: Tick) -> Vec<crate::view::ShotRow> {
        self.a2.artillery(db, now).map(|round| crate::view::ShotRow {
            id: round.id, shooter: round.source, weapon: round.weapon, target: EntityId::NONE, pos: round.pos,
            heading: (round.dir.x, round.dir.z), heading_y: round.dir.y,
        }).collect()
    }

    pub(crate) fn launch_stock_artillery(&mut self, tick: Tick, caster: &Entity, weapon: &WeaponDef, at: Vec3, id: Option<u32>) {
        let Some(round) = &weapon.ground_ordnance else { return };
        let step = weapon.shot_speed / Fixed::from_int(TICK_HZ as i32);
        if step <= Fixed::ZERO {
            return;
        }
        let (x, y, z) = (at.x - caster.pos.x, at.y - caster.pos.y, at.z - caster.pos.z);
        let distance = (x * x + y * y + z * z).sqrt().to_bits() as u64;
        let flight = distance / step.to_bits() as u64 + 1;
        if round.life == 0 || flight <= round.life {
            self.a2.shots.push(Shot { source: caster.id, owner: caster.owner, target: EntityId::NONE, weapon: weapon.key, at, expires: tick.saturating_add(flight), aim: EntityId::NONE });
            self.a2.rounds.extend(id.map(|id| Round { id, from: caster.pos, launched: tick }));
        }
    }

    pub(crate) fn hold_nebula_sensors(&mut self, target: EntityId, field: ContentKey, now: Tick) {
        // Both engines dispatch nebula system 6 to the one-second sensor disable.
        self.a2.record_effect(Effect {
            target,
            source: EntityId::NONE,
            weapon: field,
            status: Status::Disable(Subsystem::Sensors),
            until: now.saturating_add(u64::from(TICK_HZ)),
        });
    }

    /// `transferStats` under the Fleet Operations hooks: the timed disables running on `old`'s
    /// systems run on `new` for the time they have left (one `old` put on itself, such as a field
    /// weapon's hold on its own caster, is `new`'s own), for each system in `present` (bit `n` in
    /// [`crate::combat::damage::system`] order; the hooks copy a system's disable timer only onto
    /// a system the new craft has; read from the hooks, static).
    pub(crate) fn copy_timed_disables(&mut self, old: EntityId, new: EntityId, present: u8, now: Tick) {
        let copies: Vec<Effect> = self.a2.effects.iter()
            .filter(|e| e.target == old && e.until > now && matches!(e.status,
                Status::Disable(sub) if present & (1 << crate::combat::damage::system(sub)) != 0))
            .map(|e| Effect { target: new, source: if e.source == old { new } else { e.source }, ..*e })
            .collect();
        for effect in copies {
            self.a2.record_effect(effect);
        }
    }

    /// `transferStats` under the Fleet Operations hooks: a slowing effect on `old` is copied onto
    /// `new` with the time it has left, and the new craft's speed limit is the old one's in
    /// proportion to the two classes' speeds (read from the hooks, static). STA64's slow is a share
    /// of the class's own speed, so the same share gives that proportion.
    pub(crate) fn copy_slow(&mut self, old: EntityId, new: EntityId, now: Tick) {
        let copies: Vec<Effect> = self.a2.effects.iter()
            .filter(|e| e.target == old && e.until > now && matches!(e.status, Status::Stock(stock::Status::Slow(_))))
            .map(|e| Effect { target: new, source: if e.source == old { new } else { e.source }, ..*e })
            .collect();
        if copies.is_empty() {
            return;
        }
        self.a2.effects.retain(|e| e.target != new || !matches!(e.status, Status::Stock(stock::Status::Slow(_))));
        self.a2.effects.extend(copies);
    }

    /// `transferStats` under the Fleet Operations hooks: the other timed effects running on `old`
    /// run on `new` unscaled, for the time they have left (read from the hooks, static): a shared
    /// sight, a drain, a chant buff, an invulnerability or remodulation, a stasis hold, a
    /// sleeper's spy and a cloak-detection reveal. The hooks recreate only these kinds: a speed
    /// boost, a boarding party on its way aboard `old` and the hooks' repair effect end with it.
    /// Effects `old` cast on itself name `new` as their source. Cloak state, a ram and an extra
    /// weapon are no part of it (the cloak and the extra weapons have their own transfer, a ram
    /// names its target). Effects `old` cast on other units stay on them and run their time.
    /// Walked in the effect list's order and recorded one by one, so the result is deterministic.
    pub(crate) fn copy_timed_effects(&mut self, old: EntityId, new: EntityId, now: Tick) {
        let copies: Vec<Effect> = self.a2.effects.iter()
            .filter(|e| e.target == old && e.until > now && Self::carried_timed_effect(e.status))
            .map(|e| Effect { target: new, source: if e.source == old { new } else { e.source }, ..*e })
            .collect();
        for effect in copies {
            self.a2.record_effect(effect);
        }
        self.a1.copy_stasis(old, new, now);
    }

    /// The statuses [`Self::copy_timed_effects`] carries.
    fn carried_timed_effect(status: Status) -> bool {
        match status {
            Status::Drain | Status::Remodulate | Status::Chant => true,
            Status::Stock(status) => matches!(status, stock::Status::Intel { .. }),
            Status::Fleet(status) => matches!(status,
                fleet_ops4::Status::Drain { .. } | fleet_ops4::Status::Spy(_) | fleet_ops4::Status::Reveal),
            _ => false,
        }
    }

    /// A timed effect of the kind named `status` on `id` until `until` (tests).
    #[cfg(test)]
    pub(crate) fn hold_effect_for_test(&mut self, id: EntityId, status: &str, until: Tick) {
        let status = match status {
            "weapons" => Status::Disable(Subsystem::Weapons),
            "drain" => Status::Drain,
            "remodulate" => Status::Remodulate,
            "chant" => Status::Chant,
            "intel" => Status::Stock(stock::Status::Intel { observer: PlayerId(1), fleet: false }),
            "boost" => Status::Stock(stock::Status::Boost(0)),
            "fleet_drain" => Status::Fleet(fleet_ops4::Status::Drain { index: 0, per_second: Fixed::ONE }),
            "spy" => Status::Fleet(fleet_ops4::Status::Spy(PlayerId(1))),
            "reveal" => Status::Fleet(fleet_ops4::Status::Reveal),
            "boarding" => Status::Boarding { size: Fixed::ONE, team: PlayerId(1) },
            "fleet_boarding" => Status::Fleet(fleet_ops4::Status::Boarding { team: PlayerId(1), size: Fixed::ONE }),
            "repair" => Status::Fleet(fleet_ops4::Status::Repair),
            "view" => Status::GiveView { team: PlayerId(1), from: PlayerId(2) },
            other => panic!("unknown test effect {other}"),
        };
        self.a2.effects.push(Effect { target: id, source: id, weapon: ContentKey(0), status, until });
    }

    /// Name `source` as the caster of every effect on `target` (tests).
    #[cfg(test)]
    pub(crate) fn retag_effect_source_for_test(&mut self, target: EntityId, source: EntityId) {
        for e in self.a2.effects.iter_mut().filter(|e| e.target == target) {
            e.source = source;
        }
    }

    /// The remaining time of the effect `status` (as named by [`Self::hold_effect_for_test`]) on
    /// `id`, if any.
    #[cfg(test)]
    pub(crate) fn effect_left_for_test(&self, id: EntityId, status: &str, now: Tick) -> Option<Tick> {
        let mut probe = Self::default();
        probe.hold_effect_for_test(id, status, 0);
        let wanted = probe.a2.effects[0].status;
        self.a2.effects.iter().find(|e| e.target == id && e.status == wanted && e.until > now).map(|e| e.until - now)
    }

    /// A gravity slow of `id` to `fraction` of its speed (tests).
    #[cfg(test)]
    pub(crate) fn slow_for_test(&mut self, id: EntityId, fraction: Fixed) {
        self.a2.effects.push(Effect { target: id, source: id, weapon: ContentKey(0), status: Status::Stock(stock::Status::Slow(fraction)), until: Tick::MAX });
    }

    /// A timed disable of `sub` on `id` until `until` (tests).
    #[cfg(test)]
    pub(crate) fn hold_a2_for_test(&mut self, id: EntityId, sub: Subsystem, until: Tick) {
        self.a2.effects.push(Effect { target: id, source: id, weapon: ContentKey(0), status: Status::Disable(sub), until });
    }

    /// Hold the shields of `id` as Armada I's shield disruptor does.
    #[cfg(test)]
    pub(crate) fn hold_a1_shields_for_test(&mut self, id: EntityId, until: Tick) {
        self.a1.hold_shields_for_test(id, until);
    }

    /// End the timed switch-off of the engines of every craft `safe` names. A repulsion wave goes on
    /// pushing such a craft.
    pub(crate) fn free_engines(&mut self, safe: impl Fn(EntityId) -> bool) {
        for e in &mut self.a2.effects {
            if let Status::Stock(stock::Status::Drift { holds, .. }) = &mut e.status
                && *holds && safe(e.target)
            {
                *holds = false;
            }
        }
        self.a2.effects.retain(|e| e.status != Status::Disable(Subsystem::Engines) || !safe(e.target));
    }

    pub(crate) fn a2_held(&self, id: EntityId, sub: Subsystem, now: Tick) -> bool {
        self.a2
            .effects
            .iter()
            .any(|e| e.target == id && e.until > now
                && (e.status == Status::Disable(sub)
                    || sub == Subsystem::Weapons && e.status == Status::Fleet(fleet_ops4::Status::Repair)
                    || sub == Subsystem::Weapons && matches!(e.status, Status::Fleet(fleet_ops4::Status::Ramming(_)))
                    || sub == Subsystem::Shields && e.status == Status::Fleet(fleet_ops4::Status::CloakShield)
                    || sub == Subsystem::Engines && matches!(e.status, Status::Stock(stock::Status::Drift { holds: true, .. }))))
            || sub == Subsystem::Engines
                && self
                    .a2
                    .channels
                    .iter()
                    .any(|c| c.holding && c.target == id && c.until > now)
    }

    /// A starbase taken by fighting boarders: seat `team` sees what seat `from` sees until
    /// `until`, while the station stays `team`'s ([`Self::capture_views`]).
    pub(crate) fn give_capture_view(&mut self, station: EntityId, source: EntityId, team: PlayerId, from: PlayerId, until: Tick) {
        self.a2.effects.push(Effect { target: station, source, weapon: ContentKey::NONE, status: Status::GiveView { team, from }, until });
    }

    /// The running capture views as `(seat that sees, seat whose sight it shares)`: one way only,
    /// and only while the station is still the capturing seat's (read from the executable,
    /// static: the effect ends on its first update after the station changed hands).
    pub(crate) fn capture_views<'a>(&'a self, units: &'a Entities, now: Tick) -> impl Iterator<Item = (PlayerId, PlayerId)> + 'a {
        self.a2.effects.iter().filter_map(move |e| match e.status {
            Status::GiveView { team, from } if e.until > now && units.get(e.target).is_some_and(|u| u.owner == team) => Some((team, from)),
            _ => None,
        })
    }

    /// The Fleet Operations hooks' capture invulnerability on `target` for `ticks`, shown with the
    /// remodulation bubble: none when a remodulation-type invulnerability already runs on it,
    /// which keeps its own time (read from the executable and the hooks, static). Returns
    /// whether it was given.
    pub(crate) fn capture_invulnerability(&mut self, target: EntityId, source: EntityId, weapon: ContentKey, now: Tick, ticks: Tick) -> bool {
        if self.a2_invulnerable(target, now) {
            return false;
        }
        self.a2.effects.push(Effect { target, source, weapon, status: Status::Remodulate, until: now.saturating_add(ticks) });
        true
    }

    pub(crate) fn a2_invulnerable(&self, id: EntityId, now: Tick) -> bool {
        self.a2
            .effects
            .iter()
            .any(|e| e.target == id && e.status == Status::Remodulate && e.until > now)
    }

    pub(crate) fn a2_disabled_units(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.a2
            .effects
            .iter()
            .filter_map(|e| matches!(e.status, Status::Disable(_) | Status::Stock(stock::Status::Drift { holds: true, .. })).then_some(e.target))
            .chain(
                self.a2
                    .channels
                    .iter()
                    .filter(|c| c.holding)
                    .map(|c| c.target),
            )
    }

    pub(crate) fn a2_chant(&self, db: &ContentDb, id: EntityId, tick: Tick) -> Option<A2Effect> {
        let e = self
            .a2
            .effects
            .iter()
            .find(|e| e.target == id && e.status == Status::Chant && e.until > tick)?;
        Some(db.weapon(e.weapon)?.a2_special?.effect)
    }

    pub(crate) fn effect_view(
        &self,
        tick: Tick,
        units: &Entities,
        db: Option<&ContentDb>,
        subsystems: &crate::combat::damage::Subsystems,
    ) -> a1::SpecialView {
        let mut view = self.a1.view(tick, units, db);
        self.a2.merge_view(&mut view, tick, db);
        if let Some(db) = db {
            if db.profile() == Profile::Sta1Classic && !db.rules().legacy_a1_cloaked_specials() || db.profile().is_armada2() {
                view.cloak_weapon_holds = self.muted.iter().filter_map(|(id, _)| {
                    let def = db.unit(units.get(id)?.def)?;
                    (self.cloak_only_weapon_hold(db, id, def, subsystems) && !self.a2_held(id, Subsystem::Weapons, tick))
                        .then_some(id)
                }).collect();
            }
            view.ready_at.extend(self.recloak_ready(db, units, tick));
            view.ready_at.sort_unstable();
            view.cloak_fire_open = self.cloak.iter().map(|(id, _)| id)
                .filter(|&id| units.get(id).is_some_and(|unit| self.cloak_fire_open(db, unit)))
                .collect();
            let mut exits = std::collections::BTreeMap::new();
            let mut entries = std::collections::BTreeMap::new();
            for (source, slot, [entry, exit]) in self.a2.federation.gate_sources(tick) {
                let effect = units.get(source).and_then(|unit| db.unit(unit.def)).and_then(|def| {
                    weapon_at(db, def, slot).map(|(_, _, rule)| rule.effect)
                });
                if effect == Some(A2Effect::TranswarpGate) && units.contains(exit) {
                    exits.insert(source, exit);
                }
                if effect == Some(A2Effect::TranswarpGate) && units.contains(entry) {
                    entries.insert(source, entry);
                }
            }
            view.transwarp_exits.extend(exits);
            view.transwarp_entries.extend(entries);
        }
        view
    }
}

impl Sim {
    /// Armada II family: a special weapon starts on the initial reload every weapon is made with, so a new
    /// craft's special does not fire before it has run out: a random share of `shotDelay`, or what
    /// `initialShotDelayModifier` says in Fleet Operations 4 and Roots (read from the executables and the hooks,
    /// static; a special launcher and Roots' modifier measured). Copies the initial reloads drawn since the last
    /// call to where a special and a replacement weapon keep their wait.
    pub(crate) fn seed_first_waits(&mut self, db: &ContentDb) {
        let waits = self.weapons.take_first_waits();
        if !super::rules::weapon_start(db.profile()).specials_wait {
            return;
        }
        for (id, mount, until) in waits {
            let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) else { continue };
            let Some((slot, kind)) = specials_indexed(db, def).enumerate()
                .find_map(|(slot, (index, kind, _))| (index == mount).then_some((slot, kind))) else { continue };
            match kind {
                SpecialKind::A2(_) => {
                    let Ok(slot) = u8::try_from(slot) else { continue };
                    if let Err(i) = self.specials.a2.cooling.binary_search_by_key(&(id, slot), |r| (r.0, r.1)) {
                        self.specials.a2.cooling.insert(i, (id, slot, until));
                    }
                }
                // A passive detector is never fired.
                SpecialKind::A1(sta_content::A1SpecialKind::DetectCloak) => {}
                SpecialKind::A1(_) => {
                    let Ok(slot) = u8::try_from(slot) else { continue };
                    self.specials.a1.seed_wait(id, slot, until);
                }
                SpecialKind::Replace => self.replacements.seed_wait(id, mount, until),
                // These read the mount itself, or have no shot timer: a resource weapon works by its own clock.
                SpecialKind::Cloak | SpecialKind::PointDefence | SpecialKind::Resource => {}
            }
        }
    }

    /// Make the weapons of `id` now when an order or a carried weapon state meets it before its first weapon
    /// update, so that its specials' first waits count at once.
    pub(crate) fn make_first_waits(&mut self, db: &ContentDb, id: EntityId) {
        if !super::rules::weapon_start(db.profile()).specials_wait {
            return;
        }
        let Some(def) = self.units.get(id).filter(|u| !u.is_unfinished()).and_then(|u| db.unit(u.def)) else { return };
        self.weapons.init_mounts(self.clock, db, id, def, &mut self.rng);
        self.seed_first_waits(db);
    }

    /// Whether the weapon trigger itself lets `caster` fire `weapon`: its weapons are not switched off or
    /// held (unless the weapon bypasses that), and a cloak lets it fire.
    pub(super) fn trigger_allows(&self, db: &ContentDb, caster: &Entity, def: &UnitDef, weapon: &WeaponDef, dip: Diplomacy<'_>) -> bool {
        let id = caster.id;
        let bypass = super::weapon_hold::overrides(weapon);
        let enabled = !caster.flags.contains(UnitFlags::WEAPONS_OFF)
            || super::passes_cloak_hold(db, weapon) && self.specials.cloak_only_weapon_hold(db, id, def, &self.subsystems);
        (bypass || enabled && !self.specials.a2_held(id, Subsystem::Weapons, self.clock))
            && super::cloak_lets_special(caster.flags, weapon, || self.specials.cloak_fire_open(db, caster)
                || self.specials.enhanced_by_cloak_aura(db, &self.units, self.clock, dip, caster))
    }

    fn ready_a2_cast(&self, db: &ContentDb, caster: &Entity, def: &UnitDef, weapon: &WeaponDef, cooldown: Result<usize, usize>, dip: Diplomacy<'_>) -> bool {
        let id = caster.id;
        self.trigger_allows(db, caster, def, weapon, dip)
            && !self.specials.stasis(id, self.clock)
            && !self.specials.is_gemini(id)
            && !cooldown.is_ok_and(|i| self.specials.a2.cooling[i].2 > self.clock)
            && (self.specials.assimilated(id).any(|key| key == weapon.key)
                || a1::researched_in_world(db, &self.units, dip, caster, weapon))
            && !tech_beam_full(weapon, def, self.specials.assimilated(id).count())
            && self.specials.energy_of(id).unwrap_or(def.special_energy_max) >= weapon.energy_cost
    }

    pub(super) fn ready_automatic_a2(&self, db: &ContentDb, caster: &Entity, def: &UnitDef, weapon: &WeaponDef, slot: u8) -> bool {
        let cooldown = self.specials.a2.cooling.binary_search_by_key(&(caster.id, slot), |entry| (entry.0, entry.1));
        !self.specials.a2.channels.iter().any(|channel| channel.source == caster.id && channel.slot == slot)
            && !self.specials.a2.effects.iter().any(|effect| {
                effect.target == caster.id && effect.status == Status::Regenerate(slot) && effect.until > self.clock
            })
            && self.ready_a2_cast(db, caster, def, weapon, cooldown, Diplomacy::new(&self.players, &self.relations))
            && self.weapons.ammunition.affordable(caster, def, weapon.ammunition_cost) > 0
            && self.computer_cloak_allows(db, caster.id, weapon)
    }

    /// Whether the computer's own choice of a special may take `weapon` as far as the cloak goes: in the Armada II
    /// family only a `cloakEnable` one in every cloak state, an enhancer or not (read from the executable, static).
    pub(super) fn computer_cloak_allows(&self, db: &ContentDb, id: EntityId, weapon: &WeaponDef) -> bool {
        !super::rules::special_gate(db.profile()).one_trigger || self.specials.cloak_state(id).is_none() || weapon.base.cloak_enable == Some(true)
    }

    /// `special_order_approach` (#1769; measured on stock Armada II through the order path): a
    /// player's special ordered at a unit or a point beyond its reach is kept, and the craft
    /// closes in to fire it. True when the order may be held ([`Sim::a2_special_hold_valid`]),
    /// the cast is ready now and only the distance stands in the way.
    pub(crate) fn a2_special_wants_approach(&self, db: &ContentDb, player: PlayerId, id: EntityId, slot: u8, target: Target) -> bool {
        if !self.a2_special_hold_valid(db, player, id, slot, target) {
            return false;
        }
        let (Some(caster), dip) = (self.units.get(id), Diplomacy::new(&self.players, &self.relations)) else { return false };
        let Some(def) = db.unit(caster.def) else { return false };
        let Some((_, w, _)) = weapon_at_with(db, def, slot, self.specials.assimilated(id)) else { return false };
        let cooldown = self.specials.a2.cooling.binary_search_by_key(&(id, slot), |r| (r.0, r.1));
        self.ready_a2_cast(db, caster, def, w, cooldown, dip)
            && self.weapons.ammunition.affordable(caster, def, w.ammunition_cost) > 0
            && !self.a2_special_in_reach(db, id, slot, target)
    }

    /// Armada II family: whether an order of `id`'s special in `slot` at `target` meets the
    /// special switched on: a `toggle` special that needs a target, running a sustained beam or
    /// a hologram projection, ordered at a target (the same one or another). The engine then
    /// switches it off; its switch-off and the new shot land in the same weapon update and
    /// cancel out (the special-attack handler and the weapon's trigger; read from the
    /// executable, static). Out of reach the order is held whether or not the switch-off took
    /// or the special is ready, and triggers the special once on arrival
    /// ([`Sim::a2_special_hold_valid`], `orders::a1_special_attack`). An open gate
    /// (`wormholegen`) whose weapon sets `needTarget = 1` takes the same path: the switch-off
    /// closes the gate (its closing is not timed, and in reach the new point is not used); out of
    /// reach the craft closes in and triggers the gate once on arrival, which opens it at the new
    /// point only when it is ready and paid for (read from the executable, static). With
    /// `needTarget = 0` the engine ignores the repeat, as STA64's refusal does; a gate weapon that
    /// leaves the key out takes the class's own default, which is not read, so STA64 keeps
    /// refusing (INTERIM). A running fusion ordered at a target again keeps being refused
    /// (INTERIM: the engine flips it off). Native refuses such an order for every special.
    pub(crate) fn a2_toggle_refire(&self, db: &ContentDb, id: EntityId, slot: u8, target: Target) -> bool {
        if !db.profile().is_armada2() || target == Target::None {
            return false;
        }
        let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) else { return false };
        let Some((_, w, rule)) = weapon_at_with(db, def, slot, self.specials.assimilated(id)) else { return false };
        let federation = &self.specials.a2.federation;
        w.toggle && rule.target != A2Target::Immediate
            && (self.specials.a2.channel_running(id, slot) || federation.projects(id, slot)
                || w.base.need_target == Some(true) && rule.effect == A2Effect::TranswarpGate
                    && federation.holds_gate(id, slot))
    }

    /// Armada II family: whether the weapon's own update drops a switch-off order for `id`'s
    /// running special `w` in `slot`. A sustained-beam or area-effect weapon class (`toggleweapon`,
    /// `areacannon`, `areamissile`) ignores it while the shot timer its switch-on reloaded still
    /// runs; the order is spent all the same. Switching off does not reload the timer, so once it
    /// has run out a switch-off acts at once. Cloaks, reflection, regeneration, speed boost,
    /// point defence, holograms, fusion and self-destruct act on the order at once (read from the
    /// executable, static; the Fleet Operations hooks and the Roots engine leave the test as it
    /// is, static; `areamissile` is STA64's reading of the class label). STA64's shot timer is the
    /// special's cooldown row.
    pub(crate) fn a2_switch_off_dropped(&self, db: &ContentDb, id: EntityId, slot: u8, w: &WeaponDef) -> bool {
        db.profile().is_armada2()
            && matches!(w.class.0.as_str(), "toggleweapon" | "areacannon" | "areamissile")
            && self.specials.a2.cooling.binary_search_by_key(&(id, slot), |r| (r.0, r.1))
                .is_ok_and(|i| self.specials.a2.cooling[i].2 > self.clock)
    }

    /// Armada II family: whether `id`'s special in `slot` would be triggered but lacks what its
    /// own update asks: the trigger lets it fire (weapons on and not held, no cloak in the way),
    /// and its cooldown still runs, or it lacks special energy or ammunition.
    /// The order path asks none of these, so a held order that comes in reach is spent whether
    /// or not they allow the shot (read from the executable, static; see
    /// `orders::a1_special_attack`).
    pub(crate) fn a2_special_unready(&self, db: &ContentDb, id: EntityId, slot: u8) -> bool {
        let Some(caster) = self.units.get(id) else { return false };
        let Some(def) = db.unit(caster.def) else { return false };
        let Some((_, w, _)) = weapon_at_with(db, def, slot, self.specials.assimilated(id)) else { return false };
        // The trigger's own refusals (weapons off or held, a cloak that does not let it fire) keep the order.
        self.trigger_allows(db, caster, def, w, Diplomacy::new(&self.players, &self.relations))
            && (self.specials.a2.cooling.binary_search_by_key(&(id, slot), |r| (r.0, r.1))
            .is_ok_and(|i| self.specials.a2.cooling[i].2 > self.clock)
            || self.specials.energy_of(id).unwrap_or(def.special_energy_max) < w.energy_cost
            || self.weapons.ammunition.affordable(caster, def, w.ammunition_cost) == 0)
    }

    /// The view's flown shots, ascending by number: the torpedoes and the followed artillery rounds.
    pub(crate) fn shot_rows(&self) -> Vec<crate::view::ShotRow> {
        let mut rows = self.weapons.shot_rows();
        if let Some(db) = self.content.as_deref().filter(|_| !self.specials.a2.rounds.is_empty()) {
            rows.extend(self.specials.artillery_rows(db, self.clock));
            rows.sort_unstable_by_key(|row| row.id);
        }
        rows
    }

    /// Whether a held special order of `id` stands: a mobile craft of `player` (or, for an order
    /// that is no computer player's, any craft or station already in reach) whose special in
    /// `slot` may close in (not a self-destruct, a regeneration or a running channel), and a target
    /// it may take. A ram, a transwarp drive and a terrain artillery weapon follow the same rule; the
    /// artillery's pick of a unit is the place that unit is at (read from the executables and the
    /// hooks, static). Energy, ammunition and cooldown are not asked here: a held order that comes in reach without them is spent
    /// ([`Sim::a2_special_unready`]). A running toggled channel ordered at a target again
    /// ([`Sim::a2_toggle_refire`]) may close in: its switch-off was dropped by the shot timer, and
    /// the order path keeps the order until it is in reach (read from the executable, static).
    pub(crate) fn a2_special_hold_valid(&self, db: &ContentDb, player: PlayerId, id: EntityId, slot: u8, target: Target) -> bool {
        if !db.features().special_order_approach || !player.is_player() {
            return false;
        }
        // A craft that cannot close in (a station, engines off) keeps a player's order only in reach.
        let Some(caster) = self.units.get(id).filter(|u| u.owner == player && u.hull[0] > Fixed::ZERO && !u.is_unfinished()
            && (u.kind == EntityKind::Craft && u.mobile()
                || matches!(u.kind, EntityKind::Craft | EntityKind::Station) && !self.ai_seats.contains(&player)
                    && self.a2_special_in_reach(db, id, slot, target))) else { return false };
        let Some(def) = db.unit(caster.def) else { return false };
        let Some((_, w, rule)) = weapon_at_with(db, def, slot, self.specials.assimilated(id)) else { return false };
        if w.range <= Fixed::ZERO
            || matches!(rule.effect, A2Effect::SelfDestruct(_) | A2Effect::Regeneration(_))
            || self.specials.a2.channels.iter().any(|c| c.source == id && c.slot == slot)
                && !self.a2_toggle_refire(db, id, slot, target)
        {
            return false;
        }
        let dip = Diplomacy::new(&self.players, &self.relations);
        let target = match target {
            Target::Entity(t) if terrain_artillery(w, rule) => {
                let Some(t) = self.units.get(t).filter(|t| t.hull[0] > Fixed::ZERO && !t.flags.contains(UnitFlags::DYING)
                    && (t.owner == player || !t.flags.contains(UnitFlags::CLOAKED))) else { return false };
                Target::Point(t.pos)
            }
            target => target,
        };
        match (rule.target, target) {
            (A2Target::Entity, Target::Entity(t)) => self.units.get(t)
                .is_some_and(|t| target_ok(db, w, rule, caster, t, dip, None, None) && !self.assimilation_refused(rule, t.id)),
            (A2Target::Point, Target::Point(at)) => self.bounds.is_none_or(|(min, max)| at.x >= min.x && at.x <= max.x && at.z >= min.z && at.z <= max.z),
            _ => false,
        }
    }

    /// A player's special order the cast refused, to a craft that may use the weapon but cannot
    /// fire it now (Armada II family; read from the executables, static: neither the press nor
    /// the order asks recharge, special energy, switched-off weapons or a cloak). True when the
    /// craft takes the order.
    ///
    /// - A special without a target gets one try and no order is stored, so nothing waits: it
    ///   drops the craft's warp unless the weapon sets `warpEnable`; a weapon that is recharging
    ///   or short of energy or ammunition fires no shot and spends nothing, but its
    ///   `regularWeaponDelay` still holds the regular weapons. With the weapons off, or under a
    ///   cloak that does not let the weapon fire, the try does nothing more.
    /// - A special with a target replaces the craft's orders and is held
    ///   ([`Sim::hold_a2_special`]): the craft closes in; in reach a recharging or short weapon
    ///   spends the order without a shot, while weapons that are off keep it, tried again every
    ///   tick, until another order, a stop or the target's loss ends it.
    ///
    /// Computer players fire their specials by their own rule, which asks readiness first, and
    /// scripts keep theirs: neither gives such an order. A weapon with a multi-ship requirement
    /// goes another way in the original and is left out.
    pub(crate) fn take_unready_a2_special(&mut self, db: &ContentDb, (player, seq): (PlayerId, u32), id: EntityId, slot: u8, target: Target) -> bool {
        if !db.features().special_order_approach || !player.is_player() || self.ai_seats.contains(&player) {
            return false;
        }
        let Some(caster) = self.units.get(id).filter(|u| u.owner == player && u.hull[0] > Fixed::ZERO && !u.is_unfinished()).cloned() else { return false };
        let Some(def) = db.unit(caster.def) else { return false };
        let Some((_, w, rule)) = weapon_at_with(db, def, slot, self.specials.assimilated(id)) else { return false };
        let dip = Diplomacy::new(&self.players, &self.relations);
        let may_use = !w.multi_ship
            && !self.specials.stasis(id, self.clock)
            && !self.specials.is_gemini(id)
            && !tech_beam_full(w, def, self.specials.assimilated(id).count())
            && (self.specials.assimilated(id).any(|key| key == w.key) || a1::researched_in_world(db, &self.units, dip, &caster, w));
        let unready = self.a2_special_unready(db, id, slot);
        let refused = self.a2_special_refuses(db, id, slot, target);
        if !may_use || !refused && !unready && self.trigger_allows(db, &caster, def, w, dip) && self.a2_special_in_reach(db, id, slot, target) {
            return false;
        }
        if target != Target::None {
            return self.a2_special_hold_valid(db, player, id, slot, target);
        }
        if rule.target != A2Target::Immediate {
            return false;
        }
        if w.base.warp_enable != Some(true) && (self.approach_warp.contains(id) || self.scripted.is_warp(id)) {
            self.apply_command(&crate::command::Command {
                player, seq, kind: crate::command::CommandKind::Order(crate::command::Order::Stop { units: vec![id] }),
            });
        }
        if unready {
            self.hold_regular_weapons(db, &caster, def, w);
        }
        true
    }

    /// The `regularWeaponDelay` of `id`'s special in `slot` when its order is spent without a
    /// shot: the engine applies it as the trigger takes the order, before the weapon's own update
    /// drops the shot (read from the executable, static).
    pub(crate) fn delay_for_unfired_special(&mut self, db: &ContentDb, id: EntityId, slot: u8) {
        let Some(caster) = self.units.get(id).cloned() else { return };
        let Some(def) = db.unit(caster.def) else { return };
        let Some((_, w, _)) = weapon_at_with(db, def, slot, self.specials.assimilated(id)) else { return };
        self.hold_regular_weapons(db, &caster, def, w);
    }

    /// Whether `target` is within the reach of `id`'s special in `slot` (see [`special_in_reach`]).
    pub(crate) fn a2_special_in_reach(&self, db: &ContentDb, id: EntityId, slot: u8, target: Target) -> bool {
        let Some(caster) = self.units.get(id) else { return false };
        let Some((_, w, rule)) = db.unit(caster.def).and_then(|def| weapon_at_with(db, def, slot, self.specials.assimilated(id))) else { return false };
        match target {
            // The artillery fires at the unit's place, as at any point.
            Target::Entity(t) if terrain_artillery(w, rule) => self.units.get(t).is_some_and(|t| a1::in_range(caster.pos, t.pos, w.range)),
            Target::Entity(t) => self.units.get(t).is_some_and(|t| special_in_reach(db, caster, t, w.range)),
            Target::Point(at) => a1::in_range(caster.pos, at, w.range),
            Target::None => true,
        }
    }

    /// Whether the `validTargets` of `id`'s special in `slot` keeps it from firing at `target`. The engine's
    /// special shot asks it first and leaves the order standing: the order is accepted, the craft closes in and
    /// does not fire until another order or the target's loss ends it (read from the hooks and the executable,
    /// static).
    pub(crate) fn a2_special_refuses(&self, db: &ContentDb, id: EntityId, slot: u8, target: Target) -> bool {
        let Target::Entity(target) = target else { return false };
        let weapon = self.units.get(id).and_then(|u| db.unit(u.def))
            .and_then(|def| weapon_at_with(db, def, slot, self.specials.assimilated(id)));
        let Some(((_, w, _), t)) = weapon.zip(self.units.get(target)) else { return false };
        !crate::combat::hit_roll::valid_target(db, w, t)
    }

    pub(crate) fn order_a2_special(
        &mut self,
        db: &ContentDb,
        player: PlayerId,
        id: EntityId,
        slot: u8,
        target: Target,
    ) -> Option<bool> {
        let caster = self.units.get(id)?.clone();
        let def = db.unit(caster.def)?;
        let (mount, w, rule) = weapon_at_with(db, def, slot, self.specials.assimilated(id))?;
        debug_assert_eq!(SpecialKind::of(w), Some(SpecialKind::A2(rule.target)));
        if (player.is_player() && caster.owner != player)
            || caster.hull[0] <= Fixed::ZERO
            || caster.is_unfinished()
        {
            return Some(false);
        }
        self.make_first_waits(db, id);
        if self.a2_special_refuses(db, id, slot, target) {
            return Some(false);
        }
        // CannonImp stores the selected entity's world position at firing
        // and clears its entity target before creating the position ordnance.
        let target = if terrain_artillery(w, rule) && let Target::Entity(id) = target {
            let Some(target) = self.units.get(id).filter(|t| t.hull[0] > Fixed::ZERO && !t.flags.contains(UnitFlags::DYING)) else {
                return Some(false);
            };
            if player.is_player() && !self.players.is_empty() {
                let shared = crate::sensors::compute_memo(
                    &mut self.nav.sight, &self.units, Some(db), Diplomacy::new(&self.players, &self.relations),
                    &self.specials, &self.subsystems, self.clock,
                ).shared;
                if self.wormhole_transit.is_stuffed(id)
                    || db.unit(target.def).is_some_and(EntityKind::hidden)
                    || !shared.iter().any(|(owner, ids)| *owner == player && ids.binary_search(&id).is_ok())
                {
                    return Some(false);
                }
            }
            Target::Point(target.pos)
        } else {
            target
        };
        // An active toggled special that needs a target, ordered at a target again, is switched
        // off ([`Sim::a2_toggle_refire`]): in reach the order ends there, counted as fired; out of
        // reach the craft closes in and fires anew on arrival.
        // A beam whose shot timer still runs drops the switch-off ([`Sim::a2_switch_off_dropped`]).
        // In reach the switch-off goes through the weapon's trigger first: weapons switched off or
        // held, or a cloak that does not let the weapon fire, refuse it and the order is kept
        // (read from the executable, static).
        if self.a2_toggle_refire(db, id, slot, target) {
            let in_reach = self.a2_special_in_reach(db, id, slot, target);
            if in_reach && !self.trigger_allows(db, &caster, def, w, Diplomacy::new(&self.players, &self.relations)) {
                return Some(false);
            }
            if !self.a2_switch_off_dropped(db, id, slot, w) {
                self.specials.a2.channels.retain(|c| (c.source, c.slot) != (id, slot));
            }
            let _ = self.cancel_federation(id, slot, Target::None);
            if in_reach {
                return Some(true);
            }
        }
        if let Some(result) = self.cancel_federation(id, slot, target) {
            return Some(result);
        }
        // A repeated order with no target switches an active weapon off when its `toggle` is set (the
        // engine's special-attack handler; the regeneration, speed-boost and area-effect classes force it on;
        // read from the executable, static). A self-destruct's class leaves `toggle` off, yet a second order
        // cancels its countdown (measured on the original).
        let toggle = match rule.effect {
            A2Effect::SelfDestruct(_) => Some(Status::Destruct(slot)),
            A2Effect::Regeneration(_) => Some(Status::Regenerate(slot)),
            _ => None,
        };
        let switches_off = w.toggle || matches!(rule.effect, A2Effect::SelfDestruct(_));
        if switches_off
            && target == Target::None
            && let Some(index) = self.specials.a2.effects.iter().position(|e| e.target == id && e.status.toggled_slot() == Some(slot))
        {
            if !self.a2_switch_off_dropped(db, id, slot, w) {
                self.specials.a2.effects.remove(index);
            }
            return Some(true);
        }
        if let Some(index) = self
            .specials
            .a2
            .channels
            .iter()
            .position(|c| c.source == id && c.slot == slot)
        {
            if target == Target::None {
                if !self.a2_switch_off_dropped(db, id, slot, w) {
                    self.specials.a2.channels.remove(index);
                }
                return Some(true);
            }
            return Some(false);
        }
        let dip = Diplomacy::new(&self.players, &self.relations);
        let cooldown = self
            .specials
            .a2
            .cooling
            .binary_search_by_key(&(id, slot), |r| (r.0, r.1));
        if !self.ready_a2_cast(db, &caster, def, w, cooldown, dip) {
            return Some(false);
        }
        let at = match (rule.target, target) {
            (A2Target::Immediate, Target::None) => caster.pos,
            (A2Target::Entity, Target::Entity(target)) => {
                let Some(t) = self
                    .units
                    .get(target)
                    .filter(|t| target_ok(db, w, rule, &caster, t, dip, None, self.mine_cast.then(|| self.perceived_owner(t.id)).flatten())
                        && (rule.effect.is_ram() || special_in_reach(db, &caster, t, w.range))
                        && !self.assimilation_refused(rule, t.id))
                else {
                    return Some(false);
                };
                t.pos
            }
            (A2Target::Point, Target::Point(at))
                if a1::in_range(caster.pos, at, w.range)
                    && (super::authored_a1_gate_exit(db, player, w) || self.bounds.is_none_or(|(min, max)| {
                        at.x >= min.x && at.x <= max.x && at.z >= min.z && at.z <= max.z
                    })) =>
            {
                at
            }
            _ => return Some(false),
        };
        let shots = self.weapons.ammunition.affordable(&caster, def, w.ammunition_cost);
        if shots == 0 || db.rules().custom_fire_arcs()
            && w.custom_arc.is_some_and(|arc| !arc.allows(caster.heading, caster.pos, at))
        {
            return Some(false);
        }
        if matches!(rule.effect, A2Effect::SelfDestruct(_))
            && !matches!(caster.kind, EntityKind::Craft | EntityKind::Station)
        {
            return Some(false);
        }
        if let A2Effect::TranswarpDrive { initial } = rule.effect {
            // A launcher with `targetLocation` clear fires the drive at an object ([`drive_follows_object`],
            // [`drive_jumps_to_origin`]); shipped data sets it on every launcher.
            let (at, aim) = match target {
                Target::Point(_) => (at, EntityId::NONE),
                Target::Entity(object) if drive_follows_object(db.profile()) => (at, object),
                Target::Entity(_) if drive_jumps_to_origin(db.profile()) => (crate::boundary::keep_on_map(Vec3::ZERO, self.bounds, Fixed::ZERO), EntityId::NONE),
                _ => return Some(false),
            };
            if caster.kind != EntityKind::Craft
                || self.specials.a2.shots.iter().any(|s| s.source == id && s.target == id && s.weapon == w.key)
            {
                return Some(false);
            }
            self.charge_a2_special(db, &caster, def, w, slot, cooldown);
            // The drive is placed `initialDistance` ahead of the caster's nose and the caster is ordered there until
            // the jump stops it (Armada II family, read from the executables, static). With none that is a move to its
            // own place, which STA64 gives as a stop; Armada I and Native read none (content). "Ahead" is along the
            // caster's 3-D front, so a pitched craft is sent up or down its nose (executable, static).
            // A move the caster cannot take (engines out, an order it refuses) leaves the stop.
            let moved = initial != Fixed::ZERO && {
                let nose = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: initial };
                let ahead = crate::combat::fire_node::on_unit(&caster, nose);
                self.apply_command(&crate::command::Command {
                    player: caster.owner,
                    seq: 0,
                    kind: crate::command::CommandKind::Order(crate::command::Order::move_to(vec![id], ahead, false)),
                })
            };
            if !moved {
                self.stop_for_transwarp(caster.owner, id);
            }
            self.specials.a2.shots.push(Shot {
                source: id, owner: caster.owner, target: id, weapon: w.key, at,
                expires: self.clock.saturating_add(rule.flight.max(1)), aim,
            });
            self.events.push(SimEvent::Fired { shooter: id, weapon: w.key, hardpoint: mount as u8, target });
            return Some(true);
        }
        if matches!(rule.effect, A2Effect::Stock(_))
            && let Some(accepted) = self.cast_stock(db, &caster, w, rule, slot, target)
        {
            if accepted {
                if self.units.contains(id) {
                    self.charge_a2_special(db, &caster, def, w, slot, cooldown);
                }
                self.events.push(SimEvent::Fired { shooter: id, weapon: w.key, hardpoint: mount as u8, target });
            }
            return Some(accepted);
        }
        if let A2Effect::FleetOps(ability) = rule.effect {
            if matches!(ability.kind, sta_content::def::FleetSpecialKind::CloakControl(_))
                && !def.hardpoints.iter().any(|hp| db.weapon(hp.weapon.key).is_some_and(|w| w.fleet_cloak.is_some()))
            {
                return Some(false);
            }
            if !self.pay_fleet_special(caster.owner, ability) { return Some(false); }
            if !rule.effect.is_ram() {
                self.charge_a2_special(db, &caster, def, w, slot, cooldown);
            }
            self.cast_fleet_special(db, &caster, w, rule, ability.kind, target);
            if !rule.effect.is_ram() {
                self.events.push(SimEvent::Fired { shooter: id, weapon: w.key, hardpoint: mount as u8, target });
            }
            return Some(true);
        }
        if rule.effect.sustained_beam() && !matches!(target, Target::Entity(t) if t != id) {
            return Some(false);
        }
        if matches!(rule.effect, A2Effect::TractorBeam(_))
            && let Target::Entity(target) = target
            && (!self.tractor_target_disabled(db, w, &caster, target)
                || self.specials.a2.channels.iter().any(|c| c.target == target
                    && db.weapon(c.weapon).and_then(|w| w.a2_special).is_some_and(|s| matches!(s.effect, A2Effect::TractorBeam(_)))))
        {
            return Some(false);
        }
        if let Some(accepted) = self.activate_federation(db, &caster, w, rule, slot, target) {
            if accepted {
                if self.units.contains(id) {
                    self.charge_a2_special(db, &caster, def, w, slot, cooldown);
                }
                self.events.push(SimEvent::Fired { shooter: id, weapon: w.key, hardpoint: mount as u8, target });
            }
            return Some(accepted);
        }
        let dip = Diplomacy::new(&self.players, &self.relations);
        let area_rule = w.a1_area_cannon.filter(|_| db.profile() == Profile::Sta1Classic);
        let mut targets = match (target, toggle.is_some(), area_rule) {
            (_, true, _) => Vec::new(),
            (_, _, Some(area)) => {
                let grid = crate::combat::a1_area_cannon::A1AreaGrid::new(&self.units, db, self.bounds, dip, &self.perception);
                let arc = w.custom_arc.filter(|_| db.rules().custom_fire_arcs());
                grid.targets(&caster, area, w.range, self.specials.holographic_team(id, self.clock), shots,
                    |t| db.unit(t.def).is_some_and(|def| valid_def(w, def))
                        && arc.is_none_or(|arc| arc.allows(caster.heading, caster.pos, t.pos)))
                    .into_iter().map(|t| t.id).collect()
            }
            (Target::Entity(t), _, _) if !area_search(db, w, rule) => vec![t],
            // Roots: a shield remodulation that needs no target remodulates its own carrier (read from
            // the Roots engine's change notes, data; the computer's score of it is read from the Roots
            // executable, static).
            (Target::None, _, None) if rule.effect == A2Effect::Remodulate && rule.target == A2Target::Immediate
                && db.profile() == Profile::Fo4 => vec![id],
            _ if area_search(db, w, rule) => self.area_launcher_targets(db, w, rule, &caster),
            _ => {
                let mut targets: Vec<_> = self
                    .units
                    .iter()
                    .filter(|t| t.id != id && target_in_reach(db, w, rule, &caster, t, dip, w.range))
                    .map(|t| (flat(at, t.pos).1, t.id))
                    .collect();
                targets.sort_unstable();
                targets
                    .into_iter()
                    .take(rule.max_targets as usize)
                    .map(|(_, id)| id)
                    .collect()
            }
        };
        // The Armada I area launcher fires and charges before scanning the grid.
        let fires_without_targets = area_rule.is_some() || rule.effect == A2Effect::ContainmentBreach;
        // One of the Armada II family pays and reloads, and nothing leaves it.
        let pays_without_targets = area_search(db, w, rule) && super::rules::area_launcher_searches_itself(db.profile());
        if targets.is_empty() && toggle.is_none() && !fires_without_targets && !pays_without_targets {
            return Some(false);
        }

        if w.kind == sta_content::WeaponKind::Projectile {
            targets.truncate(shots);
        }
        self.charge_a2_special(db, &caster, def, w, slot, cooldown);
        if let A2Effect::PlasmaOverload { mount, delay } = rule.effect {
            self.delay_plasma_mount(db, &caster, def, mount as usize, delay);
        }
        if let Some(status) = toggle {
            self.specials.a2.record_effect(Effect {
                target: id,
                source: id,
                weapon: w.key,
                status,
                until: if matches!(status, Status::Regenerate(_)) {
                    Tick::MAX
                } else {
                    self.clock.saturating_add(rule.duration.max(1))
                },
            });
            self.events.push(SimEvent::Fired {
                shooter: id,
                weapon: w.key,
                hardpoint: mount as u8,
                target: Target::None,
            });
        }
        if fires_without_targets && targets.is_empty() {
            let target = if area_search(db, w, rule) { Target::None } else { target };
            self.events.push(SimEvent::Fired { shooter: id, weapon: w.key, hardpoint: mount as u8, target });
        }
        for (i, target) in targets.into_iter().enumerate() {
            if i > 0 && w.kind == sta_content::WeaponKind::Projectile {
                self.weapons.ammunition.spend(&caster, def, w.ammunition_cost);
            }
            self.events.push(SimEvent::Fired {
                shooter: id,
                weapon: w.key,
                hardpoint: mount as u8,
                target: Target::Entity(target),
            });
            let expires = self.clock.saturating_add(shot_life(db.profile(), rule));
            if rule.effect.sustained_beam() {
                let delay = match rule.effect {
                    A2Effect::HoldingBeam { delay, .. } => delay,
                    A2Effect::Stock(StockSpecial::Beam { effect: sta_content::stock_special::Beam::BioPulse { charge, .. }, .. }) => charge,
                    A2Effect::Stock(StockSpecial::Beam { effect: sta_content::stock_special::Beam::TechAssimilation { time }, .. }) => time,
                    _ => 0,
                };
                // A tow has no time limit: the beam counts its ordnance's life down but never tests it
                // (every game; read from the executables, static). What ends it is in
                // [`Sim::step_a2_channel`]: a lost end, a target no longer disabled or the break
                // distance, and here the weapon switched off.
                let until = if matches!(rule.effect, A2Effect::TractorBeam(_)) {
                    Tick::MAX
                } else {
                    expires
                };
                self.specials.a2.channels.push(channel::Channel {
                    source: id,
                    owner: caster.owner,
                    target,
                    weapon: w.key,
                    slot,
                    holding: matches!(rule.effect, A2Effect::HoldingBeam { .. }),
                    until,
                    next_pulse: self.clock.saturating_add(delay),
                    mine: self.mine_cast,
                });
            } else if expires > self.clock {
                self.specials.a2.shots.push(Shot {
                    source: id,
                    owner: caster.owner,
                    target,
                    weapon: w.key,
                    at: caster.pos,
                    expires,
                    aim: EntityId::NONE,
                });
            }
            // A shot with no tick of life ([`shot_life`]) is fired and spent at once: it is never held, so a cast made
            // after this tick's special-shot update leaves nothing behind for the next tick.
        }
        Some(true)
    }

    /// Whom an area launcher on `caster` hits: up to `maxTargets` in its range, nearest first, by its `hitCondition`;
    /// `validTargets` counts for each of them (the area missile measured in Roots; the rest read from the hooks, static).
    fn area_launcher_targets(&self, db: &ContentDb, w: &WeaponDef, rule: A2SpecialDef, caster: &Entity) -> Vec<EntityId> {
        let dip = Diplomacy::new(&self.players, &self.relations);
        let mut targets: Vec<_> = self.units.iter()
            .filter(|t| {
                let relation = dip.view(caster.owner, t.owner);
                let condition = hit_condition(db, w, rule.hit_condition, relation, t);
                t.id != caster.id
                    && condition != Condition::Skip
                    && special_in_reach(db, caster, t, w.range)
                    && judged(db, w, rule, caster, t, relation, Some(condition), false)
                    && !passes_over(db.profile(), w, rule.hit_condition, relation, self.specials.cloak_state(t.id), self.marked_for(caster, t))
                    && crate::combat::hit_roll::valid_target(db, w, t)
            })
            .map(|t| (flat(caster.pos, t.pos).1, t.id))
            .collect();
        targets.sort_unstable();
        targets.into_iter().take(rule.max_targets as usize).map(|(_, id)| id).collect()
    }

    /// The tech assimilation weapon's `CanAttack` refuses a target that may not be
    /// decommissioned (read from the executable, static).
    pub(super) fn assimilation_refused(&self, rule: A2SpecialDef, target: EntityId) -> bool {
        matches!(rule.effect, A2Effect::Stock(StockSpecial::Beam { effect: sta_content::stock_special::Beam::TechAssimilation { .. }, .. }))
            && self.switches.get(target).no_decommission
    }

    fn delay_plasma_mount(&mut self, db: &ContentDb, caster: &Entity, def: &UnitDef, mount: usize, delay: Tick) {
        let slot = specials_indexed(db, def)
            .position(|(index, kind, _)| index == mount && matches!(kind, SpecialKind::A2(_)))
            .and_then(|slot| u8::try_from(slot).ok());
        if let Some(slot) = slot {
            let cooling = &mut self.specials.a2.cooling;
            match cooling.binary_search_by_key(&(caster.id, slot), |r| (r.0, r.1)) {
                Ok(index) => cooling[index].2 = cooling[index].2.max(self.clock).saturating_add(delay),
                Err(index) => cooling.insert(index, (caster.id, slot, self.clock.saturating_add(delay))),
            }
        } else {
            self.weapons.init_mounts(self.clock, db, caster.id, def, &mut self.rng);
            self.weapons.delay_mount(self.clock, caster.id, def.hardpoints.len(), mount, delay);
        }
    }

    fn stop_for_transwarp(&mut self, player: PlayerId, id: EntityId) {
        self.apply_command(&crate::command::Command {
            player,
            seq: 0,
            kind: crate::command::CommandKind::Order(crate::command::Order::Stop { units: vec![id] }),
        });
    }

    pub(crate) fn scavenger_tractor(&self, db: &ContentDb, id: EntityId) -> Option<(u8, Fixed, Option<EntityId>)> {
        let def = db.unit(self.units.get(id)?.def)?;
        specials_indexed(db, def).enumerate().find_map(|(slot, (_, _, weapon))| {
            let slot = u8::try_from(slot).ok()?;
            if !matches!(weapon.a2_special?.effect, A2Effect::TractorBeam(_)) {
                return None;
            }
            let target = self.specials.a2.channels.iter().find(|c| c.source == id && c.slot == slot).map(|c| c.target);
            Some((slot, weapon.range, target))
        })
    }

    fn tractor_target_disabled(&self, db: &ContentDb, w: &WeaponDef, caster: &Entity, target: EntityId) -> bool {
        if crate::ferengi::has_role(db, caster, sta_content::def::FerengiRole::Scavenger) {
            return self.is_derelict(target) == Some(true);
        }
        self.is_match_flag(target)
            || matches!(w.federation, Some(sta_content::FederationWeaponDef::OmegaTractor))
            || self.subsystem_state(target, Subsystem::Engines).is_some_and(|(online, _)| !online)
    }

    pub(crate) fn active_tractor_for(&self, db: &ContentDb, target: EntityId) -> Option<(EntityId, u8)> {
        self.specials.a2.channels.iter().find(|channel| {
            channel.target == target && db.weapon(channel.weapon).and_then(|w| w.a2_special)
                .is_some_and(|rule| matches!(rule.effect, A2Effect::TractorBeam(_)))
        }).map(|channel| (channel.source, channel.slot))
    }

    pub(crate) fn release_tractor(&mut self, source: EntityId, slot: u8) {
        self.specials.a2.channels.retain(|channel| channel.source != source || channel.slot != slot);
    }

    fn charge_a2_special(&mut self, db: &ContentDb, caster: &Entity, def: &UnitDef, w: &WeaponDef, slot: u8, cooldown: Result<usize, usize>) {
        let id = caster.id;
        self.weapons.ammunition.spend(caster, def, w.ammunition_cost);
        self.specials.ensure_pool(id, def);
        if !matches!(w.a2_special.expect("A2 special").effect,
            A2Effect::Regeneration(_) | A2Effect::Stock(StockSpecial::SpeedBoost { .. } | StockSpecial::Aura { .. }))
            && !matches!(w.a2_special.expect("A2 special").effect, A2Effect::Stock(StockSpecial::Beam { drain, .. }) if drain > Fixed::ZERO)
            && let Some(energy) = self.specials.energy_mut(id)
        {
            *energy = *energy - w.energy_cost;
        }
        if w.refire > 0 {
            let delay = self.a2_special_reload(db, caster, w);
            let row = (id, slot, self.clock.saturating_add(delay));
            match cooldown {
                Ok(i) => self.specials.a2.cooling[i] = row,
                Err(i) => self.specials.a2.cooling.insert(i, row),
            }
        }
        self.hold_regular_weapons(db, caster, def, w);
    }

    /// Ticks of the cooldown a special's cast (or a toggled weapon's switch-on) starts: the shot
    /// timer every weapon reloads, `shotDelay` x the team's reload modifier x (1 + a 0 to 5 %
    /// jitter) x the crew factor (Armada II family, read from the executable, static, for the
    /// toggled-beam class; inferred for the other special classes that reset the shot timer).
    /// `ignoreShotDelayEffects` (Evolution and Roots) drops the jitter and the team modifier and
    /// keeps the crew factor (read from the hooks, static). Armada I and Native keep `shotDelay`.
    fn a2_special_reload(&mut self, db: &ContentDb, caster: &Entity, w: &WeaponDef) -> u64 {
        let features = db.weapon_features(w);
        if !db.profile().is_armada2() || !features.weapon_shot_timing {
            return w.refire;
        }
        let upgrade = if w.ignore_shot_delay_effects {
            Fixed::ONE
        } else {
            use crate::ship_upgrades::{Effect, ShipUpgrades};
            ShipUpgrades::collect(db, &self.units).multiplier(caster.owner, Effect::WeaponReload)
        };
        let crew = if features.crew_weapon_delay && w.base.crew_affects_weapon_delay != Some(false) {
            self.specials.crew_delay_of(caster.id)
        } else {
            Fixed::ONE
        };
        shot_reload(true, w, upgrade * crew, &mut self.rng)
    }

    /// `regularWeaponDelay`: when a special fires, the reload of every weapon of the craft that is not
    /// itself `special` grows by the special's value, whether a player or the computer fired it (Armada
    /// II family, read from the executable, static; Armada I the same, measured on the original).
    /// Point defence is among them, but only Roots' point defence has a reload to grow; the other Armada II
    /// family games' never reads it (read from the executables and the hooks, static). Armada I's keeps its own
    /// cycle here.
    fn hold_regular_weapons(&mut self, db: &ContentDb, caster: &Entity, def: &UnitDef, w: &WeaponDef) {
        let hold = w.base.regular_weapon_delay.map_or(0, crate::combat::boarding::ticks);
        if hold == 0 {
            return;
        }
        if db.profile() == Profile::Fo4 {
            for (index, hp) in def.hardpoints.iter().enumerate() {
                if db.weapon(hp.weapon.key).is_some_and(|weapon| weapon.base.special != Some(true)
                    && weapon.kind == sta_content::WeaponKind::PointDefence && weapon.cannon_cycle.is_none())
                {
                    self.weapons.delay_point_defence(caster.id, def.hardpoints.len(), index, hold);
                }
            }
        }
        let regular: Vec<usize> = def.hardpoints.iter().enumerate()
            .filter(|(_, hp)| db.weapon(hp.weapon.key).is_some_and(|weapon| {
                weapon.base.special != Some(true) && weapon.kind != sta_content::WeaponKind::PointDefence
            }))
            .map(|(index, _)| index)
            .collect();
        if regular.is_empty() {
            return;
        }
        self.weapons.init_mounts(self.clock, db, caster.id, def, &mut self.rng);
        for index in regular {
            self.weapons.delay_mount(self.clock, caster.id, def.hardpoints.len(), index, hold);
        }
    }

    /// One tick of the special effects and shots. `hidden`: the units inside a hiding nebula this tick (ascending).
    pub(crate) fn step_a2_specials(&mut self, db: &ContentDb, hidden: &[EntityId]) -> Vec<PlayerId> {
        let mut lost = Vec::new();
        if self.specials.a2.is_empty() {
            return lost;
        }
        self.specials.a2.cooling.retain(|r| r.2 > self.clock);
        self.step_federation(db);
        let effects = self.specials.a2.effects.clone();
        self.specials.a2.effects.retain(|e| e.until > self.clock);
        for effect in effects {
            if effect.until <= self.clock {
                if matches!(effect.status, Status::Destruct(_)) {
                    lost.extend(self.a2_self_destruct(db, effect));
                }
                if let Status::Stock(status) = effect.status {
                    self.expire_stock(effect, status);
                }
                if effect.status == Status::Fleet(fleet_ops4::Status::Repair) {
                    self.fleet_repair_effects(effect.target);
                }
                if effect.status == Status::Remodulate {
                    self.end_remodulation(effect.target);
                }
                if let Status::Boarding { size, team } = effect.status {
                    self.commando_boards(db, effect.target, effect.source, size, team);
                }
                if let Status::Fleet(fleet_ops4::Status::Boarding { team, size }) = effect.status {
                    self.fleet_party_boards(db, effect, team, size);
                }
                continue;
            }
            match effect.status {
                Status::Drain => lost.extend(self.a2_drain(db, effect)),
                Status::Fleet(status) => lost.extend(self.step_fleet_effect(db, effect, status)),
                Status::Regenerate(_) if !self.a2_regenerate(db, effect) => {
                    self.specials.a2.effects.retain(|e| *e != effect);
                }
                Status::Stock(status) if !self.step_stock(db, effect, status) => {
                    self.specials.a2.effects.retain(|e| *e != effect);
                }
                // The shared view ends early once the station is no longer the capturer's (S).
                Status::GiveView { team, .. } if self.units.get(effect.target).is_none_or(|u| u.owner != team) => {
                    self.specials.a2.effects.retain(|e| *e != effect);
                }
                _ => {}
            }
        }
        self.step_a2_blasts(db);
        for mut channel in std::mem::take(&mut self.specials.a2.channels) {
            if self.step_a2_channel(db, &mut channel) {
                self.specials.a2.channels.push(channel);
            }
        }
        let mut rounds = std::mem::take(&mut self.specials.a2.rounds).into_iter();
        for mut shot in std::mem::take(&mut self.specials.a2.shots) {
            let Some(w) = db.weapon(shot.weapon) else {
                continue;
            };
            if let Some(ground) = &w.ground_ordnance {
                let round = rounds.next();
                if self.clock < shot.expires {
                    self.specials.a2.shots.push(shot);
                    self.specials.a2.rounds.extend(round);
                } else {
                    self.events.push(SimEvent::GroundImpact { weapon: w.key, at: shot.at });
                    if let Some(blast) = ground.blast {
                        let radius = ground.radius * blast.radius_factor;
                        if radius > Fixed::ZERO {
                            self.specials.a2.blasts.push(Blast {
                                source: shot.source, def: ContentKey::NONE, weapon: w.key,
                                at: shot.at, radius, reached: Fixed::ZERO,
                            });
                        }
                    }
                }
                continue;
            }
            let Some(rule) = w.a2_special else { continue };
            if let A2Effect::Stock(effect) = rule.effect
                && shot.target == EntityId(0)
                && self.step_stock_point(db, w, rule, shot, effect)
            {
                continue;
            }
            if matches!(rule.effect, A2Effect::TranswarpDrive { .. }) {
                if self.clock < shot.expires {
                    self.specials.a2.shots.push(shot);
                } else if self.units.get(shot.source)
                    .is_some_and(|u| u.owner == shot.owner && u.hull[0] > Fixed::ZERO)
                {
                    // A drive at an object jumps to where the object is now; with it gone the caster stays.
                    let to = if shot.aim == EntityId::NONE {
                        Some(shot.at)
                    } else {
                        self.units.get(shot.aim).filter(|t| t.hull[0] > Fixed::ZERO).map(|t| t.pos)
                    };
                    // The native drive sets a movement command at launch and
                    // stops on arrival. Use Stop for charge-up in STA64.
                    if to.is_none_or(|to| self.edit_position(shot.source, to)) {
                        self.stop_for_transwarp(shot.owner, shot.source);
                    }
                }
                continue;
            }
            if shot.expires <= self.clock {
                continue;
            }
            if let A2Effect::Stock(StockSpecial::GravityMine { radius, .. }) = rule.effect
                && shot.target == EntityId(0)
            {
                shot.target = self.mine_target(db, w, shot, radius).unwrap_or(EntityId(0));
                if shot.target == EntityId(0) {
                    self.specials.a2.shots.push(shot);
                    continue;
                }
            }
            if micro_drain_seeks(db.profile(), rule) {
                self.step_micro_drain(db, w, rule, shot, hidden);
                continue;
            }
            let Some(t) = self
                .units
                .get(shot.target)
                .filter(|u| u.hull[0] > Fixed::ZERO)
            else {
                continue;
            };
            if rule.projectile {
                let (dir, distance) = flat(shot.at, t.pos);
                let speed = w.shot_speed / Fixed::from_int(TICK_HZ as i32);
                if speed > Fixed::ZERO && distance > speed {
                    shot.at.x = shot.at.x + dir.0 * speed;
                    shot.at.z = shot.at.z + dir.1 * speed;
                    self.specials.a2.shots.push(shot);
                    continue;
                }
            }
            let relation = Diplomacy::new(&self.players, &self.relations).view(shot.owner, t.owner);
            // The area launcher checked its directional stance when it created this shot.
            let area_shot = db.profile() == Profile::Sta1Classic && w.a1_area_cannon.is_some();
            // The others ask for the side again, not for the damage or the cloak that chose the target.
            let condition = area_search(db, w, rule).then(|| wanted_side(db.profile(), w, rule.hit_condition, relation));
            // A mine chose its target with the target's own view of the layer and asks nothing more on the way, nor
            // whether it is in stasis (read from the executable, static).
            let mine = matches!(rule.effect, A2Effect::Stock(StockSpecial::GravityMine { .. }))
                && super::rules::mine_picks_enemies(db.profile());
            if mine || (area_shot || db.unit(t.def).is_some_and(|def| allowed(w, rule, def, relation, condition)))
                && !self.specials.stasis(t.id, self.clock)
            {
                self.a2_impact(db, w, rule, shot);
            }
        }
        lost
    }

    /// One tick of an Armada II family micro drain in flight ([`micro_drain_seeks`]). Its target is held while it is
    /// present and neither phase cloaked nor hidden in a hiding nebula from a live shooter outside one; a target lost
    /// is lost for good, and the shot then hits nothing (it flies on only in the drawing). While held, the hit comes
    /// when the shot is within one step of the target, or its step crosses the raised shield of a target whose
    /// ordnance does not ignore shields; otherwise it turns to the target led by its velocity and moves one step (read
    /// from the executable, static). A dying target is still followed and reached, and takes no drain.
    fn step_micro_drain(&mut self, db: &ContentDb, w: &WeaponDef, rule: A2SpecialDef, mut shot: Shot, hidden: &[EntityId]) {
        use crate::combat::ordnance_motion::{shield_entry, shield_hit_shape, travel};
        let inside = |id: EntityId| hidden.binary_search(&id).is_ok();
        let hidden = inside(shot.target) && !inside(shot.source)
            && self.units.get(shot.source).is_some_and(|u| !u.flags.contains(UnitFlags::DYING));
        let Some(t) = crate::combat::flight::valid(&self.units, &self.specials, db, shot.target).filter(|_| !hidden) else {
            return;
        };
        let step = w.shot_speed / Fixed::from_int(TICK_HZ as i32);
        // The sim flies the shot at its caster's height: it aims and moves in the plane.
        let goal = Vec3 { y: shot.at.y, ..t.pos };
        let shift = travel(crate::combat::flight::lead_to(shot.at, goal, t, w.shot_speed), step);
        let shielded = t.shields.now[0] > Fixed::ZERO && w.base.ignore_shield != Some(true);
        let crosses_shield = shielded
            && shield_hit_shape(db, t.def).and_then(|shape| shield_entry(shot.at, shift, t, shape)).is_some();
        if crosses_shield || flat(shot.at, t.pos).1 < step {
            // The hit drains whatever craft it reaches: no relation, target or stasis test (read from the executable,
            // static). A dying craft takes no drain; the hit still ends the shot (its drawing ends on it).
            if t.hull[0] > Fixed::ZERO && !t.flags.contains(UnitFlags::DYING) {
                self.a2_impact(db, w, rule, shot);
            } else {
                self.events.push(SimEvent::Hit {
                    target: t.id,
                    by: shot.source,
                    weapon: w.key,
                    facing: shield_facing(t, shot.at),
                    shield: Fixed::ZERO,
                    hull: Fixed::ZERO,
                    at: t.pos,
                });
            }
            return;
        }
        shot.at.x = shot.at.x + shift.x;
        shot.at.z = shot.at.z + shift.z;
        self.specials.a2.shots.push(shot);
    }

    /// A commando team boards its target now: a boarding party of the team's race.
    fn commando_boards(&mut self, db: &ContentDb, target: EntityId, source: EntityId, size: Fixed, team: PlayerId) {
        let party = crate::combat::boarding::Party {
            arrive: self.clock,
            seq: 0,
            target,
            size,
            strength: crate::combat::boarding::race_strength(db, "klingon"),
            race: "klingon".into(),
            team,
            source,
        };
        self.resolve_party(db, party);
    }

    fn a2_impact(&mut self, db: &ContentDb, w: &WeaponDef, rule: A2SpecialDef, shot: Shot) {
        let id = shot.target;
        let status = match rule.effect {
            A2Effect::FleetOps(ability) => {
                self.impact_fleet_special(db, w, shot, ability.kind);
                return;
            }
            A2Effect::Myotron => Some(Status::Disable(Subsystem::Weapons)),
            A2Effect::DeathChant { .. } => Some(Status::Chant),
            // The plasma cannon's hit is the plain ordnance hit: damage and no
            // timed status on the target; its one timed effect is on the
            // caster at launch. Read from the executable, static.
            A2Effect::Plasma | A2Effect::PlasmaOverload { .. } | A2Effect::Damage => None,
            A2Effect::Stock(stock) => self.impact_stock(db, w, rule, shot, stock).map(Status::Stock),
            A2Effect::Commando(size) => {
                // The team boards `timeDelay` after the hit (the weapon's duration), in Armada I and
                // II alike (read from the executable, static); with no delay it boards at once.
                if size > Fixed::ZERO {
                    if rule.duration == 0 {
                        self.commando_boards(db, id, shot.source, size, shot.owner);
                    } else {
                        // Pushed, not merged: two teams from one weapon board separately.
                        self.specials.a2.effects.push(Effect {
                            target: id,
                            source: shot.source,
                            weapon: w.key,
                            status: Status::Boarding { size, team: shot.owner },
                            until: self.clock.saturating_add(rule.duration),
                        });
                    }
                }
                None
            }
            A2Effect::SensorJammer => Some(Status::Disable(Subsystem::Sensors)),
            A2Effect::ContainmentBreach => Some(Status::Disable(Subsystem::LifeSupport)),
            A2Effect::Polaron => self.a2_polaron(db, id).map(Status::Disable),
            A2Effect::Remodulate => Some(Status::Remodulate),
            A2Effect::MicroDrain { .. } => Some(Status::Drain),
            A2Effect::RestoreShields(amount) => {
                if let Some(u) = self.units.get_mut(id) {
                    let count = if u.shields.directional { 4 } else { 1 };
                    let caps = u.shields.caps();
                    for (shield, cap) in u.shields.now[..count].iter_mut().zip(caps) {
                        *shield = add_capped(*shield, amount, cap);
                    }
                }
                None
            }
            A2Effect::RestoreEnergy(amount) => {
                if let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) {
                    self.specials.ensure_pool(id, def);
                    let max = self.specials.max_energy(id, def);
                    if let Some(energy) = self.specials.energy_mut(id) {
                        *energy = add_capped(*energy, amount, max);
                    }
                }
                None
            }
            A2Effect::PsychonicBlast(fraction) => {
                if let Some([crew, _]) = self.units.get(id).and_then(|u| u.crew) {
                    self.a2_lose_crew(id, crew * fraction);
                }
                None
            }
            A2Effect::SelfDestruct(_)
            | A2Effect::Regeneration(_)
            | A2Effect::AutoAssimilator { .. }
            | A2Effect::HoldingBeam { .. }
            | A2Effect::ShieldProjector(_)
            | A2Effect::ShieldInversion(_)
            | A2Effect::TranswarpGate
            | A2Effect::TranswarpDrive { .. }
            | A2Effect::GalaxySeparate
            | A2Effect::GalaxyIntegrate { .. }
            | A2Effect::HoloGenerator
            | A2Effect::TractorBeam(_) => return,
        };
        if let Some(status) = status {
            self.specials.a2.record_effect(Effect {
                target: id,
                source: shot.source,
                weapon: w.key,
                status,
                until: self.clock.saturating_add(rule.duration.max(1)),
            });
        }
        if let Some(t) = self.units.get(id) {
            self.events.push(SimEvent::Hit {
                target: id,
                by: shot.source,
                weapon: w.key,
                facing: shield_facing(t, shot.at),
                shield: Fixed::ZERO,
                hull: w.damage.max(Fixed::ZERO),
                at: t.pos,
            });
        }
    }

    /// A shield remodulation's end: the original's timed effect clears the object's invincible
    /// flag as it goes, so an object whose class or mission made it invincible loses that too
    /// (read from the executable, static). A second remodulation still running keeps it covered.
    pub(crate) fn end_remodulation(&mut self, target: EntityId) {
        self.specials.set_invincible(&self.units, target, false);
    }

    fn a2_polaron(&mut self, db: &ContentDb, target: EntityId) -> Option<Subsystem> {
        let u = self.units.get(target)?;
        let def = db.unit(u.def)?;
        // Polaron retries random slots, and a ship with none of the rolled
        // systems keeps its existing state.
        let (indices, systems) = ([0, 1, 3, 4], SYSTEMS);
        for _ in 0..5 {
            let index = indices[(self.rng.next_u64() % indices.len() as u64) as usize];
            if def.system_hit_points[index] > Fixed::ZERO {
                return Some(systems[index]);
            }
        }
        None
    }

    fn a2_lose_crew(&mut self, id: EntityId, loss: Fixed) {
        if let Some([crew, _]) = self.units.get(id).and_then(|u| u.crew) {
            self.apply_edit(
                PlayerId::SCRIPT,
                &crate::command::Edit::UnitCrew(id, (crew - loss).max(Fixed::ZERO)),
            );
        }
    }

    fn a2_drain(&mut self, db: &ContentDb, effect: Effect) -> Option<PlayerId> {
        let A2Effect::MicroDrain { system, per_second } =
            db.weapon(effect.weapon)?.a2_special?.effect
        else {
            return None;
        };
        let amount = per_second / Fixed::from_int(TICK_HZ as i32);
        self.apply_drain(effect, system, amount)
    }

    fn apply_drain(&mut self, effect: Effect, system: u32, amount: Fixed) -> Option<PlayerId> {
        if self.specials.stasis(effect.target, self.clock) || amount == Fixed::ZERO {
            return None;
        }
        let id = effect.target;
        // The engine's special-energy drain takes `min(amount, energy)` while energy is above
        // zero, so a negative amount recharges past the maximum, and nothing happens at zero
        // (read from the executable, static).
        if system == 9 {
            if let Some(energy) = self.specials.energy_mut(id).filter(|energy| **energy > Fixed::ZERO) {
                *energy = *energy - amount.min(*energy);
            }
            return None;
        }
        // A negative amount gives back (read from the executable, static): the shield drain adds
        // shields while they are above zero, capped at their maximum; the hull drain heals, capped at
        // the maximum health, with no above-zero test; the crew loss ignores it. Other systems: not
        // traced, dropped (interim).
        if amount < Fixed::ZERO {
            let gain = Fixed::ZERO - amount;
            match system {
                8 => {
                    let u = self.units.get_mut(id)?;
                    let count = if u.shields.directional { 4 } else { 1 };
                    let caps = u.shields.caps();
                    for (shield, cap) in u.shields.now[..count].iter_mut().zip(caps) {
                        if *shield > Fixed::ZERO {
                            *shield = add_capped(*shield, gain, cap);
                        }
                    }
                }
                10 => {
                    let u = self.units.get_mut(id)?;
                    u.hull[0] = add_capped(u.hull[0], gain, u.hull[1]);
                }
                _ => {}
            }
            return None;
        }
        match system {
            7 => self.a2_lose_crew(id, amount),
            8 => {
                let u = self.units.get_mut(id)?;
                let count = if u.shields.directional { 4 } else { 1 };
                for shield in &mut u.shields.now[..count] {
                    *shield = (*shield - amount).max(Fixed::ZERO);
                }
            }
            1 => {
                if let Some(energy) = self.specials.energy_mut(id) {
                    *energy = (*energy - amount).max(Fixed::ZERO);
                }
            }
            // Type 10 takes the same hull-damage path as type 0 (read from the executable, static).
            0 | 10 if !self.units.get(id).is_some_and(|u| self.specials.invincible(self.content.as_deref(), u, self.clock)) => {
                let rules = crate::combat::rules::CannotDieRules::of(self.content.as_deref()?.profile());
                let u = self.units.get_mut(id)?;
                let floor = crate::combat::damage::hull_floor(u, rules).min(u.hull[0]);
                u.hull[0] = (u.hull[0] - amount).max(floor);
                if u.hull[0] == Fixed::ZERO {
                    let owner = u.owner;
                    return self.despawn(id, Some(effect.source)).then_some(owner);
                }
            }
            _ => {}
        }
        None
    }

    fn a2_regenerate(&mut self, db: &ContentDb, effect: Effect) -> bool {
        let Some(w) = db.weapon(effect.weapon) else {
            return false;
        };
        let Some(A2Effect::Regeneration(rate)) = w.a2_special.map(|s| s.effect) else {
            return false;
        };
        let id = effect.target;
        let Some(u) = self.units.get(id) else {
            return false;
        };
        if u.hull[0] <= Fixed::ZERO || u.flags.contains(UnitFlags::WEAPONS_OFF) && !super::weapon_hold::overrides(w) {
            return false;
        }
        if self.specials.stasis(id, self.clock) {
            return true;
        }
        let ticks = Fixed::from_int(TICK_HZ as i32);
        let cost = w.energy_cost / ticks;
        if cost > Fixed::ZERO {
            let Some(energy) = self.specials.energy_mut(id) else {
                return false;
            };
            if *energy <= Fixed::ZERO {
                return false;
            }
            *energy = (*energy - cost).max(Fixed::ZERO);
        }
        self.a1_engineering(db, id, Fixed::ZERO);
        let u = self
            .units
            .get_mut(id)
            .expect("engineering repairs a live unit");
        let gain = rate / ticks;
        u.hull[0] = add_capped(u.hull[0], gain, u.hull[1]);
        let count = if u.shields.directional { 4 } else { 1 };
        let caps = u.shields.caps();
        let pools = &mut u.shields.now[..count];
        for (now, cap) in pools.iter_mut().zip(caps) {
            *now = add_capped(*now, gain, cap);
        }
        let full = u.hull[0] == u.hull[1] && pools.iter().zip(caps).all(|(&now, cap)| now == cap);
        !full
            && (cost == Fixed::ZERO || self.specials.energy_of(id).is_some_and(|e| e > Fixed::ZERO))
    }

    fn a2_self_destruct(&mut self, db: &ContentDb, effect: Effect) -> Option<PlayerId> {
        let caster = self.units.get(effect.target)?;
        if caster.flags.contains(UnitFlags::IMMORTAL) || caster.flags.contains(UnitFlags::DYING) {
            return None;
        }
        let owner = caster.owner;
        // The countdown ends in the destroy step a lethal hit ends in, so every game with a dying phase runs it here
        // too (read from the executables, static; the Fleet Operations hooks leave the countdown alone).
        if matches!(caster.kind, EntityKind::Craft | EntityKind::Station)
            && db.unit(caster.def).is_some_and(|def| db.unit_features(def).dying_phase)
        {
            self.units.get_mut(effect.target)?.hull[0] = Fixed::ZERO;
            self.start_dying(db, vec![(effect.target, Some(effect.target))]);
            // Keep the weapon identity until actual removal, including through a save.
            self.specials.a2.record_effect(Effect { until: Tick::MAX, ..effect });
            return None;
        }
        self.queue_self_destruct_blast(db, effect);
        self.despawn_self_destructed(effect.target).then_some(owner)
    }

    /// A committed countdown explodes at the craft's final position. `true`: the craft goes with
    /// its self-destruct explosion, not its `fireball`.
    pub(crate) fn release_self_destruct(&mut self, id: EntityId) -> bool {
        let Some(db) = self.content.clone() else { return false };
        let Some(effect) = self.specials.a2.effects.iter().copied().find(|effect| {
            effect.target == id && effect.until == Tick::MAX && matches!(effect.status, Status::Destruct(_))
        }) else {
            return false;
        };
        self.queue_self_destruct_blast(&db, effect);
        true
    }

    /// An Armada II family freighter that explodes with latinum aboard: its self-destruct
    /// explosion over `radius` (load times `explosionUnitsPerLatinum`) in place of the usual one
    /// (read from the executable, static). `false`: no blast (no self-destruct explosion rule, or
    /// no radius), and the craft's own explosion rules stay as they are.
    pub(crate) fn queue_latinum_blast(&mut self, db: &ContentDb, id: EntityId, radius: Fixed) -> bool {
        let Some(craft) = self.units.get(id) else { return false };
        if radius <= Fixed::ZERO || db.unit(craft.def).and_then(|d| d.self_destruct_blast).is_none() {
            return false;
        }
        self.specials.a2.blasts.push(Blast {
            source: craft.id,
            def: craft.def,
            weapon: ContentKey::NONE,
            at: craft.pos,
            radius,
            reached: Fixed::ZERO,
        });
        true
    }

    /// An Armada II family mine array that reaches its target: its self-destruct explosion over
    /// `radius` (`destructRadius`) at the target's centre (read from the executable, static).
    /// `false`: no blast (no self-destruct explosion rule, or no radius).
    pub(crate) fn queue_mine_blast(&mut self, db: &ContentDb, mine: EntityId, at: Vec3, radius: Fixed) -> bool {
        let Some(def) = self.units.get(mine).map(|m| m.def) else { return false };
        if radius <= Fixed::ZERO || db.unit(def).and_then(|d| d.self_destruct_blast).is_none() {
            return false;
        }
        self.specials.a2.blasts.push(Blast { source: mine, def, weapon: ContentKey::NONE, at, radius, reached: Fixed::ZERO });
        true
    }

    fn queue_self_destruct_blast(&mut self, db: &ContentDb, effect: Effect) {
        let Some(A2Effect::SelfDestruct(radius)) = db.weapon(effect.weapon).and_then(|w| w.a2_special).map(|s| s.effect) else { return };
        let Some(caster) = self.units.get(effect.target) else { return };
        if let Some(blast) = db.unit(caster.def).and_then(|d| d.self_destruct_blast) {
            let radius = radius * blast.radius_factor;
            if radius > Fixed::ZERO {
                self.specials.a2.blasts.push(Blast {
                    source: caster.id,
                    def: caster.def,
                    weapon: effect.weapon,
                    at: caster.pos,
                    radius,
                    reached: Fixed::ZERO,
                });
            }
        }
    }

    fn step_a2_blasts(&mut self, db: &ContentDb) {
        let ticks = Fixed::from_int(TICK_HZ as i32);
        for mut blast in std::mem::take(&mut self.specials.a2.blasts) {
            let artillery = if blast.def == ContentKey::NONE { db.weapon(blast.weapon) } else { None };
            let rule = if let Some(weapon) = artillery {
                weapon.ground_ordnance.as_ref().and_then(|ground| ground.blast)
            } else {
                db.unit(blast.def).and_then(|d| d.self_destruct_blast)
            };
            let Some(rule) = rule else { continue; };
            let step = (rule.rate * Fixed::from_int(2) / ticks).max(Fixed::from_bits(1));
            blast.reached = add_capped(blast.reached, step, blast.radius);
            let spatial = artillery.is_some_and(crate::combat::weapons::regular_artillery);
            let credit = self.blast_credit(db, &blast);
            for target in self.units.iter().filter(|u| {
                matches!(u.kind, EntityKind::Craft | EntityKind::Station)
                    && u.hull[0] > Fixed::ZERO
                    && a1::in_range(blast.at, u.pos, blast.reached)
            }) {
                let (dx, dy, dz) = (target.pos.x - blast.at.x, target.pos.y - blast.at.y, target.pos.z - blast.at.z);
                if spatial && dy.abs() > blast.reached {
                    continue;
                }
                let height = if spatial { dy * dy } else { Fixed::ZERO };
                let d = (dx * dx + dz * dz + height).sqrt();
                let share = (Fixed::ONE - d / blast.reached).max(Fixed::ZERO);
                if share <= Fixed::ZERO {
                    continue;
                }
                // Each frame the shockwave deals `damageBase + damageVariance x U[-1, 1]` times the
                // falloff (read from the executables, static).
                let per_tick = crate::combat::casualty::varied(rule.damage, rule.variance, &mut self.rng) / ticks;
                let hull = per_tick * share;
                if hull <= Fixed::ZERO {
                    continue;
                }
                // The hit goes through shields, a location roll and the crew laws with the
                // shockwave's own crew keys (read from the executables, static).
                self.specials.a2.blast_hits.push((self.events.len(), rule.crew_loss, credit));
                self.events.push(SimEvent::Hit {
                    target: target.id,
                    by: blast.source,
                    weapon: blast.weapon,
                    facing: shield_facing(target, blast.at),
                    shield: Fixed::ZERO,
                    hull,
                    at: target.pos,
                });
            }
            if blast.reached < blast.radius {
                self.specials.a2.blasts.push(blast);
            }
        }
    }
}

impl Sim {
    /// Who a kill by `blast`'s ring is credited to. In the Armada II family the ring of a
    /// self-destruct or a latinum load carries the exploding craft as its damage source only when its
    /// `selfDestruct` explosion sets `blameTheExploder`; otherwise (no `blameTheShooter` either) it
    /// carries none, and a mine array's ring never carries one (read from the executables, static;
    /// Fleet Operations and Roots unchanged). An artillery ring, Armada I and Native keep the blast's
    /// source.
    fn blast_credit(&self, db: &ContentDb, blast: &Blast) -> Option<EntityId> {
        if !db.profile().is_armada2() || blast.def == ContentKey::NONE {
            return Some(blast.source);
        }
        let def = db.unit(blast.def)?;
        if def.mine_array.is_some() {
            return None;
        }
        def.stats.self_destruct.as_deref().filter(|name| db.explosion_blames_exploder(name)).map(|_| blast.source)
    }
}

fn add_capped(value: Fixed, amount: Fixed, max: Fixed) -> Fixed {
    Fixed::from_bits(
        value
            .to_bits()
            .saturating_add(amount.to_bits())
            .clamp(0, max.to_bits().max(0)),
    )
}

#[cfg(test)]
#[path = "a2_federation_tests.rs"]
mod federation_tests;

#[cfg(test)]
#[path = "first_wait_tests.rs"]
mod first_wait_tests;
#[cfg(test)]
#[path = "a2_sweep_tests.rs"]
mod sweep_tests;
