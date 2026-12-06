//! The move mode of `Order::Move` (SIM-76, ADR 0011 G4): the order carries it,
//! the group record keeps each group's resolved mode, and the mode survives
//! snapshots, replays and the wire encoding. Nothing steers by it yet (SIM-77
//! and SIM-79 read it), so a run with either mode moves identically while
//! hashing the mode in simulation state.
//!
//! Authored data only: the fake content with its authored formations
//! (`sta_content::fake::db_with_formations`) and synthetic maps. No game files
//! are read. Evidence for the two modes themselves: read from the executable,
//! static, not measured (TOOL-26).

use std::sync::Arc;

use sta_content::{ContentDb, GroupRules, MapDef, Profile};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, MoveMode, Order};
use sta_sim::replay::{Recorder, Replay};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::snapshot::SnapshotError;
use sta_sim::{Sim, WorldSource};

#[path = "fixtures/empty_snapshot_sections.rs"]
mod empty_snapshot_sections;
use empty_snapshot_sections::{FROM_EMPTY_MOVE_MODE_TO_FORMAT_59, before_move_mode};

fn content() -> Arc<ContentDb> {
    Arc::new(sta_content::fake::db_with_formations())
}

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

fn seat(id: u8) -> PlayerSetup {
    PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human }
}

fn setup(map: MapDef) -> GameSetup {
    GameSetup { seed: 5, map: Arc::new(map), content: content(), players: vec![seat(0), seat(1)], options: GameOptions::default() }
}

/// An empty map with four cruisers of the first seat.
fn fleet() -> (Sim, [EntityId; 4]) {
    let mut sim = Sim::from_setup(&setup(MapDef::empty()));
    let key = sim.content().expect("content").key("fx_cruiser").expect("authored unit");
    let ids = [0, 200, 400, 600].map(|x| {
        sim.spawn_def(key, PlayerId(0), v(x, 0), (Fixed::ZERO, Fixed::ONE)).expect("spawns")
    });
    (sim, ids)
}

fn go(seq: u32, units: &[EntityId], to: Vec3, queue: bool, mode: Option<MoveMode>) -> Command {
    Command { player: PlayerId(0), seq, kind: CommandKind::Order(Order::Move { units: units.to_vec(), to, queue, mode }) }
}

fn modes(sim: &Sim) -> Vec<(EntityId, MoveMode)> {
    sim.view().attrs.move_modes.clone()
}

fn run(sim: &mut Sim, ticks: u32) {
    for _ in 0..ticks {
        sim.step(&[]);
    }
}

#[test]
fn group_moves_record_each_mode_and_stop_clears_it() {
    let (mut sim, [a, b, c, d]) = fleet();
    let rules = sim.content().unwrap().group_rules();
    // Two groups: one explicitly in Formation, one explicitly in Group.
    sim.step(&[
        go(0, &[a, b], v(3000, 0), false, Some(MoveMode::Formation)),
        go(1, &[c, d], v(3000, 600), false, Some(MoveMode::Group)),
    ]);
    assert_eq!(
        modes(&sim),
        vec![(a, MoveMode::Formation), (b, MoveMode::Formation), (c, MoveMode::Group), (d, MoveMode::Group)],
    );
    assert_eq!(sim.move_mode(a), Some(MoveMode::Formation));
    assert_eq!(sim.move_mode(c), Some(MoveMode::Group));

    // A new group move with `mode: None` resolves to the content's default.
    sim.step(&[go(2, &[c, d], v(-3000, 0), false, None)]);
    let default = MoveMode::resolve(None, &rules);
    assert_eq!(sim.move_mode(c), Some(default));
    assert_eq!(sim.move_mode(d), Some(default));

    // A craft ordered alone leaves its group and gets no group (G1).
    sim.step(&[go(3, &[a], v(0, 3000), false, Some(MoveMode::Group))]);
    assert!(sim.group_of(a).is_none());
    assert_eq!(sim.move_mode(a), Some(default));

    // Stop removes all members from their groups and leaves them idle.
    sim.step(&[Command { player: PlayerId(0), seq: 4, kind: CommandKind::Order(Order::Stop { units: vec![a, b, c, d] }) }]);
    assert!(modes(&sim).is_empty());
    assert!(sim.groups().is_empty());
    assert_eq!(sim.move_mode(a), None);
}

#[test]
fn a_unit_that_is_gone_leaves_no_row() {
    let (mut sim, [a, b, _, _]) = fleet();
    sim.step(&[go(0, &[a, b], v(3000, 0), false, Some(MoveMode::Formation))]);
    assert_eq!(modes(&sim).len(), 2);
    assert!(sim.despawn(a, None));
    sim.step(&[]);
    assert_eq!(modes(&sim), vec![(b, MoveMode::Formation)]);
}

#[test]
fn a_named_mode_changes_no_movement_only_the_digest() {
    let moves = |mode| {
        let (mut sim, [a, b, c, _]) = fleet();
        sim.step(&[go(0, &[a, b, c], v(2500, 600), false, mode)]);
        run(&mut sim, 240);
        let at: Vec<_> = sim.view().units.iter().map(|u| (u.id, u.pos, u.speed)).collect();
        (at, sim.digest())
    };
    let (plain, plain_digest) = moves(None);
    let (formation, formation_digest) = moves(Some(MoveMode::Formation));
    let (group, group_digest) = moves(Some(MoveMode::Group));
    // In SIM-77, `MoveMode::Formation` (default on Native) steers followers relative
    // to the leader, while `MoveMode::Group` keeps independent targets until SIM-79.
    assert_eq!(plain, formation, "absent mode resolves to Formation on Native defaults");
    assert_ne!(formation, group, "SIM-77 steers Formation followers relative to the leader");
    // `fake::db_with_formations` uses Native defaults (`default_to_formation_move == true`),
    // so `None` resolves identically to `Some(MoveMode::Formation)`.
    assert_eq!(plain_digest, formation_digest, "absent mode resolves to the content's default");
    assert_ne!(formation_digest, group_digest, "the resolved mode is state, so it is in the digest");
}

#[test]
fn the_modes_round_trip_through_a_snapshot_and_the_run_continues_on_the_same_digests() {
    let (mut sim, [a, b, c, d]) = fleet();
    sim.step(&[
        go(0, &[a, b], v(3000, 0), false, Some(MoveMode::Formation)),
        go(1, &[c, d], v(3000, 600), false, Some(MoveMode::Group)),
        go(2, &[a, b], v(3000, 1200), true, Some(MoveMode::Formation)),
    ]);
    run(&mut sim, 30);
    let bytes = sim.snapshot();
    let mut back = Sim::from_snapshot(&bytes, sim.content().cloned()).expect("loads");
    assert_eq!(back.digest(), sim.digest());
    assert_eq!(modes(&back), modes(&sim));
    assert_eq!(
        modes(&back),
        vec![(a, MoveMode::Formation), (b, MoveMode::Formation), (c, MoveMode::Group), (d, MoveMode::Group)],
    );
    assert_eq!(back.snapshot(), bytes, "save, load, save");
    for tick in 0..120 {
        let (x, y) = (sim.step(&[]), back.step(&[]));
        assert_eq!(x.view.digest, y.view.digest, "tick {tick}");
    }
    assert_eq!(back.snapshot(), sim.snapshot());
}

#[test]
fn older_snapshots_load_with_every_order_on_the_content_default() {
    let (mut sim, [a, ..]) = fleet();
    sim.step(&[go(0, &[a], v(3000, 0), false, None)]);
    let bytes = sim.snapshot();
    // Format 51 lacks the move-mode, beams, dying, warp-ramp, warp-option, flights and groups records
    // the weapon-research cutoff, the alert fire targets, the wormhole links, the idle seats, the
    // region state, the wormhole transit, the latinum tally, the asteroid belts, the dock motions,
    // the command policy, the script pause and the records of formats 75 to 78 (2 + 2 + 2 + 2 + 1 +
    // 2 + 2 + 1 + 2 + 4 + 1 + 2 + 4 + 2 + 3 + 1 + 4 + 3 + 9 = 49 bytes when off or empty).
    let mut old = bytes[..bytes.len() - 49].to_vec();
    old[4..6].copy_from_slice(&sta_sim::snapshot::PRE_MOVE_MODE_FORMAT.to_le_bytes());
    let back = Sim::from_snapshot(&old, sim.content().cloned()).expect("the previous format loads");
    assert!(modes(&back).is_empty());
    assert_eq!(back.digest(), sim.digest());
    assert_eq!(back.snapshot(), bytes);
}

#[test]
fn a_mode_row_for_a_unit_that_does_not_exist_is_a_corrupt_snapshot() {
    let (sim, _) = fleet();
    let bytes = sim.snapshot();
    // In format 59, replace the empty move-mode record by one row for unit 999 (varint) with
    // mode `Group` (tag 1), followed by the empty beams, dying, warp-ramp, warp-option and flights records
    // (the current format's last 49 bytes: those records, the groups record, the weapon-research cutoff,
    // the alert fire targets, the wormhole links, the idle seats, the region state, the wormhole
    // transit, the latinum tally, the asteroid belts, the dock motions, the command policy, the script
    // pause and the records of formats 75 to 78).
    let mut forged = bytes[..bytes.len() - 49].to_vec();
    forged[4..6].copy_from_slice(&sta_sim::snapshot::PRE_GROUPS_FORMAT.to_le_bytes());
    forged.extend_from_slice(&[1, 1, 0xE7, 0x07, 1]);
    forged.extend_from_slice(&FROM_EMPTY_MOVE_MODE_TO_FORMAT_59[2..]);
    assert!(matches!(Sim::from_snapshot(&forged, sim.content().cloned()), Err(SnapshotError::Corrupt(why)) if why.contains("move mode unit")));
}

#[test]
fn the_default_mode_follows_the_profile_s_rule() {
    // Read from data per profile (`cfgDEFAULT_TO_FORMATION_MOVE`, `DEFAULT_TO_FORMATION_MOVE` in Armada I):
    // the profile defaults are CON-59's; the order's own mode always wins.
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::Sta1Classic] {
        let rules = GroupRules::defaults(profile);
        let default = MoveMode::resolve(None, &rules);
        assert_eq!(default == MoveMode::Formation, rules.default_to_formation_move, "{profile:?}");
        assert_eq!(MoveMode::resolve(Some(MoveMode::Group), &rules), MoveMode::Group);
        assert_eq!(MoveMode::resolve(Some(MoveMode::Formation), &rules), MoveMode::Formation);
    }
    assert_eq!(MoveMode::resolve(None, &GroupRules::defaults(Profile::Sta2Classic)), MoveMode::Formation);
    assert_eq!(MoveMode::resolve(None, &GroupRules::defaults(Profile::Fo3)), MoveMode::Group);
    assert_eq!(MoveMode::resolve(None, &GroupRules::defaults(Profile::Sta1Classic)), MoveMode::Group);
}

#[test]
fn the_wire_encoding_carries_the_mode_and_none_is_one_zero_byte() {
    let wire = |mode| {
        let c = go(7, &[EntityId(4)], v(1, 2), true, mode);
        let bytes = postcard::to_allocvec(&c).unwrap();
        assert_eq!(postcard::from_bytes::<Command>(&bytes).unwrap(), c);
        bytes
    };
    let none = wire(None);
    let formation = wire(Some(MoveMode::Formation));
    let group = wire(Some(MoveMode::Group));
    // The mode is the last field of the order: `None` is the byte 0, `Some(mode)` is 1 and the variant tag.
    assert_eq!(none.last(), Some(&0));
    assert_eq!(formation[formation.len() - 2..], [1, 0]);
    assert_eq!(group[group.len() - 2..], [1, 1]);
    assert_eq!(formation.len(), none.len() + 1);
    // The older tags keep their values: Move is still variant 0.
    assert_eq!(postcard::to_allocvec(&Order::move_to(vec![EntityId(1)], v(0, 0), false)).unwrap()[0], 0);
}

/// The offset of `needle` in `hay`, which must contain it once.
fn find(hay: &[u8], needle: &[u8]) -> usize {
    let at: Vec<usize> = hay.windows(needle.len()).enumerate().filter(|(_, w)| *w == needle).map(|(i, _)| i).collect();
    assert_eq!(at.len(), 1, "the command's bytes appear once");
    at[0]
}

#[test]
fn an_unknown_mode_value_is_refused_by_the_decoders() {
    // A command: the mode is the last two bytes, `Some` tag then the variant index.
    let c = go(7, &[EntityId(4)], v(1, 2), true, Some(MoveMode::Group));
    let bytes = postcard::to_allocvec(&c).unwrap();
    for (from_end, bad) in [(1, 2u8), (2, 2u8)] {
        let mut forged = bytes.clone();
        let at = forged.len() - from_end;
        forged[at] = bad;
        assert!(postcard::from_bytes::<Command>(&forged).is_err(), "byte {from_end} from the end set to {bad}");
    }
    // A snapshot record naming a mode that does not exist (format 59 move-mode slot).
    let (sim, _) = fleet();
    let snap = sim.snapshot();
    let mut forged = before_move_mode(&snap).to_vec();
    forged[4..6].copy_from_slice(&sta_sim::snapshot::PRE_GROUPS_FORMAT.to_le_bytes());
    forged.extend_from_slice(&[1, 1, 1, 2]);
    forged.extend_from_slice(&FROM_EMPTY_MOVE_MODE_TO_FORMAT_59[2..]);
    assert!(matches!(Sim::from_snapshot(&forged, sim.content().cloned()), Err(SnapshotError::Corrupt(_))));
    // A replay whose logged move order carries one.
    let mut rec = Recorder::with_interval(&setup(MapDef::empty()), 10);
    rec.step(&[go(0, &[EntityId(1)], v(5, 5), false, Some(MoveMode::Group))]);
    let replay = rec.finish();
    let command = postcard::to_allocvec(&replay.commands[0].command).unwrap();
    let mut file = replay.encode();
    assert!(Replay::decode(&file).is_ok());
    let end = find(&file, &command) + command.len() - 1;
    file[end] = 2;
    assert!(Replay::decode(&file).is_err());
}

#[test]
fn a_replay_with_named_modes_plays_back_to_the_same_digests() {
    let setup = self::setup(MapDef::empty());
    let mut rec = Recorder::with_interval(&setup, 10);
    // Two cruisers arrive by a mission's spawn edit, which is in the command log like any command.
    let cruiser = setup.content.key("fx_cruiser").expect("authored unit");
    let spawn = |seq, x| Command {
        player: PlayerId::SCRIPT,
        seq,
        kind: CommandKind::Edit(Edit::SpawnRequest { request: u64::from(seq), odf: cruiser, player: PlayerId(0), pos: v(x, 0), heading: (Fixed::ZERO, Fixed::ONE) }),
    };
    rec.step(&[spawn(0, 0), spawn(1, 300)]);
    rec.step(&[]);
    let mine: Vec<EntityId> = rec.sim().view().units.iter().filter(|u| u.owner == PlayerId(0)).map(|u| u.id).collect();
    assert_eq!(mine.len(), 2);
    // Target far enough (3000) and run 30 ticks so the group has not yet dissolved under G10.
    rec.step(&[go(0, &mine, v(3000, 400), false, Some(MoveMode::Group))]);
    rec.step(&[go(1, &mine, v(-300, 100), true, Some(MoveMode::Formation))]);
    for _ in 0..30 {
        rec.step(&[]);
    }
    let expected = modes(rec.sim());
    assert!(!expected.is_empty(), "some unit took the move");
    let replay = Replay::decode(&rec.finish().encode()).expect("decodes");
    let played = replay.play(setup.content.clone()).expect("every recorded digest matches");
    assert_eq!(modes(&played), expected);
}

#[test]
fn replay_formats_before_the_mode_are_refused() {
    let setup = setup(MapDef::empty());
    let replay = Recorder::with_interval(&setup, 10).finish();
    for old in [6u16, 7] {
        let mut bytes = replay.encode();
        bytes[4..6].copy_from_slice(&old.to_le_bytes());
        assert!(Replay::decode(&bytes).is_err(), "format {old}");
    }
}
