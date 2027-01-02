//! Test helper: a snapshot as its chain of records, so a test replaces ONE
//! record and re-joins the rest unchanged. Adding a record to the format is one
//! edit here ([`split`] and the index constants), not one per test file.

use super::*;

pub(super) const PERSONNEL: usize = 6;
pub(super) const CREW: usize = 7;
pub(super) const SUBSYSTEMS: usize = 10;
pub(super) const ATTACK: usize = 11;
pub(super) const WATCH: usize = 12;
pub(super) const SCRIPTED: usize = 13;
pub(super) const SWITCHES: usize = 14;
pub(super) const ATTRS: usize = 15;
pub(super) const APPEARANCE: usize = 16;
pub(super) const ADJUST: usize = 17;
pub(super) const RELATIONS: usize = 18;
pub(super) const COLONIES: usize = 19;
pub(super) const WARP: usize = 20;
pub(super) const TRANSPORTS: usize = 21;
pub(super) const RECREW: usize = 22;
pub(super) const ALERTS: usize = 23;
pub(super) const MISSION_SWITCHES: usize = 24;
pub(super) const REPAIRS: usize = 25;
pub(super) const RECYCLES: usize = 26;
pub(super) const NEBULA_SHIELDS: usize = 27;
/// Number of segments [`split`] returns, including the header and the fingerprint trailer.
pub(crate) const LEN: usize = 153;
pub(super) const GROUPS: usize = 41;
pub(crate) const HOMEBOUND: usize = 128;
pub(super) const IDLE_SEATS: usize = 45;
pub(super) const REGION_STATES: usize = 46;
pub(super) const WORMHOLE_TRANSIT: usize = 47;
pub(super) const LATINUM_TRADED: usize = 48;
pub(super) const BELTS: usize = 49;
pub(crate) const DIRECTORS_CUT: usize = 34;
pub(crate) const MOVE_MODE: usize = 35;
pub(crate) const BEAMS: usize = 36;
pub(crate) const DYING: usize = 37;
pub(crate) const WARP_RAMP: usize = 38;
pub(crate) const WARP_ALLOWED: usize = 39;
pub(crate) const FLIGHTS: usize = 40;
pub(crate) const UPGRADED_ORDNANCE: usize = 42;
pub(crate) const ALERT_AIM: usize = 43;
pub(crate) const WORMHOLE_LINKS: usize = 44;
pub(crate) const REPAIR_MOTIONS: usize = 50;
pub(crate) const SCRIPT_PAUSE: usize = 52;
pub(crate) const RANKS: usize = 54;
pub(crate) const FLEET_OPS: usize = 55;
pub(crate) const FLEET_MATCH: usize = 56;
pub(crate) const AMMUNITION: usize = 57;
pub(crate) const WORMHOLE_DELETE: usize = 58;
pub(crate) const WORMHOLE_EXPIRY: usize = 59;
pub(crate) const WORMHOLE_STUFF: usize = 60;
pub(crate) const COLONY_FLIGHTS: usize = 61;
pub(crate) const FERENGI_POLICY: usize = 62;
pub(crate) const COLLECT_LATINUM: usize = 63;
pub(crate) const CAPTURE_FLAG: usize = 64;
pub(crate) const PLANET_MAJORITY: usize = 65;
pub(crate) const DEFEND_PLANET: usize = 66;
pub(crate) const ASSAULT: usize = 67;
pub(crate) const TRADE_DISPLAY: usize = 68;
pub(crate) const A1_DAMAGE_REMAINDERS: usize = 71;
pub(crate) const BLACK_HOLE_DRIFT: usize = 72;
pub(crate) const STOCK_MINE_FLIGHT: usize = 73;
pub(crate) const MISSILE_HEADING_Y: usize = 74;
pub(crate) const DILITHIUM_CAPS: usize = 75;
pub(crate) const A1_MANEUVERS: usize = 76;
pub(crate) const A1_BEAM_AIMS: usize = 77;
pub(crate) const A1_ALLIED_VICTORY: usize = 78;
pub(crate) const A1_HERO_FLAGS: usize = 79;
pub(crate) const A1_EXPLORATION: usize = 80;
pub(crate) const A1_FLIGHT: usize = 81;
pub(crate) const BORG_FLIGHT: usize = 85;
pub(crate) const NODE_POOLS: usize = 86;
pub(crate) const CRAFT_NAMES: usize = 87;
pub(crate) const FLEET_CLOAK: usize = 88;
pub(crate) const ATTITUDES: usize = 91;
pub(crate) const MINE_ARRAYS: usize = 92;
/// The first record of the development format; the numbered formats end before it.
pub(crate) const DEV_RECORDS: usize = 93;
pub(crate) const LAST_BENEFICIAL: usize = 113;
pub(crate) const RETREAT_SPOTS: usize = 135;
pub(crate) const FILED: usize = 139;
pub(crate) const OVER_STATIONS: usize = 140;
pub(crate) const ESCORTS_AHEAD: usize = 142;
pub(crate) const DEATH_RINGS: usize = 144;
pub(crate) const OVER: usize = 145;

fn cut<T: serde::de::DeserializeOwned>(rest: &mut &[u8], out: &mut Vec<Vec<u8>>) {
    let (_, tail): (T, _) = postcard::take_from_bytes(rest).expect("record parses");
    out.push(rest[..rest.len() - tail.len()].to_vec());
    *rest = tail;
}

/// The header, then each record's bytes in file order.
pub(crate) fn split(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut out = vec![bytes[..HEADER].to_vec()];
    let mut rest = &bytes[HEADER..];
    cut::<Provenance>(&mut rest, &mut out);
    cut::<Body>(&mut rest, &mut out);
    cut::<Option<(Vec3, Vec3)>>(&mut rest, &mut out);
    cut::<BoundaryRec>(&mut rest, &mut out);
    cut::<PerceptionRec>(&mut rest, &mut out);
    cut::<PersonnelRec>(&mut rest, &mut out);
    cut::<UnitCrewRec>(&mut rest, &mut out);
    cut::<StartEffectsRec>(&mut rest, &mut out);
    cut::<crate::autonomy::AutonomyWire>(&mut rest, &mut out);
    cut::<SubsystemsRec>(&mut rest, &mut out);
    cut::<AttackRec>(&mut rest, &mut out);
    cut::<WatchRec>(&mut rest, &mut out);
    cut::<ScriptedRec>(&mut rest, &mut out);
    cut::<SwitchesRec>(&mut rest, &mut out);
    cut::<crate::attrs::AttrsRec>(&mut rest, &mut out);
    cut::<AppearanceRec>(&mut rest, &mut out);
    cut::<AdjustRec>(&mut rest, &mut out);
    cut::<RelationsRec>(&mut rest, &mut out);
    cut::<crate::colony::ColoniesRec>(&mut rest, &mut out);
    cut::<WarpRec>(&mut rest, &mut out);
    cut::<crate::combat::boarding::TransportsRec>(&mut rest, &mut out);
    cut::<crate::recrew::RecrewRec>(&mut rest, &mut out);
    cut::<crate::alert::AlertRec>(&mut rest, &mut out);
    cut::<crate::mission_switches::SwitchesRec>(&mut rest, &mut out);
    cut::<crate::repair::RepairsRec>(&mut rest, &mut out);
    cut::<crate::economy::recycle::RecyclesRec>(&mut rest, &mut out);
    cut::<crate::nebula::NebulaShieldsRec>(&mut rest, &mut out);
    cut::<crate::replacement::Record>(&mut rest, &mut out);
    cut::<ZeroShieldHoldsRec>(&mut rest, &mut out);
    cut::<crate::production::research::ResearchRec>(&mut rest, &mut out);
    cut::<crate::economy::dock::DockRec>(&mut rest, &mut out);
    cut::<crate::production::officer_upgrades::OfficerUpgradeRec>(&mut rest, &mut out);
    cut::<crate::economy::trade::TradeRec>(&mut rest, &mut out);
    cut::<bool>(&mut rest, &mut out);
    cut::<MoveModeRec>(&mut rest, &mut out);
    cut::<BeamsRec>(&mut rest, &mut out);
    cut::<DyingRec>(&mut rest, &mut out);
    cut::<WarpRampRec>(&mut rest, &mut out);
    cut::<bool>(&mut rest, &mut out);
    cut::<FlightRec>(&mut rest, &mut out);
    cut::<crate::group::GroupsRec>(&mut rest, &mut out);
    cut::<u32>(&mut rest, &mut out);
    cut::<AlertAimRec>(&mut rest, &mut out);
    cut::<crate::wormholes::links::WormholeLinksRec>(&mut rest, &mut out);
    cut::<Vec<PlayerId>>(&mut rest, &mut out);
    cut::<crate::regions::state::RegionStatesRec>(&mut rest, &mut out);
    cut::<crate::wormholes::transit::TransitsRec>(&mut rest, &mut out);
    cut::<crate::economy::trade::LatinumTradedRec>(&mut rest, &mut out);
    cut::<crate::belts::BeltsRec>(&mut rest, &mut out);
    cut::<crate::repair::DockMotionsRec>(&mut rest, &mut out);
    cut::<CommandPolicyRec>(&mut rest, &mut out);
    cut::<(bool, u64, Vec<crate::command::Command>)>(&mut rest, &mut out);
    cut::<AlphaParityRec>(&mut rest, &mut out);
    cut::<crate::ranks::RankProgressRec>(&mut rest, &mut out);
    cut::<FleetOpsRec>(&mut rest, &mut out);
    cut::<crate::fleet_ops4::MatchState>(&mut rest, &mut out);
    cut::<crate::combat::ammunition::Record>(&mut rest, &mut out);
    cut::<Vec<EntityId>>(&mut rest, &mut out);
    cut::<Vec<EntityId>>(&mut rest, &mut out);
    cut::<Vec<crate::wormholes::transit::StuffedCraft>>(&mut rest, &mut out);
    cut::<crate::colony::Flights>(&mut rest, &mut out);
    cut::<crate::ferengi::Policy>(&mut rest, &mut out);
    cut::<Option<crate::victory::CollectLatinum>>(&mut rest, &mut out);
    cut::<Vec<crate::victory::capture_flag::Flag>>(&mut rest, &mut out);
    cut::<Option<crate::victory::PlanetMajority>>(&mut rest, &mut out);
    cut::<Vec<(PlayerId, Option<EntityId>)>>(&mut rest, &mut out);
    cut::<Option<crate::victory::Assault>>(&mut rest, &mut out);
    cut::<crate::economy::trade::TradeDisplayRec>(&mut rest, &mut out);
    cut::<Vec<String>>(&mut rest, &mut out);
    cut::<crate::specials::automatic::Record>(&mut rest, &mut out);
    cut::<Vec<(EntityId, Fixed)>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, Vec3)>>(&mut rest, &mut out);
    cut::<Vec<(u64, crate::specials::a1::MineMotion)>>(&mut rest, &mut out);
    cut::<Vec<(u32, Fixed)>>(&mut rest, &mut out);
    cut::<Vec<(PlayerId, Fixed)>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, crate::movement::directors_cut::Maneuver)>>(&mut rest, &mut out);
    cut::<Vec<(usize, crate::combat::a1_beam::BeamAim)>>(&mut rest, &mut out);
    cut::<Option<crate::victory::ArmadaOneVictory>>(&mut rest, &mut out);
    cut::<Vec<crate::a1_hero_flags::Flag>>(&mut rest, &mut out);
    cut::<(crate::orders::a1_scout::Exploration, bool)>(&mut rest, &mut out);
    cut::<Vec<(EntityId, crate::kinematics::a1::flight::Flight)>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, crate::orders::a1_special_attack::SpecialAttack)>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, u8)>>(&mut rest, &mut out);
    cut::<Vec<((EntityId, u8), [Fixed; 2])>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, crate::kinematics::borg::State)>>(&mut rest, &mut out);
    cut::<Vec<(u32, u8, i64)>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, crate::craft_names::CraftName)>>(&mut rest, &mut out);
    cut::<crate::specials::FleetCloakRows>(&mut rest, &mut out);
    cut::<crate::combat::weapons::HitLocationsRec>(&mut rest, &mut out);
    cut::<Vec<(u32, u16)>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, crate::kinematics::attitude::Attitude)>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, crate::mine_array::Mine)>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, Fixed)>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, bool)>>(&mut rest, &mut out);
    cut::<crate::mission_objects::ScriptObjectRows>(&mut rest, &mut out);
    cut::<Vec<(PlayerId, PlayerId, Fixed)>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, crate::craft_systems::Row)>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, u64)>>(&mut rest, &mut out);
    cut::<crate::script_draw::ScriptDrawRows>(&mut rest, &mut out);
    cut::<Vec<(EntityId, EntityId)>>(&mut rest, &mut out);
    cut::<crate::economy::PlanRows>(&mut rest, &mut out);
    cut::<Option<u16>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, bool)>>(&mut rest, &mut out);
    cut::<Vec<crate::economy::ShipAttackRow>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, crate::repair::dock::DockMotion)>>(&mut rest, &mut out);
    cut::<crate::combat::weapons::ShiftNodesRec>(&mut rest, &mut out);
    cut::<u16>(&mut rest, &mut out);
    cut::<Vec<crate::economy::BeamRow>>(&mut rest, &mut out);
    cut::<Vec<(PlayerId, i64)>>(&mut rest, &mut out);
    cut::<crate::combat::invalid_target::InvalidTargetRows>(&mut rest, &mut out);
    cut::<Vec<crate::specials::probe::Probe>>(&mut rest, &mut out);
    cut::<Vec<EntityId>>(&mut rest, &mut out);
    cut::<Vec<EntityId>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, u32, crate::command::Target)>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, crate::warp_in::Flight)>>(&mut rest, &mut out);
    cut::<sta_content::MapDepth>(&mut rest, &mut out);
    cut::<crate::ai_handicap::TimeRows>(&mut rest, &mut out);
    cut::<crate::ai_handicap::Rows>(&mut rest, &mut out);
    cut::<Option<u32>>(&mut rest, &mut out);
    cut::<std::collections::BTreeMap<EntityId, u64>>(&mut rest, &mut out);
    cut::<Vec<(PlayerId, Fixed)>>(&mut rest, &mut out);
    cut::<Vec<PlayerId>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, crate::movement::approach::FlyByRun)>>(&mut rest, &mut out);
    cut::<Vec<(EntityId, u32, Vec3)>>(&mut rest, &mut out);
    cut::<bool>(&mut rest, &mut out);
    cut::<crate::ferengi::SalvageRec>(&mut rest, &mut out);
    cut::<crate::ai_team::AiTeamRows>(&mut rest, &mut out);
    cut::<crate::ferengi::HomeboundRec>(&mut rest, &mut out);
    cut::<Vec<(PlayerId, Vec3)>>(&mut rest, &mut out);
    cut::<crate::threat_peak::Rows>(&mut rest, &mut out);
    cut::<Vec<PlayerId>>(&mut rest, &mut out);
    cut::<Vec<crate::specials::ArtilleryRound>>(&mut rest, &mut out);
    cut::<Vec<EntityId>>(&mut rest, &mut out);
    cut::<crate::replacement::orders::SavedOrders>(&mut rest, &mut out);
    cut::<Vec<(EntityId, crate::repair::retreat_spots::RetreatSpot)>>(&mut rest, &mut out);
    cut::<NextTickRec>(&mut rest, &mut out);
    cut::<Vec<(EntityId, sta_core::PlayerId)>>(&mut rest, &mut out);
    cut::<crate::specials::ordnance_effects::Rows>(&mut rest, &mut out);
    cut::<Vec<(sta_core::EntityId, Vec<sta_core::Vec3>)>>(&mut rest, &mut out);
    cut::<Vec<EntityId>>(&mut rest, &mut out);
    cut::<crate::ai_handicap::Levels>(&mut rest, &mut out);
    cut::<std::collections::BTreeMap<EntityId, EntityId>>(&mut rest, &mut out);
    cut::<crate::match_switches::MatchSwitches>(&mut rest, &mut out);
    cut::<crate::combat::death_rings::Rec>(&mut rest, &mut out);
    cut::<OverRec>(&mut rest, &mut out);
    cut::<crate::colony::last_race::Rows>(&mut rest, &mut out);
    cut::<crate::combat::difficulty::Rows>(&mut rest, &mut out);
    cut::<crate::combat::weapons::BanksRec>(&mut rest, &mut out);
    cut::<Vec<crate::specials::BioPulse>>(&mut rest, &mut out);
    cut::<crate::script_fields::Rec>(&mut rest, &mut out);
    cut::<Vec<crate::specials::PushWaveRow>>(&mut rest, &mut out);
    // The build fingerprint trailer of the development format: kept by `with`, dropped by `before`.
    assert_eq!(rest.len(), crate::fingerprint::LEN, "the chain ends with the build fingerprint");
    out.push(rest.to_vec());
    assert_eq!(out.len(), LEN);
    out
}

pub(super) fn join(segments: &[Vec<u8>]) -> Vec<u8> {
    segments.concat()
}

pub(crate) fn enc<T: Serialize>(record: &T) -> Vec<u8> {
    postcard::to_allocvec(record).unwrap()
}

/// `bytes` with record `index` replaced.
pub(crate) fn with(bytes: &[u8], index: usize, record: Vec<u8>) -> Vec<u8> {
    let mut segments = split(bytes);
    segments[index] = record;
    join(&segments)
}

/// `bytes` cut before record `index`.
pub(crate) fn before(bytes: &[u8], index: usize) -> Vec<u8> {
    join(&split(bytes)[..index])
}

/// `bytes` with `extra` after its last record, before the build fingerprint trailer: what a
/// decoder that stops early leaves over.
pub(crate) fn trailing(bytes: &[u8], extra: &[u8]) -> Vec<u8> {
    let mut segments = split(bytes);
    segments.insert(LEN - 1, extra.to_vec());
    join(&segments)
}

/// The same snapshot prefix written before the given record existed.
pub(crate) fn legacy(bytes: &[u8], index: usize, format: u16) -> Vec<u8> {
    let mut out = before(bytes, index);
    out[4..6].copy_from_slice(&format.to_le_bytes());
    out
}

/// The error text of a rejected load.
pub(crate) fn corrupt(bytes: &[u8], content: Option<Arc<ContentDb>>) -> String {
    match Sim::from_snapshot(bytes, content) {
        Err(SnapshotError::Corrupt(why)) => why,
        other => panic!("expected Corrupt, got {:?}", other.map(|_| "a sim")),
    }
}
