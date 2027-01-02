//! The world as everything outside the sim sees it (S3).
//!
//! - An immutable snapshot built at the end of each tick; readers never
//!   borrow `Sim`. Render, UI, audio, AI, Lua and the bench read only views
//!   and events.
//! - Everything in it is `Fixed`; readers convert with `to_f32` and never
//!   feed the result back.
//! - Per-player visibility is `visible_to` (SIM-12); a view without
//!   visibility data is omniscient.
//! - Evolution: fields are added, never removed, within a milestone.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sta_content::def::LogOrigin;
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TeamId, Tick, Vec3};

use crate::event::SimEvent;

/// The world after a tick.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WorldView {
    /// Native presentation metadata, never a substitute for gameplay state.
    #[serde(default)]
    pub appearance: crate::appearance::AppearanceView,
    pub tick: Tick,
    /// The game clock (`Sim::clock`): `tick` less the ticks a script had the world paused. The
    /// view's own tick fields (end ticks, hit stamps, ramp starts) are on `tick`.
    #[serde(default)]
    pub clock: Tick,
    /// `Sim::digest` of the state this view shows.
    pub digest: u64,
    /// Ascending id.
    pub units: Vec<UnitView>,
    #[serde(default)]
    pub ammunition: AmmunitionView,
    #[serde(default)]
    pub mission_cargo: MissionCargoView,
    /// What the Roots loader reads of freighters, resource nodes, fields and orbital stations
    /// (mission scripts only).
    #[serde(default)]
    pub mission_objects: crate::mission_objects::MissionObjectsView,
    /// Ascending id.
    pub players: Vec<PlayerView>,
    #[serde(default)]
    pub collect_latinum: Option<crate::victory::CollectLatinum>,
    /// Active Capture the Flag objectives, by owning seat.
    #[serde(default)]
    pub match_flags: Vec<(PlayerId, EntityId)>,
    /// Armada I mission flags and the disguises of their active carriers.
    #[serde(default)]
    pub a1_hero_flags: crate::a1_hero_flags::View,
    /// The stock Colonize Planets objective and the result once decided.
    #[serde(default)]
    pub planet_majority: Option<crate::victory::PlanetMajority>,
    /// Defend Planet objectives, in ascending seat order. A start may have no suitable planet.
    #[serde(default)]
    pub defended_planets: Vec<(PlayerId, Option<EntityId>)>,
    /// The Assault deadline and the result if the defenders held.
    #[serde(default)]
    pub assault: Option<crate::victory::Assault>,
    /// Visible while a stock Armada II mission asks for the cargo trade panel.
    #[serde(default)]
    pub trade_display: Option<TradeDisplay>,
    /// Labels of authored map lights disabled by an Armada I mission.
    #[serde(default)]
    pub disabled_map_lights: Vec<String>,
    /// Builds in progress for capacity lists and fleet caps, sorted by player and definition.
    #[serde(default)]
    pub construction_counts: Vec<((PlayerId, ContentKey), u32)>,
    /// Per player, the ids it sees (ascending), ascending player. Empty when
    /// the source computes no visibility, in which case the view is omniscient.
    #[serde(default)]
    pub visibility: Vec<(PlayerId, Vec<EntityId>)>,
    /// As `visibility`, but each seat's own scan only, without its allies' sight
    /// (`crate::sensors::Passes::own`). Empty means omniscient, as there.
    #[serde(default)]
    pub scanned: Vec<(PlayerId, Vec<EntityId>)>,
    /// Where each seat sees the ground: the discs of the sensor pass that made `visibility`
    /// ([`crate::sensors::SightMap`]). A spot is in a seat's sight by
    /// [`crate::sensors::SightMap::covers`], the rule the sim itself uses (#2484). `None` in a
    /// view the sim did not build. Derived; no state of its own.
    #[serde(default)]
    pub sight: Option<crate::sensors::SightMap>,
    /// Temporary base sensor ranges, ascending entity id. Apply the owning
    /// team's research multiplier to these just as for a definition's range.
    #[serde(default)]
    pub sensor_range_overrides: Vec<(EntityId, Fixed)>,
    /// Global perceived-owner overrides, ascending entity id. Absence means
    /// real owner; this never grants command authority or sensor sharing.
    #[serde(default)]
    pub perceived_owners: Vec<(EntityId, PlayerId)>,
    /// Units a temporary takeover holds, with the owner it took them from (who gets them back when
    /// it ends), ascending entity id. Absence means [`UnitView::owner`] is the real owner. Derived
    /// from the specials state; no state of its own.
    #[serde(default)]
    pub real_owners: Vec<(EntityId, PlayerId)>,
    /// Craft standing in a facility's docking queue, ascending id: in a repair yard's line within its
    /// waiting reach or on the dock, or in a resource-transfer berth's line once arrived at it.
    /// Wormhole queues are [`Self::transit_rows`]. Derived; no state of its own.
    #[serde(default)]
    pub dock_queued: Vec<EntityId>,
    #[serde(default)]
    pub retained_footprints: Vec<crate::production::site::Bounds>,
    #[serde(default)]
    pub cease_fire_until: Tick,
    #[serde(default)]
    pub refit_log: Vec<RefitRecord>,
    /// The teams of effect objects that are gone while a shot, an effect or a dying victim still names them, ascending
    /// id: whose kill it is.
    #[serde(default)]
    pub gone_objects: Vec<(EntityId, PlayerId)>,
    /// Mission-set names and races (SIM-54); empty when nothing was set.
    #[serde(default)]
    pub attrs: crate::attrs::AttrsView,
    /// The names the simulation drew from each class's `possibleCraftNames`, ascending id: the
    /// row of the name and its repeat count (the suffix). Absent for a unit with no list.
    #[serde(default)]
    pub craft_names: Vec<(EntityId, crate::craft_names::CraftName)>,
    /// Planets with a population row (SIM-30), ascending id; the owner is
    /// the planet's [`UnitView::owner`].
    #[serde(default)]
    pub colonies: Vec<crate::colony::ColonyView>,
    /// Switched-on point defence, sorted by entity id and `Order::Special` slot.
    #[serde(default)]
    pub active_point_defence: Vec<(EntityId, u8)>,
    /// Stations whose Recrew toggle is on (`Sim::is_recrewing`), ascending by entity id.
    #[serde(default)]
    pub recrewing: Vec<EntityId>,
    #[serde(default)]
    pub a1_specials: crate::specials::SpecialView,
    /// Every craft in warp or dropping out of it (the attack approach and
    /// scripted warp moves), ascending entity id. Derived from the sim's warp
    /// record and the craft's speed; no state of its own.
    #[serde(default)]
    pub warp_rows: Vec<WarpRow>,
    /// Every craft whose cloak is not off, ascending entity id: the renderer's ramp over the
    /// device's `effectTimer`. Presentation only.
    #[serde(default)]
    pub cloak_rows: Vec<CloakRow>,
    /// Beams in flight under `beam_damage_at_end` (#1068): fired, their damage not yet applied, sorted by
    /// shooter, weapon, target and end tick. Empty when the switch is off. Derived from the weapons state.
    #[serde(default)]
    pub beam_rows: Vec<BeamRow>,
    /// The shots in flight that fly by their own flight under `ordnance_flight` (#1068): where each is and which way
    /// it heads, by shot id. Empty when the switch is off. Derived from the weapons state; no state of its own.
    #[serde(default)]
    pub shot_rows: Vec<ShotRow>,
    /// The map's nebulae a mission moved or removed (#1485), ascending index into `MapDef::regions`: a
    /// removed one is drawn nowhere, a moved one at `drawn`. Every other region is as the map placed it.
    #[serde(default)]
    pub region_rows: Vec<(u32, crate::regions::RegionState)>,
    /// Every active transport as `(carrier, target)`, ascending carrier (#1551): the effect on
    /// both and the carrier's lit button. Derived from the transporter state.
    #[serde(default)]
    pub transport_rows: Vec<(EntityId, EntityId)>,
    /// Armada I wormhole gates' opening state and model scale, ascending id (#1481).
    #[serde(default)]
    pub wormhole_gates: Vec<GateRow>,
    /// Craft in an Armada I wormhole's entry or exit queue, ascending id (#1481).
    #[serde(default)]
    pub transit_rows: Vec<TransitRow>,
    /// The live centres of the Armada I asteroid fields that move along a belt path (#1482), ascending index
    /// into `MapDef::regions`. Every other region stands where the map placed it.
    #[serde(default)]
    pub field_centres: Vec<(u32, Vec3)>,
    /// Completed Fleet Operations allied-repair upgrades, by yard id.
    #[serde(default)]
    pub allied_repair_yards: Vec<EntityId>,
    /// Seats whose setup said `Control::Ai` or `Control::RemoteAi`, ascending id.
    #[serde(default)]
    pub ai_seats: Vec<PlayerId>,
    /// The build-cost rules of each seat that has any (race resources and latinum factor, computer
    /// cost handicap), ascending seat. Derived from the economy's rows; no state of its own.
    #[serde(default)]
    pub cost_rules: Vec<CostRule>,
    /// Damaged craft of computer sides without a yard that are flying to an open spot at their base (Fleet Operations),
    /// ascending id. Other warp moves are not in it. Derived; no state of its own.
    #[serde(default)]
    pub ai_retreating: Vec<EntityId>,
    /// Craft of computer sides that carry the mark of a repair trip they left for by themselves
    /// ([`crate::repair::Repairs::trip_marked`]), ascending id: a computer player gives them no new goal. Copied from
    /// the simulation's state each tick.
    #[serde(default)]
    pub trip_marked: Vec<EntityId>,
    /// Craft that take an order to a repair yard: they can get there and need something a yard repairs. Ascending id.
    /// Derived; no state of its own.
    #[serde(default)]
    pub yard_takes: Vec<EntityId>,
    /// Producers a craft they built is still leaving through their build output (the way out the production node
    /// gives it), ascending id. A yard animated by its building holds its pose while this lasts. Derived; no state of
    /// its own.
    #[serde(default)]
    pub launching_yards: Vec<EntityId>,
    /// Craft on a station's dock, ascending by station, a freighter before a craft in for repairs. Derived; no state
    /// of its own.
    #[serde(default)]
    pub docked_craft: Vec<DockedCraft>,
    /// Craft a yard is taking apart, from the moment the yard starts, ascending id. Derived; no state of its own.
    #[serde(default)]
    pub recycled_at_yard: Vec<EntityId>,
    /// Craft a weapon enhancer or a sensor scrambler aura reaches this tick, objects whose own speed boost runs and
    /// craft a psionic insanity holds, ascending by unit then kind: the wave lights the renderer draws on their hulls.
    /// Derived from the special-weapon effects; presentation only.
    #[serde(default)]
    pub aura_rows: Vec<AuraRow>,
    /// The effects that show an icon in a Fleet Operations single-unit display's effect bar, in effect order: ascending
    /// by unit, the effects of one unit in the order they were cast. Empty outside the three Fleet Operations hook
    /// profiles. Derived from the special-weapon effects; presentation only.
    #[serde(default)]
    pub effect_bar_rows: Vec<EffectBarRow>,
    #[serde(default)]
    pub armada_one_victory: Option<crate::victory::ArmadaOneVictory>,
    /// Producers with a queue, a build in progress, a rally point, a weld, research pods, a berth
    /// or repair line, and repair ships with a target, ascending by id: what mission scripts read
    /// of them (the Roots loader's producer, station and repair ship fields).
    #[serde(default)]
    pub producer_rows: Vec<ProducerRow>,
    /// What mission scripts read back of simulation state no other row shows: turn rates, hidden
    /// units, wormhole links, travel switches and trade tallies (#2028 batch S1).
    #[serde(default)]
    pub script_reads: crate::script_reads::ScriptReadsView,
    /// The per-unit facts the engine's target-validity tests read, for the client's combat
    /// situation (Fleet Operations combat voice variants). Derived; presentation only.
    #[serde(default)]
    pub target_tests: TargetTestsView,
}

/// What the Armada II family's target-validity tests read of each unit, for readers outside the
/// simulation (the combat situation behind the Fleet Operations combat voice variants). Every list
/// ascends by id and holds only units that are not in the default state.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TargetTestsView {
    /// Units under the derelict latch (no crew left).
    pub derelicts: Vec<EntityId>,
    /// Units a mission barred as a target (`AllowAsTarget`): bit `p` set bars seat `p`.
    pub barred: Vec<(EntityId, u32)>,
    /// The per-team "invalid as target" marks (`combat::invalid_target`): bit `p` set marks it for
    /// seat `p`.
    pub invalid_marks: Vec<(EntityId, u32)>,
    /// Units inside a nebula kind with `hideContents`.
    pub nebula_hidden: Vec<EntityId>,
    /// Units whose current order is a search and destroy.
    pub searching: Vec<EntityId>,
}

impl TargetTestsView {
    pub fn is_derelict(&self, id: EntityId) -> bool {
        self.derelicts.binary_search(&id).is_ok()
    }

    /// A mission barred `id` as a target for seat `by`.
    pub fn barred_for(&self, id: EntityId, by: PlayerId) -> bool {
        by.0 < 32 && self.barred.binary_search_by_key(&id, |r| r.0).is_ok_and(|i| self.barred[i].1 & (1 << by.0) != 0)
    }

    /// `id` carries the "invalid as target" mark for seat `by`.
    pub fn marked_for(&self, id: EntityId, by: PlayerId) -> bool {
        by.0 < 32 && self.invalid_marks.binary_search_by_key(&id, |r| r.0).is_ok_and(|i| self.invalid_marks[i].1 & (1 << by.0) != 0)
    }

    pub fn in_hiding_nebula(&self, id: EntityId) -> bool {
        self.nebula_hidden.binary_search(&id).is_ok()
    }

    pub fn is_searching(&self, id: EntityId) -> bool {
        self.searching.binary_search(&id).is_ok()
    }
}

/// One producer as mission scripts read it ([`WorldView::producer_rows`]).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProducerRow {
    pub id: EntityId,
    /// The queued items in order, the one being built first.
    pub queue: Vec<ContentKey>,
    /// The build in progress as `[ticks done, ticks it takes]`: a yard's started head or a rig's weld.
    pub building: Option<[u64; 2]>,
    /// Where its new craft go: the rally point set on it (an entity rally at that entity's position).
    pub rally: Option<Vec3>,
    /// A yard or trading station: where its craft go while no rally point is set on it.
    #[serde(default)]
    pub default_rally: Option<Vec3>,
    /// The unit it last finished, while that is in the match.
    #[serde(default)]
    pub last_built: Option<EntityId>,
    /// The ticks its last build had left when it was stopped; zero once the next one starts, and
    /// after a build that was finished.
    #[serde(default)]
    pub time_left: u64,
    /// The site a construction rig is welding.
    pub welding: Option<EntityId>,
    /// Its research pods, by slot.
    pub pods: Vec<EntityId>,
    /// The freighter or trader holding its transfer berth (a mining, trading or starbase berth).
    #[serde(default)]
    pub docked: Option<EntityId>,
    /// The craft in its transfer berth's line: the one at the berth first, then those waiting in
    /// the order they joined.
    #[serde(default)]
    pub dock_line: Vec<EntityId>,
    /// The phase of the trader at its trade berth: 0 none or just docked, 1 loading, 2 unloading,
    /// 3 in the one tick its visit ends (the Roots loader's `TradingStation.DockingState`).
    #[serde(default)]
    pub docking_state: u8,
    /// The Ferengi trader on its way to or trading at this station.
    #[serde(default)]
    pub ferengi: Option<EntityId>,
    /// The ship docked at its repair berth and being repaired.
    #[serde(default)]
    pub repairing: Option<EntityId>,
    /// Its repair line, head first.
    #[serde(default)]
    pub repair_line: Vec<EntityId>,
    /// On a repair ship: the ship it is ordered to repair.
    #[serde(default)]
    pub repair_target: Option<EntityId>,
}

impl ProducerRow {
    /// The row of `id` in `rows`, made empty when missing.
    pub(crate) fn entry(rows: &mut std::collections::BTreeMap<EntityId, ProducerRow>, id: EntityId) -> &mut ProducerRow {
        rows.entry(id).or_insert_with(|| ProducerRow { id, ..ProducerRow::default() })
    }
}

impl WorldView {
    /// The producer row of `id`, if it has one.
    pub fn producer(&self, id: EntityId) -> Option<&ProducerRow> {
        self.producer_rows.binary_search_by_key(&id, |r| r.id).ok().map(|i| &self.producer_rows[i])
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradeDisplay {
    pub to: PlayerId,
    /// Dilithium, latinum and metal delivered to `to`, indexed by the sender's seat.
    pub sent: [[Fixed; 3]; PlayerId::MAX_PLAYERS as usize],
}

/// Cargo and command state used by the stock mission queries, in entity order.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MissionCargoView {
    pub holds: Vec<crate::economy::view::CargoView>,
    pub stopped_cargo_ships: Vec<EntityId>,
    pub full_resource_holds: Vec<EntityId>,
    /// What is left of each stock resource in every resource node, by stock slot, ascending id
    /// (the Roots loader's `resources`). View rows only, outside the digest.
    #[serde(default)]
    pub nodes: Vec<(EntityId, [Fixed; crate::economy::RESOURCES])>,
    /// Every cargo ship's trade state, ascending id (the Roots loader's `CargoShip`).
    #[serde(default)]
    pub cargo_ships: Vec<CargoShipRow>,
    /// Every colony ship with a colonize order, ascending id (the Roots loader's `Colony`).
    #[serde(default)]
    pub colony_ships: Vec<ColonyShipRow>,
}

/// A cargo ship's trade route and hold ([`MissionCargoView::cargo_ships`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CargoShipRow {
    pub id: EntityId,
    /// The station its route starts at.
    pub start: Option<EntityId>,
    /// The station its route is bound for.
    pub goal: Option<EntityId>,
    /// On a goods route between two trading stations.
    pub trading: bool,
    /// The resource its route loads or ships.
    pub next: Option<crate::command::TradeResource>,
    pub hold: Option<CargoHoldRow>,
}

/// What a cargo ship holds ([`CargoShipRow::hold`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CargoHoldRow {
    pub amount: Fixed,
    /// The resource held; `None` for goods.
    pub resource: Option<crate::command::TradeResource>,
    /// Goods: the station they were loaded at and their value per unit.
    pub goods: Option<(EntityId, Fixed)>,
}

/// A colony ship's order counters ([`MissionCargoView::colony_ships`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColonyShipRow {
    pub id: EntityId,
    pub planet: EntityId,
    pub colonists: Fixed,
    pub initial_colonists: Fixed,
    pub initial_population: Fixed,
}

impl MissionCargoView {
    pub fn hold(&self, id: EntityId) -> Option<&crate::economy::view::CargoView> {
        self.holds.binary_search_by_key(&id, |hold| hold.entity).ok().map(|i| &self.holds[i])
    }

    /// The amounts of the resource node `id`, by stock slot.
    pub fn node(&self, id: EntityId) -> Option<&[Fixed; crate::economy::RESOURCES]> {
        self.nodes.binary_search_by_key(&id, |r| r.0).ok().map(|i| &self.nodes[i].1)
    }

    pub fn cargo_ship(&self, id: EntityId) -> Option<&CargoShipRow> {
        self.cargo_ships.binary_search_by_key(&id, |r| r.id).ok().map(|i| &self.cargo_ships[i])
    }

    pub fn colony_ship(&self, id: EntityId) -> Option<&ColonyShipRow> {
        self.colony_ships.binary_search_by_key(&id, |r| r.id).ok().map(|i| &self.colony_ships[i])
    }
}

/// Ammunition is sparse. Units with no authored stores have no row.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AmmunitionView {
    pub stores: Vec<(EntityId, [[Fixed; 2]; 3])>,
    pub resupplying: Vec<(EntityId, u8, EntityId)>,
    pub supplied: Vec<EntityId>,
}

impl AmmunitionView {
    pub fn stores_for(&self, id: EntityId) -> Option<[[Fixed; 2]; 3]> {
        self.stores.binary_search_by_key(&id, |row| row.0).ok().map(|i| self.stores[i].1)
    }

    pub fn resupply_target(&self, id: EntityId, slot: u8) -> Option<EntityId> {
        self.resupplying.binary_search_by_key(&(id, slot), |&(provider, mount, _)| (provider, mount))
            .ok().map(|i| self.resupplying[i].2)
    }
}

/// A torpedo in flight under `ordnance_flight`, as the drawing needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShotRow {
    /// The sim's shot number: ascending in the order the shots fired in.
    pub id: u32,
    pub shooter: EntityId,
    pub weapon: ContentKey,
    pub target: EntityId,
    /// Where the shot is now in simulation space.
    pub pos: Vec3,
    /// X and Z components of the flight direction.
    pub heading: (Fixed, Fixed),
    /// Vertical component of the flight direction.
    pub heading_y: Fixed,
}

/// A beam whose life has not ended: the sim still holds it, and applies its damage on tick `ends`
/// unless the beam is lost before (its shooter or target gone, the target phased, out of range).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BeamRow {
    pub shooter: EntityId,
    pub weapon: ContentKey,
    pub target: EntityId,
    /// The sim tick the beam's hit is applied on (fire tick plus the weapon's `duration`); the view that step
    /// makes has the next tick and no row for the beam.
    pub ends: Tick,
    pub attachment: Option<BeamAttachment>,
}

/// Model-space endpoints chosen at fire for an Armada I phaser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BeamAttachment {
    pub mount: u8,
    pub muzzle: Vec3,
    pub target: Vec3,
}

/// An Armada I wormhole gate's opening state (#1481).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GateState {
    Closed,
    Opening,
    Open,
    Closing,
}

/// Which spline a craft going through a stock wormhole is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitPhase {
    /// From where it joined down into the gate.
    Entering,
    /// From the partner's centre out to the plane.
    Exiting,
}

/// A stock wormhole gate for the renderer: the scale is the gate model's uniform scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateRow {
    pub id: EntityId,
    pub state: GateState,
    pub scale: Fixed,
}

/// A craft going through an Armada I wormhole (#1481). The renderer draws it `stretch` times
/// longer along its forward axis and `1 / stretch` across it, its nose pitched to `pitch` (the
/// sine of the angle above the plane, negative going down). Its position is the unit's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitRow {
    pub id: EntityId,
    /// The entry gate while entering, the exit gate while exiting.
    pub gate: EntityId,
    pub phase: TransitPhase,
    pub stretch: Fixed,
    pub pitch: Fixed,
}

impl WorldView {
    pub fn construction_count(&self, player: PlayerId, def: ContentKey) -> u32 {
        self.construction_counts.binary_search_by_key(&(player, def), |&(key, _)| key)
            .map_or(0, |i| self.construction_counts[i].1)
    }

    /// `id`'s wormhole transit, if it is in one.
    pub fn transit(&self, id: EntityId) -> Option<&TransitRow> {
        self.transit_rows.binary_search_by_key(&id, |row| row.id).ok().map(|i| &self.transit_rows[i])
    }

    /// The gate row of `id`, if it is an Armada I gate.
    pub fn wormhole_gate(&self, id: EntityId) -> Option<&GateRow> {
        self.wormhole_gates.binary_search_by_key(&id, |row| row.id).ok().map(|i| &self.wormhole_gates[i])
    }
}

/// Where a craft is in its cloak.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CloakPhase {
    Engaging,
    Cloaked,
    Disengaging,
}

/// One craft's cloak for the renderer: the phase and, while engaging or disengaging, the ticks
/// left of the `total` the transition takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloakRow {
    pub id: EntityId,
    pub phase: CloakPhase,
    pub left: Tick,
    pub total: Tick,
}

/// Where a craft is in its warp (SIM-36).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WarpPhase {
    /// On its way from impulse speed to warp speed.
    Entering,
    /// At warp speed.
    AtWarp,
    /// Dropping out of warp.
    Leaving,
}

/// One craft's warp for the renderer (#1102 part 1).
///
/// `ramp_start` and `ramp_len` say how far the craft is into the short ramp of
/// its entry or exit: `tick - ramp_start` of `ramp_len` ticks.
///
/// Under `warp_shape` (#1102 part 2) they are the stored ramp: the tick it
/// began and its length, fixed when it began. The speed does not change over
/// that ramp (the craft holds its speed and is shifted forward, then is at warp
/// speed; leaving is the mirror image), so the ramp is the time of the stretch
/// to draw. At warp the row keeps the entry's ramp, which is then over
/// (`tick - ramp_start >= ramp_len`). A craft loaded from a snapshot older than
/// the stored ramp has a row of length zero.
///
/// Without the switch the ramp is the smooth speed change between impulse and
/// warp speed: `ramp_len` is that change's length in ticks, and `ramp_start` is
/// worked out from the craft's speed, so it is exact for a ramp that runs
/// unbroken and is clamped to the current tick otherwise. At warp it is the
/// tick the ramp would have begun to end now (`tick - ramp_len`).
///
/// `phase` is the contract; the ramp fields are presentation hints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WarpRow {
    pub id: EntityId,
    pub phase: WarpPhase,
    pub ramp_start: Tick,
    pub ramp_len: u32,
    /// The craft's stretch factor at full warp: the one the ramp's length and shift are made from (the sim's own rule,
    /// derived from the craft's speeds, one source for the drawing). Never below one.
    #[serde(default = "one")]
    pub stretch: Fixed,
}

fn one() -> Fixed {
    Fixed::ONE
}

impl WorldView {
    /// Live beams of this weapon from this shooter to the specified target.
    pub fn beams_at(&self, shooter: EntityId, weapon: ContentKey, target: EntityId) -> impl Iterator<Item = &BeamRow> {
        let key = (shooter, weapon, target);
        let at = self.beam_rows.partition_point(|r| (r.shooter, r.weapon, r.target) < key);
        self.beam_rows[at..].iter().take_while(move |r| (r.shooter, r.weapon, r.target) == key)
    }

    /// Whether any beam of this weapon from this shooter to the target is still live.
    pub fn beam_held(&self, shooter: EntityId, weapon: ContentKey, target: EntityId) -> bool {
        self.beams_at(shooter, weapon, target).next().is_some()
    }

    /// The flown shot `id`, if the sim still holds it (it has not hit, expired or been shot down).
    pub fn shot_row(&self, id: u32) -> Option<&ShotRow> {
        self.shot_rows.binary_search_by_key(&id, |row| row.id).ok().map(|i| &self.shot_rows[i])
    }

    /// The craft's cloak row, if its cloak is not off.
    pub fn cloak_of(&self, id: EntityId) -> Option<&CloakRow> {
        self.cloak_rows.binary_search_by_key(&id, |row| row.id).ok().map(|i| &self.cloak_rows[i])
    }

    /// The craft's warp row, if it is in warp or dropping out.
    pub fn warp_of(&self, id: EntityId) -> Option<&WarpRow> {
        self.warp_rows.binary_search_by_key(&id, |row| row.id).ok().map(|i| &self.warp_rows[i])
    }

    pub fn is_recrewing(&self, id: EntityId) -> bool {
        self.recrewing.binary_search(&id).is_ok()
    }

    pub fn point_defence_on(&self, id: EntityId, slot: u8) -> bool {
        self.active_point_defence.binary_search(&(id, slot)).is_ok()
    }

    pub fn perceived_owner(&self, id: EntityId) -> Option<PlayerId> {
        let unit = self.unit(id)?;
        Some(match self.perceived_owners.binary_search_by_key(&id, |row| row.0) {
            Ok(i) => self.perceived_owners[i].1,
            Err(_) => unit.owner,
        })
    }

    /// `id`'s real owner: the one a temporary takeover holding it took it from, else its owner.
    pub fn real_owner(&self, id: EntityId) -> Option<PlayerId> {
        let unit = self.unit(id)?;
        Some(match self.real_owners.binary_search_by_key(&id, |row| row.0) {
            Ok(i) => self.real_owners[i].1,
            Err(_) => unit.owner,
        })
    }

    /// `id` stands in a facility's docking queue ([`Self::dock_queued`]).
    pub fn in_dock_queue(&self, id: EntityId) -> bool {
        self.dock_queued.binary_search(&id).is_ok()
    }

    /// The units `player` sees, ascending id: its team's and whatever its
    /// team's sensors reach (`crate::sensors`). Everything when the view
    /// carries no visibility data; nothing for a player it does not know.
    pub fn visible_to(&self, player: PlayerId) -> Vec<&UnitView> {
        self.listed_for(&self.visibility, player)
    }

    /// Whether the ground under `at` is in `player`'s sight: not the same as seeing the object there, which a large
    /// one is by its edge. Everywhere when the view carries no sight.
    pub fn spot_in_sight(&self, player: PlayerId, at: Vec3) -> bool {
        self.sight.as_ref().is_none_or(|map| map.covers(player, at.x, at.z))
    }

    /// The units `player`'s own scan holds, ascending id: [`Self::visible_to`] without what
    /// only an ally sees.
    pub fn scanned_by(&self, player: PlayerId) -> Vec<&UnitView> {
        self.listed_for(&self.scanned, player)
    }

    fn listed_for(&self, sight: &[(PlayerId, Vec<EntityId>)], player: PlayerId) -> Vec<&UnitView> {
        if sight.is_empty() {
            return self.units.iter().collect();
        }
        match sight.binary_search_by_key(&player, |v| v.0) {
            Ok(i) => sight[i].1.iter().filter_map(|&id| self.unit(id)).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn unit(&self, id: EntityId) -> Option<&UnitView> {
        self.units.binary_search_by_key(&id, |u| u.id).ok().map(|i| &self.units[i])
    }

    /// The team of `id`, also of an effect object that is gone while something of it still destroys units.
    pub fn owner_of(&self, id: EntityId) -> Option<PlayerId> {
        self.unit(id).map(|u| u.owner)
            .or_else(|| self.gone_objects.binary_search_by_key(&id, |row| row.0).ok().map(|i| self.gone_objects[i].1))
    }

    /// The name the simulation drew for the craft from its class's `possibleCraftNames`.
    pub fn craft_name(&self, id: EntityId) -> Option<crate::craft_names::CraftName> {
        self.craft_names.binary_search_by_key(&id, |n| n.0).ok().map(|i| self.craft_names[i].1)
    }

    /// Whether the craft carries the special-forces flag (`Edit::SpecialForces`).
    pub fn is_special_forces(&self, id: EntityId) -> bool {
        self.attrs.special_forces.binary_search(&id).is_ok()
    }

    /// Whether the craft has something to do: it is under way, attacks, repairs or is repaired, or colonises a planet.
    pub fn is_busy(&self, id: EntityId) -> bool {
        let attrs = &self.attrs;
        attrs.under_way.binary_search(&id).is_ok()
            || attrs.order_rows.binary_search_by_key(&id, |row| row.unit).is_ok_and(|i| {
                let row = &attrs.order_rows[i];
                row.attack.is_some() || row.repair != crate::attrs::RepairJob::None
            })
            || self.mission_cargo.colony_ship(id).is_some()
    }

    /// Whether the craft is currently queued for or undergoing yard repair (derived from `attrs.order_rows`).
    pub fn is_getting_repaired(&self, id: EntityId) -> bool {
        self.attrs
            .order_rows
            .binary_search_by_key(&id, |r| r.unit)
            .ok()
            .is_some_and(|i| self.attrs.order_rows[i].repair == crate::attrs::RepairJob::GettingRepaired)
    }

    /// Whether the craft carries the mark of a repair trip ([`WorldView::trip_marked`]).
    pub fn is_trip_marked(&self, id: EntityId) -> bool {
        self.trip_marked.binary_search(&id).is_ok()
    }

    /// Whether the craft is currently queued for yard repair or executing an AI retreat warp.
    pub fn is_retreating(&self, id: EntityId) -> bool {
        self.is_getting_repaired(id) || self.ai_retreating.binary_search(&id).is_ok()
    }

    /// `cost` as `player` pays it for a build: [`Economy::build_cost`](crate::economy::Economy::build_cost)
    /// as the view carries its rules (unused resources zeroed, the latinum factor, then the unit cost
    /// modifier and a computer seat's handicap, truncated).
    pub fn build_cost(&self, player: PlayerId, cost: &[Fixed]) -> Vec<Fixed> {
        let Ok(i) = self.cost_rules.binary_search_by_key(&player, |r| r.player) else { return cost.to_vec() };
        let r = &self.cost_rules[i];
        let scaled = crate::economy::seat::scaled_by(r.latinum_scale, &r.unused, cost);
        if r.factor.is_none() && r.unit_cost.is_none() {
            return scaled;
        }
        let (unit, handicap) = (r.unit_cost.map_or(1.0, f32::from_bits), r.factor.map_or(1.0, f32::from_bits));
        scaled.into_iter().map(|c| crate::ai_handicap::scale_cost(c, unit, handicap)).collect()
    }

    /// The most of stock slot `slot` the team of `player` can hold:
    /// [`Economy::store_cap`](crate::economy::Economy::store_cap) as the view carries it. `None`: no maximum.
    pub fn store_cap(&self, db: &sta_content::ContentDb, player: PlayerId, slot: usize) -> Option<Fixed> {
        crate::economy::store_cap_of(db, slot, || self.attrs.seats.iter().find(|seat| seat.player == player).and_then(|seat| seat.dilithium_cap))
    }

    /// Whether `player`'s builds take crew from the team:
    /// [`Economy::uses_crew`](crate::economy::Economy::uses_crew) as the view carries it.
    pub fn uses_crew(&self, player: PlayerId) -> bool {
        !self.cost_rules.binary_search_by_key(&player, |r| r.player).is_ok_and(|i| self.cost_rules[i].crew_free)
    }

    pub fn player(&self, id: PlayerId) -> Option<&PlayerView> {
        self.players.binary_search_by_key(&id, |p| p.id).ok().map(|i| &self.players[i])
    }
}

/// One entity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnitView {
    pub id: EntityId,
    /// [`ContentKey::NONE`] for units not made from content (today's sim).
    pub def: ContentKey,
    pub owner: PlayerId,
    pub pos: Vec3,
    /// Unit vector in XZ, `(x, z)`.
    pub heading: (Fixed, Fixed),
    /// Units per second.
    pub speed: Fixed,
    /// `[now, max]`.
    pub hull: [Fixed; 2],
    /// `[now, max]` per facing: fore, aft, port, starboard. Without
    /// directional shields all four show the one pool.
    pub shields: [[Fixed; 2]; 4],
    pub flags: UnitFlags,
    /// Building or under construction, 0..1.
    pub progress: Option<Fixed>,
    /// `[now, max]`; absent when unit crew has not been initialized.
    #[serde(default)]
    pub crew: Option<[Fixed; 2]>,
    /// `[now, max]`; absent until special energy has a live row.
    #[serde(default)]
    pub energy: Option<[Fixed; 2]>,
    /// `[movement, special weapon]` autonomy, 0 low, 1 medium, 2 high
    /// (SIM-38); craft and stations carry it, `None` for other entities and for
    /// sources that do not track it.
    #[serde(default)]
    pub autonomy: Option<[u8; 2]>,
}

/// What an effect on a unit is, for its effect-bar icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EffectBarKind {
    /// A weapon the unit has been granted for a time (`extraWeapon`), `granted` the weapon class.
    ExtraWeapon { granted: ContentKey },
    /// A line-of-sight effect of a spy or sleeper agent: the caster sees what the unit sees.
    LineOfSight,
    /// A slowing special's slow.
    Slow,
}

/// One effect on a unit that may show an icon in the effect bar ([`WorldView::effect_bar_rows`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectBarRow {
    pub unit: EntityId,
    pub kind: EffectBarKind,
    /// The weapon class that cast it; [`ContentKey::NONE`] when no class is known.
    pub caster: ContentKey,
    /// Ticks the effect has left; `None` for one that does not run out (the slow).
    pub ticks_left: Option<Tick>,
}

/// Which aura or effect a craft carries, for its wave light ([`WorldView::aura_rows`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AuraKind {
    /// A weapon enhancer (`affectorType` 1).
    Weapons,
    /// A sensor scrambler (`affectorType` 2).
    Sensors,
    /// Its own speed boost (a station's too).
    Speed,
    /// A psionic insanity that holds it.
    Insanity,
}

/// One craft an aura reaches or an effect holds: the craft, the kind and the weapon that casts it (the first one, when
/// several of a kind reach the craft).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuraRow {
    pub unit: EntityId,
    pub kind: AuraKind,
    pub weapon: ContentKey,
}

/// A craft on a station's dock ([`WorldView::docked_craft`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DockedCraft {
    pub station: EntityId,
    /// In for repairs; else a freighter or a trader that loads or unloads.
    pub for_repairs: bool,
    pub craft: EntityId,
}

/// Unit state bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct UnitFlags(pub u8);

impl UnitFlags {
    pub const CLOAKED: UnitFlags = UnitFlags(1);
    pub const DYING: UnitFlags = UnitFlags(1 << 1);
    pub const BUILDING: UnitFlags = UnitFlags(1 << 2);
    /// A craft is docked at this facility for transfer or repair (RND-21).
    /// Derived each tick so a client that joins or loads mid-dock sees it.
    pub const DOCKED: UnitFlags = UnitFlags(1 << 3);
    pub const SELECTABLE: UnitFlags = UnitFlags(1 << 4);
    /// Hull never falls below one (bench `Immortal`).
    pub const IMMORTAL: UnitFlags = UnitFlags(1 << 5);
    /// Fires nothing (bench `Weapons` off).
    pub const WEAPONS_OFF: UnitFlags = UnitFlags(1 << 6);
    /// Does not move (bench `Engines` off).
    pub const ENGINES_OFF: UnitFlags = UnitFlags(1 << 7);

    pub fn contains(self, other: UnitFlags) -> bool {
        self.0 & other.0 == other.0
    }

    /// These bits set or cleared.
    pub fn with(self, other: UnitFlags, on: bool) -> UnitFlags {
        UnitFlags(if on { self.0 | other.0 } else { self.0 & !other.0 })
    }
}

impl std::ops::BitOr for UnitFlags {
    type Output = UnitFlags;
    fn bitor(self, o: UnitFlags) -> UnitFlags {
        UnitFlags(self.0 | o.0)
    }
}

/// How one player stands toward another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Relation {
    Ally,
    Neutral,
    Enemy,
}

/// A craft or station that took another's place under the Fleet Operations hooks, and what the
/// after-match log makes of it (`crate::ship_log`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefitRecord {
    pub source: EntityId,
    pub vessel: EntityId,
    /// Whose log entry the vessel goes by: its own, or that of the first ship of the line it goes on.
    pub log_id: EntityId,
    /// The class that entry was opened with, which it keeps.
    pub entry: ContentKey,
    pub owner: PlayerId,
    pub definition: ContentKey,
    pub clock: Tick,
    /// How an entry of its own says the vessel came about; `Built` on one that goes on.
    pub origin: LogOrigin,
}

/// One seat's build-cost rules ([`WorldView::build_cost`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CostRule {
    pub player: PlayerId,
    pub latinum_scale: Fixed,
    /// Per stock slot: the seat's race does not use the resource.
    pub unused: Vec<bool>,
    /// A computer seat's cost handicap, the factor's `f32` bits.
    pub factor: Option<u32>,
    /// The match's unit cost modifier, `f32` bits; `None` for one.
    #[serde(default)]
    pub unit_cost: Option<u32>,
    /// The seat's race pays no crew for a build ([`WorldView::uses_crew`]).
    #[serde(default)]
    pub crew_free: bool,
}

/// One player.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerView {
    pub id: PlayerId,
    pub team: TeamId,
    /// Stock per resource id (0 dilithium, 1 latinum, 2 metal, 3 biomatter).
    pub resources: Vec<Fixed>,
    /// `[in use, capacity]`.
    pub officers: [Fixed; 2],
    pub eliminated: bool,
    /// Toward every other player, ascending id.
    pub relations: Vec<(PlayerId, Relation)>,
    /// Current initialized crew stock; None means the source has no crew state.
    #[serde(default)]
    pub crew: Option<Fixed>,
}

/// What one step of a [`WorldSource`](crate::WorldSource) produces.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TickOutput {
    pub view: Arc<WorldView>,
    pub events: Vec<SimEvent>,
}
