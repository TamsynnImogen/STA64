//! LUA-39: format 33 carries guard rows in the scripted-order record; the previous formats
//! are refused and a forged or unknown-tag row is a load error.

use super::*;
use crate::command::{Command, CommandKind, Order};
use crate::movement::approach_tests;
use sta_core::{Fixed, PlayerId, Vec3};

fn guarded() -> Sim {
    let mut sim = approach_tests::sim(approach_tests::db(sta_content::Profile::Sta2Classic, Some(1100)));
    let db = sim.content.clone().unwrap();
    let at = |x: i32| Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO };
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let ward = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(1), at(0), ahead).unwrap();
    let guard = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), at(250), ahead).unwrap();
    let cmd = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Guard { units: vec![guard], ward }) };
    crate::WorldSource::step(&mut sim, &[cmd]);
    assert!(matches!(sim.scripted.job(guard), Some(crate::orders::Job::Guard { .. })));
    sim
}

#[test]
fn the_guard_rows_are_in_a_format_from_33_and_the_previous_formats_are_refused() {
    // Format 33 added the guard rows; LUA-41 followed with 34, SIM-46's transport attacks with 35,
    // SIM-40's repair queues with 36, SIM-41's repair-ship beams with 37, SIM-45's decommissions with 38,
    // SIM-75's nebula shields with 39, ReplaceWeapon with 40, shield zero holds with 41,
    // research pod links with 42, freighter docks with 43, and officer upgrades with 44.
    assert_eq!(FORMAT_VERSION, 72);
    let sim = guarded();
    let bytes = sim.snapshot();
    assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), FORMAT_VERSION);
    for old in 31u16..PRE_DIRECTORS_CUT_FORMAT {
        let mut stale = bytes.clone();
        stale[4..6].copy_from_slice(&old.to_le_bytes());
        assert!(matches!(Sim::from_snapshot(&stale, sim.content.clone()), Err(SnapshotError::FormatVersion { found }) if found == old));
    }
}

#[test]
fn a_guard_row_survives_and_an_unknown_tag_or_a_cut_file_is_a_load_error() {
    let sim = guarded();
    let bytes = sim.snapshot();
    let back = Sim::from_snapshot(&bytes, sim.content.clone()).unwrap();
    assert_eq!(back.snapshot(), bytes, "save, load, save");
    // Format 71 is the same record chain before the asteroid belts (three bytes: version 1, no paths,
    // no belts).
    let old = without_belts(&bytes);
    assert_eq!(old.len() + 3, bytes.len());
    assert_eq!(Sim::from_snapshot(&old, sim.content.clone()).unwrap().snapshot(), bytes);
    // Format 69 is the same record chain before the latinum tally (two bytes: version 1, no rows).
    let mut parts = chain_parts(&bytes);
    parts.truncate(super::chain::LATINUM_TRADED);
    let mut old = parts.concat();
    old[4..6].copy_from_slice(&PRE_LATINUM_TRADED_FORMAT.to_le_bytes());
    assert_eq!(Sim::from_snapshot(&old, sim.content.clone()).unwrap().snapshot(), bytes);
    // Format 66 also lacks the wormhole transit before that (four bytes: version 1, no gates,
    // none sent, none in a queue).
    let mut parts = chain_parts(&bytes);
    parts.truncate(super::chain::WORMHOLE_TRANSIT);
    old = parts.concat();
    old[4..6].copy_from_slice(&PRE_WORMHOLE_TRANSIT_FORMAT.to_le_bytes());
    assert_eq!(Sim::from_snapshot(&old, sim.content.clone()).unwrap().snapshot(), bytes);
    // Format 65 also lacks the region state before that (two bytes: version 1, no rows).
    old = without_region_states(&bytes);
    assert_eq!(old[4..6], PRE_REGION_STATE_FORMAT.to_le_bytes());
    assert_eq!(Sim::from_snapshot(&old, sim.content.clone()).unwrap().snapshot(), bytes);
    // Format 64 is the same record chain before the idle seats; the older formats below lack
    // them too, so a load of one is given the seats back before it is written again.
    let idle = idle_seats_tail(&bytes);
    let base = &bytes[..bytes.len() - idle];
    let reload = |old: &[u8]| {
        let mut back = Sim::from_snapshot(old, sim.content.clone()).unwrap();
        back.idle_seats.clone_from(&sim.idle_seats);
        back
    };
    old = base.to_vec();
    old[4..6].copy_from_slice(&PRE_IDLE_SEATS_FORMAT.to_le_bytes());
    assert_eq!(reload(&old).snapshot(), bytes);
    // Format 63 is the same record chain before the wormhole links (four bytes: version 1, no
    // gates, none waiting, no travel switch); format 62 also lacks the alert fire targets before
    // that (two bytes: version 1, no rows); format 61 also lacks the weapon-research cutoff before that (one byte: no
    // projectile launched before the format); format 59 also lacks the groups record before it
    // (two bytes: version 1, no groups); format 58 also lacks the torpedo flights record before
    // that (two bytes, no rows); format 56 also lacks the warp option before that (one byte);
    // format 54 also lacks the warp ramp record before that (two bytes, no rows); format 53 also
    // lacks the dying record before that (two bytes, no rows); format 52 also lacks the beams
    // record before that (two bytes, no rows); format 51 also lacks the move-mode record before
    // that (two bytes, no rows); format 50 also lacks the Director's Cut field before that (one
    // byte).
    let mut old = base[..base.len() - 4].to_vec();
    old[4..6].copy_from_slice(&PRE_WORMHOLE_LINKS_FORMAT.to_le_bytes());
    assert_eq!(reload(&old).snapshot(), bytes);
    let mut old = base[..base.len() - 6].to_vec();
    old[4..6].copy_from_slice(&PRE_ALERT_AIM_FORMAT.to_le_bytes());
    assert_eq!(reload(&old).snapshot(), bytes);
    let mut old = base[..base.len() - 7].to_vec();
    old[4..6].copy_from_slice(&PRE_STOCK_SPECIALS_FORMAT.to_le_bytes());
    assert_eq!(reload(&old).snapshot(), bytes);
    let mut old = base[..base.len() - 9].to_vec();
    old[4..6].copy_from_slice(&PRE_GROUPS_FORMAT.to_le_bytes());
    assert_eq!(reload(&old).snapshot(), bytes);
    let mut old = base[..base.len() - 11].to_vec();
    old[4..6].copy_from_slice(&PRE_FLIGHT_FORMAT.to_le_bytes());
    assert_eq!(reload(&old).snapshot(), bytes);
    let mut old = base[..base.len() - 12].to_vec();
    old[4..6].copy_from_slice(&PRE_WARP_OPTION_FORMAT.to_le_bytes());
    assert_eq!(reload(&old).snapshot(), bytes);
    let mut old = base[..base.len() - 14].to_vec();
    old[4..6].copy_from_slice(&PRE_WARP_RAMP_FORMAT.to_le_bytes());
    assert_eq!(reload(&old).snapshot(), bytes);
    let mut old = base[..base.len() - 16].to_vec();
    old[4..6].copy_from_slice(&PRE_DYING_FORMAT.to_le_bytes());
    assert_eq!(reload(&old).snapshot(), bytes);
    let mut old = base[..base.len() - 18].to_vec();
    old[4..6].copy_from_slice(&PRE_BEAMS_FORMAT.to_le_bytes());
    assert_eq!(reload(&old).snapshot(), bytes);
    let mut old = base[..base.len() - 20].to_vec();
    old[4..6].copy_from_slice(&PRE_MOVE_MODE_FORMAT.to_le_bytes());
    assert_eq!(reload(&old).snapshot(), bytes);
    let mut old = base[..base.len() - 21].to_vec();
    old[4..6].copy_from_slice(&PRE_DIRECTORS_CUT_FORMAT.to_le_bytes());
    let previous = reload(&old);
    assert!(!previous.directors_cut);
    assert_eq!(previous.snapshot(), bytes);
    // The guard's job tag is the second byte from the end of the scripted record; an unknown tag
    // is what a build without guards would meet.
    let rows = sim.scripted.to_rows();
    let record = chain::enc(&ScriptedRec { version: 1, rows });
    let mut forged = record.clone();
    let tag = forged.len() - 2;
    assert_eq!(forged[tag], 6, "Job::Guard is the seventh variant, tag 6");
    forged[tag] = 7;
    let bad = chain::with(&bytes, chain::SCRIPTED, forged);
    assert!(!chain::corrupt(&bad, sim.content.clone()).is_empty());
    // Truncation anywhere is refused.
    for cut in [bytes.len() - 1, bytes.len() / 2, HEADER + 1] {
        assert!(Sim::from_snapshot(&bytes[..cut], sim.content.clone()).is_err(), "cut at {cut}");
    }
}

#[test]
fn forged_groups_records_are_refused_through_the_chain() {
    use crate::command::MoveMode;
    use crate::group::{BuiltInFormation, Group, GroupFormation, GroupId, GroupsRec, Member};
    let sim = guarded();
    let bytes = sim.snapshot();
    let content = sim.content.clone();
    let entities: Vec<EntityId> = sim.units.iter().map(|u| u.id).collect();
    let (a, b) = (entities[0], entities[1]);
    let base_group = |formation, members: Vec<Member>, leader| Group {
        id: GroupId(1),
        formation,
        leader,
        members,
        destination: Vec3::ZERO,
        mode: MoveMode::Formation,
        min_cruise_speed: Fixed::from_int(100),
        min_warp_speed: Fixed::ZERO,
    };
    let m = |entity, slot| Member {
        entity,
        slot,
        rank: i32::from(slot),
        offset: Vec3::ZERO,
        state: crate::group::FollowerState::default(),
    };
    let cases = [
        // Unknown content formation id (content here has no formation files).
        base_group(GroupFormation::Content(0), vec![m(a, 0), m(b, 1)], a),
        // BuiltIn formation without formation content.
        base_group(GroupFormation::BuiltIn(BuiltInFormation::Sheet), vec![m(a, 0), m(b, 1)], a),
        // Fallback kind beyond FORM_WEDGE.
        base_group(GroupFormation::Fallback(4), vec![m(a, 0), m(b, 1)], a),
        // Duplicate slot index inside one group.
        base_group(GroupFormation::Fallback(1), vec![m(a, 0), m(b, 0)], a),
        // Leader is not a member.
        base_group(GroupFormation::Fallback(1), vec![m(a, 0)], b),
        // Empty group.
        base_group(GroupFormation::Fallback(1), Vec::new(), a),
    ];
    for g in cases {
        let bad = chain::with(&bytes, chain::GROUPS, chain::enc(&GroupsRec { version: 2, groups: vec![g] }));
        assert!(!chain::corrupt(&bad, content.clone()).is_empty());
    }
}

#[test]
fn format_60_snapshot_upgrades_with_fresh_watches() {
    use sta_content::MapDef;
    use sta_core::TeamId;
    use crate::WorldSource;
    use crate::command::MoveMode;
    use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    let content = Arc::new(sta_content::fake::db_with_formations());
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 11,
        map: Arc::new(MapDef::empty()),
        content: content.clone(),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    });
    let key = content.key("fx_cruiser").unwrap();
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let a = sim.spawn_def(key, PlayerId(0), Vec3 { x: Fixed::from_int(-40), y: Fixed::ZERO, z: Fixed::ZERO }, ahead).unwrap();
    let b = sim.spawn_def(key, PlayerId(0), Vec3 { x: Fixed::from_int(40), y: Fixed::ZERO, z: Fixed::ZERO }, ahead).unwrap();
    sim.step(&[Command {
        player: PlayerId(0),
        seq: 0,
        kind: CommandKind::Order(Order::Move {
            units: vec![a, b],
            to: Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(3000) },
            queue: false,
            mode: Some(MoveMode::Formation),
        }),
    }]);
    // Format 61 is the current chain before the weapon-research cutoff (one byte: no projectile),
    // the alert fire targets (two bytes), the wormhole links (four bytes), the idle seats and the
    // records after them.
    let current = sim.snapshot();
    let bytes61 = &current[..current.len() - 7 - idle_seats_tail(&current)];
    let v2_len = sim.groups().to_v2_bytes_len();
    let mut v60 = bytes61[..bytes61.len() - v2_len].to_vec();
    v60[4..6].copy_from_slice(&crate::snapshot::PRE_FOLLOWER_STATE_FORMAT.to_le_bytes());
    v60.extend_from_slice(&sim.groups().to_v1_bytes());

    let mut loaded = Sim::from_snapshot(&v60, Some(content)).expect("format 60 loads");
    let g = loaded.group_of(a).expect("group preserved from format 60");
    assert_eq!(g.leader, a);
    for m in &g.members {
        assert_eq!(m.state, Default::default(), "format 60 gets fresh G6 watches");
    }
    for _ in 0..30 {
        loaded.step(&[]);
    }
}
