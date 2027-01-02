//! What happened during a tick (S4).
//!
//! - Emitted in a deterministic order, identical on every peer, so marks and
//!   mission triggers can key on them. Not hashed separately: they follow
//!   from state.
//! - Client-side events the sim never sees (`OrderIssued`,
//!   `SelectionChanged`) are Bevy messages in `sta64_shared::sim_link`.
//! - Evolution: new variants freely; consumers must ignore unknown ones.

use serde::{Deserialize, Serialize};
use sta_content::ContentDb;
use sta_content::stock_special::is_repulsion_wave;
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, Tick, Vec3};

use crate::specials::rules::repulsion_wave_registers;

pub use crate::command::Target;

/// How a unit left the world, on [`SimEvent::Destroyed`] (#1433). Rule (read from the Armada II
/// executable, static; measured on the original for a weapons kill, a scripted explode and a
/// self-destruct): the original throws hull pieces only when a unit leaves through its explode
/// routine and is not being decommissioned; removals that only expire the unit throw none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Removal {
    /// It exploded: the end of its dying phase (any lethal damage), a scripted explode
    /// (`Edit::Kill`), a self-destruct.
    Exploded,
    /// It was destroyed while a decommission order was under way (the order's own end
    /// retires the unit without a `Destroyed`).
    Decommissioned,
    /// A script removed it (`Edit::Remove`), or it went with what held it (a construction
    /// site, a production child): no explosion of its own, and the client shows and says nothing.
    Removed,
    /// A single-use Fleet Operations construction yard shed its hull in pieces.
    YardFragmented,
    /// A single-use Fleet Operations construction yard was disassembled.
    YardDisassembled,
    /// A stock Armada II black hole drew in the craft and its hull pieces.
    BlackHole { centre: Vec3 },
    /// A mine array went off with its `selfDestruct` explosion of radius `radius` at its target's place `at`.
    Detonated { at: Vec3, radius: Fixed },
}

/// Something that happened in a tick.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum SimEvent {
    Spawned { id: EntityId },
    /// A unit left the world. `by`: who destroyed it, if anyone; `cause`: how it left
    /// (#1433), which the client's hull pieces follow.
    Destroyed { id: EntityId, by: Option<EntityId>, cause: Removal },
    Fired { shooter: EntityId, weapon: ContentKey, hardpoint: u8, target: Target },
    /// `facing`: 0 fore, 1 aft, 2 port, 3 starboard. `shield`/`hull`: damage
    /// taken by each. An explosion ring's hit names no weapon ([`ContentKey::NONE`]), and only an
    /// artillery round's ring names a shooter; any other's has `by` [`EntityId::NONE`].
    Hit { target: EntityId, by: EntityId, weapon: ContentKey, facing: u8, shield: Fixed, hull: Fixed, at: Vec3 },
    ShieldsDown { id: EntityId, facing: u8 },
    BuildStarted { builder: EntityId, what: ContentKey },
    Built { builder: EntityId, id: EntityId },
    Delivered { player: PlayerId, resource: u8, amount: Fixed },
    CloakChanged { id: EntityId, on: bool },
    /// A command that was ignored, by its `(player, seq)`.
    Rejected { player: PlayerId, seq: u32 },
    PlayerEliminated { player: PlayerId },
    /// A mission's presentation, passed through from
    /// [`Edit::Present`](crate::command::Edit::Present) the tick it applied.
    Present(crate::present::Presentation),
    /// The actual ID allocated by a successful SCRIPT `Edit::SpawnRequest`.
    /// This accompanies ordinary `Spawned`, not a liveness guarantee: a
    /// later command or combat can destroy the entity during the same tick.
    /// Consumers must match an outstanding unique request and check the view.
    /// Appended to preserve every existing postcard event tag.
    ScriptSpawned { request: u64, id: EntityId },
    /// Accepted player mission text, in command application order. The
    /// originating `(player, seq)` identifies it within this tick; it is not
    /// a chat-display instruction or a keyboard event. See `MissionText` in
    /// [`crate::command::CommandKind`]. Appended after spawn receipts.
    MissionText { player: PlayerId, seq: u32, text: String },
    /// A point-defence weapon switched on or off (SIM-37), by an order or by
    /// running out of special energy. Only with `Features::pd_energy`.
    /// Appended to preserve every existing postcard event tag.
    PointDefenceChanged { id: EntityId, on: bool },
    /// A freighter changed what it is doing in its mining cycle (RND-29): the renderer
    /// draws the beam while `Mining` and the berth while `Unloading` from it (the sim itself
    /// circles the node). Not hashed with the state; a miner is announced when its phase
    /// changes and when a stop, move or new order takes it off its work (a phase a loaded save
    /// resumes in is not announced until the next change).
    /// Appended to preserve every existing postcard event tag.
    /// `dock`: the station it unloads at, when `phase` is `Unloading`.
    MinerPhase { id: EntityId, phase: MinerPhase, node: EntityId, dock: Option<Vec3> },
    /// A craft's move order cannot be served: it is held walled in (SIM-22,
    /// order kept for now) or the stuck-order watch ended it after a replan
    /// and a second window without getting nearer along its route. Raised once per order, the tick the hold
    /// starts or, failing that, when the watch ends it. Not hashed.
    /// Appended to preserve every existing postcard event tag.
    OrderBlocked { id: EntityId },
    /// The sim ended a craft's move order itself (the stuck-order watch): its
    /// target and queued legs are cleared. A controller that remembers the
    /// order should forget it; `OrderBlocked` alone does not mean that (the
    /// SIM-22 hold keeps the order). Not hashed. Appended to preserve every
    /// existing postcard event tag.
    OrderAbandoned { id: EntityId },
    /// A replacement weapon or Evolution retired one object and created its successor.
    Replaced { old: EntityId, new: EntityId, select: bool },
    /// A craft or station's hull reached zero and its dying phase began (`dying_phase`,
    /// #1100): it stays in the world, drawn, until its [`SimEvent::Destroyed`], which names
    /// the same `by` (the first lethal hitter). Without the switch a unit at zero hull is
    /// destroyed on the same tick and no `Dying` is sent. Appended to preserve every
    /// existing postcard event tag.
    Dying { id: EntityId, by: Option<EntityId> },
    /// An Armada I wormhole gate starts to open (its definition's `openSound`, #1481).
    WormholeOpening { gate: EntityId },
    /// An Armada I wormhole gate starts to close (its definition's `closeSound`, #1481).
    WormholeClosing { gate: EntityId },
    /// A craft reached the end of `from`'s entry spline and was set at `to`'s centre (#1481).
    WormholeTransported { craft: EntityId, from: EntityId, to: EntityId },
    /// A weapon's firing sound with no shot to draw: Fleet Operations 4 point defence on a miss, a replacement
    /// weapon under the Fleet Operations hooks. Appended to preserve event tags.
    WeaponFireSound { shooter: EntityId, weapon: ContentKey },
    /// A Fleet Operations vessel reached its next class through experience.
    RankPromoted { id: EntityId, owner: PlayerId },
    /// A Fleet Operations detector marks the position on its owner's minimap.
    CloakPing { owner: PlayerId, at: Vec3, radius: Fixed, shrink: Fixed, color: [Fixed; 3], ticks: Tick },
    /// The observer's camera moves to the ship infiltrated by a sleeper agent.
    SpyPlanted { observer: PlayerId, at: Vec3 },
    /// Artillery arrived at its fixed destination.
    GroundImpact { weapon: ContentKey, at: Vec3 },
    /// A recorded answer delivered to the mission controller in command order.
    MissionReply { player: PlayerId, seq: u32, reply: crate::present::MissionReply },
    /// A CannonImp mount resumed after its authored idle reset.
    CannonMuzzleReset { shooter: EntityId, weapon: ContentKey, hardpoint: u8 },
    /// A flag was delivered to a starbase that is hostile to its owner.
    FlagCaptured { owner: PlayerId, by: PlayerId },
    /// An enemy began towing a flag or released it.
    FlagTowChanged { owner: PlayerId, tug: PlayerId, towing: bool },
    /// An owner's nearby craft recalled its unattended flag.
    FlagRecovered { owner: PlayerId },
    /// A Defend Planet seat lost its assigned colony.
    DefendedPlanetLost { owner: PlayerId },
    /// A cloak engages (`on`) or starts to disengage, the moment the state changes: the engines
    /// say `eventCloakEngage` / `eventCloakDisengage` and play the device's `fireSound` /
    /// `offSound` then (read from the executable, static). `ticks` is the transition's length.
    /// [`SimEvent::CloakChanged`] keeps its meaning: the moment the cloak completes or drops.
    CloakStarted { id: EntityId, on: bool, weapon: ContentKey, ticks: Tick },
    /// Armada II family: a craft of a player entered a dangerous nebula (`nebulaType` 1 or 2) and
    /// the computer warns its owner, once per entry (#1740). Appended to preserve event tags.
    NebulaEntered { id: EntityId },
    /// Armada II family: a craft of a player in a nebula is below its `percentNebulaWarn` (crew in a
    /// nebula that switches life support off, or shields and hull after the nebula's damage). Said
    /// on every tick the rule holds; the client's event gate spaces the voice (#1740).
    NebulaWarning { id: EntityId },
    /// Right after a [`SimEvent::Fired`] at a unit: the hit location the shot rolled when it
    /// was made (Armada II family; `sta_content::target_hardpoints::AimLocation::index`),
    /// which its hit lands on and its drawing aims at. Appended to preserve event tags.
    HitLocationRolled { shooter: EntityId, weapon: ContentKey, hardpoint: u8, target: EntityId, location: u8 },
    /// An accepted order of a kind that takes a craft out of a mission script fleet in some game
    /// (B1b; the mission host applies each game's rule): a move or warp move naming one unit,
    /// and any build, mine, colonize, repair, search-and-destroy or scout order. `units`: the
    /// units it was applied to; `player`, `seq`: the command's; `by_script`: a mission script
    /// gave it in the seat's name ([`CommandKind::ScriptOrder`](crate::command::CommandKind)),
    /// the same on every peer and in replays. Not hashed. Appended to preserve event tags.
    Ordered { units: Vec<EntityId>, player: PlayerId, seq: u32, kind: OrderedKind, by_script: bool },
    /// After a [`SimEvent::Fired`] at a unit (and its [`SimEvent::HitLocationRolled`], if any),
    /// before that mount's next `Fired` at that target, in the original games: `firing`, the node of
    /// the weapon's resolved list the shot leaves from (`combat::fire_node`); `aim`, the node of
    /// the rolled location's resolved aim list it flies to. Indices count the listed names the
    /// unit's model has, in list order (`root` included). Sent when either is known. Armada I
    /// sends it for a shot at a point too, with [`EntityId::NONE`] as the target. Appended to
    /// preserve event tags.
    ShotNodes { shooter: EntityId, weapon: ContentKey, hardpoint: u8, target: EntityId, firing: Option<u16>, aim: Option<u16> },
    /// Fleet Operations hooks: a replacement weapon's `replacementEvent`, said by `speaker` (the
    /// new or the old vessel, `Sim::execute_replacement`) as the replacement happens. The old
    /// vessel may already be gone from the view. Not hashed. Appended to preserve event tags.
    ReplacementSaid { speaker: EntityId, weapon: ContentKey },
    /// A producer's running build of `what` was cancelled by its owner: the queue delete of the
    /// started job, or a stop of the producer (or of a rig welding a structure). A queued job that
    /// had not started is removed without one. The client's construction-cancelled advisor lines
    /// follow it. Not hashed. Appended to preserve event tags.
    BuildCancelled { builder: EntityId, what: ContentKey },
    /// A start the team could not pay was refused at `by`, and `shortage` was the first lack in the
    /// engines' test order ([`crate::production::afford::start_shortfall`]): a rig's structure on arrival at its site, or (Fleet
    /// Operations 4 and Roots hooks) a replacement weapon's activation or a build order paid as it is given. Nothing was charged. The
    /// client's shortage advisor lines follow it. Not hashed. Appended to preserve event tags.
    StartRefused { by: EntityId, shortage: crate::production::afford::Shortfall },
    /// Fleet Operations hooks: a replacement weapon's `selectMode` other than 2, after its
    /// [`SimEvent::Replaced`] (whose `select` is then false). Each of `results` is selected where
    /// `old` was selected, or wherever it is with `always` (`selectMode` 1), in `old`'s place in
    /// the selection; with `group` the first result joins `old`'s numbered groups. Selection and
    /// groups are the client's. Not hashed. Appended to preserve event tags.
    ReplacementSelect { old: EntityId, results: Vec<EntityId>, always: bool, group: bool },
    /// Right after the [`SimEvent::Destroyed`] of a craft or finished station: whose it was, where it was
    /// and its maximum shields then. The Armada II family computer players log every such loss on
    /// their strategic maps, weighed by those shields (read from the executable, static); the
    /// unit is gone from the view that comes with this event. Not hashed. Appended to preserve
    /// event tags.
    Lost { id: EntityId, owner: PlayerId, at: Vec3, max_shields: Fixed },
    /// Armada II family: an unowned scavenger set off home with the derelict `id` in tow (again,
    /// after a way home that failed), and the computer warns the derelict's owner (read from the
    /// executable, static). Not hashed. Appended to preserve event tags.
    SalvageTowStarted { id: EntityId },
    /// The engine's own changes of class (an evolver's end, ships that join, a ship that separates):
    /// the after-match log ends the entries of `old` and opens those of `new`, both with `how`
    /// (Armada II family; read from the executables, static). Before the [`SimEvent::Replaced`] of
    /// the same change. Not hashed. Appended to preserve event tags.
    Transformed { old: Vec<EntityId>, new: Vec<EntityId>, how: sta_content::def::LogOrigin },
    /// `new` took the name of `old`, whose place it takes (`replacementKeepName`, a promotion): a
    /// tactical camera on `old` goes on with `new` (read from the hooks, static). The first ship or
    /// station of several. Not hashed. Appended to preserve event tags.
    NameHandedOn { old: EntityId, new: EntityId },
    /// Armada II family: a pause of the team `owner`, launched by `weapon`, took hold at `at`, whether or not it
    /// caught a craft; the computer warns of it (read from the executables, static). Not hashed. Appended to preserve
    /// event tags.
    PauseLanded { owner: PlayerId, weapon: ContentKey, at: Vec3 },
    /// A builder stands as near to its building site as it gets and the planner finds no way in, whose grid holds
    /// neither ships nor moving fields: the order ended ([`SimEvent::OrderAbandoned`] follows). `from`: where the builder stands. Not
    /// raised for an order the stuck-order watch ended. Appended to preserve every existing postcard event tag.
    SiteOutOfReach { builder: EntityId, site: Vec3, from: Vec3 },
    /// An order ended, a mission script's included, and the craft is well short of its goal: a move that stops at the nearest point
    /// it can reach, or an order the stuck-order watch ended ([`SimEvent::OrderAbandoned`] came with it). Not raised
    /// while the order stands, for a craft just short of its goal, for an attack an idle craft began itself, nor for a
    /// system that aims the craft again by itself. It is what the client tells the player. Not hashed. Appended to
    /// preserve every existing postcard event tag.
    OrderFellShort { id: EntityId },
    /// Right after a [`SimEvent::Hit`] on a planet with a population that reached its surface: the people it cost. The
    /// hit itself reports no hull. Not hashed. Appended to preserve every existing postcard event tag.
    PeopleLost { planet: EntityId, by: EntityId, people: Fixed },
    /// A craft or station left the world without a [`SimEvent::Destroyed`] and not by a decommission order, for the
    /// after-match log. Not hashed. Appended to preserve every existing postcard event tag.
    Departed { id: EntityId, how: Departure },
    /// Boarders of `race` (empty when they had none) took `id` for the seat `by`, for the after-match log. Not hashed.
    /// Appended to preserve every existing postcard event tag.
    Boarded { id: EntityId, by: PlayerId, race: String },
    /// The shot of the [`SimEvent::Fired`] before it (same mount, same target) missed its hit roll: it does no damage
    /// and nothing of it is flown or kept, and no [`SimEvent::Hit`] follows. The shot paid, sounded and reloaded as
    /// one that hits; whether anything leaves the ship is the weapon class's (`combat::hit_roll::miss_leaves_the_ship`). Sent after that shot's
    /// [`SimEvent::ShotNodes`], if any, and before that mount's next `Fired` at that target, so the drawing can fly
    /// the shot past its target. Not hashed. Appended to preserve every existing postcard event tag.
    ShotMissed { shooter: EntityId, weapon: ContentKey, hardpoint: u8, target: EntityId },
    /// A fire cycle that made no shot and is heard and seen all the same (`forceAudioVisual`): the weapon's fire
    /// sound and its owner's fire animation. Appended to preserve every existing postcard event tag.
    EmptyFireCycle { shooter: EntityId, weapon: ContentKey },
    /// The ships of a fusing weapon start to gather round `leader`, which says the weapon's `eventFire`.
    /// Not hashed. Appended to preserve every existing postcard event tag.
    FusionStarted { leader: EntityId, weapon: ContentKey },
    /// A fusion of `owner`'s was called off before its ship was built. Not hashed. Appended to preserve
    /// every existing postcard event tag.
    FusionCancelled { owner: PlayerId, weapon: ContentKey },
    /// A mission script took the queued `what` out of `builder`'s build queue (`pop`, `clear`,
    /// `remove`), so a computer player stops counting it. Nothing is announced. Not hashed.
    /// Appended to preserve event tags.
    ScriptDequeued { builder: EntityId, what: ContentKey },
    /// The configured hatch explosion at the victim’s position.
    InfestationExplosion { weapon: ContentKey, at: Vec3 },
}

/// How a unit went that nobody destroyed ([`SimEvent::Departed`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Departure {
    /// An unowned scavenger brought the derelict home.
    Salvaged,
    /// A script put another object in its place that takes no replacement link.
    Replaced,
}

impl SimEvent {
    /// The [`SimEvent::ShotNodes`] that follows the `Fired` of a shot at a point or at nothing, when a node fired it.
    pub(crate) fn node_of_a_shot_at_a_point(shooter: EntityId, weapon: ContentKey, hardpoint: u8, firing: Option<u16>) -> Option<Self> {
        firing.map(|_| Self::ShotNodes { shooter, weapon, hardpoint, target: EntityId::NONE, firing, aim: None })
    }

    /// The unit hit and its attacker, when this is a hit the target registers: its alert, answer to the
    /// attacker, under-attack voice, distress call and fleet timing follow such hits only. Not registered:
    ///
    /// - a shot of ordnance with `registerTargetHit = 0` ([`ContentDb::registers_target_hit`]);
    /// - a hit that names no attacker: the ring of a self-destruct, a latinum load or a mine array, and what drones do;
    /// - a repulsion wave's, but in Armada I ([`repulsion_wave_registers`]).
    ///
    /// An artillery round's ring names its shooter and no weapon, so it registers whatever its launcher's
    /// `registerTargetHit` says (Armada II family: read from the executable and the hooks, static;
    /// Armada I: inferred).
    pub fn registered_hit(&self, db: Option<&ContentDb>) -> Option<(EntityId, EntityId)> {
        match *self {
            SimEvent::Hit { target, by, weapon, .. }
                if by != EntityId::NONE
                    && db.is_none_or(|db| {
                        db.registers_target_hit(weapon)
                            && (repulsion_wave_registers(db.profile()) || !db.weapon(weapon).is_some_and(is_repulsion_wave))
                    }) => Some((target, by)),
            _ => None,
        }
    }

    /// The unit hit and its attacker, when this is a registered hit by an enemy: what the original keeps as the time
    /// of a unit's last enemy hit. `enemies(target, attacker)` is `None` when one of the two is no longer in the
    /// world. A shot whose shooter is gone does not count, but an artillery round's ring does, whoever fired it: the
    /// original asks the shot for its shooter, while the ring carries a team, which STA64 does not keep (Armada II
    /// family: read from the executable and the Roots hooks, static; Armada I and Native follow the same rule, unread).
    pub fn enemy_hit(&self, db: Option<&ContentDb>, enemies: impl FnOnce(EntityId, EntityId) -> Option<bool>) -> Option<(EntityId, EntityId)> {
        let (target, by) = self.registered_hit(db)?;
        let ring = matches!(self, SimEvent::Hit { weapon, .. } if *weapon == ContentKey::NONE);
        enemies(target, by).unwrap_or(ring).then_some((target, by))
    }
}

/// The order kinds [`SimEvent::Ordered`] reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum OrderedKind {
    /// A plain move of one unit.
    Move,
    /// A warp move of one unit.
    MoveWarp,
    Build,
    Mine,
    Colonize,
    /// A yard repair (also a priority one) or a repair ship's repair order.
    Repair,
    SearchAndDestroy,
    Scout,
    /// A player's move or warp move onto a wormhole gate, of any number of units.
    Wormhole,
}

/// Where a freighter is in `ToNode -> Mining -> ToDock -> Unloading` ([`SimEvent::MinerPhase`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MinerPhase {
    /// On its way to the resource.
    ToNode,
    /// At the resource, filling its hold.
    Mining,
    /// Carrying the load to the station.
    ToDock,
    /// At the station, unloading.
    Unloading,
    /// Mining ended (a new order, or nothing left to mine).
    Idle,
}
