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

/// A ward can go after the scripted orders of the tick were stepped: a save before the next tick loads.
#[test]
fn a_save_right_after_the_ward_is_gone_loads_and_its_guard_stops() {
    let mut sim = guarded();
    let (guard, ward) = sim.scripted.guards()[0];
    assert!(sim.retire(ward));
    let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(back.digest(), sim.digest());
    assert!(sim.scripted.job(guard).is_none() && sim.unit(guard).unwrap().target.is_none());
    for _ in 0..3 {
        assert_eq!(crate::WorldSource::step(&mut back, &[]), crate::WorldSource::step(&mut sim, &[]));
    }
}

#[test]
fn map_light_switches_round_trip_and_can_be_cleared() {
    use crate::command::Edit;
    use crate::WorldSource;

    // Each game's mission call switches a map light (read from the executables, static).
    for profile in sta_content::Profile::ALL {
        let mut sim = approach_tests::sim(approach_tests::db(profile, None));
        let lamp = "test_lamp";
        let edit = |enabled| Command {
            player: PlayerId::SCRIPT,
            seq: 0,
            kind: CommandKind::Edit(Edit::A1MapLight { label: lamp.into(), enabled }),
        };
        sim.step(&[edit(false)]);
        assert_eq!(sim.view().disabled_map_lights, [lamp], "{profile:?}");
        let mut restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        assert_eq!(restored.view().disabled_map_lights, [lamp]);
        assert_eq!(restored.digest(), sim.digest());
        restored.step(&[edit(true)]);
        assert!(restored.view().disabled_map_lights.is_empty());
    }
}

#[test]
fn the_guard_rows_are_in_a_format_from_33_and_the_previous_formats_are_refused() {
    // Format 33 added the guard rows; LUA-41 followed with 34, SIM-46's transport attacks with 35,
    // SIM-40's repair queues with 36, SIM-41's repair-ship beams with 37, SIM-45's decommissions with 38,
    // SIM-75's nebula shields with 39, ReplaceWeapon with 40, shield zero holds with 41,
    // research pod links with 42, freighter docks with 43, and officer upgrades with 44.
    assert_eq!(FORMAT_VERSION, DEV_FORMAT);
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
fn stock_format_97_uses_the_pre_shield_hash() {
    use sta_content::{ContentDb, Profile, UnitDef, def::ShieldGeometry};

    for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
        let mut def = UnitDef::new("ship", "craft");
        def.stats.is_hero = Some(true);
        let build = |unit, features| ContentDb::builder().profile(profile).features(features).unit(unit).build().unwrap();
        let mut features = profile.features();
        features.ordnance_flight = profile == Profile::Sta2Classic;
        let old = approach_tests::sim(build(def.clone(), features));
        let mut bytes = chain::legacy(&old.snapshot(), chain::MISSILE_HEADING_Y, PRE_MINE_SHIELD_FORMAT);
        def.shield_geometry = Some(ShieldGeometry { centre: Vec3::ZERO, axes: Vec3::from_f32([5.0, 3.0, 8.0]) });
        let now = std::sync::Arc::new(build(def, profile.features()));
        assert_ne!(old.content().unwrap().hash(), now.hash());
        assert!(Sim::from_snapshot(&bytes, Some(now.clone())).is_ok());
        bytes[4..6].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
        crate::fingerprint::append(&mut bytes);
        assert!(matches!(Sim::from_snapshot(&bytes, Some(now)), Err(SnapshotError::ContentMismatch { .. })));
    }
}

#[test]
fn armada_one_format_100_loads_after_the_header_cap_is_digested() {
    use sta_content::{ContentDb, Profile, Rules};

    let content = |header| ContentDb::builder().profile(Profile::Sta1Classic).build().unwrap()
        .with_rules(Rules::from_header(header).0);
    let start = "int cfgStartingDilithium = 90;\nint cfgStartingCrew = 20;\n";
    let old = approach_tests::sim(content(start));
    let bytes = chain::legacy(&old.snapshot(), chain::DILITHIUM_CAPS, PRE_DILITHIUM_CAP_FORMAT);
    let now = std::sync::Arc::new(content(&format!("{start}int cfgMaxDilithium = 123;\n")));
    assert_ne!(old.content().unwrap().hash(), now.hash());
    let back = Sim::from_snapshot(&bytes, Some(now)).unwrap();
    assert!(back.seat_views().iter().all(|seat| seat.dilithium_cap == Some(Fixed::from_int(123))));
}

#[test]
fn a_guard_row_survives_and_an_unknown_tag_or_a_cut_file_is_a_load_error() {
    let sim = guarded();
    let bytes = sim.snapshot();
    let back = Sim::from_snapshot(&bytes, sim.content.clone()).unwrap();
    assert_eq!(back.snapshot(), bytes, "save, load, save");
    let before_trade_display = chain::legacy(&bytes, chain::TRADE_DISPLAY, PRE_TRADE_DISPLAY_FORMAT);
    assert_eq!(Sim::from_snapshot(&before_trade_display, sim.content.clone()).unwrap().snapshot(), bytes);
    let before_assault = chain::legacy(&bytes, chain::ASSAULT, PRE_ASSAULT_FORMAT);
    assert_eq!(Sim::from_snapshot(&before_assault, sim.content.clone()).unwrap().snapshot(), bytes);
    let before_defend_planet = chain::legacy(&bytes, chain::DEFEND_PLANET, PRE_DEFEND_PLANET_FORMAT);
    assert_eq!(Sim::from_snapshot(&before_defend_planet, sim.content.clone()).unwrap().snapshot(), bytes);
    let before_planet_majority = chain::legacy(&bytes, chain::PLANET_MAJORITY, PRE_PLANET_MAJORITY_FORMAT);
    assert_eq!(Sim::from_snapshot(&before_planet_majority, sim.content.clone()).unwrap().snapshot(), bytes);
    let before_capture_flag = chain::legacy(&bytes, chain::CAPTURE_FLAG, PRE_CAPTURE_FLAG_FORMAT);
    assert_eq!(Sim::from_snapshot(&before_capture_flag, sim.content.clone()).unwrap().snapshot(), bytes);
    let before_collect_latinum = chain::legacy(&bytes, chain::COLLECT_LATINUM, PRE_COLLECT_LATINUM_FORMAT);
    assert_eq!(Sim::from_snapshot(&before_collect_latinum, sim.content.clone()).unwrap().snapshot(), bytes);
    let before_ferengi_policy = chain::legacy(&bytes, chain::FERENGI_POLICY, PRE_FERENGI_POLICY_FORMAT);
    assert_eq!(Sim::from_snapshot(&before_ferengi_policy, sim.content.clone()).unwrap().snapshot(), bytes);
    let before_colony_flights = chain::legacy(&bytes, chain::COLONY_FLIGHTS, PRE_COLONY_FLIGHT_FORMAT);
    assert_eq!(Sim::from_snapshot(&before_colony_flights, sim.content.clone()).unwrap().snapshot(), bytes);
    let before_wormhole_stuff = chain::legacy(&bytes, chain::WORMHOLE_STUFF, PRE_WORMHOLE_STUFF_FORMAT);
    assert_eq!(Sim::from_snapshot(&before_wormhole_stuff, sim.content.clone()).unwrap().snapshot(), bytes);
    let before_wormhole_expiry = chain::legacy(&bytes, chain::WORMHOLE_EXPIRY, PRE_WORMHOLE_EXPIRY_FORMAT);
    assert_eq!(Sim::from_snapshot(&before_wormhole_expiry, sim.content.clone()).unwrap().snapshot(), bytes);
    let before_wormhole_delete = chain::legacy(&bytes, chain::WORMHOLE_DELETE, PRE_WORMHOLE_DELETE_FORMAT);
    assert_eq!(Sim::from_snapshot(&before_wormhole_delete, sim.content.clone()).unwrap().snapshot(), bytes);
    let before_ammunition = chain::legacy(&bytes, chain::AMMUNITION, PRE_AMMUNITION_FORMAT);
    assert_eq!(Sim::from_snapshot(&before_ammunition, sim.content.clone()).unwrap().snapshot(), bytes);
    let before_match = chain::legacy(&bytes, chain::FLEET_MATCH, PRE_FLEET_MATCH_FORMAT);
    assert_eq!(Sim::from_snapshot(&before_match, sim.content.clone()).unwrap().snapshot(), bytes);
    let before_fleet_ops = chain::legacy(&bytes, chain::FLEET_OPS, PRE_FLEET_OPS_STATE_FORMAT);
    let migrated = Sim::from_snapshot(&before_fleet_ops, sim.content.clone()).unwrap();
    assert_eq!(migrated.snapshot(), bytes);
    for (record, format) in [
        (chain::REPAIR_MOTIONS, PRE_PARITY_FORMAT),
        (chain::BELTS, PRE_ASTEROID_BELTS_FORMAT),
        (chain::LATINUM_TRADED, PRE_LATINUM_TRADED_FORMAT),
        (chain::WORMHOLE_TRANSIT, PRE_WORMHOLE_TRANSIT_FORMAT),
        (chain::REGION_STATES, PRE_REGION_STATE_FORMAT),
        (chain::IDLE_SEATS, PRE_IDLE_SEATS_FORMAT),
        (chain::WORMHOLE_LINKS, PRE_WORMHOLE_LINKS_FORMAT),
        (chain::ALERT_AIM, PRE_ALERT_AIM_FORMAT),
        (chain::UPGRADED_ORDNANCE, PRE_STOCK_SPECIALS_FORMAT),
        (chain::GROUPS, PRE_GROUPS_FORMAT),
        (chain::FLIGHTS, PRE_FLIGHT_FORMAT),
        (chain::WARP_ALLOWED, PRE_WARP_OPTION_FORMAT),
        (chain::WARP_RAMP, PRE_WARP_RAMP_FORMAT),
        (chain::DYING, PRE_DYING_FORMAT),
        (chain::BEAMS, PRE_BEAMS_FORMAT),
        (chain::MOVE_MODE, PRE_MOVE_MODE_FORMAT),
        (chain::DIRECTORS_CUT, PRE_DIRECTORS_CUT_FORMAT),
    ] {
        let old = chain::legacy(&bytes, record, format);
        let mut loaded = Sim::from_snapshot(&old, sim.content.clone()).unwrap();
        if format <= PRE_IDLE_SEATS_FORMAT {
            assert!(loaded.idle_seats.is_empty());
            loaded.idle_seats.clone_from(&sim.idle_seats);
        }
        assert_eq!(loaded.snapshot(), bytes, "snapshot format {format}");
    }
    // The guard's job tag comes right before its ward and station offset at the end of the
    // scripted record (#2233 added the offset to the variant and kept its tag); an unknown tag
    // is what a build without guards would meet.
    let rows = sim.scripted.to_rows();
    let Some((_, crate::orders::Job::Guard { ward, offset })) = rows.last().cloned() else { panic!("no guard row") };
    assert_ne!(offset, Vec3::ZERO, "the offset is stored");
    let back_rows = back.scripted.to_rows();
    assert!(matches!(back_rows.last(), Some((_, crate::orders::Job::Guard { offset: o, .. })) if *o == offset), "the offset survives");
    let record = chain::enc(&ScriptedRec { version: 1, rows });
    let mut forged = record.clone();
    let tag = forged.len() - chain::enc(&(ward, offset)).len() - 1;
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
        script_fleet: false,
        files: Vec::new(),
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
fn forged_points_in_a_file_are_refused() {
    let sim = guarded();
    let (bytes, content) = (sim.snapshot(), sim.content.clone());
    let ids: Vec<EntityId> = sim.units.iter().map(|u| u.id).collect();
    let with = |rows: Vec<(EntityId, Vec<Vec3>)>| chain::with(&bytes, chain::FILED, chain::enc(&rows));
    let some = vec![Vec3::ZERO];
    assert!(Sim::from_snapshot(&with(vec![(ids[0], some.clone()), (ids[1], some.clone())]), content.clone()).is_ok());
    for (why, rows) in [
        ("no craft", vec![(EntityId(u32::MAX), some.clone())]),
        ("no points", vec![(ids[0], Vec::new())]),
        ("out of order", vec![(ids[1], some.clone()), (ids[0], some)]),
    ] {
        assert!(!chain::corrupt(&with(rows), content.clone()).is_empty(), "{why}");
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
    let mut v60 = chain::legacy(&sim.snapshot(), chain::GROUPS, PRE_FOLLOWER_STATE_FORMAT);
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

#[test]
fn saves_older_than_the_command_policy_entries_load_on_content_that_now_has_them() {
    // Content built the same way, with or without a unit that opts out of the combat patterns.
    let content = |attack_modes_off: bool| {
        let base = sta_content::fake::db();
        let mut builder = sta_content::ContentDb::builder();
        for weapon in base.weapons() {
            builder = builder.weapon(weapon.clone());
        }
        for unit in base.units() {
            let mut unit = unit.clone();
            unit.attack_modes_off = attack_modes_off && unit.odf == "fx_cruiser";
            builder = builder.unit(unit);
        }
        std::sync::Arc::new(builder.build().unwrap())
    };
    let (before, after) = (content(false), content(true));
    assert_ne!(before.hash(), after.hash(), "the opt-out is digested");
    let sim = Sim::from_setup(&crate::setup::GameSetup {
        seed: 3,
        map: std::sync::Arc::new(sta_content::MapDef::empty()),
        content: before,
        players: Vec::new(),
        options: Default::default(),
    });
    let bytes = sim.snapshot();
    for (record, format) in [(chain::REPAIR_MOTIONS, PRE_PARITY_FORMAT), (chain::BELTS, PRE_ASTEROID_BELTS_FORMAT)] {
        let old = chain::legacy(&bytes, record, format);
        Sim::from_snapshot(&old, Some(after.clone())).unwrap_or_else(|e| panic!("format {format}: {e:?}"));
    }
    assert!(matches!(Sim::from_snapshot(&bytes, Some(after)), Err(SnapshotError::ContentMismatch { .. })));
}
