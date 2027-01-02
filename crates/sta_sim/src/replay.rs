//! Replay files (S7): a game's setup, its command log and digests.
//!
//! - A [`Replay`] holds what a game started from ([`GameSetup`] minus the
//!   content database, which is too big to embed: the file carries its hash
//!   and the loader supplies the database), every command applied, and the
//!   sim's digest at intervals. Controllers are not recorded or rerun; their
//!   commands are in the log like any player's.
//! - [`Recorder`] steps a [`Sim`] and logs as it goes; [`Replay::play`] runs
//!   a replay from tick 0 and checks every digest, so a desync (or a sim
//!   change that breaks old replays) names the first tick that differs.
//! - Wire format: magic `STAR`, a `u16` format version, then `postcard`; in
//!   the development format ([`DEV_FORMAT`]) the recording build's
//!   [`SIM_FINGERPRINT`] follows ([`crate::fingerprint`]).
//!   The body also carries [`SEAM_REV`] and the content hash; [`Replay::decode`]
//!   rejects a file whose magic, format, build fingerprint or seam revision it
//!   does not know, or whose body leaves trailing bytes.
//!   Content is checked when a game is built from the replay.
//! - Until the first alpha the format number is frozen (see [`FORMAT_VERSION`]):
//!   a change to the simulation or to this layout raises no number; the
//!   fingerprint refuses files of other builds.
//! - [`GameOptions`] is recorded explicitly (since format 2). When it gains
//!   fields, add them here (with a format bump after the first alpha).
//! - Format 3 adds [`StartRec`]: whether the game was started with each seat's
//!   race start forces (`Sim::from_setup_with_starts`, Instant Action) and a
//!   hash of the loadouts that produced. The loadouts themselves are not in
//!   the file: they come from the race ODFs, which the player of the replay
//!   supplies ([`Replay::play_with_starts`]). Formats 1 and 2 are rejected.
//! - Format 4 (CON-35) records the content lineage and pack names of the
//!   recording peer and, for a networked game, of every other peer
//!   (MODDING_DECISIONS D10). They are informational; only the content
//!   hash is checked. Older formats are refused, not migrated: their content
//!   hash is of the pre-CON-35 kind and can match no current database.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, MapDef};
use sta_core::{PlayerId, TeamId, Tick};

use sta_content::Races;

use crate::command::Command;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::source::WorldSource;
use crate::{SEAM_REV, SIM_FINGERPRINT, Sim};

/// First four bytes of every replay file.
pub const MAGIC: [u8; 4] = *b"STAR";
/// Bumped when the layout of [`Replay`] changes. Format 4 (CON-35) adds the
/// lineage and pack names and carries the keyed content digest's hash;
/// format 5 adds `ControlRec::RemoteAi` and digests the AI seats, so the
/// digests of a replay with a computer player differ from format 4's.
/// Format 6 adds single-job cancellation and digests production job identities.
/// Format 7 records the Armada I Director's Cut match option.
/// Format 8 (SIM-76) logs the move mode of `Order::Move` (a new field in the
/// middle of the command bytes): formats 6 and 7 are refused, not migrated, as
/// their commands no longer decode alike.
/// Format 9 (#1102) records the match option "warp allowed" (a new field of the options in the
/// header): format 8 is refused, not migrated.
/// Format 10 (#1480) carries the map's wormhole partners (`MapDef::wormhole_links`, a new field of
/// the embedded map): format 9 is refused, not migrated.
/// Format 11 (#1484) carries the crew and hull a map stores for a placed unit
/// (`MapObject::initial`, a new field of the embedded map's objects): format 10 is refused,
/// not migrated.
/// Format 12 (#1485) carries the map's nebula labels (`MapDef::region_labels`, a new field of the
/// embedded map): earlier formats are refused, not migrated.
/// Format 14 (#1433) may log `Edit::Remove` (an appended edit tag, which an older build cannot read):
/// earlier formats are refused, not migrated. (13 is reserved for another change.)
/// Format 15 (#1482) carries the map's Armada I asteroid belts (`MapDef::belt_paths` and `belts`, new
/// fields of the embedded map): earlier formats are refused, not migrated.
/// Format 16 (#1576) may log `Edit::ScriptPause` (an appended edit tag): earlier formats are
/// refused, not migrated.
/// Format 17 adds Stand Down and the alpha stock and Fleet Ops 4 combat rules.
/// Format 18 records player answers to mission presentation and scripted wormhole exits.
/// Format 19 stores the authored win condition in the embedded map.
/// Format 20 records the Armada I multiplayer diplomacy mode.
/// Format 21 records games with Armada I's shared exploration grid.
/// Format 22 integrates the seeded service order for freighters arriving on the same tick.
/// Format 23 (#1717) changes the smooth flight model's turn limits and Fleet Operations braking for
/// the Armada II family; the content digest does not move for Sta2Classic, so the format is what
/// refuses an older recording that would diverge: format 22 is refused, not migrated.
/// Format 24 (#1724; 23 is #1721's) runs the cloaking core rules per game (#1724): most leave the
/// content digest unchanged, so earlier recordings with a cloak are refused, not replayed into a desync.
/// Format 25 (#1727) flies Armada II engine Borg craft by their own control: earlier recordings
/// with Borg craft would desync, so format 24 is refused, not replayed.
/// Format 26 (#1780) applies the Fleet Operations hook keys in all three FO profiles: allied gifts,
/// the FO cloak and other rules change under Fo3 and Fo4 where the content digest may not move, so
/// format 25 is refused, not replayed into a desync.
/// Format 27 pays Fleet Operations promotion payouts without the seat race's latinum factor: a
/// mod's authored factor leaves the content digest unchanged, so format 26 is refused, not replayed
/// into a desync.
/// Format 28 holds a nebula creator's engines while its cloud grows, a rule the
/// content digest does not record: earlier formats are refused, not replayed into a desync.
/// Format 29 runs the FO fighter, allied-repair upgrade, BuildYard and cease-fire rules under all
/// three FO profiles: they change Fo3 and Fo4 play where the content digest may not move, so
/// earlier formats are refused, not replayed into a desync.
/// Format 30 mines Armada II family freighters at the node's rate times the freighter race's
/// factor, keeps one pool per resource on a node, and lets a freighter carry only the resources
/// it has a hold for: the content digest does not record these rules, so earlier formats are
/// refused, not replayed into a desync.
/// Format 31 varies nebula damage by `damageVariance`, hits the nebula flux's
/// square box once per nebula kind, searches for a quantum singularity's exit as the original
/// does and lets Roots latinum objects expire: the variance moves every nebula's content digest,
/// the other rules only that of keys at the old clamps or a Roots latinum `autoExpireTime`, so
/// earlier formats are refused, not replayed into a desync.
/// Format 32 follows the Dominion War hook's ship-upgrade pod redirect in Fo3 and the stock split
/// in Fo4, the FO hooks' repair-yard queue weight and stock Armada II's own-yards-only repair
/// rule: none moves the content digest, so earlier formats are refused, not replayed into a desync.
/// Format 33 (#1865) steers round a rotated station's box rather than its bounding circle, in the
/// profiles with station rotation: the content digest does not move, so format 32 is refused, not
/// replayed into a desync.
/// Format 34 builds a replacement (weapon swap, rank promotion) with its owner's shield-capacity
/// upgrade in the new maximum before current shields carry over as a fraction: the content digest
/// does not record this, so earlier formats are refused, not replayed into a desync.
/// Format 35 (#1739) raises a human craft's alert from red to yellow when it engages a stock
/// cloaking device in Armada II and the stock devices of Fo3 and FleetOps4, and has a Roots craft
/// built with a stock cloaking device whose `stepSize` is zero engage its cloak: neither moves the
/// content digest, so format 34 is refused, not replayed into a desync.
/// Earlier parity formats still decode and retain their recorded digest checks.
/// Format 36 enables deferred repeat construction and checks the technology
/// of waiting FO 4 jobs. Format 35 has the same layout and keeps its rules.
/// Format 37 (#1740) has a `nebulaType` 3 nebula end the drones' damage over time on the craft
/// inside it in the Armada II family, and carries `nebulaType` in the content digest of a nebula
/// that sets it: format 36 is refused, not replayed into a desync.
/// Format 38 (#1766, #1764, #1769) refuses attack, anchored attack, transport attack and
/// search-and-destroy from a craft without the COMBAT type bit, ends a craft's warp when a special
/// on a weapon without `warpEnable` is ordered, follows a commanded special with an attack or a
/// stop by `switchToAttack` and `needTarget`, and offers the tech-assimilation beam only below
/// `maxExtraWeapons` (Armada II family): a craft's orders after a special differ, so formats 36
/// and 37 are refused, not replayed into a desync.
/// Format 39 (#1767) draws each craft's name from its class's `possibleCraftNames` with the
/// simulation's random sequence, as the originals do (a name in use gives way to the first unused
/// one unless the craft is a hero; a repeat takes a letter suffix): the draw moves the random
/// sequence of every game with named craft, so format 38 is refused, not replayed into a desync.
/// Format 40 (#1739) keeps a Fleet Operations cloak's engage request pending while special energy
/// is short and holds the cloak off for its `shotDelay` after a decloak: a cloak order that an
/// earlier build refused or accepted now goes the other way, so format 39 is refused, not
/// replayed into a desync.
/// Format 41 logs `Edit::ImmediateCloak` (an appended edit tag, which an older build cannot read):
/// a mission's immediate cloak puts the device straight into the fully cloaked state with no cost
/// or timer, where earlier builds ran a normal engage (Armada I) or did nothing (Fleet Operations
/// entity scripts), so format 40 is refused, not replayed into a desync.
/// Format 42 (#1739) has Roots engage a stock cloaking device whose `stepSize` reads zero on every
/// spawn (map objects, script spawns, starting units), not only on a yard's, and lets a Roots craft
/// of the fire-from-cloak `avoidanceClass` fire its regular weapons from a full cloak: neither moves
/// the content digest, so format 41 is refused, not replayed into a desync.
/// Format 43 (#1768) tests Armada II family station sites in three layers: `footprintBuffer`
/// widens only the map-edge test (inside `MAP_EDGE_BUFFER`) and the station grid, starbases block
/// only through the grid, and Fleet Operations use the stock box: a build order an earlier build
/// refused or accepted now goes the other way, so format 42 is refused, not replayed into a
/// desync.
/// Format 44 rolls an Armada II family shot's hit location when the shot is made, with the
/// facing blend of `cfgFACING_WEIGHT`, and carries it to the hit: the random sequence and the
/// damaged systems of every Armada II family battle differ, so format 43 is refused, not
/// replayed into a desync.
/// Format 45 (#883) runs the Fleet Operations special-weapon effect keys per game: a Uni drain
/// spreads its rate over its time and each hit drains on its own, a Uni boarding hit sends one
/// party that acts when its time runs out, an extra-weapon re-hit keeps the longer time, Roots
/// applies every effect once at `affectedSystems = 99`, `oneTimeMode` resource weapons grant
/// once, `requiredCrew` checks the 3.x crew pool, and `ignoreShotDelayEffects`, `autoExpireTime`
/// and resource weapons take effect only where the original reads them: a match's outcome
/// differs, so earlier formats are refused, not replayed into a desync.
/// Format 46 (sweep slice R5) lets an ion storm grow, hold for its `lifeTimer` and shrink, harming craft only
/// until it shrinks: the storm lives longer than an earlier build let it, so format 45 is refused, not replayed into
/// a desync.
/// Format 47 adds the tech level to `GameOptions` (an instant-action or network game plays with
/// the tree the tech-level ODF names for it, not the map's), grants a finished Fleet Operations
/// research station's `buildItem#Provided` research, and gives a map object without a label its
/// class `label`: format 46 is refused.
/// Format 48 has the Fleet Operations family's smooth craft accelerate at `backwardAccel` times
/// the forward acceleration for the whole approach to a point at rest, read an explicit zero as
/// a value, and ask for the hooks' speed behind a moving chase point; the smooth models' deploy
/// reach takes the full turn rate, nebula damage keeps a negative value and an Armada II family
/// ion storm's damage is a whole number. Most of this leaves the content digest as it was, so
/// formats 44 to 47 are refused, not replayed into a desync.
/// Format 49 (#1946) gates a cloak order on the device's research for every cloaking device
/// class, not only the phase device: a cloak order an earlier build accepted is now refused
/// until the research is built, and the content digest does not move, so formats 44 to 48 are
/// refused, not replayed into a desync.
/// Format 50 (#1975) flies an Armada II family shot to the aim node of the location it rolled
/// when it was made, fires a multi-node mount from its node nearest the target for the aim and
/// the facing blend, and lets a reflected shot or beam roll its location on its new target: a
/// match's outcome differs, so formats 44 to 49 are refused, not replayed into a desync.
/// Format 51 (#1765) follows Armada I in four rules: a `restrictFireArc` weapon fires only in
/// the fixed bow wedge, a positive `collisionRadius` is the unit radius (reversed by #2119), life support drains
/// crew at a `lifeSupportLoss` of zero, and yard and repair-beam service reads `RepairTime` as
/// the whole system's time. The last two leave the content digest as it was, so formats 44 to
/// 50 are refused, not replayed into a desync.
/// Format 52 (#1968, sweep slice R2) reads the build and repair keys per game: each Fleet
/// Operations build admits a replacement past its own fleet-cap or tech test only by the key it
/// reads (`warpIn` skips the whole test), a cloaked repair ship repairs nothing under 3.x as well,
/// `canRepairshipRepair = 0` keeps repair ships away, and an Armada II family nebula blocks
/// station sites only through the station grid unless `canWeBuildInHere` or `addToPathPlanner = 0`
/// lets building inside: a match's outcome differs, so formats 44 to 51 are refused, not replayed into a
/// desync.
/// Format 53 (#1974, sweep slice R6): a repeated order leaves point defence without `toggle` on,
/// and a Fleet Operations craft with `turnToFire = 0` holds its heading while it stands and
/// shoots: a match's outcome differs, so formats 44 to 52 are refused, not replayed into a desync.
/// Format 54 (#1987, sweep M2 must-stops) stops keys a game ignores from acting in that profile: the
/// Armada II family drops the Armada I warp-on-move keys and applies the chant's speed factor to
/// hover-controlled craft only, Armada I drops the race mining factor,
/// and both classic games drop the replacement weapon class. A match's outcome differs, so
/// formats 44 to 53 are refused, not replayed into a desync.
/// Format 55 (#1994, sweep slice M2, combat and economy): Roots rolls its hit chance (with `hitChanceMod`)
/// and runs the numbered cannon cycle, a special's `regularWeaponDelay` holds the regular weapons
/// in the Armada II family, an absent `shieldsReturned` restores one half, and black holes act in
/// the Fleet Operations profiles: a match's outcome differs, so formats 44 to 54 are refused, not
/// replayed into a desync.
/// Format 56 (#1996, sweep slice M2, FO build and replacement keys): an `invincible` class takes no damage
/// and keeps its hull against scripts, a `priorityBuild` job goes behind the build in progress,
/// `transferExtraWeapons` carries extra-weapon effects to a replacement, and a reversed default
/// rally point is no longer clamped into the map: a match's outcome differs, so formats 44 to 55
/// are refused, not replayed into a desync.
/// Format 57 (sweep slice M2, flight keys): an Armada II family smooth craft whose physics file sets
/// `pitchOmega` changes its height by its pitch servo, flying along its pitched nose, and banks
/// into its turns by `rollCoupling` (a bank that is simulation state): a match's outcome differs,
/// so formats 44 to 56 are refused, not replayed into a desync.
/// Format 58 (#2004, sweep slice M2 leftovers): an Armada II family mine array (`minearray`) chases
/// enemy craft by its `acceleration`, `accelCont` and `drag` keys, blows up on them and flies home by
/// `returnSpeed` and `slowdownDist`; it stood still before, so a match's outcome differs and format
/// 57 is refused, not replayed into a desync.
///
/// **Frozen until the first alpha.** Format 59 ([`DEV_FORMAT`]) is the development format: pull
/// requests that change the simulation no longer raise the number (parallel requests formed
/// rebase chains over it, and before alpha no recording has to load in another build). Instead a
/// format-59 file ends with the [`SIM_FINGERPRINT`] of the build that recorded it (the trailer of
/// [`crate::fingerprint`], after the `postcard` body), and [`Replay::decode`] refuses one whose
/// fingerprint is not this build's ([`ReplayError::OtherBuild`]) before it reads the body. A layout change
/// needs no number either: it moves the fingerprint like any other sim change. Formats 58 and
/// earlier keep the rules above. At the first alpha the numbers move per change again.
pub const FORMAT_VERSION: u16 = DEV_FORMAT;
/// The replay format of every development build until the first alpha (see [`FORMAT_VERSION`]):
/// files in it are told apart by [`SIM_FINGERPRINT`], not by their number.
pub const DEV_FORMAT: u16 = 59;
pub(crate) const PRE_REPEAT_FORMAT: u16 = 35;

/// Supported pre-repeat journals also predate the name draw. Apply both
/// before placing starting units, even when the content hash matches.
pub(crate) fn journal_content(version: u16, db: &ContentDb) -> Option<Arc<ContentDb>> {
    (version <= PRE_REPEAT_FORMAT && !db.rules().pre_name_journal())
        .then(|| Arc::new(db.with_pre_repeat_rules()))
}

const PRE_FAIR_MINING_FORMAT: u16 = 21;
pub(crate) const PRE_A1_SCOUT_FORMAT: u16 = 20;
const PRE_A1_DIPLOMACY_FORMAT: u16 = 19;
const PRE_MAP_OBJECTIVE_FORMAT: u16 = 18;
pub(crate) const PRE_MISSION_REPLIES_FORMAT: u16 = 17;
/// Digest every this many ticks unless the recorder is told otherwise.
pub const DEFAULT_DIGEST_EVERY: Tick = 30;

/// Why a replay could not be read or played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayError {
    /// Not a replay file (wrong or missing magic).
    BadMagic,
    /// Written by a different layout of this file.
    FormatVersion { found: u16 },
    /// Recorded in the development format by a build with other simulation rules
    /// ([`SIM_FINGERPRINT`] `found`).
    OtherBuild { found: u64 },
    /// Written against another seam revision: commands may not decode alike.
    SeamRev { found: u32 },
    /// Truncated or corrupt body.
    Corrupt(String),
    /// The command log is not in tick order.
    Unordered,
    /// The supplied content is not the content the game was recorded with.
    ContentMismatch { expected: u64, found: u64 },
    /// The replay was recorded with race start forces and was played without
    /// race data ([`Replay::play`]).
    StartsNeedRaces,
    /// The race data supplied resolves other start forces than the recording's.
    StartsMismatch { expected: u64, found: u64 },
    /// The re-run's digest differs from the recorded one.
    Desync {
        tick: Tick,
        expected: u64,
        found: u64,
    },
}

impl std::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReplayError::BadMagic => write!(f, "not a replay file"),
            ReplayError::FormatVersion { found } if *found < FORMAT_VERSION => {
                write!(f, "replay format {found} is from an older STA64 (this build reads format {FORMAT_VERSION}). Play it with the build that recorded it.")
            }
            ReplayError::FormatVersion { found } => {
                write!(f, "replay format {found}, expected {FORMAT_VERSION}")
            }
            ReplayError::OtherBuild { found } => {
                write!(f, "replay was recorded by a different development build of STA64 (sim fingerprint {found:016x}, this build {SIM_FINGERPRINT:016x}). Play it with the build that recorded it.")
            }
            ReplayError::SeamRev { found } => {
                write!(f, "replay seam revision {found}, expected {SEAM_REV}")
            }
            ReplayError::Corrupt(e) => write!(f, "corrupt replay: {e}"),
            ReplayError::Unordered => write!(f, "replay commands are not in tick order"),
            ReplayError::ContentMismatch { expected, found } => {
                write!(
                    f,
                    "replay expects content rules {expected:#018x}. The mounted rules have digest {found:#018x}. Use the STA64 build, installation and mods used when recording."
                )
            }
            ReplayError::StartsNeedRaces => {
                write!(f, "replay was recorded with race start forces; play it with race data")
            }
            ReplayError::StartsMismatch { expected, found } => {
                write!(
                    f,
                    "race start forces hash {found:#018x}, replay was recorded with {expected:#018x}"
                )
            }
            ReplayError::Desync {
                tick,
                expected,
                found,
            } => {
                write!(
                    f,
                    "desync at tick {tick}: digest {found:#018x}, recorded {expected:#018x}"
                )
            }
        }
    }
}

impl std::error::Error for ReplayError {}

/// A seat, as stored (mirrors [`PlayerSetup`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatRec {
    pub id: PlayerId,
    pub team: TeamId,
    pub race: String,
    pub control: ControlRec,
}

/// [`Control`], as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControlRec {
    Human,
    Remote,
    Ai(String),
    Idle,
    /// A computer player run by the host, recorded by a non-host peer.
    RemoteAi(String),
}

/// How a recorded game's seats got their starting forces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartRec {
    /// `Sim::from_setup`: the map's own objects only.
    Bare,
    /// `Sim::from_setup_with_starts`; `loadouts` is [`crate::start::loadouts_hash`]
    /// of the recording's race data.
    Races { loadouts: u64 },
}

/// A command and the tick it was applied on (the tick the sim was at when
/// it was passed to `step`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Logged {
    pub tick: Tick,
    pub command: Command,
}

/// Where a peer's content came from (D10): shown, recorded, never compared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerRec {
    pub slot: PlayerId,
    /// `ContentDb::lineage` of the peer's content.
    pub lineage: String,
    /// `ContentDb::packs` of the peer's content, top first.
    pub packs: Vec<String>,
}

/// A recorded game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Replay {
    /// Rule version from the file header. Decoding an older layout normalizes it to format 20.
    #[serde(skip)]
    pub recording_format: u16,
    pub seam_rev: u32,
    /// `ContentDb::hash` of the content the game ran on: the first eight
    /// bytes of its rules digest (D10).
    pub content_hash: u64,
    /// `ContentDb::lineage` of the recording peer's content (format 4).
    pub lineage: String,
    /// `ContentDb::packs` of the recording peer's content, top first
    /// (format 4). Informational: a replay plays on any content whose
    /// digest matches, whatever its packs are called.
    pub packs: Vec<String>,
    /// Every other peer's lineage and packs in a networked game, as the
    /// host's `Start` lists them (NET-02 fills it); empty for a local game.
    pub peers: Vec<PeerRec>,
    pub seed: u64,
    pub map: MapDef,
    pub players: Vec<SeatRec>,
    pub options: GameOptions,
    pub starts: StartRec,
    /// Ascending tick, then `(player, seq)`.
    pub commands: Vec<Logged>,
    /// `(tick, digest)`, ascending; starts with tick 0.
    pub digests: Vec<(Tick, u64)>,
    /// The tick the recording stopped at.
    pub end_tick: Tick,
}

// Formats 17 and 18 used the same map body without the map's objective.
#[derive(Serialize, Deserialize)]
struct LegacyMap {
    name: String,
    label: Option<String>,
    mission: Option<String>,
    bounds: (sta_core::Vec3, sta_core::Vec3),
    starts: Vec<sta_content::StartPos>,
    objects: Vec<sta_content::MapObject>,
    regions: Vec<sta_content::Region>,
    scenery: sta_content::Scenery,
    wormhole_links: Vec<sta_content::WormholeLink>,
    region_labels: Vec<sta_content::RegionLabel>,
    belt_paths: Vec<sta_content::BeltPath>,
    belts: Vec<sta_content::AsteroidBelt>,
}

impl From<LegacyMap> for MapDef {
    fn from(old: LegacyMap) -> Self {
        let LegacyMap { name, label, mission, bounds, starts, objects, regions, scenery, wormhole_links, region_labels, belt_paths, belts } = old;
        Self { name, label, mission, bounds, starts, objects, regions, scenery, wormhole_links, wormhole_names: Vec::new(), object_names: Vec::new(), quad_shields: Default::default(), region_labels, belt_paths, belts, objective: Default::default(), a1_teams: Vec::new(), start_levels: Vec::new() }
    }
}

// The other supported historical maps end at objective. In postcard
// reading an extra team vector would consume the following seat records.
#[derive(Deserialize)]
struct PreTeamsMap {
    name: String,
    label: Option<String>,
    mission: Option<String>,
    bounds: (sta_core::Vec3, sta_core::Vec3),
    starts: Vec<sta_content::StartPos>,
    objects: Vec<sta_content::MapObject>,
    regions: Vec<sta_content::Region>,
    scenery: sta_content::Scenery,
    wormhole_links: Vec<sta_content::WormholeLink>,
    wormhole_names: Vec<sta_content::WormholeName>,
    region_labels: Vec<sta_content::RegionLabel>,
    belt_paths: Vec<sta_content::BeltPath>,
    belts: Vec<sta_content::AsteroidBelt>,
    objective: sta_content::MapObjective,
}

impl From<PreTeamsMap> for MapDef {
    fn from(m: PreTeamsMap) -> Self {
        Self {
            name: m.name, label: m.label, mission: m.mission, bounds: m.bounds, starts: m.starts,
            objects: m.objects, regions: m.regions, scenery: m.scenery, wormhole_links: m.wormhole_links,
            wormhole_names: m.wormhole_names, object_names: Vec::new(), quad_shields: Default::default(), region_labels: m.region_labels, belt_paths: m.belt_paths,
            belts: m.belts, objective: m.objective, a1_teams: Vec::new(), start_levels: Vec::new(),
        }
    }
}

fn pre_teams_map(m: &MapDef) -> impl Serialize + '_ {
    (
        &m.name, &m.label, &m.mission, &m.bounds, &m.starts, &m.objects, &m.regions, &m.scenery,
        &m.wormhole_links, &m.wormhole_names, &m.region_labels, &m.belt_paths, &m.belts, &m.objective,
    )
}

#[derive(Serialize, Deserialize)]
struct LegacyGameOptions {
    starting_resources: sta_content::StartingResources,
    officer_limit: u32,
    directors_cut: bool,
    allow_warp: bool,
}

#[derive(Serialize, Deserialize)]
struct LegacyReplay<M, O = LegacyGameOptions> {
    seam_rev: u32,
    content_hash: u64,
    lineage: String,
    packs: Vec<String>,
    peers: Vec<PeerRec>,
    seed: u64,
    map: M,
    players: Vec<SeatRec>,
    options: O,
    starts: StartRec,
    commands: Vec<Logged>,
    digests: Vec<(Tick, u64)>,
    end_tick: Tick,
}

impl From<LegacyGameOptions> for GameOptions {
    fn from(old: LegacyGameOptions) -> Self {
        let LegacyGameOptions {
            starting_resources,
            officer_limit,
            directors_cut,
            allow_warp,
        } = old;
        Self {
            starting_resources,
            officer_limit,
            directors_cut,
            allow_warp,
            ..Self::default()
        }
    }
}

// Postcard has no field boundaries. In formats 20, 21 and 35 the start tag
// immediately follows diplomacy. Reading a defaulted level would consume that tag.
#[derive(Serialize, Deserialize)]
struct PreLevelOptions(LegacyGameOptions, Option<crate::setup::ArmadaOneDiplomacy>);

impl From<PreLevelOptions> for GameOptions {
    fn from(old: PreLevelOptions) -> Self {
        Self {
            armada_one_diplomacy: old.1,
            ..old.0.into()
        }
    }
}

impl<M: Into<MapDef>, O: Into<GameOptions>> From<LegacyReplay<M, O>> for Replay {
    fn from(old: LegacyReplay<M, O>) -> Self {
        let LegacyReplay { seam_rev, content_hash, lineage, packs, peers, seed, map, players, options, starts, commands, digests, end_tick } = old;
        Self {
            recording_format: PRE_A1_SCOUT_FORMAT,
            seam_rev, content_hash, lineage, packs, peers, seed, players, starts, commands, digests, end_tick,
            options: options.into(),
            map: map.into(),
        }
    }
}

#[cfg(test)]
pub(crate) fn encode_legacy(replay: Replay, version: u16) -> Vec<u8> {
    let Replay { seam_rev, content_hash, lineage, packs, peers, seed, map, players, options, starts, commands, digests, end_tick, .. } = replay;
    let legacy = LegacyReplay {
        seam_rev, content_hash, lineage, packs, peers, seed, players, map, starts, commands, digests, end_tick,
        options: LegacyGameOptions { starting_resources: options.starting_resources, officer_limit: options.officer_limit,
            directors_cut: options.directors_cut, allow_warp: options.allow_warp },
    };
    let body = if version == PRE_A1_DIPLOMACY_FORMAT {
        let l = &legacy;
        postcard::to_allocvec(&(
            l.seam_rev, l.content_hash, &l.lineage, &l.packs, &l.peers, l.seed, pre_teams_map(&l.map),
            &l.players, &l.options, l.starts, &l.commands, &l.digests, l.end_tick,
        )).unwrap()
    } else {
        let LegacyReplay { seam_rev, content_hash, lineage, packs, peers, seed, map, players, options, starts, commands, digests, end_tick } = legacy;
        let MapDef { name, label, mission, bounds, starts: positions, objects, regions, scenery, wormhole_links, region_labels, belt_paths, belts, .. } = map;
        postcard::to_allocvec(&LegacyReplay {
            seam_rev, content_hash, lineage, packs, peers, seed, players, options, starts, commands, digests, end_tick,
            map: LegacyMap { name, label, mission, bounds, starts: positions, objects, regions, scenery, wormhole_links, region_labels, belt_paths, belts },
        }).unwrap()
    };
    [MAGIC.as_slice(), &version.to_le_bytes(), &body].concat()
}

impl Replay {
    /// The header of a game started from `setup`: no commands yet, no digests
    /// and `end_tick` 0. A recorder fills in the rest ([`Recorder`], or a
    /// client that steps its own sim and logs with [`Replay::log_step`]).
    pub fn new(setup: &GameSetup) -> Replay {
        Replay {
            recording_format: if setup.content.rules().legacy_a1_scouting() {
                PRE_A1_SCOUT_FORMAT
            } else if setup.content.rules().pre_name_journal() || setup.content.rules().legacy_fo_queues() {
                PRE_REPEAT_FORMAT
            } else {
                FORMAT_VERSION
            },
            seam_rev: SEAM_REV,
            content_hash: setup.content.hash(),
            lineage: setup.content.lineage().to_owned(),
            packs: setup.content.packs().to_vec(),
            peers: Vec::new(),
            seed: setup.seed,
            map: (*setup.map).clone(),
            players: setup
                .players
                .iter()
                .map(|p| SeatRec {
                    id: p.id,
                    team: p.team,
                    race: p.race.clone(),
                    control: match &p.control {
                        Control::Human => ControlRec::Human,
                        Control::Remote => ControlRec::Remote,
                        Control::Ai(n) => ControlRec::Ai(n.clone()),
                        Control::RemoteAi(n) => ControlRec::RemoteAi(n.clone()),
                        // Idle, and any seat kind added later: nothing sends for them.
                        _ => ControlRec::Idle,
                    },
                })
                .collect(),
            options: setup.options.clone(),
            starts: StartRec::Bare,
            commands: Vec::new(),
            digests: Vec::new(),
            end_tick: 0,
        }
    }

    /// Logs one step of a game: `commands` were applied at tick `before` and
    /// the sim then stood at tick `after` with `digest`. Commands go in
    /// `(player, seq)` order as the sim applies them, `end_tick` follows, and
    /// a digest is kept when `after` is a multiple of `every`.
    pub fn log_step(&mut self, before: Tick, commands: &[Command], after: Tick, digest: u64, every: Tick) {
        let mut sorted: Vec<&Command> = commands.iter().collect();
        sorted.sort_by_key(|c| c.sort_key());
        self.commands.extend(sorted.into_iter().map(|c| Logged {
            tick: before,
            command: c.clone(),
        }));
        self.end_tick = after;
        if after.is_multiple_of(every.max(1)) {
            self.digests.push((after, digest));
        }
    }

    /// The file's bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(64);
        out.extend_from_slice(&MAGIC);
        let version = self.recording_format.clamp(PRE_A1_SCOUT_FORMAT, FORMAT_VERSION);
        out.extend_from_slice(&version.to_le_bytes());
        let body = if matches!(
            version,
            PRE_A1_SCOUT_FORMAT | PRE_FAIR_MINING_FORMAT | PRE_REPEAT_FORMAT
        ) {
            // Preserve the recording's layout on a continued journal without
            // cloning the embedded map, command history or digest list.
            let o = &self.options;
            let options = PreLevelOptions(
                LegacyGameOptions {
                    starting_resources: o.starting_resources,
                    officer_limit: o.officer_limit,
                    directors_cut: o.directors_cut,
                    allow_warp: o.allow_warp,
                },
                o.armada_one_diplomacy,
            );
            postcard::to_allocvec(&(
                self.seam_rev,
                self.content_hash,
                &self.lineage,
                &self.packs,
                &self.peers,
                self.seed,
                pre_teams_map(&self.map),
                &self.players,
                options,
                self.starts,
                &self.commands,
                &self.digests,
                self.end_tick,
            ))
        } else {
            postcard::to_allocvec(self)
        };
        out.extend(body.expect("replay serialises"));
        if version == DEV_FORMAT {
            crate::fingerprint::append(&mut out);
        }
        out
    }

    /// Reads exactly one file, checking magic, format and seam revision.
    pub fn decode(bytes: &[u8]) -> Result<Replay, ReplayError> {
        if bytes.len() < 6 || bytes[..4] != MAGIC {
            return Err(ReplayError::BadMagic);
        }
        let found = u16::from_le_bytes([bytes[4], bytes[5]]);
        if !matches!(found, PRE_MISSION_REPLIES_FORMAT | PRE_MAP_OBJECTIVE_FORMAT | PRE_A1_DIPLOMACY_FORMAT | PRE_A1_SCOUT_FORMAT | PRE_FAIR_MINING_FORMAT | PRE_REPEAT_FORMAT | FORMAT_VERSION) {
            return Err(ReplayError::FormatVersion { found });
        }
        // A development-format file ends with the fingerprint of the build that recorded it:
        // another build's rules would not replay it, whatever its body says.
        let bytes = if found == DEV_FORMAT {
            match crate::fingerprint::strip(bytes, 6, "replay") {
                Ok(body) => body,
                Err(crate::fingerprint::Trailer::Missing) => {
                    return Err(ReplayError::Corrupt("no build fingerprint at the end".into()));
                }
                Err(crate::fingerprint::Trailer::Other(found)) => return Err(ReplayError::OtherBuild { found }),
            }
        } else {
            bytes
        };
        // Revision is the first postcard field. Reject it before decoding a
        // command payload using a different schema.
        let (seam, _): (u32, _) = postcard::take_from_bytes(&bytes[6..])
            .map_err(|e| ReplayError::Corrupt(e.to_string()))?;
        if seam != SEAM_REV {
            return Err(ReplayError::SeamRev { found: seam });
        }
        let corrupt = |e: postcard::Error| ReplayError::Corrupt(e.to_string());
        let (mut r, remaining) = if found == FORMAT_VERSION {
            postcard::take_from_bytes::<Replay>(&bytes[6..]).map_err(corrupt)?
        } else if found >= PRE_A1_SCOUT_FORMAT {
            let (old, rest) =
                postcard::take_from_bytes::<LegacyReplay<PreTeamsMap, PreLevelOptions>>(&bytes[6..])
                    .map_err(corrupt)?;
            (old.into(), rest)
        } else if found == PRE_A1_DIPLOMACY_FORMAT {
            let (old, rest) = postcard::take_from_bytes::<LegacyReplay<PreTeamsMap>>(&bytes[6..]).map_err(corrupt)?;
            (old.into(), rest)
        } else {
            let (old, rest) = postcard::take_from_bytes::<LegacyReplay<LegacyMap>>(&bytes[6..]).map_err(corrupt)?;
            (old.into(), rest)
        };
        r.recording_format = found.max(PRE_A1_SCOUT_FORMAT);
        if !r.options.valid_start_stock() || r.map.a1_teams.iter().any(|t| !t.stock.valid()) {
            return Err(ReplayError::Corrupt("invalid Armada I starting resources".into()));
        }
        if !remaining.is_empty() {
            return Err(ReplayError::Corrupt("trailing bytes".into()));
        }
        if r.seam_rev != SEAM_REV {
            return Err(ReplayError::SeamRev { found: r.seam_rev });
        }
        if r.commands.windows(2).any(|w| w[0].tick > w[1].tick) {
            return Err(ReplayError::Unordered);
        }
        Ok(r)
    }

    fn matches_legacy_a1_content(&self, content: &ContentDb) -> bool {
        !self.options.directors_cut && (content.matches_pre_directors_cut_hash(self.content_hash)
            || content.matches_pre_a1_attack_paths_hash(self.content_hash))
    }

    fn legacy_scout_content(&self, content: &ContentDb) -> Option<Arc<ContentDb>> {
        (self.recording_format == PRE_A1_SCOUT_FORMAT && content.profile() == sta_content::Profile::Sta1Classic
            && !content.rules().legacy_a1_scouting())
            .then(|| Arc::new(content.with_legacy_a1_scouting()))
    }

    /// The setup the game started from, on `content`, which must be the
    /// content it was recorded with.
    pub fn setup(&self, content: Arc<ContentDb>) -> Result<GameSetup, ReplayError> {
        let content = if content.hash() == self.content_hash {
            content
        } else if let Some(legacy) = content.with_legacy_a1_movement(self.content_hash)
            .or_else(|| content.with_legacy_a1_area_cannons(self.content_hash))
            .or_else(|| content.with_legacy_a1_cloaked_specials(self.content_hash))
            .or_else(|| content.with_legacy_a1_attitude(self.content_hash))
            .or_else(|| content.with_legacy_feature_rules(self.content_hash))
        {
            Arc::new(legacy)
        } else if self.matches_legacy_a1_content(&content) {
            content
        } else {
            return Err(ReplayError::ContentMismatch {
                expected: self.content_hash,
                found: content.hash(),
            });
        };
        let content = self.legacy_scout_content(&content).unwrap_or(content);
        let content = journal_content(self.recording_format, &content).unwrap_or(content);
        Ok(GameSetup {
            seed: self.seed,
            map: Arc::new(self.map.clone()),
            content,
            players: self
                .players
                .iter()
                .map(|p| PlayerSetup {
                    id: p.id,
                    team: p.team,
                    race: p.race.clone(),
                    control: match &p.control {
                        ControlRec::Human => Control::Human,
                        ControlRec::Remote => Control::Remote,
                        ControlRec::Ai(n) => Control::Ai(n.clone()),
                        ControlRec::RemoteAi(n) => Control::RemoteAi(n.clone()),
                        ControlRec::Idle => Control::Idle,
                    },
                })
                .collect(),
            options: self.options.clone(),
        })
    }

    /// Re-runs the game from tick 0 to [`Replay::end_tick`], checking each
    /// recorded digest. Returns the final sim.
    ///
    /// A replay recorded with race starts needs [`Replay::play_with_starts`].
    pub fn play(&self, content: Arc<ContentDb>) -> Result<Sim, ReplayError> {
        if self.starts != StartRec::Bare {
            return Err(ReplayError::StartsNeedRaces);
        }
        let sim = Sim::from_setup(&self.setup(content)?);
        self.play_from(sim, self.end_tick)
    }

    /// As [`Replay::play`], rebuilding the starting forces from `races` when
    /// the game was recorded with them. `races` must resolve the same
    /// loadouts as at recording time, else [`ReplayError::StartsMismatch`].
    pub fn play_with_starts(&self, content: Arc<ContentDb>, races: &Races) -> Result<Sim, ReplayError> {
        let setup = self.setup(content)?;
        let sim = match self.starts {
            StartRec::Bare => Sim::from_setup(&setup),
            StartRec::Races { loadouts } => {
                let found = crate::start::loadouts_hash(&setup, races);
                if found != loadouts {
                    return Err(ReplayError::StartsMismatch { expected: loadouts, found });
                }
                Sim::from_setup_with_starts(&setup, races).0
            }
        };
        self.play_from(sim, self.end_tick)
    }

    /// As [`Replay::play`], from `sim`, which must be the game's sim at tick
    /// 0 (a client that places starting forces builds it that way), and up to
    /// tick `until` (a capture stops before the log ends). Recorded digests
    /// at or before `until` are checked, tick 0's included.
    pub fn play_from(&self, mut sim: Sim, until: Tick) -> Result<Sim, ReplayError> {
        if let Some(legacy) = sim.content.as_deref().filter(|db| db.hash() != self.content_hash)
            .and_then(|db| db.with_legacy_a1_movement(self.content_hash)
                .or_else(|| db.with_legacy_a1_area_cannons(self.content_hash))
                .or_else(|| db.with_legacy_a1_cloaked_specials(self.content_hash))
                .or_else(|| db.with_legacy_a1_attitude(self.content_hash))
                .or_else(|| db.with_legacy_feature_rules(self.content_hash)))
        {
            sim.content = Some(Arc::new(legacy));
        }
        if let Some(legacy) = sim.content.as_deref().and_then(|db| self.legacy_scout_content(db)) {
            sim.content = Some(legacy);
        }
        if let Some(legacy) = sim.content.as_deref().and_then(|db| journal_content(self.recording_format, db)) {
            sim.content = Some(legacy);
        }
        let legacy_hash = sim.content.as_deref().filter(|db| {
            !sim.directors_cut && db.hash() != self.content_hash && self.matches_legacy_a1_content(db)
        }).map(|_| self.content_hash);
        let mut next_digest = 0;
        let mut next_cmd = 0;
        loop {
            let tick = sim.view().tick;
            while let Some(&(t, expected)) = self.digests.get(next_digest) {
                if t > tick {
                    break;
                }
                next_digest += 1;
                let found = legacy_hash.map_or_else(|| sim.digest(), |hash| sim.digest_with_content_hash(hash));
                if t == tick && found != expected {
                    return Err(ReplayError::Desync {
                        tick,
                        expected,
                        found,
                    });
                }
            }
            if tick >= until {
                return Ok(sim);
            }
            let mut batch = Vec::new();
            while let Some(l) = self.commands.get(next_cmd).filter(|l| l.tick <= tick) {
                batch.push(l.command.clone());
                next_cmd += 1;
            }
            sim.step(&batch);
        }
    }
}

/// Steps a [`Sim`] and logs what it was given and what it digested.
pub struct Recorder {
    sim: Sim,
    replay: Replay,
    every: Tick,
}

impl Recorder {
    /// Starts from `setup`, digesting every [`DEFAULT_DIGEST_EVERY`] ticks.
    pub fn new(setup: &GameSetup) -> Recorder {
        Recorder::with_interval(setup, DEFAULT_DIGEST_EVERY)
    }

    /// As [`Recorder::new`], digesting every `every` ticks (at least 1).
    pub fn with_interval(setup: &GameSetup, every: Tick) -> Recorder {
        Recorder::build(setup, Sim::from_setup(setup), StartRec::Bare, every)
    }

    /// As [`Recorder::new`], starting each seat with its race's start forces
    /// (`Sim::from_setup_with_starts`) and recording what is needed to rebuild
    /// them. Play the result with [`Replay::play_with_starts`].
    pub fn new_with_starts(setup: &GameSetup, races: &Races) -> Recorder {
        Recorder::with_starts(setup, races, DEFAULT_DIGEST_EVERY)
    }

    /// As [`Recorder::new_with_starts`], digesting every `every` ticks.
    pub fn with_starts(setup: &GameSetup, races: &Races, every: Tick) -> Recorder {
        let sim = Sim::from_setup_with_starts(setup, races).0;
        let starts = StartRec::Races { loadouts: crate::start::loadouts_hash(setup, races) };
        Recorder::build(setup, sim, starts, every)
    }

    fn build(setup: &GameSetup, sim: Sim, starts: StartRec, every: Tick) -> Recorder {
        let mut replay = Replay::new(setup);
        replay.starts = starts;
        replay.digests.push((0, sim.digest()));
        Recorder {
            sim,
            replay,
            every: every.max(1),
        }
    }

    /// The sim being recorded.
    pub fn sim(&self) -> &Sim {
        &self.sim
    }

    /// Records the other peers' lineages and packs (a networked game's
    /// `Start`); informational, never checked on playback.
    pub fn record_peers(&mut self, peers: Vec<PeerRec>) {
        self.replay.peers = peers;
    }

    /// Logs `commands` against the current tick and steps the sim.
    pub fn step(&mut self, commands: &[Command]) -> crate::TickOutput {
        let tick = self.sim.view().tick;
        let out = self.sim.step(commands);
        self.replay
            .log_step(tick, commands, out.view.tick, out.view.digest, self.every);
        out
    }

    /// Ends the recording. The last tick's digest is always included.
    pub fn finish(mut self) -> Replay {
        let end = self.replay.end_tick;
        if self.replay.digests.last().map(|d| d.0) != Some(end) {
            self.replay.digests.push((end, self.sim.digest()));
        }
        self.replay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{CommandKind, Edit, Order};
    use sta_core::{EntityId, Fixed, Vec3};

    #[test]
    fn format_35_named_craft_with_special_energy_matches_the_original_digest() {
        // Synthetic format-35 recording (hash and digest re-pinned below). The energy row makes the
        // specials block non-empty even though this unit has no cloak.
        // With a behaviour controller, so the craft takes orders as the recording's did.
        let text = format!("classLabel=craft\ncombat=1\nmaxSpecialEnergy=137\nmaxHealth=81\npossibleCraftNames = \"Trial One\" \"Trial Two\"\naiName = \"{}\"\n",
            sta_content::Controller::Craft.ai_name());
        let (db, _) = sta_content::odf::load_with(
            sta_content::Profile::Fo4,
            &sta_content::Overrides::default(),
            &["fixture".into()],
            &mut |name, layer| (layer == 0 && name == "fixture.odf").then(|| text.clone()),
        )
        .unwrap();
        let setup = GameSetup {
            seed: 57,
            map: Arc::new(MapDef::empty()),
            content: Arc::new(db),
            players: Vec::new(),
            options: Default::default(),
        };
        let mut replay = Replay::new(&setup);
        replay.recording_format = PRE_REPEAT_FORMAT;
        // The Roots content hash, and below the digest it enters, since a craft without system
        // keys keeps the engine's minimal systems (the recording carried those of its day; content
        // from before that change is not kept loadable, pre-alpha). Re-pinned when a craft without
        // `rangeScan` took the class's built-in sensor range (it enters the digest too), and when
        // the digest recorded a craft with no physics file as having no movement control (#2173),
        // and when a craft without `buildTime` took the root template's five seconds, and when Roots
        // took its dying phase (the switch enters the digest), and when the unit's controller entered it.
        replay.content_hash = 0x64fb_1ab2_5636_c855;
        let spawn = Command {
            player: PlayerId::BENCH,
            seq: 1,
            kind: CommandKind::Edit(Edit::Spawn {
                odf: setup.content.key("fixture").unwrap(),
                player: PlayerId(0),
                pos: Vec3::ZERO,
                heading: (Fixed::ZERO, Fixed::ONE),
            }),
        };
        let digest = 376_154_042_386_057_108;
        replay.log_step(0, &[spawn], 1, digest, 1);
        let played = Replay::decode(&replay.encode())
            .unwrap()
            .play(setup.content)
            .unwrap();
        assert!(!played.specials.is_empty());
        assert_eq!(played.digest(), digest);
    }

    fn setup() -> GameSetup {
        GameSetup {
            seed: 7,
            map: Arc::new(sta_content::fake::two_bases()),
            content: Arc::new(sta_content::fake::db()),
            players: vec![
                PlayerSetup {
                    id: PlayerId(0),
                    team: TeamId(0),
                    race: "fx".into(),
                    control: Control::Human,
                },
                PlayerSetup {
                    id: PlayerId(1),
                    team: TeamId(1),
                    race: "fx".into(),
                    control: Control::Ai("idle".into()),
                },
            ],
            options: GameOptions::default(),
        }
    }

    fn record(n: Tick) -> (Replay, u64) {
        let mut rec = Recorder::with_interval(&setup(), 10);
        let cruiser = sta_content::fake::db().key("fx_cruiser").unwrap();
        for t in 0..n {
            let cmds = if t == 0 {
                vec![Command {
                    player: PlayerId::BENCH,
                    seq: 0,
                    kind: CommandKind::Edit(Edit::Spawn {
                        odf: cruiser,
                        player: PlayerId(0),
                        pos: Vec3::from_f32([0.0, 0.0, 0.0]),
                        heading: (Fixed::ZERO, Fixed::ONE),
                    }),
                }]
            } else if t % 25 == 0 {
                let units: Vec<EntityId> = rec
                    .sim()
                    .view()
                    .units
                    .iter()
                    .filter(|u| u.owner == PlayerId(0))
                    .map(|u| u.id)
                    .collect();
                assert!(!units.is_empty());
                let to = Vec3::from_f32([t as f32, 0.0, 40.0]);
                vec![Command {
                    player: PlayerId(0),
                    seq: t as u32,
                    kind: CommandKind::Order(Order::Move {
                        units,
                        to,
                        queue: false,
                        mode: None,
                    }),
                }]
            } else {
                vec![]
            };
            rec.step(&cmds);
        }
        let digest = rec.sim().digest();
        (rec.finish(), digest)
    }

    #[test]
    fn record_replay_equal_digests() {
        let (replay, digest) = record(200);
        assert_eq!(replay.end_tick, 200);
        assert_eq!(replay.commands.len(), 8);
        let decoded = Replay::decode(&replay.encode()).unwrap();
        assert_eq!(decoded, replay);
        let sim = decoded.play(Arc::new(sta_content::fake::db())).unwrap();
        assert_eq!(sim.digest(), digest);
        assert_eq!(sim.view().tick, 200);
    }

    #[test]
    fn cancellation_replays_the_same_queue_and_stock() {
        let setup = setup();
        let owner = PlayerId(0);
        let mut rec = Recorder::with_interval(&setup, 1);
        rec.step(&[
            Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::Spawn {
                odf: setup.content.key("fx_yard").unwrap(),
                player: owner,
                pos: Vec3::from_f32([0.0, 0.0, 0.0]),
                heading: (Fixed::ZERO, Fixed::ONE),
            }) },
            Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(Edit::Cargo(owner, 0, Fixed::from_int(1000))) },
        ]);
        let builder = rec.sim().view().units.iter().find(|u| u.owner == owner).unwrap().id;
        let what = setup.content.key("fx_frigate").unwrap();
        rec.step(&[0, 1, 2].map(|seq| Command { player: owner, seq, kind: CommandKind::Order(Order::Build { builder, what, at: None }) }));
        let job = rec.sim().production_view()[0].jobs[1].queue_id.unwrap();
        rec.step(&[Command { player: owner, seq: 3, kind: CommandKind::Order(Order::CancelBuild { builder, slot: 1, job }) }]);
        let queue = rec.sim().production_view();
        assert_eq!(queue[0].jobs.len(), 2);
        let digest = rec.sim().digest();
        let replay = Replay::decode(&rec.finish().encode()).unwrap();
        let playback = replay.play(setup.content).unwrap();
        assert_eq!(playback.digest(), digest);
        assert_eq!(playback.production_view(), queue);
    }

    #[test]
    fn a_replay_names_its_lineage_and_packs() {
        let mut s = setup();
        let content = sta_content::fake::db().with_packs(vec!["STA2 Classic Mod Enhanced Gameplay".into(), "STA2 Classic Mod".into(), "Data".into()]);
        // Pack names are informational: the digest does not change.
        assert_eq!(content.hash(), sta_content::fake::db().hash());
        s.content = Arc::new(content);
        let mut rec = Recorder::new(&s);
        rec.record_peers(vec![PeerRec { slot: PlayerId(1), lineage: "sta2classic".into(), packs: vec!["Data".into()] }]);
        rec.step(&[]);
        let replay = Replay::decode(&rec.finish().encode()).unwrap();
        assert_eq!(replay.lineage, "native");
        assert_eq!(replay.packs, ["STA2 Classic Mod Enhanced Gameplay", "STA2 Classic Mod", "Data"]);
        assert_eq!(replay.peers[0].packs, ["Data"]);
        // It plays on content with the same digest, whatever its packs are called.
        assert!(replay.play(Arc::new(sta_content::fake::db())).is_ok());
    }

    #[test]
    fn formats_two_and_three_are_refused_with_a_clear_error() {
        for old in [2u16, 3] {
        let mut bytes = record(10).0.encode();
        bytes[4..6].copy_from_slice(&old.to_le_bytes());
        let err = Replay::decode(&bytes).unwrap_err();
        assert_eq!(err, ReplayError::FormatVersion { found: old });
        assert!(err.to_string().contains("older STA64"), "{err}");
        }
    }

    // Genuine pre-integration Recorder output; provenance and old digests
    // are in tests/fixtures/native-control-v1.json. Never regenerate it
    // with a changed writer to make a compatibility test pass.
    const NATIVE_V1: &[u8] = include_bytes!("../tests/fixtures/native-control-v1.star");

    #[test]
    fn rejects_trailing_replay_data() {
        let valid = record(10).0.encode();
        for suffix in [&[0][..], &[0xff][..], b"unrecognized extension"] {
            let mut bytes = valid.clone();
            bytes.extend_from_slice(suffix);
            assert!(
                matches!(Replay::decode(&bytes), Err(ReplayError::Corrupt(_))),
                "accepted replay suffix {suffix:?}"
            );
        }
    }

    #[test]
    fn rejects_concatenated_replays() {
        let valid = record(10).0.encode();
        let mut bytes = valid.clone();
        bytes.extend_from_slice(&valid);
        assert!(matches!(
            Replay::decode(&bytes),
            Err(ReplayError::Corrupt(_))
        ));
    }

    #[test]
    fn rejects_revision_one_replay() {
        assert_eq!(NATIVE_V1.len(), 486);
        assert_eq!(&NATIVE_V1[..6], b"STAR\x01\x00");
        assert_eq!(
            Replay::decode(NATIVE_V1).unwrap_err(),
            ReplayError::FormatVersion { found: 1 }
        );
    }

    #[test]
    fn perceived_team_command_records_and_replays_shared_state() {
        let setup = setup();
        let mut rec = Recorder::with_interval(&setup, 1);
        rec.step(&[Command {
            player: PlayerId::SCRIPT,
            seq: 0,
            kind: CommandKind::Edit(Edit::Spawn {
                odf: setup.content.key("fx_cruiser").unwrap(),
                player: PlayerId(0),
                pos: Vec3::from_f32([2000.0, 0.0, 2000.0]),
                heading: (Fixed::ZERO, Fixed::ONE),
            }),
        }]);
        let unit = rec.sim().view().units.iter().find(|u| u.owner == PlayerId(0)).unwrap().id;
        let out = rec.step(&[Command {
            player: PlayerId::SCRIPT,
            seq: 7,
            kind: CommandKind::Edit(Edit::PerceivedTeam(unit, PlayerId(1))),
        }]);
        assert!(!out.events.iter().any(|event| matches!(event, crate::SimEvent::Rejected { .. })));
        assert_eq!(out.view.perceived_owner(unit), Some(PlayerId(1)));
        for _ in 0..10 {
            rec.step(&[]);
        }
        let expected = rec.sim().view();
        let replay = Replay::decode(&rec.finish().encode()).unwrap();
        let restored = replay.play(setup.content).unwrap();
        assert_eq!(restored.view(), expected);
        assert_eq!(restored.unit(unit).unwrap().owner, PlayerId(0));
        assert_eq!(restored.perceived_owner(unit), Some(PlayerId(1)));
    }

    #[test]
    fn replays_before_the_move_mode_are_refused() {
        // Formats 6 and 7 logged `Order::Move` without its mode (SIM-76): their commands do not decode alike.
        let replay = Recorder::with_interval(&setup(), 1).finish();
        for old in [6u16, 7] {
            let mut bytes = replay.encode();
            bytes[4..6].copy_from_slice(&old.to_le_bytes());
            assert_eq!(Replay::decode(&bytes), Err(ReplayError::FormatVersion { found: old }));
        }
        assert_eq!(Replay::decode(&replay.encode()), Ok(replay));
    }

    #[test]
    fn pre_level_recordings_keep_the_start_tag_and_diplomacy() {
        let mut r = record(10).0;
        r.options.armada_one_diplomacy = Some(crate::setup::ArmadaOneDiplomacy::Teams);
        r.options.allow_warp = false;
        r.starts = StartRec::Races { loadouts: 573 };
        // The five positional options written before the tech level was added.
        // Build the bytes independently of today's Replay and GameOptions encoders.
        let opts = (
            r.options.starting_resources,
            r.options.officer_limit,
            r.options.directors_cut,
            r.options.allow_warp,
            r.options.armada_one_diplomacy,
        );
        let body = postcard::to_allocvec(&(
            r.seam_rev,
            r.content_hash,
            &r.lineage,
            &r.packs,
            &r.peers,
            r.seed,
            (
                &r.map.name, &r.map.label, &r.map.mission, &r.map.bounds, &r.map.starts, &r.map.objects,
                &r.map.regions, &r.map.scenery, &r.map.wormhole_links, &r.map.wormhole_names,
                &r.map.region_labels, &r.map.belt_paths, &r.map.belts, &r.map.objective,
            ),
            &r.players,
            opts,
            r.starts,
            &r.commands,
            &r.digests,
            r.end_tick,
        ))
        .unwrap();
        for version in [35u16, 21, 20] {
            r.recording_format = version;
            let bytes = [MAGIC.as_slice(), &version.to_le_bytes(), &body].concat();
            let decoded = Replay::decode(&bytes).unwrap();
            assert_eq!(decoded, r);
            assert_eq!(decoded.encode(), bytes);
            assert!(Replay::decode(&bytes[..bytes.len() - 1]).is_err());
        }
    }

    #[test]
    fn the_previous_replay_keeps_its_map_objective_and_default_diplomacy() {
        let mut record = Recorder::with_interval(&setup(), 1);
        record.step(&[]);
        let mut replay = record.finish();
        replay.map.objective = sta_content::MapObjective::CaptureTheFlag;
        replay.options.allow_warp = false;
        replay.recording_format = PRE_A1_SCOUT_FORMAT;
        assert_eq!(Replay::decode(&encode_legacy(replay.clone(), PRE_A1_DIPLOMACY_FORMAT)), Ok(replay));
    }

    #[test]
    fn historical_native_commands_retain_their_default_simulation_golden() {
        // Test-only extraction of known old commands, not a public replay
        // migration path. The real decoder above correctly rejects revision 1.
        // The commands of the file as they were written, before `Order::Move` gained its mode
        // (SIM-76): only the two order tags the file uses, and the edits it holds.
        #[derive(Deserialize)]
        enum LegacyOrder { Move { units: Vec<EntityId>, to: Vec3, queue: bool }, Stop { units: Vec<EntityId> } }
        #[derive(Deserialize)]
        enum LegacyKind { Order(LegacyOrder), Edit(Edit) }
        #[derive(Deserialize)]
        struct LegacyCommand { player: PlayerId, seq: u32, kind: LegacyKind }
        #[derive(Deserialize)]
        struct LegacyLogged { tick: Tick, command: LegacyCommand }
        // The map as it was written, before it carried wormhole partners (#1480) and its
        // objects their stored crew and hull (#1484).
        #[derive(Deserialize)]
        struct LegacyObject { odf: String, owner: Option<u8>, pos: Vec3, heading: (Fixed, Fixed), label: Option<String> }
        #[derive(Deserialize)]
        struct LegacyMap {
            name: String, label: Option<String>, mission: Option<String>, bounds: (Vec3, Vec3),
            starts: Vec<sta_content::StartPos>, objects: Vec<LegacyObject>, regions: Vec<sta_content::Region>, scenery: sta_content::Scenery,
        }
        #[derive(Deserialize)]
        struct LegacyReplay {
            seam_rev: u32, content_hash: u64, seed: u64, map: LegacyMap,
            players: Vec<SeatRec>, commands: Vec<LegacyLogged>, digests: Vec<(Tick,u64)>, end_tick: Tick,
        }
        let (old, rest): (LegacyReplay, _) = postcard::take_from_bytes(&NATIVE_V1[6..]).unwrap();
        let commands = old.commands.into_iter().map(|l| Logged {
            tick: l.tick,
            command: Command {
                player: l.command.player,
                seq: l.command.seq,
                kind: match l.command.kind {
                    LegacyKind::Order(LegacyOrder::Move { units, to, queue }) => CommandKind::Order(Order::Move { units, to, queue, mode: None }),
                    LegacyKind::Order(LegacyOrder::Stop { units }) => CommandKind::Order(Order::Stop { units }),
                    LegacyKind::Edit(e) => CommandKind::Edit(e),
                },
            },
        }).collect();
        let mut replay = Replay { recording_format: PRE_A1_SCOUT_FORMAT, seam_rev: old.seam_rev, content_hash: old.content_hash,
            lineage: String::new(), packs: Vec::new(), peers: Vec::new(),
            seed: old.seed, players: old.players, commands,
            map: MapDef {
                name: old.map.name, label: old.map.label, mission: old.map.mission, bounds: old.map.bounds, starts: old.map.starts,
                objects: old.map.objects.into_iter().map(|o| sta_content::MapObject { odf: o.odf, owner: o.owner, pos: o.pos, heading: o.heading, label: o.label, initial: None }).collect(),
                regions: old.map.regions, scenery: old.map.scenery, wormhole_links: Vec::new(), wormhole_names: Vec::new(), object_names: Vec::new(), quad_shields: Default::default(), region_labels: Vec::new(), belt_paths: Vec::new(), belts: Vec::new(),
                objective: Default::default(), a1_teams: Vec::new(), start_levels: Vec::new(),
            },
            digests: old.digests, end_tick: old.end_tick, options: GameOptions::default(), starts: StartRec::Bare };
        assert!(rest.is_empty());
        assert_eq!(replay.seam_rev, 1);
        assert_eq!(replay.content_hash, crate::unit_status_tests::LEGACY_FAKE_CONTENT_HASH);
        let db = Arc::new(sta_content::fake::db());
        // The old content hash names no current database.
        assert!(matches!(replay.play(db.clone()), Err(ReplayError::ContentMismatch { .. })));
        replay.seam_rev = SEAM_REV;
        replay.content_hash = db.hash();
        // Re-labelling old hashes cannot admit an incompatible history.
        assert!(matches!(replay.play(db.clone()), Err(ReplayError::Desync { tick: 0, .. })));
        // Test old command behaviour separately, removing only the new crew
        // metadata from each control digest. The public replay path stays strict.
        let mut sim = Sim::from_setup(&replay.setup(db).unwrap());
        for tick in 0..=replay.end_tick {
            if let Some((_, expected)) = replay.digests.iter().find(|(at, _)| *at == tick) {
                assert_eq!(crate::unit_status_tests::digest_before_crew(&sim), *expected);
            }
            if tick < replay.end_tick {
                let commands: Vec<_> = replay.commands.iter().filter(|entry| entry.tick == tick).map(|entry| entry.command.clone()).collect();
                sim.step(&commands);
            }
        }
        assert_eq!(sim.view().tick, 600);
        assert_eq!(crate::unit_status_tests::digest_before_crew(&sim), 0xe551_eb38_7ec7_a1ee);
        for _ in 0..300 {
            sim.step(&[]);
        }
        assert_eq!(crate::unit_status_tests::digest_before_crew(&sim), 0x2b96_65c4_c00e_0f3b);
    }

    fn record_with_starts(races: &Races, n: Tick) -> (Replay, u64) {
        let mut rec = Recorder::with_starts(&setup(), races, 10);
        for t in 0..n {
            let mine: Vec<EntityId> = rec.sim().view().units.iter().filter(|u| u.owner == PlayerId(0)).map(|u| u.id).collect();
            let cmds = if t % 20 == 0 && !mine.is_empty() {
                vec![Command {
                    player: PlayerId(0),
                    seq: t as u32,
                    kind: CommandKind::Order(Order::Move { units: mine, to: Vec3::from_f32([t as f32, 0.0, 40.0]), queue: false, mode: None }),
                }]
            } else {
                vec![]
            };
            rec.step(&cmds);
        }
        let digest = rec.sim().digest();
        (rec.finish(), digest)
    }

    #[test]
    fn race_starts_record_and_replay_to_equal_digests() {
        let races = Races::default();
        let (replay, digest) = record_with_starts(&races, 120);
        assert!(matches!(replay.starts, StartRec::Races { .. }));
        assert!(!replay.commands.is_empty());
        // The starting forces are in the first digest: it is not the bare map's.
        assert_ne!(replay.digests[0].1, Sim::from_setup(&setup()).digest());
        let decoded = Replay::decode(&replay.encode()).unwrap();
        assert_eq!(decoded, replay);
        let sim = decoded.play_with_starts(Arc::new(sta_content::fake::db()), &races).unwrap();
        assert_eq!(sim.digest(), digest);
        assert!(sim.view().units.iter().any(|u| u.owner == PlayerId(1)));
    }

    #[test]
    fn race_start_replay_needs_matching_race_data() {
        let races = Races::default();
        let (replay, _) = record_with_starts(&races, 20);
        let db = Arc::new(sta_content::fake::db());
        assert_eq!(replay.play(db.clone()).unwrap_err(), ReplayError::StartsNeedRaces);
        let other = Races::from_defs(vec![sta_content::RaceDef {
            stem: "fx".into(), name: "fx".into(), display_key: None, slot: Some(0),
            interface: None, interface_sprites: None, interface_sprites_override_global: false,
            single_player_music: None, multiplayer_music: None, music_tracks: Vec::new(),
            standard_units: vec!["fx_cruiser".into()],
            minimal_units: vec![], super_units: Vec::new(), stock: [9, 0, 0, 0],
            lots_stock: [0; 4], normal_crew: None, lots_crew: None,
        }]);
        assert!(matches!(replay.play_with_starts(db.clone(), &other), Err(ReplayError::StartsMismatch { .. })));
        // A bare recording plays either way.
        let (bare, digest) = record(20);
        assert_eq!(bare.play_with_starts(db, &other).unwrap().digest(), digest);
    }

    #[test]
    fn a_development_format_replay_of_another_build_is_refused_by_its_fingerprint() {
        let bytes = record(10).0.encode();
        assert_eq!(FORMAT_VERSION, DEV_FORMAT, "the format number is frozen until the first alpha");
        assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), DEV_FORMAT);
        let (body, trailer) = bytes.split_at(bytes.len() - crate::fingerprint::LEN);
        assert_eq!(trailer[..4], crate::fingerprint::MARKER);
        assert_eq!(trailer[4..], SIM_FINGERPRINT.to_le_bytes());
        assert!(Replay::decode(&bytes).is_ok());

        // Another build's fingerprint: refused before the body is read, even a body that would
        // no longer decode (another build may have another layout).
        let other = crate::fingerprint::forge_other_build(&bytes);
        let found = SIM_FINGERPRINT ^ 0x5a5a_5a5a_5a5a_5a5a;
        let e = Replay::decode(&other).unwrap_err();
        assert_eq!(e, ReplayError::OtherBuild { found });
        assert!(e.to_string().contains("different development build"), "{e}");
        let mut garbled = other.clone();
        garbled[6..body.len()].fill(0xff);
        assert_eq!(Replay::decode(&garbled).unwrap_err(), ReplayError::OtherBuild { found });

        // No trailer (cut, or written without one) is damage, not another build.
        assert!(matches!(Replay::decode(body), Err(ReplayError::Corrupt(_))));
        assert!(matches!(Replay::decode(&bytes[..bytes.len() - 1]), Err(ReplayError::Corrupt(_))));
    }

    #[test]
    fn another_builds_development_replay_loads_only_when_forced() {
        use crate::fingerprint::{forge_other_build, with_other_build_allowed};
        let (replay, digest) = record(10);
        let bytes = replay.encode();
        let other = forge_other_build(&bytes);
        let found = SIM_FINGERPRINT ^ 0x5a5a_5a5a_5a5a_5a5a;
        // Unforced (the default): refused.
        with_other_build_allowed(false, || assert_eq!(Replay::decode(&other).unwrap_err(), ReplayError::OtherBuild { found }));

        // Forced: only the fingerprint check is waived; the file is read with this build's format.
        let back = with_other_build_allowed(true, || Replay::decode(&other)).expect("a forced replay loads");
        assert_eq!(back.encode(), bytes);
        assert_eq!(back.play(std::sync::Arc::new(sta_content::fake::db())).unwrap().digest(), digest);
        with_other_build_allowed(true, || {
            let body = &other[..other.len() - crate::fingerprint::LEN];
            assert!(matches!(Replay::decode(body), Err(ReplayError::Corrupt(_))), "no trailer is still damage");
            let mut garbled = other.clone();
            garbled[6..body.len()].fill(0xff);
            assert!(Replay::decode(&garbled).is_err(), "a body this format does not parse is still refused");
            let mut renumbered = other.clone();
            renumbered[4..6].copy_from_slice(&(DEV_FORMAT + 1).to_le_bytes());
            assert_eq!(Replay::decode(&renumbered).unwrap_err(), ReplayError::FormatVersion { found: DEV_FORMAT + 1 });
        });
    }

    #[test]
    fn rejects_replay_format_two_explicitly() {
        let mut bytes = record(10).0.encode();
        bytes[4..6].copy_from_slice(&2u16.to_le_bytes());
        assert_eq!(Replay::decode(&bytes).unwrap_err(), ReplayError::FormatVersion { found: 2 });
    }

    #[test]
    fn tampered_log_is_a_desync_at_the_first_differing_digest() {
        let (mut replay, _) = record(100);
        replay.commands.remove(1); // the order at tick 25
        match replay.play(Arc::new(sta_content::fake::db())) {
            Ok(_) => panic!("tampered log replayed clean"),
            Err(ReplayError::Desync { tick, .. }) => {
                assert!((30..=40).contains(&tick), "tick {tick}")
            }
            Err(e) => panic!("{e}"),
        }
    }

    #[test]
    fn rejects_foreign_files_and_content() {
        let (replay, _) = record(10);
        let mut bytes = replay.encode();
        assert_eq!(
            Replay::decode(b"nope!!").unwrap_err(),
            ReplayError::BadMagic
        );
        assert!(matches!(
            Replay::decode(&bytes[..bytes.len() - 3]),
            Err(ReplayError::Corrupt(_))
        ));
        let other = FORMAT_VERSION + 1;
        bytes[4] = other as u8;
        assert_eq!(
            Replay::decode(&bytes).unwrap_err(),
            ReplayError::FormatVersion { found: other }
        );
        // The numbered formats from before the development format, other than the ones with a
        // reader (17 to 21 and 35), are refused by number. The range does not grow until the
        // first alpha: the development format is refused by build fingerprint instead (below).
        for found in (22..=34u16).chain(36..DEV_FORMAT) {
            bytes[4] = found as u8;
            assert_eq!(Replay::decode(&bytes).unwrap_err(), ReplayError::FormatVersion { found });
        }
        let mut other = replay.clone();
        other.seam_rev = SEAM_REV + 1;
        assert_eq!(
            Replay::decode(&other.encode()).unwrap_err(),
            ReplayError::SeamRev {
                found: SEAM_REV + 1
            }
        );
        let empty = Arc::new(ContentDb::builder().build().unwrap());
        assert!(matches!(
            replay.play(empty),
            Err(ReplayError::ContentMismatch { .. })
        ));
    }
}
