//! Snapshot save/load (SIM-10): the whole simulation as bytes, so a game can
//! be saved, a mission can `Start=snapshot:`, and a bench can rewind.
//!
//! Layout: `MAGIC`, [`FORMAT_VERSION`] (u16 LE), the seam revision (u32 LE),
//! the content hash (u64 LE), then in `postcard` the [`Provenance`] (content
//! lineage and pack names, D10), the [`Body`], the map bounds and the
//! versioned confinement, perceived-team, personnel and unit-crew records and
//! the records after them; in the development format ([`DEV_FORMAT`]) the
//! build fingerprint trailer ([`crate::fingerprint`]) ends the file.
//! The fixed header and the trailer are read first so a wrong file, version,
//! build or content set is refused before anything else is parsed; [`snapshot_info`] reads the
//! header and provenance alone, for a load screen.
//!
//! The [`ContentDb`] is not stored (it is not serialisable, and the files
//! are the player's own): the snapshot keeps its hash and [`Sim::from_snapshot`]
//! checks the database supplied by the caller. Format 50 can match the same
//! content with the Director's Cut rules omitted.
//! Lineage and packs are informational and never checked.
//!
//! Adding state to the match is one record appended in [`Sim::snapshot`] and
//! read back in [`Sim::from_snapshot`]. The function that writes a struct's
//! record names every field of it without `..`, so a new field does not
//! compile until it is saved or listed there with the reason it is not (until
//! the first alpha without a [`FORMAT_VERSION`] bump: the build fingerprint refuses other builds' snapshots). Format 50 loads
//! with Director's Cut off. Earlier layouts are refused. Format 14 (SIM-28) appended the pending start-helper
//! lifecycle rows; format 15 (CON-35) is the first with provenance and with
//! the keyed content digest's hash. Formats 8 to 14, which earlier builds
//! read with narrow compatibility paths, carry a content hash of the old
//! kind that matches no current database, so they are refused by version.
//! Format 35 (SIM-46) appends the transport-attack carriers to the transport record.
//! Format 36 (SIM-40) appends the yard repair queues.
//! Format 37 (SIM-41) adds the repair ships' beam targets to the repair record (version 2).
//! Format 38 (SIM-45) appends the decommissions (merged after 37; renumbered so the two layouts differ).
//! Format 39 (SIM-75) appends the shields a nebula took from craft and gives back.
//! Format 40 adds ReplaceWeapon lineage, reload and child tracking after the nebula shields.
//! Format 47 adds Armada I special ordnance, timed effects and cooldowns to the specials record.
//! Format 49 adds Armada II specials to that record. Format 50 saves generated
//! transwarp pairs, Galaxy rendezvous, and holographic projections.
//!
//! The state types of other crates (`MoveStats`) have no serde, so the body
//! uses small mirror records here instead of touching those crates.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, MoveStats, Region, StartPos};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, SEAM_REV, TeamId, Vec3};

use crate::combat::weapons::{Weapons, WeaponsRec};
use crate::movement::{Course, Movement};
use crate::view::UnitFlags;
use crate::world::{Entities, Entity, EntityKind, Shields, Table};
use crate::{Rng, Sim, SimEvent};

pub const MAGIC: [u8; 4] = *b"STAS";
/// Format 16 (SIM-38) appended craft autonomy after the start-helper rows; 15
/// (CON-35) added the [`Provenance`] record and the keyed content digest's
/// hash. Format 17 appends the mission-set subsystem switches and damage
/// (SIM-55). Format 18 (SIM-36) appends the attack approach record
/// (crafts in warp). Format 19 appends stuck-order watch rows; format 20
/// adds their anchor, start distance and birth tick. Format 21 appends scripted
/// orders (SIM-56) and per-craft switches (SIM-58). Format 22 appends mission
/// attributes (SIM-54). Format 23 appends cosmetic seat factions. Format 24
/// adds crew casualties and the derelict latch to the subsystem rows (#652).
/// Format 25 appends the team-pool adjustments of scripts (SIM-54). Format 26
/// appends mission-set relations between seats (SIM-63). Format 27 appends the
/// planet population rows and colony ship orders (SIM-30). Format 28 appends the
/// scripted warp speeds (LUA-31). Format 29 appends the transporter orders,
/// parties in flight and shield holds (SIM-46). Format 31 appends station
/// recrew activation and damage-pause rows (SIM-70). Format 32 appends the alert levels, last
/// enemy hits and ally attack counters (LUA-32), and the decommission bit of the
/// switch rows. Format 33 adds the guard order to the scripted-order rows (LUA-39):
/// a build without it would refuse such a row as a corrupt record, but could not
/// tell the file from a valid one by version.
/// Format 34 appends the mission switches (LUA-41).
/// Format 41 appends stock A2 empty-shield recharge holds (#1101).
/// Format 42 appends research station pod attachments.
/// Format 43 appends freighter drop-off queues.
/// Format 44 appends completed Armada I starbase officer upgrades.
/// Format 45 appends cargo routes and holds.
/// Format 46 stores build queue job identities and the last allocated id.
/// Format 50 is the last without the Director's Cut match option; format 51 appends it
/// and 50 still loads with it off. The format of SIM-76 (the current one) appends the move modes
/// of move orders; 50 and 51 still load, every order then taking the content's default.
/// Format 53 appends the beams in flight of `beam_damage_at_end` (#1068); 50 to 52 still load,
/// with no beam in flight.
/// Format 54 appends the dying phases of `dying_phase` (#1100); 50 to 53 still load, with
/// nobody dying.
/// Format 56 appends the warp ramps of `warp_shape` (#1102); 50 to 54 still load, with no
/// ramp: a craft at warp is at warp, one leaving it has no shift left. (55 is neither written
/// nor read: the number is reserved.)
/// Format 58 appends the match option "warp allowed" (#1102); 50 to 56 still load, with warp
/// allowed. (57 is neither written nor read: the number is reserved.)
/// Format 59 appends the flights of the torpedoes under `ordnance_flight` (#1068): their heading and the tick
/// their life ends; 50 to 58 still load, a torpedo in flight in one of them gets its heading toward its target and
/// a life counted from the load (INTERIM: its launch is not known). (57 is neither written nor read.)
/// Format 60 appends the movement group record (SIM-76, ADR 0011 G1-G4) and retires the interim
/// move-mode rows (the format-52 slot stays as an empty record so 50 to 59 remain prefixes and load
/// with no groups).
/// Format 61 adds per-follower G6 stuck-slot watch and solo-planning state to the movement group
/// record (SIM-77, ADR 0011 G6); format 60 still loads with fresh watches on every member.
/// Format 62 is the first of the stock special weapons (#1471): the special-effect rows may carry
/// their stock effect tags, a sim loaded from it applies Roots level-2 shield research to shield
/// capacity, and it appends the last projectile id that was launched with the shooter's weapon
/// research already in its damage (Armada II; those launched later take it on impact). 50 to 61
/// still load: no stock effect can be in them, the shield memo keeps the earlier capacity rule,
/// and every projectile in flight counts as already scaled.
/// Format 63 appends the Armada I fire targets read by its yellow alert (#1473); 50 to 62
/// load with none, so each is picked up again at the shooter's next shot.
/// Format 64 appends the Armada I wormhole links (#1480): each gate's partner and owner team, the
/// gate waiting for a partner and the per-team travel switches. 50 to 63 still load: their gates
/// are linked again in creation order (id order), as they were paired then.
/// Format 65 appends the idle seats (`Control::Idle`), computer seats for the Armada I idle
/// rule (#1483). 50 to 64 still load with none, the rule they were played under.
/// Format 66 appends the nebulae a mission moved or removed (#1485); 50 to 65 load with none.
/// Format 69 (#1481; 67 and 68 are reserved by other work) appends the Armada I wormhole
/// transit: each gate's opening state and scale, the craft sent through a gate with the order
/// they carry, and the craft in a gate's queue with their splines. 50 to 66 still load with every
/// gate closed and no craft in a queue (they had none: travel was one tick).
/// Format 71 (#1445; 70 is reserved by other work) appends the latinum tally: what each team's
/// cargo ships unloaded at each team's stations, for `GetLatinumTraded`. 50 to 69 still load,
/// with an empty tally.
/// Format 72 (#1482) appends the Armada I asteroid belts: each moving field's path, offset and place
/// on it (the fields' live centres are the regions' own). 50 to 71 load with none.
/// Format 73 appends guided repair docking and departures, priority repairs, combat patterns
/// and Ferengi encounter state. Earlier snapshots load with those records empty.
/// Format 74 (#1576) appends the script pause; 50 to 73 load unpaused.
/// Format 75 adds CannonImp mount progress, Fleet Ops defence misses, beam colony
/// transfers and Stand Down.
/// Format 76 appends Fleet Operations 4 experience.
/// Format 77 adds carrier assignments, shipyard upgrade state and cannon target history.
/// Format 78 appends Fleet Operations cease-fire timing, retained footprints and refit log rows.
/// Format 79 appends spent ammunition and current resupply weapon targets.
/// Format 80 appends Armada II gates set to delete entering craft.
/// Format 81 appends the gates that expire after closing.
/// Format 82 appends the craft held inside Armada II wormholes.
/// Format 83 appends stock Armada II colony pods in flight and ships descending to a planet.
/// Format 84 appends the Ferengi mission switches and the remaining marauder pool.
/// Format 85 appends the map's Collect Latinum rules and latched result.
/// Format 86 appends flags and recovery positions for Capture the Flag.
/// Format 90 appends cargo trade totals, the stock Armada II trade panel and Armada I light state.
/// Format 91 adds the Armada I tactical point attack job.
/// Format 92 appends automatic special weapon scheduling and team policy.
/// Format 93 appends fractional Armada I subsystem and critical damage.
/// Format 94 appends Armada II black-hole drift velocities.
/// Format 95 appends stock anti-matter mine arming and movement state.
/// Format 96 also uses those records for stock gravity mines and digests hero death timing.
/// Format 97 uses the dying and countdown records for stock destruction sequences.
/// Format 98 digests stock mine shield geometry. Earlier snapshots load
/// with the new geometry and retain their existing mine motion.
/// Format 99 stores the vertical heading of existing stock torpedoes.
/// Format 100 digests the Armada I moon's inexhaustible deposit flag.
/// Format 101 stores the Armada I campaign's maximum dilithium per team.
/// Format 102 stores the Armada I tactical entity attack job.
/// Format 103 stores an Armada I attacker's current Director’s Cut path and point.
/// Format 104 stores Armada I phasers' attached hardpoints and target location.
/// Format 105 digests Armada I's authored black-hole pathing and collision rules.
/// Format 106 digests the Armada I Containment Breach effect.
/// Format 111 digests Armada I asteroid routing and its formation pace rules.
/// Format 112 stores Armada I's shared exploration grid and scout orders.
/// Format 113 stores the velocity and attitude of Armada I dogfighting craft.
/// Format 114 stores Armada I's pending scripted special attack process.
/// Format 116 appends the deterministic traverse of hull-mounted weapons.
/// Format 117 digests the mining and economy keys each game reads (the Armada I hold, latinum
/// freighters, station conversion rates, Fleet Operations destroyed-unit costs); a snapshot of
/// an earlier format whose content carries them no longer matches its content digest.
/// Format 118 can store a commando team waiting to board (a new timed special effect; earlier
/// snapshots load unchanged).
/// Format 119 appends the Armada II engine's Borg flight state.
/// Format 120 appends what is left of each other resource a node gives, once mined (one pool
/// per resource on a node; earlier snapshots load with those pools full).
/// Format 121 appends the craft names the simulation drew from each class's `possibleCraftNames`
/// (a craft of an earlier snapshot loads without one).
/// Format 122 appends the Fleet Operations cloak's pending engage requests and recloak timers
/// (a snapshot of an earlier format loads with none).
/// Format 123 appends the hit locations Armada II family shots and beams in flight rolled when
/// they were made (a snapshot of an earlier format loads with none: those hits roll when they land).
/// Format 124 stores a Fleet Operations Uni drain's per-second amount and a Uni boarding party's
/// size in its timed effect, and a used `oneTimeMode` resource weapon. A snapshot of an earlier
/// format that holds a Uni drain or boarding effect does not load (pre-alpha: no conversion).
/// Format 125 appends the aim node each Armada II family shot in flight chose when it was made
/// (a shot of an earlier snapshot flies to its target's centre).
/// Format 126 appends the smooth control's pitch, pitch rate and bank of each craft that has one
/// (a craft of an earlier snapshot loads level).
/// Format 127 appends the Armada II family mine arrays: each one's home, what it is doing and its
/// velocity (a mine array of an earlier snapshot takes the place it stands as its home).
///
/// **Frozen until the first alpha.** Format 128 ([`DEV_FORMAT`]) is the development format: pull
/// requests that change the simulation or append a record no longer raise the number (parallel
/// requests formed rebase chains over it, and before alpha no save has to load in another build).
/// A format-128 snapshot ends with the [`SIM_FINGERPRINT`](crate::SIM_FINGERPRINT) of the build
/// that took it ([`crate::fingerprint`]), and a build with another fingerprint refuses it
/// ([`SnapshotError::OtherBuild`]) before it reads the body. A record appended before alpha is
/// read when the format is above [`PRE_DEV_FORMAT`] (the numbered formats load without it, as
/// before); an older development snapshot never reaches the reader. Formats 127 and earlier keep
/// the rules above. At the first alpha the numbers move per change again.
pub const FORMAT_VERSION: u16 = DEV_FORMAT;
/// The snapshot format of every development build until the first alpha (see
/// [`FORMAT_VERSION`]): snapshots in it are told apart by their build fingerprint, not by number.
pub const DEV_FORMAT: u16 = 128;
/// The last numbered format, without the build fingerprint (still loads, but for a snapshot with
/// stuck-order watch rows: their record has grown since, so it is refused as corrupt).
pub const PRE_DEV_FORMAT: u16 = 127;
const PRE_MINE_ARRAY_FORMAT: u16 = 126;
const PRE_ATTITUDE_FORMAT: u16 = 125;
const PRE_AIM_NODE_FORMAT: u16 = 124;
const PRE_UNI_EFFECTS_FORMAT: u16 = 123;
const PRE_HIT_LOCATION_FORMAT: u16 = 122;
const PRE_FLEET_CLOAK_FORMAT: u16 = 121;
const PRE_CRAFT_NAMES_FORMAT: u16 = 120;
const PRE_NODE_POOLS_FORMAT: u16 = 119;
const PRE_BORG_FLIGHT_FORMAT: u16 = 118;
const PRE_COMMANDO_DELAY_FORMAT: u16 = 117;
const PRE_MINING_KEYS_FORMAT: u16 = 116;
const PRE_NATIVE_TURRET_FORMAT: u16 = 115;
const PRE_STATION_ROTATION_FORMAT: u16 = 114;
const PRE_A1_SPECIAL_ATTACK_FORMAT: u16 = 113;
pub(crate) const PRE_A1_FLIGHT_FORMAT: u16 = 112;
pub(crate) const PRE_A1_SCOUT_FORMAT: u16 = 111;
const PRE_A1_MOVEMENT_FORMAT: u16 = 110;
const PRE_A1_HERO_FLAGS_FORMAT: u16 = 109;
pub(crate) const PRE_A1_SPECIAL_AREA_CANNON_FORMAT: u16 = 108;
pub(crate) const PRE_A1_AREA_CANNON_FORMAT: u16 = 107;
pub(crate) const PRE_A1_ALLIED_VICTORY_FORMAT: u16 = 106;
pub(crate) const PRE_A1_CONTAINMENT_BREACH_FORMAT: u16 = 105;
pub(crate) const PRE_A1_BLACK_HOLE_PATHING_FORMAT: u16 = 104;
pub(crate) const PRE_A1_BEAM_AIM_FORMAT: u16 = 103;
pub(crate) const PRE_A1_MANEUVER_FORMAT: u16 = 102;
const PRE_TACTICAL_TARGET_FORMAT: u16 = 101;
const PRE_DILITHIUM_CAP_FORMAT: u16 = 100;
const PRE_INFINITE_MOON_FORMAT: u16 = 99;
const PRE_MISSILE_HEADING_Y_FORMAT: u16 = 98;
const PRE_MINE_SHIELD_FORMAT: u16 = 97;
const PRE_STOCK_DEATH_FORMAT: u16 = 96;
const PRE_STOCK_COMBAT_FORMAT: u16 = 95;
const PRE_STOCK_MINE_FLIGHT_FORMAT: u16 = 94;
const PRE_BLACK_HOLE_DRIFT_FORMAT: u16 = 93;
const PRE_A1_DAMAGE_REMAINDERS_FORMAT: u16 = 92;
const PRE_AUTOMATIC_SPECIALS_FORMAT: u16 = 91;
const PRE_TACTICAL_ATTACK_FORMAT: u16 = 90;
const PRE_TRADE_DISPLAY_FORMAT: u16 = 89;
const PRE_ASSAULT_FORMAT: u16 = 88;
const PRE_DEFEND_PLANET_FORMAT: u16 = 87;
const PRE_PLANET_MAJORITY_FORMAT: u16 = 86;
const PRE_CAPTURE_FLAG_FORMAT: u16 = 85;
const PRE_COLLECT_LATINUM_FORMAT: u16 = 84;
const PRE_FERENGI_POLICY_FORMAT: u16 = 83;
const PRE_COLONY_FLIGHT_FORMAT: u16 = 82;
const PRE_WORMHOLE_STUFF_FORMAT: u16 = 81;
const PRE_WORMHOLE_EXPIRY_FORMAT: u16 = 80;
const PRE_WORMHOLE_DELETE_FORMAT: u16 = 79;
const PRE_AMMUNITION_FORMAT: u16 = 78;
const PRE_FLEET_MATCH_FORMAT: u16 = 77;
const PRE_FLEET_OPS_STATE_FORMAT: u16 = 76;
const PRE_RANK_FORMAT: u16 = 75;
const PRE_ALPHA_PARITY_FORMAT: u16 = 74;
type CommandPolicyRec = (Vec<EntityId>, Vec<(EntityId, crate::command::AttackMode)>, crate::ferengi::FerengiRec);
/// Builds and trade visits that are over, as mission scripts read them.
type OverRec = (crate::production::memory::MemoryRec, Vec<(EntityId, EntityId)>);
type AlphaParityRec = (crate::combat::weapons::CannonProgressRec, crate::colony::BeamTransfersRec);
type FleetOpsRec = (crate::fleet_ops4::Record, crate::combat::cannon_targets::Record);
const PRE_PARITY_FORMAT: u16 = 72;
/// The last format without the script pause (still loads).
const PRE_SCRIPT_PAUSE_FORMAT: u16 = 73;
/// The last format without the Director's Cut flag (still loads). Fixed history, not renumbered.
#[doc(hidden)]
pub const PRE_DIRECTORS_CUT_FORMAT: u16 = 50;
/// The last format without the move-mode record (still loads): main's number before SIM-76.
#[doc(hidden)]
pub const PRE_MOVE_MODE_FORMAT: u16 = 51;
/// The last format without the beams record (still loads).
#[doc(hidden)]
pub const PRE_BEAMS_FORMAT: u16 = 52;
/// The last format without the dying record (still loads).
#[doc(hidden)]
pub const PRE_DYING_FORMAT: u16 = 53;
/// The last format without the warp ramp record (still loads).
#[doc(hidden)]
pub const PRE_WARP_RAMP_FORMAT: u16 = 54;
/// The last format without the warp option (still loads).
#[doc(hidden)]
pub const PRE_WARP_OPTION_FORMAT: u16 = 56;
/// The last format without the flights of torpedoes (still loads).
#[doc(hidden)]
pub const PRE_FLIGHT_FORMAT: u16 = 58;
/// The last format without the movement groups record (still loads).
#[doc(hidden)]
pub const PRE_GROUPS_FORMAT: u16 = 59;
/// The last format without per-follower G6 watch state in movement groups (still loads).
#[doc(hidden)]
pub const PRE_FOLLOWER_STATE_FORMAT: u16 = 60;
/// The last format before the stock special weapons (still loads, with the earlier shield
/// research rule and every projectile in flight already scaled by weapon research).
#[doc(hidden)]
pub const PRE_STOCK_SPECIALS_FORMAT: u16 = 61;
/// The last format without the alert fire targets (still loads).
#[doc(hidden)]
pub const PRE_ALERT_AIM_FORMAT: u16 = 62;
/// The last format without the wormhole links (still loads).
#[doc(hidden)]
pub const PRE_WORMHOLE_LINKS_FORMAT: u16 = 63;
/// The last format without the idle seats (still loads).
#[doc(hidden)]
pub const PRE_IDLE_SEATS_FORMAT: u16 = 64;
/// The last format without the moved and removed nebulae (still loads).
#[doc(hidden)]
pub const PRE_REGION_STATE_FORMAT: u16 = 65;
/// The last format without the wormhole transit (still loads).
#[doc(hidden)]
pub const PRE_WORMHOLE_TRANSIT_FORMAT: u16 = 66;
/// The last format without the latinum tally (still loads).
#[doc(hidden)]
pub const PRE_LATINUM_TRADED_FORMAT: u16 = 69;
/// The last format without the asteroid belts (still loads).
#[doc(hidden)]
pub const PRE_ASTEROID_BELTS_FORMAT: u16 = 71;

#[cfg(test)]
#[path = "snapshot/recrew_tests.rs"]
mod recrew_tests;
#[cfg(test)]
#[path = "snapshot/repairs_tests.rs"]
mod repairs_tests;

#[cfg(test)]
#[path = "snapshot/nebula_shields_tests.rs"]
mod nebula_shields_tests;

#[cfg(test)]
#[path = "snapshot/guard_tests.rs"]
mod guard_tests;

const HEADER: usize = 4 + 2 + 4 + 8;

/// Where the snapshot's content came from (D10): shown, never compared.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    /// `ContentDb::lineage`; empty for a sim without content.
    pub lineage: String,
    /// `ContentDb::packs`, top first.
    pub packs: Vec<String>,
}

/// What a snapshot says about itself without loading it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotInfo {
    pub content_hash: u64,
    pub provenance: Provenance,
}

/// Reads a snapshot's header and [`Provenance`] only, refusing a wrong file,
/// format or seam revision as [`Sim::from_snapshot`] does.
pub fn snapshot_info(bytes: &[u8]) -> Result<SnapshotInfo, SnapshotError> {
    let (_, content_hash, bytes) = check_header(bytes)?;
    let (provenance, _): (Provenance, _) =
        postcard::take_from_bytes(&bytes[HEADER..]).map_err(|e| SnapshotError::Corrupt(e.to_string()))?;
    Ok(SnapshotInfo { content_hash, provenance })
}

/// Magic, format, build fingerprint and seam revision; the saved content hash and `bytes`
/// without the fingerprint trailer.
fn check_header(bytes: &[u8]) -> Result<(u16, u64, &[u8]), SnapshotError> {
    if bytes.len() < HEADER || bytes[..4] != MAGIC {
        return Err(SnapshotError::BadMagic);
    }
    let found = u16::from_le_bytes([bytes[4], bytes[5]]);
    let bytes = if found == DEV_FORMAT {
        match crate::fingerprint::strip(bytes, HEADER, "snapshot") {
            Ok(body) => body,
            Err(crate::fingerprint::Trailer::Missing) => {
                return Err(SnapshotError::Corrupt("no build fingerprint at the end".into()));
            }
            Err(crate::fingerprint::Trailer::Other(found)) => return Err(SnapshotError::OtherBuild { found }),
        }
    } else {
        bytes
    };
    if !matches!(found, PRE_DIRECTORS_CUT_FORMAT | PRE_MOVE_MODE_FORMAT | PRE_BEAMS_FORMAT | PRE_DYING_FORMAT | PRE_WARP_RAMP_FORMAT | PRE_WARP_OPTION_FORMAT | PRE_FLIGHT_FORMAT | PRE_GROUPS_FORMAT | PRE_FOLLOWER_STATE_FORMAT | PRE_STOCK_SPECIALS_FORMAT | PRE_ALERT_AIM_FORMAT | PRE_WORMHOLE_LINKS_FORMAT | PRE_IDLE_SEATS_FORMAT | PRE_REGION_STATE_FORMAT | PRE_WORMHOLE_TRANSIT_FORMAT | PRE_LATINUM_TRADED_FORMAT | PRE_ASTEROID_BELTS_FORMAT | PRE_PARITY_FORMAT | PRE_SCRIPT_PAUSE_FORMAT | PRE_ALPHA_PARITY_FORMAT | PRE_RANK_FORMAT | PRE_FLEET_OPS_STATE_FORMAT | PRE_FLEET_MATCH_FORMAT | PRE_AMMUNITION_FORMAT | PRE_WORMHOLE_DELETE_FORMAT | PRE_WORMHOLE_EXPIRY_FORMAT | PRE_WORMHOLE_STUFF_FORMAT | PRE_COLONY_FLIGHT_FORMAT | PRE_FERENGI_POLICY_FORMAT | PRE_COLLECT_LATINUM_FORMAT | PRE_CAPTURE_FLAG_FORMAT | PRE_PLANET_MAJORITY_FORMAT | PRE_DEFEND_PLANET_FORMAT | PRE_ASSAULT_FORMAT | PRE_TRADE_DISPLAY_FORMAT | PRE_TACTICAL_ATTACK_FORMAT | PRE_AUTOMATIC_SPECIALS_FORMAT | PRE_A1_DAMAGE_REMAINDERS_FORMAT | PRE_BLACK_HOLE_DRIFT_FORMAT | PRE_STOCK_MINE_FLIGHT_FORMAT | PRE_STOCK_COMBAT_FORMAT | PRE_STOCK_DEATH_FORMAT | PRE_MINE_SHIELD_FORMAT | PRE_MISSILE_HEADING_Y_FORMAT | PRE_INFINITE_MOON_FORMAT | PRE_DILITHIUM_CAP_FORMAT | PRE_TACTICAL_TARGET_FORMAT | PRE_A1_MANEUVER_FORMAT | PRE_A1_BEAM_AIM_FORMAT | PRE_A1_BLACK_HOLE_PATHING_FORMAT | PRE_A1_CONTAINMENT_BREACH_FORMAT | PRE_A1_ALLIED_VICTORY_FORMAT | PRE_A1_AREA_CANNON_FORMAT | PRE_A1_SPECIAL_AREA_CANNON_FORMAT | PRE_A1_HERO_FLAGS_FORMAT | PRE_A1_MOVEMENT_FORMAT | PRE_A1_SCOUT_FORMAT | PRE_A1_FLIGHT_FORMAT | PRE_A1_SPECIAL_ATTACK_FORMAT | PRE_STATION_ROTATION_FORMAT | PRE_NATIVE_TURRET_FORMAT | PRE_MINING_KEYS_FORMAT | PRE_COMMANDO_DELAY_FORMAT | PRE_BORG_FLIGHT_FORMAT | PRE_NODE_POOLS_FORMAT | PRE_CRAFT_NAMES_FORMAT | PRE_FLEET_CLOAK_FORMAT | PRE_HIT_LOCATION_FORMAT | PRE_UNI_EFFECTS_FORMAT | PRE_AIM_NODE_FORMAT | PRE_ATTITUDE_FORMAT | PRE_MINE_ARRAY_FORMAT | PRE_DEV_FORMAT | FORMAT_VERSION) {
        return Err(SnapshotError::FormatVersion { found });
    }
    let seam = u32::from_le_bytes(bytes[6..10].try_into().unwrap());
    if seam != SEAM_REV {
        return Err(SnapshotError::SeamRev { found: seam });
    }
    Ok((found, u64::from_le_bytes(bytes[10..18].try_into().unwrap()), bytes))
}

/// Why a snapshot could not be loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapshotError {
    /// Not a snapshot (wrong or missing magic).
    BadMagic,
    /// Written by a different layout of this file.
    FormatVersion { found: u16 },
    /// Taken in the development format by a build with other simulation rules
    /// ([`crate::SIM_FINGERPRINT`] `found`).
    OtherBuild { found: u64 },
    /// Written against a different seam revision.
    SeamRev { found: u32 },
    /// The content database is not the one the snapshot was taken with
    /// (hash 0 means none).
    ContentMismatch { saved: u64, given: u64 },
    /// Truncated, garbled, or inconsistent (ids out of order).
    Corrupt(String),
}

impl std::fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SnapshotError::BadMagic => write!(f, "not a snapshot"),
            SnapshotError::FormatVersion { found } if *found < FORMAT_VERSION => {
                write!(f, "snapshot format {found} is from an older STA64 (this build reads formats {PRE_DIRECTORS_CUT_FORMAT} to {FORMAT_VERSION}). Open it with the build that saved it.")
            }
            SnapshotError::FormatVersion { found } => {
                write!(f, "snapshot format {found}, expected {FORMAT_VERSION}")
            }
            SnapshotError::OtherBuild { found } => {
                write!(f, "snapshot was saved by a different development build of STA64 (sim fingerprint {found:016x}, this build {:016x}). Open it with the build that saved it.", crate::SIM_FINGERPRINT)
            }
            SnapshotError::SeamRev { found } => {
                write!(f, "snapshot seam revision {found}, expected {SEAM_REV}")
            }
            SnapshotError::ContentMismatch { saved, given } => {
                write!(
                    f,
                    "snapshot expects content rules {saved:#018x}. The mounted rules have digest {given:#018x}. Use the STA64 build, installation and mods used when saving."
                )
            }
            SnapshotError::Corrupt(why) => write!(f, "corrupt snapshot: {why}"),
        }
    }
}

impl std::error::Error for SnapshotError {}

/// SIM-36's attack approach state: the crafts in warp (phase 1) or dropping
/// out of it (2), ascending id.
#[derive(Serialize, Deserialize)]
struct AttackRec {
    version: u8,
    warp: Vec<(EntityId, u8)>,
    /// Recent hits `(tick, attacker)` and shots, for assists.
    engagement: crate::combat::targeting::EngagementRec,
}

#[derive(Serialize, Deserialize)]
struct StatsRec {
    max_speed: Fixed,
    forward_accel: Fixed,
    turn_omega: Fixed,
    turn_alpha: Fixed,
    turn_at_rest: Fixed,
    /// The smooth-physics fields (SIM-15), as `MoveStats::smooth_fields`.
    smooth: [Fixed; 7],
}

#[derive(Serialize, Deserialize)]
struct EntityRec {
    id: EntityId,
    kind: u8,
    def: ContentKey,
    owner: PlayerId,
    pos: Vec3,
    heading: (Fixed, Fixed),
    speed: Fixed,
    omega: Fixed,
    target: Option<Vec3>,
    stats: StatsRec,
    hull: [Fixed; 2],
    shields_now: [Fixed; 4],
    shields_max: Fixed,
    shields_directional: bool,
    flags: UnitFlags,
    progress: Option<Fixed>,
}

/// Format 25: script adjustments of the team pool (SIM-54): `(player, crew
/// capacity offset bits, officer count offset bits)`.
#[derive(Serialize, Deserialize)]
struct AdjustRec {
    version: u8,
    rows: Vec<(PlayerId, i64, i64)>,
}

/// Format 23: owning-seat faction labels. They select the seat's officer cap
/// and latinum rules (SIM-54), so they are gameplay input; they are fixed at
/// set-up and snapshotted. `digest.rs` does not hash them for that reason: they
/// cannot change after set-up.
#[derive(Serialize, Deserialize)]
struct AppearanceRec {
    version: u8,
    factions: Vec<(PlayerId, String)>,
}

/// Format 26: mission-set relations between seats (SIM-63): `(from, to, code)`
/// with code 0 Enemy, 1 Neutral, 2 Ally, only pairs that differ from the
/// team default.
#[derive(Serialize, Deserialize)]
struct RelationsRec {
    version: u8,
    rows: crate::relations::RelationRows,
}

/// Format 28 (LUA-31): the craft whose warp speed a script changed from their
/// definition's (`warp_override`), ascending id.
#[derive(Serialize, Deserialize)]
struct WarpRec {
    version: u8,
    rows: Vec<(EntityId, Fixed)>,
}

/// Format 19, changed in 20 and in the development format: the stuck-order watch rows
/// (`watchdog`). Numbered snapshots that hold such rows no longer decode.
#[derive(Serialize, Deserialize)]
struct WatchRec {
    version: u8,
    rows: Vec<(EntityId, crate::watchdog::Row)>,
}

/// Format 52 (SIM-76 seam): retired per-unit move-mode record. Format 60 keeps
/// this slot empty so formats 50 to 59 remain strict prefixes; move modes live
/// in [`crate::group::GroupsRec`].
#[derive(Serialize, Deserialize)]
struct MoveModeRec {
    version: u8,
    rows: Vec<(EntityId, crate::command::MoveMode)>,
}

/// Format 53 (#1068): the beams in flight under `beam_damage_at_end`, in the order they fired.
#[derive(Serialize, Deserialize)]
struct BeamsRec {
    version: u8,
    rows: Vec<crate::combat::weapons::Beam>,
}

/// Format 56 (#1102): the warp ramps of `warp_shape`, by craft id.
#[derive(Serialize, Deserialize)]
struct WarpRampRec {
    version: u8,
    rows: Vec<(EntityId, crate::movement::approach::Ramp)>,
}

/// Format 59 (#1068): the flights of the torpedoes in flight under `ordnance_flight`, by shot id.
#[derive(Serialize, Deserialize)]
struct FlightRec {
    version: u8,
    rows: Vec<(u32, crate::combat::flight::Flight)>,
}

/// Format 63 (#1473): `(shooter, target)` fire targets, ascending shooter ids.
#[derive(Serialize, Deserialize)]
struct AlertAimRec {
    version: u8,
    rows: Vec<(EntityId, EntityId)>,
}

/// Format 54 (#1100): the units in their dying phase under `dying_phase`, by unit id.
#[derive(Serialize, Deserialize)]
struct DyingRec {
    version: u8,
    rows: Vec<(EntityId, crate::combat::dying::Row)>,
}

#[derive(Serialize, Deserialize)]
struct CourseRec {
    waypoints: Vec<Vec3>,
    formation: u8,
}

/// Everything in [`Sim`] but the content database. One field per subsystem.
#[derive(Serialize, Deserialize)]
struct Body {
    tick: u64,
    rng: u64,
    players: Vec<(PlayerId, TeamId)>,
    /// SIM-09 AI-controlled seats.
    ai_seats: Vec<PlayerId>,
    starts: Vec<StartPos>,
    regions: Vec<Region>,
    next_entity: u32,
    entities: Vec<EntityRec>,
    labels: Vec<(EntityId, String)>,
    events: Vec<SimEvent>,
    /// SIM-02 courses and formations.
    courses: Vec<(EntityId, CourseRec)>,
    /// SIM-04 mounts, attack orders and projectiles in flight.
    weapons: WeaponsRec,
    /// SIM-07 stock, nodes and miners (build costs and refunds use the stock).
    economy: crate::economy::EconomyRec,
    /// SIM-08 yard queues, rig deploys and welds.
    production: crate::production::ProductionRec,
    /// SIM-13 eliminated seats.
    victory: crate::victory::VictoryRec,
    /// SIM-14 special energy and cloaks.
    specials: crate::specials::SpecialsRec,
}

/// Mandatory v10+ suffix; the old body stays byte-for-byte unchanged.
#[derive(Serialize, Deserialize)]
struct BoundaryRec {
    version: u8,
    rows: Vec<(EntityId, bool)>,
}

/// Mandatory v11 suffix after the confinement record.
#[derive(Serialize, Deserialize)]
struct PerceptionRec {
    version: u8,
    rows: Vec<(EntityId, PlayerId)>,
}

/// Mandatory v12 suffix. Earlier Body and suffix schemas are unchanged.
#[derive(Serialize, Deserialize)]
struct PersonnelRec {
    version: u8,
    rows: Vec<(PlayerId, Option<i64>, Option<i64>)>,
}

/// Mandatory v13 suffix; absence from rows means unknown, not full capacity.
#[derive(Serialize, Deserialize)]
struct UnitCrewRec {
    version: u8,
    rows: Vec<(EntityId, [i64; 2])>,
}

/// Mandatory suffix since v14: pending start-helper lifecycle rows (SIM-28).
#[derive(Serialize, Deserialize)]
struct StartEffectsRec {
    version: u8,
    rows: crate::start_effects::Rows,
}

/// Mandatory suffix since v17: switched-off and damaged subsystems (SIM-55).
#[derive(Serialize, Deserialize)]
struct SubsystemsRec {
    version: u8,
    rows: Vec<(EntityId, crate::combat::damage::SubsystemRow)>,
}

/// Mandatory v41 suffix: absolute held-until ticks for empty shield pools.
#[derive(Serialize, Deserialize)]
struct ZeroShieldHoldsRec {
    version: u8,
    rows: Vec<(EntityId, [crate::Tick; 4])>,
}

/// Format 21: scripted orders (SIM-56).
#[derive(Serialize, Deserialize)]
struct ScriptedRec {
    version: u8,
    rows: Vec<(EntityId, crate::orders::Job)>,
}

/// Format 21: per-craft switches (SIM-58).
#[derive(Serialize, Deserialize)]
struct SwitchesRec {
    version: u8,
    rows: Vec<(EntityId, crate::switches::Switches)>,
}

fn kind_from(b: u8) -> Option<EntityKind> {
    Some(match b {
        0 => EntityKind::Craft,
        1 => EntityKind::Station,
        2 => EntityKind::Resource,
        3 => EntityKind::Projectile,
        4 => EntityKind::Prop,
        _ => return None,
    })
}

/// What a tick leaves for the next one to take in.
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct NextTickRec {
    /// Units captured by boarding: their `activateOnTeamChange` weapons engage on the next weapon pass.
    team_changes: Vec<EntityId>,
    /// Cloaks that engaged as a yard finished the craft: said by the next cloak step.
    cloak_starts: Vec<crate::specials::CloakStart>,
    last_targets: crate::combat::weapons::LastTargets,
    // A step in which a script pauses the match ends after its orders: these, and `cloak_starts`,
    // then wait for the end of the pause.
    recloaks: Vec<crate::specials::RecloakDue>,
    first_waits: Vec<(EntityId, usize, u64)>,
    /// Miners an order took off their work: said by the next economy step.
    miners: Vec<EntityId>,
    /// The craft inside a nebula whose entry voice was said, ascending.
    nebula_latch: Vec<EntityId>,
    /// The attacks without a target or on an own pick that close in on an enemy (`watchdog`).
    closing: Vec<(EntityId, crate::watchdog::Closing)>,
    /// The enemies such attacks were ended on (`watchdog`).
    given_up: crate::watchdog::GivenUpRec,
    /// The enemies idle craft picked themselves and attack (`watchdog`).
    own_picks: Vec<(EntityId, crate::watchdog::OwnPick)>,
    /// The yards computers' ships did not get to (`repair::service`).
    unreached_yards: Vec<crate::repair::Unreached>,
    /// The ships that carry the mark of a repair trip (`repair::service`).
    trip_marks: Vec<EntityId>,
    /// The moves made to an object that stands still (`orders::follow`).
    toward: Vec<(EntityId, crate::orders::Toward)>,
}

impl EntityRec {
    fn of(e: &Entity) -> EntityRec {
        let &Entity {
            id,
            kind,
            def,
            owner,
            pos,
            heading,
            speed,
            omega,
            target,
            ref stats,
            hull,
            shields,
            flags,
            progress,
            // Records of their own (`Sim::snapshot`).
            crew: _,
            a1_flight: _,
            borg: _,
            attitude: _,
            tumble: _,
            // Read from the definition again.
            mobile_station: _,
        } = e;
        let &MoveStats {
            max_speed,
            forward_accel,
            turn_omega,
            turn_alpha,
            turn_at_rest,
            // `smooth_fields`.
            combat_speed: _,
            turn_alpha_at_rest: _,
            too_close_to_turn: _,
            path_lead: _,
            turn_control_angle: _,
            turn_control_squared: _,
            forward_control_distance: _,
            // Read from the definition again; a script's warp speed is a record of its own (`WarpRec`).
            warp_speed: _,
            too_close_for_warp: _,
            heading_close_for_warp: _,
            backward_accel: _,
            brake_accel: _,
            control: _,
            borg: _,
            attitude: _,
        } = stats;
        // The template and the armour rule are read from the definition again.
        let Shields { now, max, directional, facing_template: _, armour: _, instance_facings: _ } = shields;
        EntityRec {
            id,
            kind: kind as u8,
            def,
            owner,
            pos,
            heading,
            speed,
            omega,
            target,
            stats: StatsRec {
                max_speed,
                forward_accel,
                turn_omega,
                turn_alpha,
                turn_at_rest,
                smooth: stats.smooth_fields(),
            },
            hull,
            shields_now: now,
            shields_max: max,
            shields_directional: directional,
            flags,
            progress,
        }
    }

    fn into_entity(self) -> Result<Entity, SnapshotError> {
        let kind = kind_from(self.kind)
            .ok_or_else(|| SnapshotError::Corrupt(format!("entity kind {}", self.kind)))?;
        let s = self.stats;
        Ok(Entity {
            mobile_station: false,
            id: self.id,
            kind,
            def: self.def,
            owner: self.owner,
            pos: self.pos,
            heading: self.heading,
            speed: self.speed,
            omega: self.omega,
            a1_flight: None,
            borg: None,
            attitude: None,
            tumble: None,
            target: self.target,
            stats: MoveStats {
                max_speed: s.max_speed,
                forward_accel: s.forward_accel,
                turn_omega: s.turn_omega,
                turn_alpha: s.turn_alpha,
                turn_at_rest: s.turn_at_rest,
                combat_speed: s.smooth[0],
                turn_alpha_at_rest: s.smooth[1],
                too_close_to_turn: s.smooth[2],
                path_lead: s.smooth[3],
                turn_control_angle: s.smooth[4],
                turn_control_squared: s.smooth[5] != Fixed::ZERO,
                forward_control_distance: s.smooth[6],
                // Not in the snapshot: `from_snapshot` re-reads it from the
                // definition once the entities exist.
                warp_speed: Fixed::ZERO,
                too_close_for_warp: Fixed::ZERO,
                heading_close_for_warp: Fixed::ZERO,
                backward_accel: None,
                brake_accel: false,
                control: sta_content::FlightControl::Smooth,
                borg: None,
                attitude: None,
            },
            hull: self.hull,
            crew: None,
            shields: Shields {
                now: self.shields_now,
                max: self.shields_max,
                facing_template: None,
                instance_facings: false,
                armour: false,
                directional: self.shields_directional,
            },
            flags: self.flags,
            progress: self.progress,
        })
    }
}

fn corrupt(what: &str) -> SnapshotError {
    SnapshotError::Corrupt(format!("{what} out of order"))
}

impl Sim {
    /// The whole simulation as bytes. Loading them with the same content
    /// database gives a sim that steps exactly as this one would.
    pub fn snapshot(&self) -> Vec<u8> {
        // Every field of the match state is named here, without `..`: a new one does not compile until it
        // is written below or listed as not saved, with the reason. The subsystems do the same where
        // they make their records.
        let Sim {
            tick, clock, rng, units, labels, craft_names, players, ai_seats, plan_skips_tech, ai_levels, base_sites,
            idle_seats, scripted_mission, content, directors_cut, a1_maneuvers, match_warp_off,
            match_switches, map_depth, starts, regions, bounds, confinement, perception, events, weapons, movement, economy,
            production, objectives, disabled_map_lights, specials, automatic_specials, threat_peaks,
            retreat_spots, black_hole_drift, autonomy, attack_modes, flyby_runs, ferengi, approach_warp,
            engagement, invalid_targets, enemy_of_all, last_special_beneficial, alerts, start_effects,
            replacements, warp_ins, ranks, fleet_ops4, watchdog, subsystems, zero_shield_holds, attrs,
            scripted, a1_exploration, scout_plans, switches, relations, appearance_factions, colonies,
            transports, recrew, repairs, recycles, nebula_shields, mission_switches, game_speed_setting,
            script_paused, held_orders, groups, dying, gone_objects, over_stations, death_rings, wormhole_links, region_states, wormhole_transit,
            belts, mine_arrays, script_objects, craft_systems, script_draw, last_races,
            // Read through `script_fields_rec`.
            script_fields: _,
            // `ai_team_rows`, a method of `Sim`.
            ai_team: _,
            // Set and cleared around one command.
            script_order: _,
            // The loader's: a restored match has its entities already.
            map_objects: _,
            mine_cast: _,
            team_changes: _, // `next_tick_rec`
            // Empty between ticks.
            owner_changes: _,
            // `restore_ship_upgrade_memo` works it out from the units.
            ship_upgrades: _,
            // Memos, except `nav::Cache::nebula_latch` (`next_tick_rec`). New fields of the cache are
            // not checked here.
            nav: _,
        } = self;
        let crate::victory::ObjectivesRec {
            eliminated, undecided, armada_one, collect_latinum, match_flags, a1_hero_flags, planet_majority, defended_planets, assault,
        } = objectives.to_rec();
        let (entities, next_entity) = units.saved();
        let body = Body {
            tick: *tick,
            rng: rng.0,
            players: players.clone(),
            ai_seats: ai_seats.clone(),
            starts: starts.clone(),
            regions: regions.clone(),
            next_entity,
            entities: entities.iter().map(EntityRec::of).collect(),
            labels: labels.iter().map(|(id, l)| (id, l.clone())).collect(),
            events: events.clone(),
            courses: movement
                .rows()
                .into_iter()
                .map(|(id, c)| {
                    (
                        id,
                        CourseRec {
                            waypoints: c.waypoints,
                            formation: c.formation,
                        },
                    )
                })
                .collect(),
            weapons: weapons.to_rec(),
            economy: economy.to_rec(),
            production: production.to_rec(),
            victory: eliminated,
            specials: specials.to_rec(),
        };
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        out.extend_from_slice(&SEAM_REV.to_le_bytes());
        out.extend_from_slice(&content.as_ref().map_or(0, |c| c.hash()).to_le_bytes());
        let provenance = content.as_ref().map_or_else(Provenance::default, |c| Provenance {
            lineage: c.lineage().to_owned(),
            packs: c.packs().to_vec(),
        });
        out.extend(postcard::to_allocvec(&provenance).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&body).expect("snapshot serialises"));
        // The new suffix is mandatory, even without content, bounds or actors.
        out.extend(postcard::to_allocvec(bounds).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&BoundaryRec { version: 1, rows: confinement.rows() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&PerceptionRec {
            version: 1,
            rows: perception.iter().map(|(id, player)| (id, *player)).collect(),
        }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&PersonnelRec { version: 1, rows: economy.personnel_rec() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&UnitCrewRec {
            version: 1,
            rows: units.iter().filter_map(|unit| unit.crew.map(|pool| (unit.id, pool.map(Fixed::to_bits)))).collect(),
        }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&StartEffectsRec { version: 1, rows: start_effects.to_rec() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&crate::autonomy::AutonomyWire { version: 1, rows: autonomy.to_rec() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&SubsystemsRec { version: 1, rows: subsystems.to_rows() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&AttackRec { version: 1, warp: approach_warp.to_rec(), engagement: engagement.to_rec() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&WatchRec { version: 1, rows: watchdog.to_rec() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&ScriptedRec { version: 1, rows: scripted.to_rows() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&SwitchesRec { version: 1, rows: switches.to_rows() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&attrs.to_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&AppearanceRec { version: 1, factions: appearance_factions.clone() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&AdjustRec { version: 1, rows: economy.adjust_rec() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&RelationsRec { version: 1, rows: relations.to_rows() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&colonies.to_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&WarpRec { version: 1, rows: self.warp_overrides() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&transports.to_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&recrew.to_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&alerts.to_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&mission_switches.to_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&repairs.to_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&recycles.to_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&nebula_shields.to_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&replacements.record()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&ZeroShieldHoldsRec { version: 1, rows: zero_shield_holds.to_rows() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&production.research_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&economy.dock_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&production.officer_upgrade_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&economy.trade_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(directors_cut).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&MoveModeRec { version: 1, rows: Vec::new() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&BeamsRec { version: 1, rows: weapons.beams_rec() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&DyingRec { version: 1, rows: dying.to_rows() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&WarpRampRec { version: 1, rows: approach_warp.ramps_rec() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&!*match_warp_off).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&FlightRec { version: 1, rows: weapons.flights_rec() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&groups.to_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&weapons.legacy_damage_through()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&AlertAimRec { version: 1, rows: alerts.aim_rows() }).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&wormhole_links.to_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(idle_seats).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&region_states.to_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&wormhole_transit.to_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&economy.latinum_traded_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&belts.to_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(repairs.dock_motions()).expect("snapshot serialises"));
        let attack_modes: Vec<_> = attack_modes.iter().map(|(id, mode)| (id, *mode)).collect();
        out.extend(postcard::to_allocvec(&(repairs.priority_rows(), attack_modes, ferengi.record())).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&(script_paused, tick - clock, held_orders)).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&(weapons.cannon_progress_rec(), colonies.beam_rec())).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&ranks.to_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&(fleet_ops4.record(), weapons.cannon_history_rec())).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&fleet_ops4.rules).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&weapons.ammunition.record()).expect("snapshot serialises"));
        let delete_gates: Vec<EntityId> = wormhole_links.delete_gates().collect();
        out.extend(postcard::to_allocvec(&delete_gates).expect("snapshot serialises"));
        let expiring_gates: Vec<EntityId> = wormhole_links.expiring_gates().collect();
        out.extend(postcard::to_allocvec(&expiring_gates).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&wormhole_transit.stuffed).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(colonies.flight_record()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&ferengi.policy).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&collect_latinum).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&match_flags).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&planet_majority).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&defended_planets).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&assault).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&economy.trade_display_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(disabled_map_lights).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&automatic_specials.to_record()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&subsystems.a1_remainder_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&black_hole_drift.to_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&specials.a1.mine_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&weapons.flight_heading_y_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(economy.a1_dilithium_caps()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&a1_maneuvers.rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&weapons.beam_aims()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&armada_one).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&a1_hero_flags).expect("snapshot serialises"));
        let legacy_a1_scouting = content.as_ref().is_some_and(|db| db.rules().legacy_a1_scouting());
        out.extend(postcard::to_allocvec(&(a1_exploration, legacy_a1_scouting)).expect("snapshot serialises"));
        let flight: Vec<_> = units.iter().filter_map(|unit| unit.a1_flight.map(|flight| (unit.id, flight))).collect();
        out.extend(postcard::to_allocvec(&flight).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&scripted.a1_special_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&production.rotation_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&weapons.turret_angles()).expect("snapshot serialises"));
        let borg: Vec<_> = units.iter().filter_map(|unit| unit.borg.map(|state| (unit.id, state))).collect();
        out.extend(postcard::to_allocvec(&borg).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&economy.pool_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&craft_names.rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&specials.fleet_cloak_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&weapons.hit_locations_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&weapons.aim_nodes_rec()).expect("snapshot serialises"));
        let attitudes: Vec<_> = units.iter().filter_map(|unit| unit.attitude.map(|a| (unit.id, a))).collect();
        out.extend(postcard::to_allocvec(&attitudes).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(mine_arrays.rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&specials.max_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&economy.infinite_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&script_objects.rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&economy.crew_traded_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&craft_systems.rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&economy.seen_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&script_draw.rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&economy.remembered_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&economy.plan_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(game_speed_setting).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&specials.invincible_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&economy.ship_attack_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&economy.freight_motions()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&weapons.shift_nodes_rec()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&production.build_time_percent()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&economy.beam_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&economy.mining_difficulty_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&invalid_targets.rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&specials.probe_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&enemy_of_all.rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&last_special_beneficial.rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&replacements.pending_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&warp_ins.rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(map_depth).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(production.ai_build_time_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(economy.ai_cost_rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&economy.unit_cost()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(&wormhole_transit.emptied).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(scout_plans.rows()).expect("snapshot serialises"));
        out.extend(postcard::to_allocvec(plan_skips_tech).expect("snapshot serialises"));
        // Appended in the development format: the Armada II family's fly-by runs.
        let flyby_runs: Vec<_> = flyby_runs.iter().map(|(id, run)| (id, *run)).collect();
        out.extend(postcard::to_allocvec(&flyby_runs).expect("snapshot serialises"));
        // Appended in the development format: the `warpIn` weapons' last points.
        out.extend(postcard::to_allocvec(&self.replacements.point_rows()).expect("snapshot serialises"));
        // Appended in the development format: whether the match is a scripted mission.
        out.extend(postcard::to_allocvec(scripted_mission).expect("snapshot serialises"));
        // Appended in the development format: the unowned scavengers' homes and pursuits.
        out.extend(postcard::to_allocvec(&ferengi.salvage_record()).expect("snapshot serialises"));
        // Appended in the development format: the AI-team flags mission scripts wrote.
        out.extend(postcard::to_allocvec(&self.ai_team_rows()).expect("snapshot serialises"));
        // Appended in the development format: the unowned scavengers on their way home with a tow.
        out.extend(postcard::to_allocvec(&ferengi.homebound_record()).expect("snapshot serialises"));
        // Appended in the development format: the computer players' current base sites.
        out.extend(postcard::to_allocvec(base_sites.rows()).expect("snapshot serialises"));
        // Appended in the development format: the teams' peak threats.
        out.extend(postcard::to_allocvec(&threat_peaks.rows()).expect("snapshot serialises"));
        // Appended in the development format: the seats out once the match is decided.
        out.extend(postcard::to_allocvec(&undecided).expect("snapshot serialises"));
        // Appended in the development format: the flights of Roots' artillery rounds.
        out.extend(postcard::to_allocvec(specials.a2.rounds()).expect("snapshot serialises"));
        // Appended in the development format: the craft whose weapons went down (`overrideSubSystem`).
        out.extend(postcard::to_allocvec(&specials.weapons_dropped).expect("snapshot serialises"));
        // Appended in the development format: the orders `replacementMaintainOrders` hands on.
        out.extend(postcard::to_allocvec(&self.replacements.orders.saved()).expect("snapshot serialises"));
        // Appended in the development format: the spots computer craft without a yard retreat to.
        out.extend(postcard::to_allocvec(&retreat_spots.rows()).expect("snapshot serialises"));
        // Appended in the development format: what a tick leaves for the next one.
        out.extend(postcard::to_allocvec(&self.next_tick_rec()).expect("snapshot serialises"));
        // Appended in the development format: the teams of effect objects that are gone.
        out.extend(postcard::to_allocvec(&gone_objects.rows()).expect("snapshot serialises"));
        // Appended in the development format: running shield charges.
        out.extend(postcard::to_allocvec(&specials.ordnance.rows()).expect("snapshot serialises"));
        // Appended in the development format: the points of group moves' files on each craft's way.
        out.extend(postcard::to_allocvec(&self.groups.filed().collect::<Vec<_>>()).expect("snapshot serialises"));
        // Appended in the development format: the craft flying over stations.
        out.extend(postcard::to_allocvec(&over_stations.rows()).expect("snapshot serialises"));
        // Appended in the development format: the computer seats' levels.
        out.extend(postcard::to_allocvec(ai_levels).expect("snapshot serialises"));
        // Appended in the development format: the escorts through a gate before their ward or carrier.
        out.extend(postcard::to_allocvec(&wormhole_transit.ahead).expect("snapshot serialises"));
        // Appended in the development format: the match options that are off (`match_switches`).
        out.extend(postcard::to_allocvec(match_switches).expect("snapshot serialises"));
        // Appended in the development format: the death shockwaves and the units' last attackers.
        out.extend(postcard::to_allocvec(&death_rings.rec()).expect("snapshot serialises"));
        // Appended in the development format: what scripts read of builds and trade visits that are over.
        out.extend(postcard::to_allocvec(&(production.memory_rec(), economy.trade_exit_rows())).expect("snapshot serialises"));
        // Appended in the development format: the race each planet last lived under.
        out.extend(postcard::to_allocvec(&last_races.rows()).expect("snapshot serialises"));
        // Appended in the development format: the campaign level's factors on damage (`combat::difficulty`).
        out.extend(postcard::to_allocvec(subsystems.difficulty_rows()).expect("snapshot serialises"));
        // Appended in the development format: the banks of cannons that bank shots.
        out.extend(postcard::to_allocvec(&weapons.banks_rec()).expect("snapshot serialises"));
        // Appended in the development format: the bio pulses under way.
        out.extend(postcard::to_allocvec(specials.a2.pulses()).expect("snapshot serialises"));
        // Appended in the development format: script-written fields, goods keys and kept rally points.
        out.extend(postcard::to_allocvec(&self.script_fields_rec()).expect("snapshot serialises"));
        // Appended in the development format: the repulsion waves under way.
        out.extend(postcard::to_allocvec(specials.a2.push_waves()).expect("snapshot serialises"));
        let squads = production.squad_rows();
        if !squads.is_empty() {
            out.extend_from_slice(b"SQUA");
            out.extend(postcard::to_allocvec(&squads).expect("snapshot serialises"));
        }
        if !economy.extra.is_empty() {
            let rows: Vec<_> = economy.extra.iter().collect();
            out.extend_from_slice(b"XRES");
            out.extend(postcard::to_allocvec(&(economy.extra_free, rows)).expect("snapshot serialises"));
        }
        let quad_overrides: Vec<_> = entities.iter().filter_map(|unit|
            Some((unit.id, unit.shields.instance_template()?))).collect();
        if !quad_overrides.is_empty() {
            out.extend_from_slice(b"QCAP");
            out.extend(postcard::to_allocvec(&quad_overrides).expect("snapshot serialises"));
        }
        if !self.ranks.collective.is_empty() {
            out.extend_from_slice(b"CEXP");
            out.extend(postcard::to_allocvec(&self.ranks.collective).expect("snapshot serialises"));
        }
        // Appended in the development format, after the shield block: scripted spins (`kinematics::tumble`).
        let tumbles: Vec<_> = entities.iter().filter_map(|unit| Some((unit.id, unit.tumble?))).collect();
        if !tumbles.is_empty() {
            out.extend_from_slice(b"SPIN");
            out.extend(postcard::to_allocvec(&tumbles).expect("snapshot serialises"));
        }
        crate::fingerprint::append(&mut out);
        out
    }

    pub(crate) fn next_tick_rec(&self) -> NextTickRec {
        NextTickRec {
            team_changes: self.team_changes.clone(),
            cloak_starts: self.specials.started.clone(),
            last_targets: self.weapons.last_targets(),
            recloaks: self.specials.recloak_due.clone(),
            first_waits: self.weapons.first_waits.clone(),
            miners: self.economy.announce.clone(),
            nebula_latch: self.nav.nebula_latch.clone(),
            closing: self.watchdog.closing_rec(),
            given_up: self.watchdog.given_up_rec(),
            own_picks: self.watchdog.own_picks_rec(),
            unreached_yards: self.repairs.unreached_rows().to_vec(),
            trip_marks: self.repairs.trip_mark_rows().to_vec(),
            toward: self.scripted.toward_rows(),
        }
    }

    /// Restore and compute the digest used at capture time. A snapshot
    /// through 121 predates the two Fleet Operations cloak tables. Keep the
    /// restored simulation on its normal rules for subsequent ticks.
    pub fn from_snapshot_with_digest(
        bytes: &[u8],
        content: Option<Arc<ContentDb>>,
    ) -> Result<(Self, u64), SnapshotError> {
        let sim = Self::from_snapshot(bytes, content)?;
        let (version, hash, _) = check_header(bytes)?;
        let digest = if version <= PRE_FLEET_CLOAK_FORMAT {
            sim.digest_with_cloak_tables(hash, false)
        } else {
            sim.digest()
        };
        Ok((sim, digest))
    }

    /// Rebuild a sim from [`Sim::snapshot`]. `content` must be the database
    /// the snapshot was taken with (`None` for a sim that had none); its hash
    /// is checked.
    pub fn from_snapshot(
        bytes: &[u8],
        content: Option<Arc<ContentDb>>,
    ) -> Result<Sim, SnapshotError> {
        let (format, saved, bytes) = check_header(bytes)?;
        let given = content.as_ref().map_or(0, |c| c.hash());
        let legacy_content = content.as_ref().filter(|_| given != saved)
            .and_then(|db| db.with_legacy_a1_cloaked_specials(saved)
                .or_else(|| db.with_legacy_a1_attitude(saved))
                .or_else(|| db.with_legacy_feature_rules(saved)));
        let legacy_hash = || content.as_ref().is_some_and(|db| {
            format <= PRE_A1_MOVEMENT_FORMAT && db.matches_pre_a1_movement_hash(saved)
                || format <= PRE_A1_SPECIAL_AREA_CANNON_FORMAT && db.matches_pre_a1_special_area_cannon_hash(saved)
                || format <= PRE_A1_AREA_CANNON_FORMAT && db.matches_pre_a1_area_cannon_hash(saved)
                || format <= PRE_A1_CONTAINMENT_BREACH_FORMAT && db.matches_pre_a1_containment_breach_hash(saved)
                || format <= PRE_A1_BLACK_HOLE_PATHING_FORMAT && db.matches_pre_a1_black_hole_pathing_hash(saved)
                || format <= PRE_A1_BEAM_AIM_FORMAT && db.matches_pre_a1_beam_hardpoints_hash(saved)
                || format <= PRE_A1_MANEUVER_FORMAT && db.matches_pre_a1_attack_paths_hash(saved)
                || format <= PRE_DILITHIUM_CAP_FORMAT && db.matches_pre_dilithium_cap_hash(saved)
                || format <= PRE_INFINITE_MOON_FORMAT && db.matches_pre_infinite_moon_hash(saved)
                || format <= PRE_MISSILE_HEADING_Y_FORMAT && db.matches_pre_stock_missile_hash(saved)
                || format <= PRE_MINE_SHIELD_FORMAT && db.matches_pre_mine_shield_hash(saved)
                || format <= PRE_STOCK_DEATH_FORMAT && db.matches_pre_stock_death_hash(saved)
                || format <= PRE_STOCK_COMBAT_FORMAT && db.matches_pre_stock_combat_hash(saved)
                || format <= PRE_STOCK_MINE_FLIGHT_FORMAT && db.matches_pre_stock_mine_hash(saved)
                || format <= PRE_BLACK_HOLE_DRIFT_FORMAT && db.matches_pre_black_hole_hash(saved)
                || format <= PRE_A1_DAMAGE_REMAINDERS_FORMAT && db.matches_pre_stock_artillery_hash(saved)
                || format == PRE_RANK_FORMAT && db.matches_pre_rank_hash(saved)
                || format <= PRE_ALPHA_PARITY_FORMAT && db.matches_pre_alpha_parity_hash(saved)
                || format == PRE_DIRECTORS_CUT_FORMAT && db.matches_pre_directors_cut_hash(saved)
                || format <= PRE_PARITY_FORMAT && db.matches_pre_command_policy_hash(saved)
                || format <= PRE_PARITY_FORMAT && db.matches_pre_repair_dock_hash(saved)
                || format <= PRE_WORMHOLE_LINKS_FORMAT && db.matches_pre_damaged_scan_hash(saved)
        });
        if saved != given && legacy_content.is_none() && !legacy_hash() {
            return Err(SnapshotError::ContentMismatch { saved, given });
        }
        let content = legacy_content.map(Arc::new).or(content);
        let corrupt_postcard = |e: postcard::Error| SnapshotError::Corrupt(e.to_string());
        // Informational; read past (and checked to parse).
        let (_, rest): (Provenance, &[u8]) = postcard::take_from_bytes(&bytes[HEADER..]).map_err(corrupt_postcard)?;
        let (b, rest): (Body, &[u8]) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        let (bounds, rest) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        let (record, rest): (BoundaryRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        if record.version != 1 { return Err(SnapshotError::Corrupt("unknown confinement record version".into())); }
        let boundary_rows = record.rows;
        let (record, rest): (PerceptionRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        if record.version != 1 { return Err(SnapshotError::Corrupt("unknown perceived-team record version".into())); }
        let perception_rows = record.rows;
        let (record, rest): (PersonnelRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        if record.version != 1 { return Err(SnapshotError::Corrupt("unknown personnel record version".into())); }
        let personnel_rows = record.rows;
        let (record, rest): (UnitCrewRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        if record.version != 1 { return Err(SnapshotError::Corrupt("unknown unit crew record version".into())); }
        let crew_rows = record.rows;
        let (record, rest): (StartEffectsRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        if record.version != 1 { return Err(SnapshotError::Corrupt("unknown start effects record version".into())); }
        let effect_rows = record.rows;
        let (record, rest): (crate::autonomy::AutonomyWire, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        if record.version != 1 { return Err(SnapshotError::Corrupt("unknown autonomy record version".into())); }
        let autonomy_rows = record.rows;
        let (record, rest): (SubsystemsRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        if record.version != 1 { return Err(SnapshotError::Corrupt("unknown subsystems record version".into())); }
        let subsystem_rows = record.rows;
        let (record, rest): (AttackRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        if record.version != 1 { return Err(SnapshotError::Corrupt("unknown attack approach record version".into())); }
        let warp_rows = record.warp;
        let engagement_rows = record.engagement;
        let (record, rest): (WatchRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        if record.version != 1 { return Err(SnapshotError::Corrupt("unknown order watch record version".into())); }
        let watch_rows = record.rows;
        let (record, rest): (ScriptedRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        if record.version != 1 { return Err(SnapshotError::Corrupt("unknown scripted orders record version".into())); }
        let scripted_rows = record.rows;
        if format <= PRE_TACTICAL_TARGET_FORMAT && scripted_rows.iter().any(|(_, job)| matches!(job, crate::orders::Job::TacticalAttack)) {
            return Err(corrupt("tactical entity attack job in older snapshot format"));
        }
        if format <= PRE_A1_SCOUT_FORMAT && scripted_rows.iter().any(|(_, job)| matches!(job, crate::orders::Job::A1Scout(_))) {
            return Err(corrupt("Armada I scout order in an older snapshot"));
        }
        if format <= PRE_TACTICAL_ATTACK_FORMAT && scripted_rows.iter().any(|(_, job)| matches!(job, crate::orders::Job::TacticalAttackPoint { .. })) {
            return Err(SnapshotError::Corrupt("tactical attack job in older snapshot format".into()));
        }
        let (record, rest): (SwitchesRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        if record.version != 1 { return Err(SnapshotError::Corrupt("unknown switches record version".into())); }
        let switch_rows = record.rows;
        let (record, rest): (crate::attrs::AttrsRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        let attrs = crate::attrs::Attrs::from_rec(record).map_err(|why| SnapshotError::Corrupt(why.into()))?;
        let (record, rest): (AppearanceRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        if record.version != 1 { return Err(SnapshotError::Corrupt("unknown appearance record version".into())); }
        let appearance_factions = record.factions;
        if !appearance_factions.windows(2).all(|w| w[0].0 < w[1].0)
            || appearance_factions.iter().any(|(id, name)| name.is_empty() || name.trim() != name || name.to_ascii_lowercase() != *name || !b.players.iter().any(|p| p.0 == *id)) {
            return Err(SnapshotError::Corrupt("invalid appearance faction rows".into()));
        }
        let (record, rest): (AdjustRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        if record.version != 1 { return Err(SnapshotError::Corrupt("unknown team adjustment record version".into())); }
        let adjust_rows = record.rows;
        let (record, rest): (RelationsRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        if record.version != 1 { return Err(SnapshotError::Corrupt("unknown relations record version".into())); }
        let relation_rows = record.rows;
        let (colony_rec, rest): (crate::colony::ColoniesRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        let (record, rest): (WarpRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        if record.version != 1 { return Err(SnapshotError::Corrupt("unknown warp speed record version".into())); }
        let warp_override_rows = record.rows;
        let (transport_rec, rest): (crate::combat::boarding::TransportsRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        let (recrew_rec, rest): (crate::recrew::RecrewRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        let (alert_rec, rest): (crate::alert::AlertRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        let (switches_rec, rest): (crate::mission_switches::SwitchesRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        let mission_switches = crate::mission_switches::MissionSwitches::from_rec(switches_rec).map_err(|why| SnapshotError::Corrupt(why.into()))?;
        let (repairs_rec, rest): (crate::repair::RepairsRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        let (recycles_rec, rest): (crate::economy::recycle::RecyclesRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        let (nebula_shields_rec, rest): (crate::nebula::NebulaShieldsRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        let (replacement_rec, rest): (crate::replacement::Record, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        let (zero_shield_holds_rec, rest): (ZeroShieldHoldsRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        if zero_shield_holds_rec.version != 1 { return Err(SnapshotError::Corrupt("unknown shield zero hold record version".into())); }
        let (research, rest): (crate::production::research::ResearchRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        let (docks, rest): (crate::economy::dock::DockRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        let (officer_upgrades, rest): (crate::production::officer_upgrades::OfficerUpgradeRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        let (trade, rest): (crate::economy::trade::TradeRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
        let (directors_cut, rest): (bool, _) = if format == PRE_DIRECTORS_CUT_FORMAT {
            (false, rest)
        } else {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        };
        // Formats 50 and 51 carry no move modes (SIM-76): every order took the content's default.
        let (move_mode_rows, rest): (Vec<(EntityId, crate::command::MoveMode)>, _) = if format <= PRE_MOVE_MODE_FORMAT {
            (Vec::new(), rest)
        } else {
            let (record, rest): (MoveModeRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
            if record.version != 1 { return Err(SnapshotError::Corrupt("unknown move mode record version".into())); }
            (record.rows, rest)
        };
        // Formats 50 to 52 carry no beams in flight (#1068): every beam had hit when it fired.
        let (beam_rows, rest): (Vec<crate::combat::weapons::Beam>, _) = if format <= PRE_BEAMS_FORMAT {
            (Vec::new(), rest)
        } else {
            let (record, rest): (BeamsRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
            if record.version != 1 { return Err(SnapshotError::Corrupt("unknown beams record version".into())); }
            (record.rows, rest)
        };
        // Formats 50 to 53 carry no dying phases (#1100): a unit was removed at hull zero.
        let (dying_rows, rest): (Vec<(EntityId, crate::combat::dying::Row)>, _) = if format <= PRE_DYING_FORMAT {
            (Vec::new(), rest)
        } else {
            let (record, rest): (DyingRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
            if record.version != 1 { return Err(SnapshotError::Corrupt("unknown dying record version".into())); }
            (record.rows, rest)
        };
        // Formats 50 to 54 carry no warp ramps (#1102): a warp there has only its phase.
        let (warp_ramps, rest): (Vec<(EntityId, crate::movement::approach::Ramp)>, _) = if format <= PRE_WARP_RAMP_FORMAT {
            (Vec::new(), rest)
        } else {
            let (record, rest): (WarpRampRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
            if record.version != 1 { return Err(SnapshotError::Corrupt("unknown warp ramp record version".into())); }
            (record.rows, rest)
        };
        // Formats 50 to 56 carry no warp option (#1102): warp was allowed in every match.
        let (allow_warp, rest): (bool, _) = if format <= PRE_WARP_OPTION_FORMAT {
            (true, rest)
        } else {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        };
        // Formats 50 to 58 carry no torpedo flights (#1068): their shots in flight are given one below.
        let (flight_rows, rest): (Vec<(u32, crate::combat::flight::Flight)>, _) = if format <= PRE_FLIGHT_FORMAT {
            (Vec::new(), rest)
        } else {
            let (record, rest): (FlightRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
            if record.version != 1 { return Err(SnapshotError::Corrupt("unknown flight record version".into())); }
            (record.rows, rest)
        };
        // Formats 50 to 59 carry no movement groups (SIM-76); format 60 carries
        // version-1 groups without G6 follower watch state (SIM-77).
        enum LoadedGroups {
            None,
            V1(crate::group::GroupsRecV1),
            V2(crate::group::GroupsRec),
        }
        let (groups_rec, rest): (LoadedGroups, _) = if format <= PRE_GROUPS_FORMAT {
            (LoadedGroups::None, rest)
        } else if format <= PRE_FOLLOWER_STATE_FORMAT {
            let (record, rest): (crate::group::GroupsRecV1, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
            (LoadedGroups::V1(record), rest)
        } else {
            let (record, rest): (crate::group::GroupsRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
            (LoadedGroups::V2(record), rest)
        };
        if !allow_warp && !content.as_deref().is_some_and(crate::setup::GameOptions::warp_option_counts) {
            return Err(SnapshotError::Corrupt("the warp option is off for content it does not count for".into()));
        }
        if directors_cut && !content.as_ref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic) {
            return Err(SnapshotError::Corrupt("Director's Cut requires Armada I content".into()));
        }
        // Formats 50 to 61 carry no weapon-research cutoff (#1471): every projectile in flight
        // was launched with the research in its damage.
        let (legacy_damage_through, rest) = if format > PRE_STOCK_SPECIALS_FORMAT {
            let (through, rest) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
            (Some(through), rest)
        } else {
            (None, rest)
        };
        let (aim_rows, rest): (Vec<(EntityId, EntityId)>, _) = if format <= PRE_ALERT_AIM_FORMAT {
            (Vec::new(), rest)
        } else {
            let (record, rest): (AlertAimRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
            if record.version != 1 { return Err(SnapshotError::Corrupt("unknown alert fire target record version".into())); }
            (record.rows, rest)
        };
        let (wormhole_links, rest) = if format > PRE_WORMHOLE_LINKS_FORMAT {
            let (record, rest): (crate::wormholes::links::WormholeLinksRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
            (Some(record), rest)
        } else {
            (None, rest)
        };
        let (idle_seats, rest): (Vec<PlayerId>, _) = if format > PRE_IDLE_SEATS_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        if idle_seats.windows(2).any(|w| w[0] >= w[1])
            || idle_seats.iter().any(|p| !b.players.iter().any(|q| q.0 == *p) || b.ai_seats.contains(p))
        {
            return Err(SnapshotError::Corrupt("idle seats out of order, unknown or AI seats".into()));
        }
        let (region_states, rest) = if format > PRE_REGION_STATE_FORMAT {
            let (record, rest): (crate::regions::state::RegionStatesRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
            (Some(record), rest)
        } else {
            (None, rest)
        };
        let (wormhole_transit, rest) = if format > PRE_WORMHOLE_TRANSIT_FORMAT {
            let (record, rest): (crate::wormholes::transit::TransitsRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
            (Some(record), rest)
        } else {
            (None, rest)
        };
        let (latinum_traded, rest) = if format > PRE_LATINUM_TRADED_FORMAT {
            let (record, rest): (crate::economy::trade::LatinumTradedRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
            (record, rest)
        } else {
            (crate::economy::trade::LatinumTradedRec { version: 1, rows: Vec::new() }, rest)
        };
        let (belts, rest) = if format > PRE_ASTEROID_BELTS_FORMAT {
            let (record, rest): (crate::belts::BeltsRec, _) = postcard::take_from_bytes(rest).map_err(corrupt_postcard)?;
            (Some(record), rest)
        } else {
            (None, rest)
        };
        let (repair_motions, rest): (crate::repair::DockMotionsRec, _) = if format > PRE_PARITY_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let ((priority_repair, attack_modes, ferengi), rest): (CommandPolicyRec, _) =
            if format > PRE_PARITY_FORMAT {
                postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
            } else {
                (CommandPolicyRec::default(), rest)
            };
        let ((script_paused, paused_for, held_orders), rest): ((bool, u64, Vec<crate::command::Command>), _) = if format > PRE_SCRIPT_PAUSE_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            ((false, 0, Vec::new()), rest)
        };
        let ((cannon_progress, colony_beams), rest): (AlphaParityRec, _) = if format > PRE_ALPHA_PARITY_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            ((Vec::new(), Vec::new()), rest)
        };
        let (rank_rows, rest): (crate::ranks::RankProgressRec, _) = if format > PRE_RANK_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let ((fleet_ops_rows, cannon_history), rest): (FleetOpsRec, _) = if format > PRE_FLEET_OPS_STATE_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        let (fleet_match, rest): (crate::fleet_ops4::MatchState, _) = if format > PRE_FLEET_MATCH_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        let (ammunition, rest) = if format > PRE_AMMUNITION_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        let (delete_gates, rest): (Vec<EntityId>, _) = if format > PRE_WORMHOLE_DELETE_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (expiring_gates, rest): (Vec<EntityId>, _) = if format > PRE_WORMHOLE_EXPIRY_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (stuffed, rest): (Vec<crate::wormholes::transit::StuffedCraft>, _) = if format > PRE_WORMHOLE_STUFF_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (colony_flights, rest): (crate::colony::Flights, _) = if format > PRE_COLONY_FLIGHT_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        let (ferengi_policy, rest): (crate::ferengi::Policy, _) = if format > PRE_FERENGI_POLICY_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        let (collect_latinum, rest): (Option<crate::victory::CollectLatinum>, _) =
            if format > PRE_COLLECT_LATINUM_FORMAT {
                postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
            } else {
                (None, rest)
            };
        let (match_flags, rest) = if format > PRE_CAPTURE_FLAG_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (planet_majority, rest): (Option<crate::victory::PlanetMajority>, _) =
            if format > PRE_PLANET_MAJORITY_FORMAT {
                postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
            } else {
                (None, rest)
            };
        let (defended_planets, rest) = if format > PRE_DEFEND_PLANET_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (assault, rest): (Option<crate::victory::Assault>, _) = if format > PRE_ASSAULT_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (None, rest)
        };
        let (trade_display, rest) = if format > PRE_TRADE_DISPLAY_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        let (lights, rest): (Vec<String>, _) = if format > PRE_TRADE_DISPLAY_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        if lights.windows(2).any(|w| w[0] >= w[1])
            || lights.iter().any(|label| !crate::valid_map_light_label(label))
            || !lights.is_empty() && !content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic)
        {
            return Err(corrupt("invalid Armada I map light state"));
        }
        let disabled_map_lights = lights.into_iter().collect();
        let (special_policy, rest): (crate::specials::automatic::Record, _) = if format > PRE_AUTOMATIC_SPECIALS_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        let automatic_specials = crate::specials::automatic::Teams::from_record(special_policy, content.as_deref())
            .ok_or_else(|| corrupt("invalid automatic special weapon policy"))?;
        let (a1_remainders, rest) = if format > PRE_A1_DAMAGE_REMAINDERS_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (black_hole_rows, rest) = if format > PRE_BLACK_HOLE_DRIFT_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (stock_mine_rows, rest) = if format > PRE_STOCK_MINE_FLIGHT_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (flight_heading_y, rest) = if format > PRE_MISSILE_HEADING_Y_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (a1_dilithium_caps, rest) = if format > PRE_DILITHIUM_CAP_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (a1_maneuvers, rest) = if format > PRE_A1_MANEUVER_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (beam_aims, rest) = if format > PRE_A1_BEAM_AIM_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (armada_one_victory, rest) = if format > PRE_A1_ALLIED_VICTORY_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (None, rest)
        };
        let (a1_hero_flags, rest): (Vec<crate::a1_hero_flags::Flag>, _) = if format > PRE_A1_HERO_FLAGS_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let ((a1_exploration, legacy_a1_scouting), rest): ((crate::orders::a1_scout::Exploration, bool), _) = if format > PRE_A1_SCOUT_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            let a1 = content.as_ref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic);
            ((Default::default(), a1), rest)
        };
        let (a1_flight, rest): (Vec<(EntityId, crate::kinematics::a1::flight::Flight)>, _) = if format > PRE_A1_FLIGHT_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (a1_specials, rest): (Vec<(EntityId, crate::orders::a1_special_attack::SpecialAttack)>, _) = if format > PRE_A1_SPECIAL_ATTACK_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (station_rotations, rest) = if format > PRE_STATION_ROTATION_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (turret_angles, rest) = if format > PRE_NATIVE_TURRET_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (borg_flight, rest): (Vec<(EntityId, crate::kinematics::borg::State)>, _) = if format > PRE_BORG_FLIGHT_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (node_pools, rest): (Vec<(u32, u8, i64)>, _) = if format > PRE_NODE_POOLS_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (craft_name_rows, rest): (Vec<(EntityId, crate::craft_names::CraftName)>, _) = if format > PRE_CRAFT_NAMES_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (fleet_cloak_rows, rest): (crate::specials::FleetCloakRows, _) = if format > PRE_FLEET_CLOAK_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        let (hit_locations, rest): (crate::combat::weapons::HitLocationsRec, _) = if format > PRE_HIT_LOCATION_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        let (aim_nodes, rest): (Vec<(u32, u16)>, _) = if format > PRE_AIM_NODE_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (attitudes, rest): (Vec<(EntityId, crate::kinematics::attitude::Attitude)>, _) = if format > PRE_ATTITUDE_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (mine_rows, rest): (Vec<(EntityId, crate::mine_array::Mine)>, _) = if format > PRE_MINE_ARRAY_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the special energy maximums missions wrote.
        let (energy_max_rows, rest): (Vec<(EntityId, Fixed)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the "never depletes" flags missions wrote.
        let (node_infinite_rows, rest): (Vec<(EntityId, bool)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: engine fields missions wrote that no rule reads.
        let (script_object_rows, rest): (crate::mission_objects::ScriptObjectRows, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        // Appended in the development format: the crew each team's cargo ships delivered.
        let (crew_traded_rows, rest): (Vec<(PlayerId, PlayerId, Fixed)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the craft-system fields missions wrote.
        let (craft_system_rows, rest): (Vec<(EntityId, crate::craft_systems::Row)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the seats that have seen each resource node.
        let (node_seen_rows, rest): (Vec<(EntityId, u64)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the draw scales and seat colours missions wrote.
        let (script_draw_rows, rest): (crate::script_draw::ScriptDrawRows, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        // Appended in the development format: the freighters' remembered drop-off stations.
        let (remembered_rows, rest): (Vec<(EntityId, EntityId)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the computer players' resource plans.
        let (plan_rows, rest): (crate::economy::PlanRows, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the game-speed setting a mission script set.
        let (game_speed_setting, rest): (Option<u16>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (None, rest)
        };
        if game_speed_setting == Some(0) {
            return Err(corrupt("a game-speed setting below one"));
        }
        // Appended in the development format: the per-object invincible flags missions wrote.
        let (invincible_rows, rest): (Vec<(EntityId, bool)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the converted Mine attacks.
        let (ship_attack_rows, rest): (Vec<crate::economy::ShipAttackRow>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (freight_motions, rest) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the `HardpointShift` mounts' last nodes.
        let (shift_node_rows, rest): (crate::combat::weapons::ShiftNodesRec, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the match's build-time modifier, in percent as it
        // counts for the content (`GameOptions::build_time_counted`).
        let (build_time_percent, rest): (u16, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (sta_content::build_time::DEFAULT_PERCENT, rest)
        };
        if content.as_deref().is_some_and(|db| sta_content::build_time::normalize(db.profile(), build_time_percent) != build_time_percent) {
            return Err(corrupt("a build-time modifier the profile's slider cannot hold"));
        }
        // Appended in the development format: the freighters' mining shots and the campaign
        // difficulty factor on the human seats' mining.
        let (mining_shot_rows, rest): (Vec<crate::economy::BeamRow>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (mining_difficulty_rows, rest): (Vec<(PlayerId, i64)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the invalid-target marks (`combat::invalid_target`).
        let (invalid_target_rows, rest): (crate::combat::invalid_target::InvalidTargetRows, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the live probe torpedoes.
        let (probe_rows, rest): (Vec<crate::specials::probe::Probe>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the units hostile to every other class
        // (`relations::EnemyOfAll`).
        let (enemy_of_all_rows, rest): (Vec<EntityId>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the crafts whose last commanded special was
        // `beneficial` (`orders::a1_special_attack::LastSpecialBeneficial`).
        let (last_beneficial_rows, rest): (Vec<EntityId>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: Roots' kept orders to use a replacement weapon
        // (`replacement::Mount::pending`).
        let (replacement_pending_rows, rest): (Vec<(EntityId, u32, crate::command::Target)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the replacement results warping in (`warp_in`).
        let (warp_in_rows, rest): (Vec<(EntityId, crate::warp_in::Flight)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the match's map depth (`GameOptions::map_depth`).
        let (map_depth, rest): (sta_content::MapDepth, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (sta_content::MapDepth::default(), rest)
        };
        if map_depth != sta_content::MapDepth::Normal && !content.as_deref().is_some_and(|db| db.profile().is_armada2()) {
            return Err(corrupt("a map depth for content it does not count for"));
        }
        // Appended in the development format: the computer seats' build-time and build-cost
        // handicaps (`crate::ai_handicap`).
        let (ai_build_time_rows, rest): (crate::ai_handicap::TimeRows, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (ai_cost_rows, rest): (crate::ai_handicap::Rows, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        if !crate::ai_handicap::valid_time(&ai_build_time_rows, content.as_deref()) || !crate::ai_handicap::valid(&ai_cost_rows, content.as_deref()) {
            return Err(corrupt("computer players' handicaps"));
        }
        // Appended in the development format: the match's unit cost modifier
        // (`GameOptions::unit_cost_percent`).
        let (unit_cost, rest): (Option<u32>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (None, rest)
        };
        if !crate::ai_handicap::valid_unit_cost(unit_cost, content.as_deref()) {
            return Err(corrupt("a unit cost modifier"));
        }
        // Appended in the development format: the tick each gate's queue last lost a craft (which
        // end of an Armada II-family pair sounds its closing).
        let (emptied_gates, rest): (std::collections::BTreeMap<EntityId, u64>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        // Appended in the development format: the computer players' scouting plans.
        let (scout_plan_rows, rest): (Vec<(PlayerId, Fixed)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the computer seats whose current plan skips the
        // Fleet Operations 4.0 replacement tech test.
        let (plan_skips_tech, rest): (Vec<PlayerId>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the Armada II family's fly-by runs.
        let (flyby_rows, rest): (Vec<(EntityId, crate::movement::approach::FlyByRun)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the `warpIn` weapons' last points
        // (`replacement::Mount::last_point`).
        let (replacement_point_rows, rest): (Vec<(EntityId, u32, Vec3)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: whether the match is a scripted mission.
        let (scripted_mission, rest): (bool, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (false, rest)
        };
        // Appended in the development format: the unowned scavengers' homes and pursuits
        // (`ferengi::SalvageRec`).
        let (salvage, rest): (crate::ferengi::SalvageRec, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            ((Vec::new(), Vec::new()), rest)
        };
        // Appended in the development format: the AI-team flags mission scripts wrote
        // (`ai_team::AiTeamRows`).
        let (ai_team_rows, rest): (crate::ai_team::AiTeamRows, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the unowned scavengers on their way home with a tow
        // (`ferengi::HomeboundRec`).
        let (homebound, rest): (crate::ferengi::HomeboundRec, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the computer players' current base sites
        // (`base_sites`).
        let (base_site_rows, rest): (Vec<(PlayerId, Vec3)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the teams' peak threats (`threat_peak`).
        let (threat_peak_rows, rest): (crate::threat_peak::Rows, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the seats out once the match is decided (`victory`).
        let (undecided_seats, rest): (Vec<PlayerId>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the flights of Roots' artillery rounds (`specials::a2`).
        let (artillery_rounds, rest): (Vec<crate::specials::ArtilleryRound>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the craft whose weapons went down (`specials::weapon_hold`).
        let (weapons_dropped, rest): (Vec<EntityId>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the orders `replacementMaintainOrders` hands on.
        let (carried_order_rows, rest): (crate::replacement::orders::SavedOrders, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        // Appended in the development format: the spots computer craft without a yard retreat to.
        let (retreat_spots, rest): (Vec<(EntityId, crate::repair::retreat_spots::RetreatSpot)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: what a tick leaves for the next one.
        let (next_tick, rest): (NextTickRec, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        if !flyby_rows.is_empty() && !content.as_deref().is_some_and(|db| db.profile().is_armada2()) {
            return Err(corrupt("fly-by runs for content of a game without them"));
        }
        let flyby_runs = crate::world::Table::from_rows(flyby_rows).ok_or_else(|| corrupt("fly-by runs"))?;
        let scout_plans = crate::orders::a2_scout::ScoutPlans::from_rows(scout_plan_rows)
            .ok_or_else(|| corrupt("computer players' scouting plans"))?;
        if plan_skips_tech.windows(2).any(|w| w[0] >= w[1]) || plan_skips_tech.iter().any(|p| !b.ai_seats.contains(p) && idle_seats.binary_search(p).is_err()) {
            return Err(corrupt("invalid computer player plan state"));
        }
        let fo_hook = content.as_deref().is_some_and(|db| db.profile().has_fo_hook());
        let base_sites = crate::base_sites::BaseSites::from_rows(base_site_rows, |p| {
            fo_hook && (b.ai_seats.contains(&p) || idle_seats.binary_search(&p).is_ok())
        })
        .ok_or_else(|| corrupt("invalid computer base sites"))?;
        let reads_peak = content.as_deref().is_some_and(sta_content::ContentDb::reads_threat_peak);
        let threat_peaks = crate::threat_peak::Peaks::from_rows(threat_peak_rows, |p, reported| {
            reads_peak && b.players.iter().any(|seat| seat.0 == p)
                && (!reported || b.ai_seats.contains(&p) || idle_seats.binary_search(&p).is_ok())
        })
        .ok_or_else(|| corrupt("invalid threat peaks"))?;
        let ai_team = crate::ai_team::restore(
            ai_team_rows,
            &b.players,
            |p| b.ai_seats.contains(&p) || idle_seats.binary_search(&p).is_ok(),
            content.as_deref().is_some_and(|db| db.profile().is_armada2()),
        )
        .ok_or_else(|| corrupt("invalid script AI-team flags"))?;
        let a1 = content.as_ref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic);
        if !a1_exploration.valid(bounds) || (!a1 && legacy_a1_scouting)
            || (!a1_exploration.is_empty() && (!a1 || legacy_a1_scouting))
            || ((!a1 || legacy_a1_scouting) && scripted_rows.iter().any(|(_, job)| matches!(job, crate::orders::Job::A1Scout(_))))
        {
            return Err(corrupt("invalid Armada I exploration state"));
        }
        let content = if legacy_a1_scouting {
            content.map(|db| if db.rules().legacy_a1_scouting() { db } else { Arc::new(db.with_legacy_a1_scouting()) })
        } else {
            content
        };
        if collect_latinum.as_ref().is_some_and(|mode| {
            !content.as_ref().is_some_and(|db| db.profile() == sta_content::Profile::Sta2Classic)
                || !mode.valid(&b.players)
        }) {
            return Err(corrupt("invalid Collect Latinum state"));
        }
        if !script_paused && !held_orders.is_empty() {
            return Err(SnapshotError::Corrupt("orders held without a pause".into()));
        }
        // The game clock every timed record below is kept on (`Sim::clock`).
        let clock = b.tick.checked_sub(paused_for).ok_or_else(|| SnapshotError::Corrupt("paused longer than the match".into()))?;
        // Appended in the development format: the teams of effect objects that are gone
        // (`combat::effect_objects::GoneObjects`).
        let (gone_objects, rest): (Vec<(EntityId, PlayerId)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: running shield charges.
        let (ordnance_rows, rest): (crate::specials::ordnance_effects::Rows, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        // Appended in the development format: the points of group moves' files on each craft's way.
        let (filed_rows, rest): (Vec<(EntityId, Vec<Vec3>)>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the craft flying over stations (`avoid::over_stations`).
        let (over_stations, rest): (Vec<EntityId>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the computer seats' levels (`ai_handicap::levels_of`).
        let (ai_levels, rest): (crate::ai_handicap::Levels, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        if ai_levels.windows(2).any(|w| w[0].0 >= w[1].0) || ai_levels.iter().any(|(p, _)| !b.players.iter().any(|(q, _)| p == q)) {
            return Err(corrupt("computer players' levels"));
        }
        // Appended in the development format: the escorts through a gate before their ward or carrier
        // (`wormholes::transit`).
        let (escorts_ahead, rest): (std::collections::BTreeMap<EntityId, EntityId>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        // Appended in the development format: the match options that are off (`match_switches`).
        let (match_switches, rest): (crate::match_switches::MatchSwitches, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        if !match_switches.valid(content.as_deref()) {
            return Err(corrupt("match options for content they do not count for"));
        }
        // Appended in the development format: the death shockwaves and the units' last attackers (`combat::death_rings`).
        let (death_rings, rest): (crate::combat::death_rings::Rec, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        // Appended in the development format: what scripts read of builds and trade visits that are over
        // (`production::memory`, `economy::trade`).
        let ((producer_memory, trade_exits), rest): (OverRec, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        // Appended in the development format: the race each planet last lived under (`colony::last_race`).
        let (last_race_rows, rest): (crate::colony::last_race::Rows, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        // Appended in the development format: the campaign level's factors on damage (`combat::difficulty`).
        let (damage_difficulty, rest): (crate::combat::difficulty::Rows, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the banks of cannons that bank shots.
        let (shot_banks, rest): (crate::combat::weapons::BanksRec, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: the bio pulses under way (`specials::a2::bio_pulse`).
        let (bio_pulses, rest): (Vec<crate::specials::BioPulse>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        // Appended in the development format: script-written fields, goods keys and kept rally points.
        let (script_field_rows, rest): (crate::script_fields::Rec, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Default::default(), rest)
        };
        // Appended in the development format: the repulsion waves under way.
        let (push_waves, rest): (Vec<crate::specials::PushWaveRow>, _) = if format > PRE_DEV_FORMAT {
            postcard::take_from_bytes(rest).map_err(corrupt_postcard)?
        } else {
            (Vec::new(), rest)
        };
        let (squad_rows, rest): (crate::production::squadrons::Rows, _) = match rest.strip_prefix(b"SQUA").filter(|_| format > PRE_DEV_FORMAT) {
            Some(data) => {
                let (rows, tail): (crate::production::squadrons::Rows, _) = postcard::take_from_bytes(data).map_err(corrupt_postcard)?;
                if rows.is_empty() { return Err(corrupt("empty squadron block")); }
                (rows, tail)
            }
            None => (Vec::new(), rest),
        };
        type ExtraAccounts = (bool, Vec<(PlayerId, [Fixed; 4])>);
        let ((extra_free, extra_rows), rest) = match rest.strip_prefix(b"XRES").filter(|_| format > PRE_DEV_FORMAT) {
            Some(data) => {
                let ((free, rows), tail): (ExtraAccounts, _) = postcard::take_from_bytes(data).map_err(corrupt_postcard)?;
                if rows.len() != b.players.len() || rows.is_empty() || rows.windows(2).any(|r| r[0].0 >= r[1].0)
                    || rows.iter().any(|(p, row)| !b.players.iter().any(|(id, _)| id == p)
                        || row.iter().any(|v| *v < Fixed::ZERO || v.to_bits() % Fixed::ONE.to_bits() != 0))
                    || content.as_ref().is_none_or(|db| db.extra_resources().is_none()) {
                    return Err(corrupt("extra resource accounts"));
                }
                ((free, rows), tail)
            }
            None => ((false, Vec::new()), rest),
        };
        let (quad_overrides, rest): (Vec<(EntityId, [Fixed; 4])>, &[u8]) = match rest.strip_prefix(b"QCAP").filter(|_| format > PRE_DEV_FORMAT) {
            Some(data) => {
                let (rows, tail): (Vec<(EntityId, [Fixed; 4])>, _) = postcard::take_from_bytes(data).map_err(corrupt_postcard)?;
                if rows.is_empty() || rows.windows(2).any(|r| r[0].0 >= r[1].0) {
                    return Err(corrupt("quad shield capacity rows"));
                }
                (rows, tail)
            }
            None => (Vec::new(), rest),
        };
        let (collective, rest) = match rest.strip_prefix(b"CEXP").filter(|_| format > PRE_DEV_FORMAT) {
            Some(data) => {
                let (rows, tail): (Vec<(PlayerId, crate::ranks::CollectiveRank)>, _) =
                    postcard::take_from_bytes(data).map_err(corrupt_postcard)?;
                if content.as_deref().is_none_or(|db| !db.has_collective_xp())
                    || rows.is_empty() || rows.windows(2).any(|w| w[0].0 >= w[1].0)
                    || rows.iter().any(|(id, row)| !(1..=64).contains(&row.level) || row.pool < Fixed::ZERO
                        || !b.players.iter().any(|(seat, _)| seat == id))
                { return Err(corrupt("collective experience")); }
                (rows, tail)
            }
            None => (Vec::new(), rest),
        };
        let tumbles: Vec<(EntityId, crate::kinematics::tumble::Tumble)> = if let Some(data) = rest.strip_prefix(b"SPIN").filter(|_| format > PRE_DEV_FORMAT) {
            let (rows, tail): (Vec<(EntityId, crate::kinematics::tumble::Tumble)>, _) = postcard::take_from_bytes(data).map_err(corrupt_postcard)?;
            if !tail.is_empty() || rows.is_empty() || rows.windows(2).any(|r| r[0].0 >= r[1].0) || rows.iter().any(|r| !r.1.valid()) {
                return Err(corrupt("scripted spin rows"));
            }
            rows
        } else if rest.is_empty() {
            Vec::new()
        } else {
            return Err(SnapshotError::Corrupt("trailing bytes".into()));
        };
        if let Some(row) = b.economy.miners.iter().find(|row| row.5 > 4) {
            return Err(SnapshotError::Corrupt(format!("mining phase {} is not supported", row.5)));
        }

        let list = b
            .entities
            .into_iter()
            .map(EntityRec::into_entity)
            .collect::<Result<Vec<_>, _>>()?;
        let mut units =
            Entities::from_parts(list, b.next_entity).ok_or_else(|| corrupt("entity ids"))?;
        if a1_flight.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return Err(corrupt("unordered Armada I flight rows"));
        }
        for (id, flight) in a1_flight {
            let unit = units.get_mut(id).ok_or_else(|| corrupt("unknown Armada I combat craft"))?;
            if !directors_cut || unit.kind != EntityKind::Craft || !flight.valid()
                || !content.as_deref().and_then(|db| crate::kinematics::a1::combat_params(db, unit.def))
                    .is_some_and(|params| params.borg.is_none() && params.play.attitude.is_some())
            {
                return Err(corrupt("invalid Armada I flight row"));
            }
            unit.a1_flight = Some(flight);
        }
        if borg_flight.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return Err(corrupt("unordered Borg flight rows"));
        }
        for (id, state) in borg_flight {
            let unit = units.get_mut(id).ok_or_else(|| corrupt("unknown Borg flight craft"))?;
            let borg = content.as_deref().filter(|db| db.profile().is_armada2())
                .and_then(|db| db.unit(unit.def))
                .is_some_and(|def| def.movement.control == sta_content::FlightControl::Borg && def.movement.borg.is_some());
            if !borg || !state.valid() {
                return Err(corrupt("invalid Borg flight row"));
            }
            unit.borg = Some(state);
        }
        if attitudes.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return Err(corrupt("unordered smooth attitude rows"));
        }
        for (id, a) in attitudes {
            let unit = units.get_mut(id).ok_or_else(|| corrupt("unknown smooth attitude craft"))?;
            let smooth = content.as_deref().filter(|db| db.profile().is_armada2())
                .and_then(|db| db.unit(unit.def))
                .is_some_and(|def| def.movement.control != sta_content::FlightControl::Borg && def.movement.attitude.is_some());
            if !smooth || !a.valid() || a == Default::default() {
                return Err(corrupt("invalid smooth attitude row"));
            }
            unit.attitude = Some(a);
        }
        if !crate::a1_hero_flags::valid(&a1_hero_flags, &units, content.as_deref()) {
            return Err(corrupt("Armada I mission flag rows"));
        }
        let black_hole_drift = crate::movement::gravity::BlackHoleDrift::from_rows(black_hole_rows, &units, content.as_deref())
            .ok_or_else(|| corrupt("black-hole drift rows"))?;
        // `warpSpeed` (and `backwardAccel`) are per-definition stats that a spawn copies and the
        // snapshot does not carry: re-read them (typed `UnitDef` field) so a
        // restored sim equals a live one.
        if let Some(db) = content.as_deref() {
            let ids: Vec<EntityId> = units.iter().map(|u| u.id).collect();
            for id in ids {
                let Some(unit) = units.get_mut(id) else { continue };
                if let Some(def) = db.unit(unit.def) {
                    unit.mobile_station = unit.kind == EntityKind::Station && def.allows_station_motion();
                    unit.shields.configure(def, db.unit_features(def));
                    unit.stats.warp_speed = def.movement.warp_speed;
                    unit.stats.too_close_for_warp = def.movement.too_close_for_warp;
                    unit.stats.heading_close_for_warp = def.movement.heading_close_for_warp;
                    unit.stats.backward_accel = def.movement.backward_accel;
                    unit.stats.brake_accel = def.movement.brake_accel;
                    unit.stats.control = def.movement.control;
                    unit.stats.borg = def.movement.borg;
                    unit.stats.attitude = def.movement.attitude;
                }
            }
        }
        for (id, tumble) in tumbles {
            let unit = units.get_mut(id).filter(|unit| unit.kind == EntityKind::Craft).ok_or_else(|| corrupt("scripted spin owner"))?;
            unit.tumble = Some(tumble);
        }
        for (id, caps) in quad_overrides {
            let unit = units.get_mut(id).ok_or_else(|| corrupt("quad shield capacity owner"))?;
            if unit.kind != EntityKind::Craft || !unit.shields.has_quad_template()
                || caps.iter().any(|cap| *cap <= Fixed::ZERO)
                || crate::inspector_edit::checked_capacity(caps).is_none()
            {
                return Err(corrupt("invalid quad shield capacities"));
            }
            unit.shields.instance_facings = true;
            unit.shields.facing_template = Some(caps);
        }
        // LUA-31: the scripted warp speeds over the definitions' values.
        if warp_override_rows.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return Err(corrupt("warp speed rows"));
        }
        // Only what the writer produces: a craft with a definition whose value differs from it.
        for (id, v) in warp_override_rows {
            let unit = units.get_mut(id).ok_or_else(|| SnapshotError::Corrupt("warp speed of an unknown entity".into()))?;
            if unit.kind != EntityKind::Craft || v < Fixed::ZERO || v > crate::warp_override::MAX_WARP {
                return Err(SnapshotError::Corrupt("warp speed of a non-craft or out of range".into()));
            }
            let class = content.as_deref().and_then(|db| db.unit(unit.def)).map(|d| d.movement.warp_speed);
            if class.is_none_or(|c| c == v) {
                return Err(SnapshotError::Corrupt("warp speed row without a definition or equal to it".into()));
            }
            unit.stats.warp_speed = v;
        }
        // A craft, a station, or a producer planet where the profile's scripts `reach` planets.
        let craft_or_planet = |unit: &Entity, reach: fn(sta_content::Profile) -> bool| {
            matches!(unit.kind, EntityKind::Craft | EntityKind::Station)
                || content.as_deref().filter(|db| reach(db.profile()))
                    .and_then(|db| db.unit(unit.def))
                    .is_some_and(|def| def.planet_role == Some(sta_content::PlanetRole::Producer))
        };
        let can_store_craft_state = |unit: &Entity| craft_or_planet(unit, crate::colony::scripts_crew_planets);
        if crew_rows.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return Err(corrupt("unit crew rows"));
        }
        for (id, [now, max]) in crew_rows {
            // Native creation permits starting crew above an authored capacity;
            // preserve both independent nonnegative values without refilling.
            if now < 0 || max < 0 {
                return Err(SnapshotError::Corrupt("invalid unit crew pool".into()));
            }
            let unit = units.get_mut(id).ok_or_else(|| SnapshotError::Corrupt("unknown unit crew entity".into()))?;
            if !can_store_craft_state(unit) {
                return Err(SnapshotError::Corrupt("unit crew entity is not a craft or station".into()));
            }
            unit.crew = Some([Fixed::from_bits(now), Fixed::from_bits(max)]);
        }
        let (mut confinement, _) = crate::boundary::state::Confinement::prepare(content.as_deref(), bounds);
        confinement.restore(&units, boundary_rows).map_err(|why| SnapshotError::Corrupt(why.into()))?;
        let perception = crate::perception::restore(&units, perception_rows)
            .map_err(|why| SnapshotError::Corrupt(why.into()))?;
        let labels = Table::from_rows(b.labels).ok_or_else(|| corrupt("labels"))?;
        let courses = b
            .courses
            .into_iter()
            .map(|(id, c)| {
                (
                    id,
                    Course {
                        waypoints: c.waypoints,
                        formation: c.formation,
                    },
                )
            })
            .collect();
        let movement = Movement::from_rows(courses).ok_or_else(|| corrupt("courses"))?;
        if move_mode_rows.iter().any(|(id, _)| units.get(*id).is_none()) {
            return Err(corrupt("move mode unit"));
        }
        // Formats 52 to 59 carried per-unit move-mode rows from the interim SIM-76 seam;
        // once validated they are intentionally discarded because format 60 stores move
        // modes in the movement group record (every pre-60 snapshot loads with no groups).
        if format > PRE_GROUPS_FORMAT && !move_mode_rows.is_empty() {
            return Err(SnapshotError::Corrupt("format 60 carries move modes in the groups record".into()));
        }
        let mut groups = match groups_rec {
            LoadedGroups::None => crate::group::Groups::default(),
            LoadedGroups::V1(rec) => crate::group::Groups::from_rec_v1(rec, &units, content.as_deref())
                .map_err(|why| SnapshotError::Corrupt(why.into()))?,
            LoadedGroups::V2(rec) => crate::group::Groups::from_rec(rec, &units, content.as_deref())
                .map_err(|why| SnapshotError::Corrupt(why.into()))?,
        };
        groups.restore_filed(filed_rows, &units).ok_or_else(|| corrupt("points in a file"))?;
        {
            let v = attrs.view();
            // Production also gives research pods their builder's race.
            let can_store_race = |unit: &Entity| {
                craft_or_planet(unit, crate::colony::scripts_set_planet_race)
                    || (unit.kind == EntityKind::Prop
                        && content.as_deref().and_then(|db| db.unit(unit.def))
                            .is_some_and(|def| def.class.0 == "pod"))
            };
            if v.races.iter().any(|(id, _)| !units.get(*id).is_some_and(can_store_race)) {
                return Err(SnapshotError::Corrupt("attribute entity is not a craft or station".into()));
            }
            if v.player_races.iter().any(|(p, _)| !b.players.iter().any(|(id, _)| id == p)) {
                return Err(SnapshotError::Corrupt("attribute seat does not exist".into()));
            }
        }
        let mut weapons = Weapons::from_rec(b.weapons).ok_or_else(|| corrupt("weapons"))?;
        weapons.restore_turret_angles(turret_angles, &units, content.as_deref()).ok_or_else(|| corrupt("native turret angles"))?;
        weapons.ammunition = crate::combat::ammunition::Ammunition::restore(ammunition, &units, content.as_deref(), clock)
            .ok_or_else(|| corrupt("ammunition or resupply weapon state"))?;
        weapons.restore_cannon_progress(cannon_progress, &units, content.as_deref()).ok_or_else(|| corrupt("CannonImp cycle"))?;
        weapons.restore_cannon_history(cannon_history, &units, content.as_deref()).ok_or_else(|| corrupt("CannonImp target history"))?;
        weapons.restore_shift_nodes(shift_node_rows, &units).ok_or_else(|| corrupt("HardpointShift nodes"))?;
        weapons.restore_banks(shot_banks, &units).ok_or_else(|| corrupt("shot banks"))?;
        if content.as_ref().is_some_and(|db| db.profile().is_armada2()) {
            weapons.restore_legacy_damage(legacy_damage_through).ok_or_else(|| corrupt("legacy weapon damage"))?;
        } else if legacy_damage_through.is_some_and(|through| through != 0) {
            return Err(corrupt("legacy weapon damage"));
        }
        if !weapons.set_beams(content.as_deref(), beam_rows) {
            return Err(corrupt("beams"));
        }
        if !weapons.restore_beam_aims(content.as_deref(), beam_aims) {
            return Err(corrupt("Armada I beam aim"));
        }
        if !weapons.restore_hit_locations(hit_locations) {
            return Err(corrupt("hit locations"));
        }
        if !weapons.restore_aim_nodes(aim_nodes) {
            return Err(corrupt("aim nodes"));
        }
        if format <= PRE_FLIGHT_FORMAT {
            if let Some(db) = content.as_deref() {
                weapons.adopt_flights(db, &units, clock);
            }
        } else if !weapons.set_flights(content.as_deref(), flight_rows, flight_heading_y, clock) {
            return Err(corrupt("torpedo flights"));
        }
        let dying = crate::combat::dying::Dying::from_rows(dying_rows, clock, &units)
            .ok_or_else(|| SnapshotError::Corrupt("dying rows out of order, ended or of a unit that is not dying".into()))?;
        let autonomy = crate::autonomy::Autonomy::from_rec(autonomy_rows).ok_or_else(|| corrupt("autonomy"))?;
        // A hidden pod that runs a controller keeps autonomy as a craft does (#2400, `controller`).
        let pod = |u: &crate::world::Entity| content.as_deref()
            .is_some_and(|db| db.unit(u.def).is_some_and(|def| crate::controller::pod_runs_controller(db, def)));
        if autonomy.to_rec().iter().any(|(id, _)| {
            units.get(*id).is_none_or(|u| !matches!(u.kind, EntityKind::Craft | EntityKind::Station) && !pod(u))
        }) {
            return Err(corrupt("autonomy entity"));
        }
        if watch_rows.iter().any(|(_, r)| r.since > clock || r.replanned > clock || r.born > clock || r.look.asked > clock || r.look.after > clock.saturating_add(crate::watchdog::LOOK_AGAIN)) {
            return Err(SnapshotError::Corrupt("order watch row from the future".into()));
        }
        if next_tick.closing.iter().any(|(id, c)| c.since > clock || units.get(*id).is_none_or(|u| u.kind != EntityKind::Craft)) {
            return Err(corrupt("closing watch rows"));
        }
        if next_tick.given_up.iter().map(|(id, _)| id).chain(next_tick.own_picks.iter().map(|(id, _)| id)).any(|id| units.get(*id).is_none_or(|u| u.kind != EntityKind::Craft)) {
            return Err(corrupt("given-up enemies or own picks"));
        }
        let watchdog = crate::watchdog::Watchdog::from_rec(watch_rows, next_tick.closing, next_tick.given_up, next_tick.own_picks).ok_or_else(|| corrupt("order watch rows"))?;
        if watchdog.to_rec().iter().any(|(id, _)| units.get(*id).is_none_or(|u| u.kind != EntityKind::Craft && !u.mobile_station)) {
            return Err(SnapshotError::Corrupt("order watch entity is not a craft".into()));
        }
        let mut scripted = crate::orders::Scripted::from_rows(scripted_rows).ok_or_else(|| corrupt("scripted order rows"))?;
        scripted.restore_a1_specials(a1_specials, &units, content.as_deref())
            .ok_or_else(|| corrupt("Armada I special attack processes"))?;
        if scripted.to_rows().iter().any(|(id, j)| units.get(*id).is_none_or(|u| u.kind != EntityKind::Craft) || matches!(j, crate::orders::Job::Patrol { points, leg, .. } if points.len() < 2 || *leg >= points.len())) {
            return Err(SnapshotError::Corrupt("scripted order entity is not a craft or a patrol has no loop".into()));
        }
        if scripted.to_rows().iter().any(|(id, j)| matches!(j, crate::orders::Job::Guard { ward, .. }
            if ward == id || units.get(*ward).is_none_or(|u| !crate::orders::can_guard(content.as_deref(), u.kind, u.def))))
        {
            return Err(SnapshotError::Corrupt("guard order has an invalid ward".into()));
        }
        if scripted.to_rows().iter().any(|(id, j)| matches!(j, crate::orders::Job::Follow { target, .. } if target == id || !units.contains(*target)))
            || next_tick.toward.iter().any(|(id, t)| !units.contains(t.object) || t.object == *id || units.get(*id).is_none_or(|u| u.kind != EntityKind::Craft))
        {
            return Err(corrupt("go command toward an unknown object"));
        }
        scripted.restore_toward(next_tick.toward).ok_or_else(|| corrupt("moves toward objects"))?;
        let relations = crate::relations::Relations::from_rows(&relation_rows, &b.players).map_err(|why| SnapshotError::Corrupt(why.into()))?;
        let switches = crate::switches::SwitchTable::from_rows(switch_rows).ok_or_else(|| corrupt("switch rows"))?;
        if switches.to_rows().iter().any(|(id, _)| units.get(*id).is_none()) {
            return Err(SnapshotError::Corrupt("switches of an unknown entity".into()));
        }
        if !crate::movement::approach::Warp::ramps_fit(&warp_rows, &warp_ramps) {
            return Err(SnapshotError::Corrupt("warp ramp rows out of order, without a length or of a craft with no warp phase".into()));
        }
        let approach_warp = crate::movement::approach::Warp::from_rec(warp_rows, warp_ramps).ok_or_else(|| SnapshotError::Corrupt("attack warp rows out of order or of an unknown phase".into()))?;
        if approach_warp.to_rec().iter().any(|(id, _)| units.get(*id).is_none_or(|u| u.kind != EntityKind::Craft)) {
            return Err(SnapshotError::Corrupt("attack warp entity is not a craft".into()));
        }
        // A ramp the rules cannot have made is refused: too long, a shift below zero or beyond
        // what the craft's class radius allows, or begun after this snapshot was taken.
        let radius = |id: EntityId| units.get(id).and_then(|u| content.as_deref().and_then(|db| db.unit(u.def))).map_or(Fixed::ZERO, |d| d.class_radius());
        if approach_warp.ramps_rec().iter().any(|(id, ramp)| !ramp.plausible(clock, radius(*id))) {
            return Err(SnapshotError::Corrupt("warp ramp longer than a ramp can be, with a shift out of range or from the future".into()));
        }
        if !invalid_target_rows.is_empty() && !content.as_deref().is_some_and(|db| crate::combat::invalid_target::units_get_marked(db.profile())) {
            return Err(corrupt("invalid-target marks outside the Armada II family"));
        }
        let invalid_targets = crate::combat::invalid_target::InvalidTargets::from_rows(invalid_target_rows, |id| units.contains(id), |p| b.players.iter().any(|(q, _)| *q == p))
            .ok_or_else(|| corrupt("invalid-target marks out of order, empty, of an unknown entity or of no seat"))?;
        if !enemy_of_all_rows.is_empty() && !content.as_deref().is_some_and(|db| db.profile().is_armada2()) {
            return Err(corrupt("enemy-of-all flags outside the Armada II family"));
        }
        let enemy_of_all = crate::relations::EnemyOfAll::from_rows(enemy_of_all_rows, |id| units.contains(id))
            .ok_or_else(|| corrupt("enemy-of-all flags out of order, repeated or of an unknown entity"))?;
        if !last_beneficial_rows.is_empty() && !content.as_deref().is_some_and(|db| db.profile().is_armada2()) {
            return Err(corrupt("last-special beneficial flags outside the Armada II family"));
        }
        let last_special_beneficial = crate::orders::a1_special_attack::LastSpecialBeneficial::from_rows(last_beneficial_rows, |id| units.contains(id))
            .ok_or_else(|| corrupt("last-special beneficial flags out of order, repeated or of an unknown entity"))?;
        let engagement = crate::combat::targeting::Engagement::from_rec(engagement_rows, clock, |id| units.contains(id))
            .ok_or_else(|| SnapshotError::Corrupt("engagement rows out of order, from the future or of an unknown entity".into()))?;
        let mut alerts = crate::alert::Alerts::from_rec(
            alert_rec,
            clock,
            |id| units.get(id).map(|u| u.kind),
            |p| b.players.iter().any(|(q, _)| q.0 == p),
        ).map_err(|why| SnapshotError::Corrupt(why.into()))?;
        alerts.restore_aim(aim_rows, |id| units.contains(id)).ok_or_else(|| corrupt("alert fire targets"))?;
        let mut specials = crate::specials::Specials::from_rec(b.specials)
            .filter(|s| s.a1.valid(clock, &units, content.as_deref(), s) && s.a2.valid(clock, &units, content.as_deref()))
            .ok_or_else(|| corrupt("specials"))?;
        specials.restore_fleet_cloak(fleet_cloak_rows).ok_or_else(|| corrupt("Fleet Operations cloak rows"))?;
        specials.restore_max(energy_max_rows).ok_or_else(|| corrupt("special energy maximum rows"))?;
        specials.restore_invincible(invincible_rows).ok_or_else(|| corrupt("invincible flag rows"))?;
        specials.restore_probes(probe_rows, content.as_deref()).ok_or_else(|| corrupt("probe torpedoes"))?;
        specials.ordnance = crate::specials::ordnance_effects::State::from_rows(ordnance_rows, content.as_deref())
            .ok_or_else(|| corrupt("ordnance effects"))?;
        specials.a1.restore_mines(stock_mine_rows, content.as_deref(), clock)
            .ok_or_else(|| corrupt("stock anti-matter mine flight rows"))?;
        let start_effects = crate::start_effects::StartEffects::from_rec(effect_rows, |id| units.contains(id))
            .ok_or_else(|| corrupt("start effect rows"))?;
        let mut subsystems = crate::combat::damage::Subsystems::from_rows(subsystem_rows, |id, n| {
            craft_system_rows.binary_search_by_key(&id, |r| r.0).is_ok_and(|i| craft_system_rows[i].1.max[n].is_some())
        }).ok_or_else(|| SnapshotError::Corrupt("invalid subsystem rows".into()))?;
        subsystems.restore_a1_remainders(a1_remainders, &units, content.as_deref())
            .ok_or_else(|| corrupt("Armada I fractional damage rows"))?;
        subsystems.restore_difficulty(damage_difficulty, content.as_deref()).ok_or_else(|| corrupt("campaign damage factors"))?;
        if subsystems.to_rows().iter().any(|(id, _)| !units.get(*id).is_some_and(can_store_craft_state)) {
            return Err(SnapshotError::Corrupt("subsystem entity is not a craft or station".into()));
        }
        if let Some(db) = content.as_deref() {
            for (id, row) in subsystems.to_rows() {
                let hp = units.get(id).and_then(|u| db.unit(u.def)).map(|d| d.system_hit_points);
                if hp.is_some_and(|hp| row.damage.iter().zip(hp).any(|(d, hp)| *d > hp.to_bits())) {
                    return Err(SnapshotError::Corrupt("subsystem damage above hit points".into()));
                }
            }
        }
        let mut colonies = crate::colony::Colonies::from_rec(
            colony_rec,
            |id| units.contains(id),
            |id| content.as_deref().zip(units.get(id)).and_then(|(db, u)| db.unit(u.def)).is_some_and(|d| d.planet_role == Some(sta_content::PlanetRole::Producer)),
        ).ok_or_else(|| corrupt("colony rows"))?;
        colonies.restore_beams(colony_beams, &units, content.as_deref(), clock).ok_or_else(|| corrupt("colonizing beams"))?;
        colonies.restore_flights(colony_flights, &units, content.as_deref()).ok_or_else(|| corrupt("colony flights"))?;
        let transports = crate::combat::boarding::Transports::from_rec(transport_rec, |id| units.contains(id)).ok_or_else(|| corrupt("transport rows"))?;
        let recrew = crate::recrew::Recrews::from_rec(recrew_rec, &units, content.as_deref(), clock)
            .ok_or_else(|| SnapshotError::Corrupt("invalid station recrew record".into()))?;
        let repairs = crate::repair::Repairs::from_rec(repairs_rec, |id| units.contains(id)).ok_or_else(|| corrupt("repair queues"))?;
        let recycles = crate::economy::recycle::Recycles::from_rec(recycles_rec, |id| units.contains(id)).ok_or_else(|| corrupt("decommissions"))?;
        let nebula_shields = crate::nebula::NebulaShields::from_rec(nebula_shields_rec, clock, |id| units.contains(id)).ok_or_else(|| corrupt("nebula shields"))?;
        let craft_names = crate::craft_names::CraftNames::from_rows(craft_name_rows, b.next_entity, |id| {
            let unit = units.get(id)?;
            let def = content.as_deref()?.unit(unit.def)?;
            Some((unit.def, def.stats.possible_craft_names.clone()))
        }).ok_or_else(|| corrupt("craft names"))?;
        let mut economy = crate::economy::Economy::from_rec(&b.economy);
        economy.extra.extend(extra_rows);
        economy.extra_free = extra_free;
        if !economy.restore_pool_rows(&node_pools, &units, content.as_deref()) {
            return Err(corrupt("invalid node resource pools"));
        }
        if !economy.restore_a1_dilithium_caps(a1_dilithium_caps, &b.players, content.as_deref()) {
            return Err(corrupt("invalid Armada I dilithium capacities"));
        }
        economy.restore_docks(docks, &units, clock).ok_or_else(|| corrupt("freighter docks"))?;
        economy.restore_freight_motions(freight_motions).ok_or_else(|| corrupt("freighter motion"))?;
        economy.restore_infinite(node_infinite_rows, &units, content.as_deref()).ok_or_else(|| corrupt("resource node infinite rows"))?;
        economy.restore_seen(node_seen_rows, &units, &b.players).ok_or_else(|| corrupt("resource node seen rows"))?;
        economy.restore_remembered(remembered_rows, &units, content.as_deref()).ok_or_else(|| corrupt("remembered drop-off stations"))?;
        economy.restore_beams(mining_shot_rows, &units, content.as_deref()).ok_or_else(|| corrupt("mining shots"))?;
        economy.restore_mining_difficulty(mining_difficulty_rows, content.as_deref()).ok_or_else(|| corrupt("mining difficulty"))?;
        economy.restore_plans(plan_rows).ok_or_else(|| corrupt("computer players' resource plans"))?;
        economy.restore_ship_attacks(ship_attack_rows, &units, content.as_deref()).ok_or_else(|| corrupt("converted Mine attacks"))?;
        economy.restore_trade(trade, &units, content.as_deref(), clock).ok_or_else(|| corrupt("cargo routes"))?;
        economy.restore_personnel(personnel_rows, &b.players).map_err(|why| SnapshotError::Corrupt(why.into()))?;
        economy.restore_adjust(adjust_rows, &b.players).map_err(|why| SnapshotError::Corrupt(why.into()))?;
        economy.restore_latinum_traded(latinum_traded).map_err(|why| SnapshotError::Corrupt(why.into()))?;
        let armada2 = content.as_deref().is_some_and(|db| db.profile().is_armada2());
        economy.restore_trade_display(trade_display, content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta2Classic), armada2)
            .ok_or_else(|| corrupt("invalid trade display state"))?;
        economy.restore_crew_traded(crew_traded_rows, armada2).ok_or_else(|| corrupt("crew trade rows"))?;
        let mut replacements = crate::replacement::Replacements::restore(replacement_rec, &units, content.as_deref())
            .ok_or_else(|| corrupt("replacement weapon state"))?;
        replacements.restore_pending(replacement_pending_rows, &units, content.as_deref())
            .ok_or_else(|| corrupt("kept replacement weapon orders"))?;
        replacements.restore_points(replacement_point_rows, content.as_deref())
            .ok_or_else(|| corrupt("replacement weapon points"))?;
        replacements.orders = crate::replacement::orders::OrderRecords::from_saved(carried_order_rows, &units, content.as_deref())
            .ok_or_else(|| corrupt("orders replacements hand on"))?;
        if !warp_in_rows.is_empty() && !content.as_deref().is_some_and(|db| db.profile().has_fo_hook()) {
            return Err(corrupt("replacement results warping in outside the Fleet Operations profiles"));
        }
        // The side a craft in flight gets back is a seat. Its unit has no side, or the one a script gave it.
        let warp_ins = crate::warp_in::WarpIns::from_rows(warp_in_rows, |id, flight| {
            units.get(id).is_some_and(|u| u.kind == crate::world::EntityKind::Craft)
                && b.players.iter().any(|(p, _)| *p == flight.owner)
        }).ok_or_else(|| corrupt("replacement results warping in out of order, repeated, of an unknown craft or of no seat"))?;
        let mut ranks = crate::ranks::RankProgress::restore(rank_rows, &units, content.as_deref())
            .ok_or_else(|| corrupt("Fleet Operations experience"))?;
        ranks.collective.extend(collective);
        let mut fleet_ops4 = crate::fleet_ops4::State::restore(fleet_ops_rows, content.as_deref(), &units, clock)
            .ok_or_else(|| corrupt("Fleet Operations fighters or shipyard upgrades"))?;
        let zero_shield_holds = crate::combat::damage::ZeroShieldHolds::from_rows(zero_shield_holds_rec.rows, clock, &units, content.as_deref())
            .ok_or_else(|| corrupt("shield zero holds"))?;
        let mut production = crate::production::Production::from_rec(&b.production).ok_or_else(|| corrupt("production"))?;
        if !production.restore_squads(squad_rows, &units, content.as_deref()) { return Err(corrupt("squadron records")); }
        economy.set_ai_cost(ai_cost_rows);
        economy.set_unit_cost(unit_cost);
        production.set_ai_build_time(ai_build_time_rows);
        production.set_build_time(content.as_deref(), build_time_percent);
        production.restore_rotations(station_rotations, &units, content.as_deref()).ok_or_else(|| corrupt("station placement rotations"))?;
        production.restore_research(research, &units, content.as_deref()).ok_or_else(|| corrupt("research pods"))?;
        production.restore_officer_upgrades(officer_upgrades, &units, content.as_deref()).ok_or_else(|| corrupt("officer upgrades"))?;
        let mut ferengi = crate::ferengi::Ferengi::restore(ferengi, ferengi_policy, &units, content.as_deref(), clock).ok_or_else(|| corrupt("Ferengi lifecycle"))?;
        ferengi.restore_salvage(salvage, &units).ok_or_else(|| corrupt("scavenger homes"))?;
        ferengi.restore_homebound(homebound).ok_or_else(|| corrupt("scavengers on their way home"))?;
        if !fleet_match.valid(content.as_deref()) {
            return Err(corrupt("invalid Fleet Operations match rules"));
        }
        fleet_ops4.rules = fleet_match;
        let a1_maneuvers = crate::movement::directors_cut::Maneuvers::from_rows(a1_maneuvers, directors_cut, &units, content.as_deref())
            .ok_or_else(|| corrupt("Armada I attack path maneuvers"))?;
        let mut sim = Sim {
            tick: b.tick,
            clock,
            rng: Rng(b.rng),
            units,
            labels,
            craft_names,
            players: b.players,
            ai_seats: b.ai_seats,
            plan_skips_tech,
            ai_levels,
            base_sites,
            threat_peaks,
            retreat_spots: Default::default(),
            script_order: false,
            mine_cast: false,
            idle_seats,
            scripted_mission,
            ai_team,
            content,
            directors_cut,
            a1_maneuvers,
            match_warp_off: !allow_warp,
            match_switches,
            map_depth,
            starts: b.starts,
            map_objects: Vec::new(),
            regions: b.regions,
            bounds,
            confinement,
            perception,
            events: b.events,
            movement,
            ship_upgrades: Default::default(),
            weapons,
            economy,
            production,
            objectives: crate::victory::Objectives::from_rec(crate::victory::ObjectivesRec {
                eliminated: b.victory,
                undecided: undecided_seats,
                armada_one: armada_one_victory,
                collect_latinum,
                match_flags,
                a1_hero_flags,
                planet_majority,
                defended_planets,
                assault,
            }),
            disabled_map_lights,
            automatic_specials,
            black_hole_drift,
            specials,
            autonomy,
            approach_warp,
            watchdog,
            engagement,
            invalid_targets,
            enemy_of_all,
            last_special_beneficial,
            alerts,
            start_effects,
            replacements,
            warp_ins,
            ranks,
            fleet_ops4,
            nav: Default::default(),
            subsystems,
            zero_shield_holds,
            scripted,
            a1_exploration,
            scout_plans,
            switches,
            relations,
            attrs,
            team_changes: next_tick.team_changes,
            owner_changes: Vec::new(),
            appearance_factions,
            colonies,
            transports,
            recrew,
            repairs,
            recycles,
            nebula_shields,
            mission_switches,
            game_speed_setting,
            script_paused,
            held_orders,
            groups,
            dying,
            gone_objects: Default::default(),
            over_stations: Default::default(),
            death_rings: Default::default(),
            ferengi,
            attack_modes: crate::world::Table::from_rows(attack_modes).ok_or_else(|| corrupt("attack modes"))?,
            flyby_runs,
            wormhole_links: Default::default(),
            region_states: Default::default(),
            wormhole_transit: Default::default(),
            belts: Default::default(),
            mine_arrays: Default::default(),
            script_objects: Default::default(),
            last_races: Default::default(),
            script_fields: Default::default(),
            craft_systems: Default::default(),
            script_draw: Default::default(),
        };
        if !sim.armada_one_victory_valid() {
            return Err(corrupt("invalid Armada I multiplayer victory state"));
        }
        if next_tick.nebula_latch.windows(2).any(|w| w[0] >= w[1]) {
            return Err(corrupt("craft inside a nebula"));
        }
        sim.nav.nebula_latch = next_tick.nebula_latch;
        sim.specials.started = next_tick.cloak_starts;
        sim.specials.recloak_due = next_tick.recloaks;
        sim.weapons.first_waits = next_tick.first_waits;
        sim.economy.announce = next_tick.miners;
        sim.weapons.restore_last_targets(next_tick.last_targets).ok_or_else(|| corrupt("current targets of the last tick"))?;
        if !sim.undecided_seats_valid() {
            return Err(corrupt("invalid undecided seats"));
        }
        let (weapons, now) = (&sim.weapons, sim.clock);
        sim.specials.a2.restore_push_waves(push_waves, sim.content.as_deref()).ok_or_else(|| corrupt("repulsion waves"))?;
        sim.specials.a2.restore_rounds(artillery_rounds, sim.content.as_deref(), now, weapons.last_shot(), |id| weapons.has_shot(id))
            .ok_or_else(|| corrupt("artillery rounds"))?;
        sim.specials.a2.restore_pulses(bio_pulses, sim.content.as_deref()).ok_or_else(|| corrupt("bio pulses"))?;
        sim.restore_weapons_dropped(weapons_dropped).ok_or_else(|| corrupt("craft with weapons gone down"))?;
        sim.gone_objects = crate::combat::effect_objects::GoneObjects::from_rows(gone_objects, &sim.units)
            .ok_or_else(|| corrupt("gone effect objects"))?;
        sim.over_stations = crate::avoid::over_stations::OverStations::from_rows(over_stations, &sim.units)
            .ok_or_else(|| corrupt("craft over stations"))?;
        sim.death_rings = crate::combat::death_rings::DeathRings::from_rec(death_rings, sim.content.as_deref(), |id| {
            sim.units.contains(id) || sim.specials.a2.has_ring_of(id)
        }).ok_or_else(|| corrupt("death shockwaves"))?;
        sim.production.restore_memory(producer_memory, &sim.units).ok_or_else(|| corrupt("producers' last builds"))?;
        sim.economy.restore_trade_exits(trade_exits, &sim.units).ok_or_else(|| corrupt("trade visits that ended"))?;
        sim.retreat_spots = crate::repair::retreat_spots::RetreatSpots::from_rows(retreat_spots, &sim.units)
            .filter(|rows| fo_hook || rows.is_empty())
            .ok_or_else(|| corrupt("retreat spots"))?;
        if let Some(fault) = sim.match_modes_fault() {
            return Err(corrupt(fault));
        }
        if let Some(record) = belts {
            sim.belts = crate::belts::Belts::from_rec(record, &sim.regions).map_err(|why| SnapshotError::Corrupt(why.into()))?;
        }
        let mine_ok = |id: &EntityId| {
            sim.units.get(*id).is_some_and(|u| {
                sim.content.as_deref().is_some_and(|db| db.unit(u.def).is_some_and(|d| crate::mine_array::chases(db, d)))
            })
        };
        if !mine_rows.iter().all(|(id, _)| mine_ok(id)) {
            return Err(corrupt("mine array row of a unit that is not a mine array"));
        }
        sim.mine_arrays = crate::mine_array::MineArrays::restore(mine_rows).ok_or_else(|| corrupt("unordered mine array rows"))?;
        sim.script_objects = crate::mission_objects::ScriptObjects::restore(script_object_rows, &sim.units, sim.content.as_deref())
            .ok_or_else(|| corrupt("script-written object rows"))?;
        sim.craft_systems = crate::craft_systems::CraftSystems::restore(craft_system_rows, &sim.units)
            .ok_or_else(|| corrupt("script-written craft system rows"))?;
        let seats: Vec<PlayerId> = sim.players.iter().map(|p| p.0).collect();
        sim.script_draw = crate::script_draw::ScriptDraw::restore(script_draw_rows, &sim.units, &seats)
            .ok_or_else(|| corrupt("script-written draw rows"))?;
        sim.last_races = crate::colony::last_race::LastRaces::restore(last_race_rows, &sim.units)
            .ok_or_else(|| corrupt("planets' last races"))?;
        sim.restore_script_fields(script_field_rows).ok_or_else(|| corrupt("script-written fields"))?;
        if let Some(record) = region_states {
            sim.region_states = crate::regions::state::RegionStates::from_rec(record, &sim.regions).map_err(|why| SnapshotError::Corrupt(why.into()))?;
        }
        if let Some(record) = wormhole_transit {
            sim.wormhole_transit = crate::wormholes::transit::Transits::from_rec(record, |id| sim.units.contains(id)).map_err(|why| SnapshotError::Corrupt(why.into()))?;
        }
        match wormhole_links {
            Some(record) => {
                sim.wormhole_links = crate::wormholes::links::WormholeLinks::from_rec(record, |id| sim.units.contains(id)).map_err(|why| SnapshotError::Corrupt(why.into()))?;
            }
            // Formats 50 to 63 paired Armada I gates by id order: link them again that way.
            None => {
                let ids: Vec<EntityId> = sim.units.iter().map(|u| u.id).collect();
                for id in ids {
                    sim.wormhole_made(id);
                }
            }
        }
        if !delete_gates.windows(2).all(|pair| pair[0] < pair[1]) || !delete_gates.iter().all(|&gate| sim.is_a2_gate(gate)) {
            return Err(corrupt("wormhole deletion gates"));
        }
        for gate in delete_gates {
            sim.wormhole_links.set_delete_on_transport(gate, true);
        }
        if !expiring_gates.windows(2).all(|pair| pair[0] < pair[1]) || !expiring_gates.iter().all(|&gate| sim.is_a2_gate(gate)) {
            return Err(corrupt("wormhole expiry gates"));
        }
        for gate in expiring_gates {
            sim.wormhole_links.set_expire_on_close(gate);
        }
        let mut waiting_craft = std::collections::BTreeSet::new();
        for row in &stuffed {
            if !sim.is_a2_gate(row.gate)
                || sim.units.get(row.craft).is_none_or(|u| u.kind != EntityKind::Craft)
                || sim.wormhole_transit.in_transit(row.craft)
                || !waiting_craft.insert(row.craft)
            {
                return Err(corrupt("wormhole exit queue"));
            }
        }
        sim.wormhole_transit.stuffed = stuffed;
        if emptied_gates.keys().any(|&id| !sim.units.contains(id)) {
            return Err(SnapshotError::Corrupt("an emptied wormhole queue names an unknown entity".into()));
        }
        sim.wormhole_transit.emptied = emptied_gates;
        if !sim.repairs.restore_unreached(next_tick.unreached_yards, &sim.units) {
            return Err(corrupt("yards out of reach"));
        }
        if !sim.repairs.restore_trip_marks(next_tick.trip_marks, &sim.units) {
            return Err(corrupt("repair trip marks"));
        }
        if escorts_ahead.iter().any(|(&id, &gate)| !sim.units.contains(id) || !sim.is_a2_gate(gate)) {
            return Err(corrupt("escorts ahead of their ward"));
        }
        sim.wormhole_transit.ahead = escorts_ahead;
        if !sim.repairs.restore_dock_motions(repair_motions, &sim.units) {
            return Err(SnapshotError::Corrupt("invalid repair docking state".into()));
        }
        if !sim.repairs.restore_priority(priority_repair) || sim.attack_modes.iter().any(|(id, _)| {
            sim.units.get(id).is_none_or(|u| u.kind != EntityKind::Craft)
        }) {
            return Err(corrupt("command policy"));
        }
        if sim.flyby_runs.iter().any(|(id, run)| sim.units.get(id).is_none_or(|u| u.kind != EntityKind::Craft) || !sim.units.contains(run.target)) {
            return Err(corrupt("fly-by runs"));
        }
        sim.refresh_seat_rules();
        if format <= PRE_A1_AREA_CANNON_FORMAT {
            sim.restore_area_hazard_lifetimes();
        }
        // Format 62 stores the same fields, with Roots level-2 shield capacity applied.
        sim.restore_ship_upgrade_memo(format <= PRE_STOCK_SPECIALS_FORMAT);
        Ok(sim)
    }
}

/// Test helper: the length of the idle seats record (format 65) and of every record after it,
/// which byte-offset tests of the earlier records step over.
#[cfg(test)]
pub(crate) fn idle_seats_tail(bytes: &[u8]) -> usize {
    chain::split(bytes)[chain::IDLE_SEATS..].iter().map(Vec::len).sum()
}

/// Test helper: `bytes` as format 63 wrote them (no wormhole links record).
#[cfg(test)]
pub(crate) fn without_wormhole_links(bytes: &[u8]) -> Vec<u8> {
    chain::legacy(bytes, chain::WORMHOLE_LINKS, PRE_WORMHOLE_LINKS_FORMAT)
}

/// Test helper: `bytes` as format 65 wrote them (no region state record, nor the ones after it).
#[cfg(test)]
pub(crate) fn without_region_states(bytes: &[u8]) -> Vec<u8> {
    let mut parts = chain::split(bytes);
    parts.truncate(chain::REGION_STATES);
    let mut out = parts.concat();
    out[4..6].copy_from_slice(&PRE_REGION_STATE_FORMAT.to_le_bytes());
    out
}

/// Test helper: `bytes` as format 66 wrote them (no wormhole transit record or later records).
#[cfg(test)]
pub(crate) fn without_wormhole_transit(bytes: &[u8]) -> Vec<u8> {
    chain::legacy(bytes, chain::WORMHOLE_TRANSIT, PRE_WORMHOLE_TRANSIT_FORMAT)
}

/// Test helper: `bytes` as format 71 wrote them (no asteroid belts record).
#[cfg(test)]
pub(crate) fn without_belts(bytes: &[u8]) -> Vec<u8> {
    let mut out = chain::before(bytes, chain::BELTS);
    out[4..6].copy_from_slice(&PRE_ASTEROID_BELTS_FORMAT.to_le_bytes());
    out
}

/// Test helper: `bytes` with the colony record replaced.
#[cfg(test)]
pub(crate) fn chain_with_colonies(bytes: &[u8], rec: &crate::colony::ColoniesRec) -> Vec<u8> {
    chain::with(bytes, chain::COLONIES, chain::enc(rec))
}

#[cfg(test)]
#[path = "snapshot/subsystem_tests.rs"]
mod subsystem_tests;

#[cfg(test)]
#[path = "snapshot/transport_tests.rs"]
mod transport_tests;
#[cfg(test)]
#[path = "snapshot/every_tick_tests.rs"]
mod every_tick_tests;
#[cfg(test)]
#[path = "snapshot/hand_over.rs"]
pub(crate) mod hand_over;
#[cfg(test)]
#[path = "snapshot/attrs_tests.rs"]
mod attrs_tests;
#[cfg(test)]
#[path = "snapshot/relations_tests.rs"]
mod relations_tests;

#[cfg(test)]
#[path = "snapshot/appearance_tests.rs"]
mod appearance_tests;

#[cfg(test)]
#[path = "snapshot/attack_tests.rs"]
mod attack_tests;
#[cfg(test)]
#[path = "snapshot/watch_tests.rs"]
mod watch_tests;
#[cfg(test)]
#[path = "snapshot/scripted_tests.rs"]
mod scripted_tests;

#[cfg(test)]
#[path = "snapshot/chain.rs"]
pub(crate) mod chain;

#[cfg(test)]
#[path = "snapshot/confinement_tests.rs"]
mod confinement_tests;

#[cfg(test)]
#[path = "snapshot/perception_tests.rs"]
mod perception_tests;

#[cfg(test)]
#[path = "snapshot/warp_tests.rs"]
mod warp_tests;
#[cfg(test)]
#[path = "snapshot/warp_ramp_tests.rs"]
mod warp_ramp_tests;

#[cfg(test)]
#[path = "snapshot/alert_tests.rs"]
mod alert_tests;

#[cfg(test)]
#[path = "snapshot/mission_switches_tests.rs"]
mod mission_switches_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WorldSource;
    use crate::command::{Command, CommandKind, Order};
    use sta_core::TeamId;

    fn v(x: i32, y: i32, z: i32) -> Vec3 {
        Vec3 {
            x: Fixed::from_int(x),
            y: Fixed::from_int(y),
            z: Fixed::from_int(z),
        }
    }

    fn cmd(seq: u32, o: Order) -> Command {
        Command {
            player: PlayerId(0),
            seq,
            kind: CommandKind::Order(o),
        }
    }

    /// A few units with queued waypoints and a formation, mid-flight.
    fn busy_sim() -> Sim {
        let mut sim = Sim::new(7);
        let st = MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
        let ids: Vec<_> = (0..4)
            .map(|i| sim.spawn(0, v(i * 50, 0, 0), (Fixed::ZERO, Fixed::ONE), st))
            .collect();
        sim.labels.insert(ids[1], "flagship".into());
        sim.step(&[
            cmd(
                0,
                Order::Formation {
                    units: ids.clone(),
                    kind: 1,
                },
            ),
            cmd(
                1,
                Order::Move {
                    units: ids.clone(),
                    to: v(400, 0, 300),
                    queue: false,
                    mode: None,
                },
            ),
            cmd(
                2,
                Order::Move {
                    units: ids.clone(),
                    to: v(-300, 20, 900),
                    queue: true,
                    mode: None,
                },
            ),
        ]);
        for _ in 0..40 {
            sim.rng.next_u64();
            sim.step(&[]);
        }
        sim
    }

    #[test]
    fn reloaded_digest_equals_continued_run_300_ticks_on() {
        let mut live = busy_sim();
        let mut loaded = Sim::from_snapshot(&live.snapshot(), None).unwrap();
        assert_eq!(loaded.digest(), live.digest());
        // Orders issued after the load, too.
        for t in 0..300 {
            let cmds = if t == 100 {
                vec![cmd(
                    0,
                    Order::Move {
                        units: vec![EntityId(2)],
                        to: v(0, 0, -500),
                        queue: false,
                        mode: None,
                    },
                )]
            } else {
                vec![]
            };
            let a = live.step(&cmds);
            let b = loaded.step(&cmds);
            assert_eq!(a.view.digest, b.view.digest, "tick {t}");
        }
        assert_eq!(loaded.digest(), live.digest());
        assert_eq!(loaded.tick, live.tick);
    }

    /// A cruiser attacking a frigate: a torpedo is in flight at the snapshot.
    #[test]
    fn mid_combat_snapshot_continues_identically() {
        use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
        let seat = |id| PlayerSetup {
            id: PlayerId(id),
            team: TeamId(id),
            race: "fx".into(),
            control: Control::Idle,
        };
        let db = sta_content::fake::db();
        let (cruiser, frigate) = (db.key("fx_cruiser").unwrap(), db.key("fx_frigate").unwrap());
        let db = Arc::new(db);
        let setup = GameSetup {
            seed: 7,
            map: Arc::new(sta_content::MapDef::empty()),
            content: Arc::clone(&db),
            players: vec![seat(1), seat(2)],
            options: GameOptions::default(),
        };
        let mut live = Sim::from_setup(&setup);
        let ahead = (Fixed::ZERO, Fixed::ONE);
        let s = live
            .spawn_def(cruiser, PlayerId(1), v(2000, 0, 2000), ahead)
            .unwrap();
        let t = live
            .spawn_def(frigate, PlayerId(2), v(2000, 0, 2350), ahead)
            .unwrap();
        let attack = Command {
            player: PlayerId(1),
            seq: 0,
            kind: CommandKind::Order(Order::Attack {
                units: vec![s],
                target: t,
            }),
        };
        live.step(&[attack]);
        for _ in 0..5 {
            live.step(&[]);
        }
        assert!(
            live.weapons.shots_in_flight() > 0,
            "snapshot should catch a shot in flight"
        );
        assert_eq!(live.weapons.attack_of(s), Some(t));
        let mut loaded = Sim::from_snapshot(&live.snapshot(), Some(Arc::clone(&db))).unwrap();
        assert_eq!(loaded.digest(), live.digest());
        let mut events = 0;
        for tick in 0..300 {
            let a = live.step(&[]);
            let b = loaded.step(&[]);
            assert_eq!(a.view.digest, b.view.digest, "tick {tick}");
            assert_eq!(a.events, b.events, "tick {tick}");
            events += a.events.len();
        }
        assert!(events > 0, "combat should produce events");
        assert_eq!(loaded.snapshot(), live.snapshot());
    }

    /// A yard half through two ships and a rig welding: loaded matches live
    /// across a `Built`.
    #[test]
    fn mid_build_snapshot_continues_identically() {
        use crate::production::tests::mid_build;
        let (mut live, db) = mid_build();
        assert!(!live.production.is_empty());
        let mut loaded = Sim::from_snapshot(&live.snapshot(), Some(Arc::clone(&db))).unwrap();
        assert_eq!(loaded.digest(), live.digest());
        let mut built = 0;
        for tick in 0..400 {
            let a = live.step(&[]);
            let b = loaded.step(&[]);
            assert_eq!(a.view.digest, b.view.digest, "tick {tick}");
            assert_eq!(a.events, b.events, "tick {tick}");
            built += a.events.iter().filter(|e| matches!(e, SimEvent::Built { .. })).count();
        }
        assert!(built >= 1, "a build should finish after the snapshot");
        assert_eq!(loaded.snapshot(), live.snapshot());
    }

    /// Step `live` and a copy loaded from its snapshot `n` ticks; they agree
    /// on every digest and event list and end with the same bytes.
    fn assert_continues(live: &mut Sim, db: Arc<sta_content::ContentDb>, n: u64) -> usize {
        let mut loaded = Sim::from_snapshot(&live.snapshot(), Some(db)).unwrap();
        assert_eq!(loaded.digest(), live.digest());
        let mut events = 0;
        for tick in 0..n {
            let a = live.step(&[]);
            let b = loaded.step(&[]);
            assert_eq!(a.view.digest, b.view.digest, "tick {tick}");
            assert_eq!(a.events, b.events, "tick {tick}");
            events += a.events.iter().filter(|e| matches!(e, SimEvent::Delivered { .. } | SimEvent::Fired { .. })).count();
        }
        assert_eq!(loaded.snapshot(), live.snapshot());
        events
    }

    #[test]
    fn mid_mining_snapshot_continues_identically() {
        let (mut live, db) = crate::economy::tests::mid_mining();
        assert!(!live.economy.is_empty());
        let delivered = assert_continues(&mut live, db, 300);
        assert!(delivered > 0, "a delivery falls inside the window");
    }

    const MINING_V8: &[u8] = include_bytes!("../tests/fixtures/mining-v8.stas");

    /// The game `tests/fixtures/mining-v8.stas` was saved from (its JSON
    /// record): seed 3, fake content, empty map, seats 0 and 1 idle, moon,
    /// station and miner at the origin, seat 0's mine order, 99 more ticks.
    /// Format 8 is refused since CON-35, so the state is rebuilt here.
    fn mining_v8_state() -> (Sim, Arc<sta_content::ContentDb>) {
        use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
        let db = Arc::new(sta_content::fake::db());
        let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 3,
            map: Arc::new(sta_content::MapDef::empty()),
            content: db.clone(),
            players: vec![seat(0), seat(1)],
            options: GameOptions::default(),
        });
        let ahead = (Fixed::ZERO, Fixed::ONE);
        for (odf, owner) in [("fx_moon", crate::world::NEUTRAL), ("fx_station", PlayerId(0)), ("fx_miner", PlayerId(0))] {
            sim.spawn_def(db.key(odf).unwrap(), owner, Vec3::ZERO, ahead).unwrap();
        }
        sim.step(&[cmd(0, Order::Mine { units: vec![EntityId(3)], node: EntityId(1) })]);
        for _ in 0..99 {
            sim.step(&[]);
        }
        (sim, db)
    }

    #[test]
    fn original_v8_mining_game_is_refused_as_a_file_and_rebuilt_keeps_its_continuation() {
        // The genuine file is refused by version now ...
        assert_eq!(u16::from_le_bytes(MINING_V8[4..6].try_into().unwrap()), 8);
        let db = Arc::new(sta_content::fake::db());
        assert_eq!(Sim::from_snapshot(MINING_V8, Some(db)).err(), Some(SnapshotError::FormatVersion { found: 8 }));
        // ... and the same game rebuilt keeps its recorded digests (crew
        // and the post-CON-35 content hash left out, as they were then).
        let (mut live, _) = mining_v8_state();
        assert_eq!(live.tick, 100);
        assert_eq!(crate::unit_status_tests::digest_before_crew(&live), 0x14c7_0e04_4af1_fb70);
        assert_eq!(live.economy.to_rec().miners[0].3, Fixed::from_int(50).to_bits());
        for _ in 0..800 { live.step(&[]); }
        assert_eq!(live.tick, 900);
        assert_eq!(crate::unit_status_tests::digest_before_crew(&live), 0x1fad_adc8_8e06_0e5a);
        assert_eq!(live.view().player(PlayerId(0)).unwrap().resources[0], Fixed::from_int(150));
        assert_eq!(u16::from_le_bytes(live.snapshot()[4..6].try_into().unwrap()), FORMAT_VERSION);
    }

    #[test]
    fn a_snapshot_names_its_lineage_and_packs() {
        let packs = vec!["Fleet Ops 4.0".to_owned(), "Data".to_owned()];
        let db = Arc::new(sta_content::fake::db().with_packs(packs.clone()));
        let mut sim = Sim::new(5);
        sim.content = Some(db.clone());
        let bytes = sim.snapshot();
        let info = snapshot_info(&bytes).unwrap();
        assert_eq!(info.content_hash, db.hash());
        assert_eq!(info.provenance, Provenance { lineage: "native".into(), packs });
        // Informational: content with the same digest loads, whatever its packs.
        let loaded = Sim::from_snapshot(&bytes, Some(Arc::new(sta_content::fake::db()))).unwrap();
        assert_eq!(loaded.digest(), sim.digest());
        assert_eq!(snapshot_info(&Sim::new(5).snapshot()).unwrap().provenance, Provenance::default());
    }

    fn stopped_loaded_miner() -> (Sim, Arc<sta_content::ContentDb>) {
        let (mut sim, db) = mining_v8_state();
        let stopped = sim.step(&[Command {
            player: PlayerId(0), seq: 0,
            kind: CommandKind::Order(Order::Stop { units: vec![EntityId(3)] }),
        }]);
        assert!(!stopped.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
        let rec = sim.economy.to_rec();
        assert_eq!(rec.miners.len(), 1);
        assert_eq!((rec.miners[0].3, rec.miners[0].5), (Fixed::from_int(50).to_bits(), 4));
        (sim, db)
    }

    #[test]
    fn suspended_cargo_snapshot_stays_idle_and_resumes_identically() {
        let (mut live, db) = stopped_loaded_miner();
        assert_eq!(assert_continues(&mut live, db.clone(), 120), 0);
        assert_eq!(live.economy.to_rec().miners[0].3, Fixed::from_int(50).to_bits());
        assert_eq!(live.view().player(PlayerId(0)).unwrap().resources.first().copied().unwrap_or(Fixed::ZERO), Fixed::ZERO);
        let mut loaded = Sim::from_snapshot(&live.snapshot(), Some(db)).unwrap();
        let order = Command {
            player: PlayerId(0), seq: 1,
            kind: CommandKind::Order(Order::Mine { units: vec![EntityId(3)], node: EntityId(1) }),
        };
        let a = live.step(std::slice::from_ref(&order));
        let b = loaded.step(&[order]);
        assert_eq!(a, b);
        for tick in 0..700 {
            let a = live.step(&[]);
            let b = loaded.step(&[]);
            assert_eq!(a, b, "tick {tick}");
        }
        assert_eq!(loaded.snapshot(), live.snapshot());
        assert!(live.view().player(PlayerId(0)).unwrap().resources[0] >= Fixed::from_int(50));
    }

    #[test]
    fn old_formats_and_unknown_mining_phases_are_refused() {
        let (sim, db) = stopped_loaded_miner();
        let mut bytes = include_bytes!("../tests/fixtures/mining-idle-v9.stas").to_vec();
        bytes[4..6].copy_from_slice(&8u16.to_le_bytes());
        assert_eq!(Sim::from_snapshot(&bytes, Some(db.clone())).err(), Some(SnapshotError::FormatVersion { found: 8 }));

        let bytes = sim.snapshot();
        let (provenance, rest): (Provenance, _) = postcard::take_from_bytes(&bytes[HEADER..]).unwrap();
        let (mut body, suffix): (Body, _) = postcard::take_from_bytes(rest).unwrap();
        body.economy.miners[0].5 = 5;
        let mut unknown = bytes[..HEADER].to_vec();
        unknown.extend(postcard::to_allocvec(&provenance).unwrap());
        unknown.extend(postcard::to_allocvec(&body).unwrap());
        unknown.extend_from_slice(suffix);
        assert!(matches!(Sim::from_snapshot(&unknown, Some(db)), Err(SnapshotError::Corrupt(why)) if why.contains("mining phase 5")));
    }

    #[test]
    fn mid_pd_saturation_snapshot_continues_identically() {
        let (mut live, db) = crate::combat::pd_tests::mid_saturation();
        assert!(live.weapons.shots_in_flight() > 0);
        let fired = assert_continues(&mut live, db, 300);
        assert!(fired > 0);
    }

    #[test]
    fn mid_pd_energy_snapshot_keeps_the_timer_and_continues_identically() {
        let (mut live, db) = crate::combat::engine_timing_tests::mid_saturation_energy();
        assert!(live.weapons.shots_in_flight() > 0);
        let fired = assert_continues(&mut live, db, 300);
        assert!(fired > 0);
    }

    /// A snapshot after P2 is eliminated (P3 still alive) continues the same,
    /// and the eliminated seat's orders are still rejected.
    #[test]
    fn snapshot_keeps_eliminated_seats() {
        use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
        let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
        let db = sta_content::fake::db();
        let (cruiser, frigate) = (db.key("fx_cruiser").unwrap(), db.key("fx_frigate").unwrap());
        let db = Arc::new(db);
        let setup = GameSetup {
            seed: 7,
            map: Arc::new(sta_content::MapDef::empty()),
            content: Arc::clone(&db),
            players: vec![seat(1), seat(2), seat(3)],
            options: GameOptions::default(),
        };
        let mut live = Sim::from_setup(&setup);
        let ahead = (Fixed::ZERO, Fixed::ONE);
        let s = live.spawn_def(cruiser, PlayerId(1), v(2000, 0, 2000), ahead).unwrap();
        let t = live.spawn_def(frigate, PlayerId(2), v(2000, 0, 2350), ahead).unwrap();
        live.spawn_def(frigate, PlayerId(3), v(6000, 0, 6000), ahead).unwrap();
        let attack = Command {
            player: PlayerId(1),
            seq: 0,
            kind: CommandKind::Order(Order::Attack { units: vec![s], target: t }),
        };
        live.step(&[attack]);
        for _ in 0..1500 {
            live.step(&[]);
        }
        assert!(live.is_eliminated(PlayerId(2)) && !live.is_eliminated(PlayerId(3)));
        let mut loaded = Sim::from_snapshot(&live.snapshot(), Some(Arc::clone(&db))).unwrap();
        assert!(loaded.is_eliminated(PlayerId(2)));
        assert_eq!(loaded.digest(), live.digest());
        let stop = Command { player: PlayerId(2), seq: 9, kind: CommandKind::Order(Order::Stop { units: vec![] }) };
        for tick in 0..300 {
            let cmds = if tick == 0 { vec![stop.clone()] } else { vec![] };
            let a = live.step(&cmds);
            let b = loaded.step(&cmds);
            assert_eq!(a.view.digest, b.view.digest, "tick {tick}");
            assert_eq!(a.events, b.events, "tick {tick}");
            if tick == 0 {
                assert!(b.events.contains(&SimEvent::Rejected { player: PlayerId(2), seq: 9 }));
            }
        }
        assert_eq!(loaded.snapshot(), live.snapshot());
    }

    #[test]
    fn snapshot_is_stable_and_round_trips_bytes() {
        let sim = busy_sim();
        let bytes = sim.snapshot();
        assert_eq!(bytes, sim.snapshot());
        assert_eq!(Sim::from_snapshot(&bytes, None).unwrap().snapshot(), bytes);
    }

    #[test]
    fn keeps_pending_events_and_removed_ids() {
        let mut sim = busy_sim();
        sim.despawn(EntityId(2), None);
        let next = sim.units.next_id();
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), None).unwrap();
        assert_eq!(loaded.units.next_id(), next);
        assert!(loaded.unit(EntityId(2)).is_none());
        assert_eq!(loaded.step(&[]).events, sim.step(&[]).events);
    }

    #[test]
    fn content_is_checked_by_hash() {
        let db = Arc::new(sta_content::fake::db());
        let mut sim = busy_sim();
        sim.content = Some(Arc::clone(&db));
        let bytes = sim.snapshot();
        let loaded = Sim::from_snapshot(&bytes, Some(Arc::clone(&db))).unwrap();
        assert_eq!(loaded.digest(), sim.digest());
        assert!(matches!(
            Sim::from_snapshot(&bytes, None),
            Err(SnapshotError::ContentMismatch { .. })
        ));
        let plain = busy_sim().snapshot();
        assert!(matches!(
            Sim::from_snapshot(&plain, Some(db)),
            Err(SnapshotError::ContentMismatch { .. })
        ));
    }

    #[test]
    fn refuses_bad_input() {
        let bytes = busy_sim().snapshot();
        assert_eq!(
            Sim::from_snapshot(b"nope", None).unwrap_err(),
            SnapshotError::BadMagic
        );
        let mut b = bytes.clone();
        let future = FORMAT_VERSION + 1;
        b[4..6].copy_from_slice(&future.to_le_bytes());
        assert_eq!(
            Sim::from_snapshot(&b, None).unwrap_err(),
            SnapshotError::FormatVersion { found: future }
        );
        let mut b = bytes.clone();
        b[6] ^= 0xff;
        assert!(matches!(
            Sim::from_snapshot(&b, None),
            Err(SnapshotError::SeamRev { .. })
        ));
        assert!(matches!(
            Sim::from_snapshot(&bytes[..bytes.len() - 5], None),
            Err(SnapshotError::Corrupt(_))
        ));
        let mut b = bytes;
        b.push(0);
        assert!(matches!(
            Sim::from_snapshot(&b, None),
            Err(SnapshotError::Corrupt(_))
        ));
    }

    #[test]
    fn a_development_format_snapshot_of_another_build_is_refused_by_its_fingerprint() {
        let sim = busy_sim();
        let bytes = sim.snapshot();
        assert_eq!(FORMAT_VERSION, DEV_FORMAT, "the format number is frozen until the first alpha");
        assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), DEV_FORMAT);
        let (body, trailer) = bytes.split_at(bytes.len() - crate::fingerprint::LEN);
        assert_eq!(trailer[..4], crate::fingerprint::MARKER);
        assert_eq!(trailer[4..], crate::SIM_FINGERPRINT.to_le_bytes());

        // Another build's fingerprint: refused by the header check, so the load list
        // (`snapshot_info`) says so too, and before a body that may no longer decode is read.
        let other = crate::fingerprint::forge_other_build(&bytes);
        let found = crate::SIM_FINGERPRINT ^ 0x5a5a_5a5a_5a5a_5a5a;
        let e = Sim::from_snapshot(&other, sim.content.clone()).err().unwrap();
        assert_eq!(e, SnapshotError::OtherBuild { found });
        assert!(e.to_string().contains("different development build"), "{e}");
        assert_eq!(snapshot_info(&other).err(), Some(SnapshotError::OtherBuild { found }));
        let mut garbled = other.clone();
        garbled[HEADER..body.len()].fill(0xff);
        assert_eq!(Sim::from_snapshot(&garbled, sim.content.clone()).err(), Some(SnapshotError::OtherBuild { found }));

        // No trailer is damage, not another build; the last numbered format had none and loads.
        assert!(matches!(Sim::from_snapshot(body, sim.content.clone()), Err(SnapshotError::Corrupt(_))));
        // Format 127 ends before the records appended in the development format, which hold nothing here.
        let numbered = chain::legacy(&bytes, chain::DEV_RECORDS, PRE_DEV_FORMAT);
        let back = Sim::from_snapshot(&numbered, sim.content.clone()).expect("format 127 loads");
        assert_eq!((back.digest(), back.snapshot()), (sim.digest(), bytes));
    }

    #[test]
    fn another_builds_development_snapshot_loads_only_when_forced() {
        use crate::fingerprint::{forge_other_build, with_other_build_allowed};
        let sim = busy_sim();
        let bytes = sim.snapshot();
        let other = forge_other_build(&bytes);
        let found = crate::SIM_FINGERPRINT ^ 0x5a5a_5a5a_5a5a_5a5a;
        with_other_build_allowed(false, || {
            assert_eq!(Sim::from_snapshot(&other, sim.content.clone()).err(), Some(SnapshotError::OtherBuild { found }));
            assert_eq!(snapshot_info(&other).err(), Some(SnapshotError::OtherBuild { found }));
        });

        // Forced: it loads as this build's would, and only the fingerprint check is waived.
        with_other_build_allowed(true, || {
            let back = Sim::from_snapshot(&other, sim.content.clone()).expect("a forced snapshot loads");
            assert_eq!((back.digest(), back.snapshot()), (sim.digest(), bytes.clone()));
            assert!(snapshot_info(&other).is_ok());
            let body = &other[..other.len() - crate::fingerprint::LEN];
            assert!(matches!(Sim::from_snapshot(body, sim.content.clone()), Err(SnapshotError::Corrupt(_))));
            let mut garbled = other.clone();
            garbled[HEADER..body.len()].fill(0xff);
            assert!(Sim::from_snapshot(&garbled, sim.content.clone()).is_err(), "a body this format does not parse is still refused");
        });
    }
}

#[cfg(test)]
#[path = "snapshot/personnel_tests.rs"]
mod personnel_tests;

#[cfg(test)]
#[path = "snapshot/unit_crew_tests.rs"]
mod unit_crew_tests;
