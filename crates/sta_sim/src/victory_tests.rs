//! Done-when for SIM-13: the last unit of a seat is killed, exactly one
//! `PlayerEliminated` comes out, on the tick of the `Destroyed`.

use crate::command::{Command, CommandKind, Edit, Order};
use crate::event::SimEvent;
use crate::setup::{ArmadaOneDiplomacy, Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::Relation;
use crate::{Sim, WorldSource};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use std::sync::Arc;

fn p(x: i32, z: i32) -> Vec3 {
    Vec3 {
        x: Fixed::from_int(x),
        y: Fixed::ZERO,
        z: Fixed::from_int(z),
    }
}

fn armada_one_setup(mode: ArmadaOneDiplomacy, teams: [u8; 4]) -> (GameSetup, [Command; 4]) {
    let mut craft = sta_content::UnitDef::new("ship", "craft");
    craft.hull = Fixed::from_int(100);
    let content = Arc::new(sta_content::ContentDb::builder().profile(sta_content::Profile::Sta1Classic)
        .unit(craft).build().unwrap());
    let spawn = [0, 1, 2, 3].map(|seat| Command {
        player: PlayerId::SCRIPT, seq: u32::from(seat),
        kind: CommandKind::Edit(Edit::Spawn { odf: content.key("ship").unwrap(), player: PlayerId(seat),
            pos: p(1000 * i32::from(seat), 2000), heading: (Fixed::ZERO, Fixed::ONE) }),
    });
    let cfg = GameSetup {
        seed: 7, content, map: Arc::new(sta_content::MapDef::empty()),
        players: teams.into_iter().enumerate().map(|(i, team)| PlayerSetup {
            id: PlayerId(i as u8), team: TeamId(team), race: String::new(),
            control: [Control::Human, Control::Remote, Control::Remote, Control::Idle][i].clone(),
        }).collect(),
        options: GameOptions { armada_one_diplomacy: Some(mode), ..GameOptions::default() },
    };
    (cfg, spawn)
}

fn player_order(player: u8, seq: u32, order: Order) -> Command {
    Command { player: PlayerId(player), seq, kind: CommandKind::Order(order) }
}

#[test]
fn armada_one_allied_victory_requires_mutual_alliance_and_each_survivors_consent() {
    let (cfg, spawn) = armada_one_setup(ArmadaOneDiplomacy::Alliances, [0, 1, 2, 3]);
    let mut replay = crate::replay::Recorder::with_interval(&cfg, 1);
    replay.step(&spawn);
    let order = |player, seq, to, relation| player_order(player, seq, Order::SetDiplomacy { to: PlayerId(to), relation });
    let opt = |player, seq, on| player_order(player, seq, Order::SetAlliedVictory(on));
    let foe = replay.sim().view().units.iter().find(|u| u.owner == PlayerId(2)).unwrap().id;
    let kill = |id| Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Kill(id)) };
    let first = replay.step(&[order(0, 1, 1, Relation::Ally), opt(0, 2, true), opt(3, 1, true), kill(foe)]);
    assert!(first.events.iter().any(|e| matches!(e, SimEvent::Rejected { player: PlayerId(3), .. })));
    assert_eq!(replay.sim().winners(), None);
    replay.step(&[opt(1, 1, true)]);
    assert_eq!(replay.sim().winners(), None, "consent alone leaves a unilateral alliance");
    replay.step(&[opt(1, 2, false), order(1, 3, 0, Relation::Ally)]);
    assert_eq!(replay.sim().winners(), None, "mutual alliance needs consent from both");

    let mut restored = Sim::from_snapshot(&replay.sim().snapshot(), Some(cfg.content.clone())).unwrap();
    let winner = replay.step(&[opt(1, 4, true)]).view;
    assert_eq!(winner, restored.step(&[opt(1, 4, true)]).view);
    assert_eq!(winner.armada_one_victory.unwrap().won(PlayerId(0)), Some(true));
    assert_eq!(winner.armada_one_victory.unwrap().won(PlayerId(2)), Some(false));
    let winners = Some(vec![PlayerId(0), PlayerId(1)]);
    assert_eq!(replay.sim().winners(), winners);
    replay.step(&[order(0, 5, 1, Relation::Enemy)]);
    assert_eq!(replay.sim().winners(), winners, "the first verdict is permanent");
    let replay = crate::replay::Replay::decode(&replay.finish().encode()).unwrap();
    assert_eq!(replay.play(cfg.content).unwrap().winners(), winners);
}

#[test]
fn armada_one_fixed_teams_cannot_opt_out_or_change_stance() {
    let (cfg, spawn) = armada_one_setup(ArmadaOneDiplomacy::Teams, [0, 0, 1, 1]);
    let mut sim = Sim::from_setup(&cfg);
    sim.step(&spawn);
    let foe = sim.view().units.iter().find(|u| u.owner == PlayerId(2)).unwrap().id;
    let result = sim.step(&[
        player_order(0, 1, Order::SetDiplomacy { to: PlayerId(1), relation: Relation::Enemy }),
        player_order(1, 1, Order::SetAlliedVictory(false)),
        Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Kill(foe)) },
    ]);
    assert_eq!(result.events.iter().filter(|e| matches!(e, SimEvent::Rejected { .. })).count(), 2);
    assert_eq!(sim.winners(), Some(vec![PlayerId(0), PlayerId(1)]));
    let prior = crate::snapshot::chain::legacy(&sim.snapshot(), crate::snapshot::chain::A1_ALLIED_VICTORY,
        crate::snapshot::PRE_A1_ALLIED_VICTORY_FORMAT);
    assert!(Sim::from_snapshot(&prior, Some(cfg.content)).unwrap().view().armada_one_victory.is_none());
}

#[test]
fn collect_latinum_counts_allied_stock_and_preserves_the_result() {
    let db = Arc::new(sta_content::ContentDb::builder()
        .profile(sta_content::Profile::Sta2Classic)
        .build()
        .unwrap());
    let goal = Fixed::from_int(1500);
    let setup = GameSetup {
        seed: 7,
        map: Arc::new(sta_content::MapDef {
            objective: sta_content::MapObjective::CollectLatinum { goal },
            ..sta_content::MapDef::empty()
        }),
        content: db.clone(),
        players: [(0, 1, Control::Human), (1, 1, Control::Remote), (2, 2, Control::Remote), (3, 2, Control::Idle)]
            .into_iter()
            .map(|(id, team, control)| PlayerSetup { id: PlayerId(id), team: TeamId(team), race: String::new(), control })
            .collect(),
        options: GameOptions::default(),
    };
    let stock = |player, amount| Command {
        player: PlayerId::BENCH,
        seq: player as u32,
        kind: CommandKind::Edit(Edit::Cargo(PlayerId(player), 1, Fixed::from_int(amount))),
    };
    let mut record = crate::replay::Recorder::with_interval(&setup, 1);
    record.step(&[stock(0, 700), stock(1, 799), stock(2, 900), stock(3, 1000)]);
    assert_eq!(record.sim().winners(), None, "idle stock does not count");
    let mut resumed = Sim::from_snapshot(&record.sim().snapshot(), Some(db.clone())).unwrap();
    let crossing = [stock(1, 800)];
    let view = record.step(&crossing).view;
    assert_eq!(view.digest, resumed.step(&crossing).view.digest);
    let winners = vec![PlayerId(0), PlayerId(1)];
    assert_eq!(view.collect_latinum.as_ref().unwrap().winners.as_ref(), Some(&winners));
    assert_eq!(record.sim().winners().as_ref(), Some(&winners));
    record.step(&[stock(0, 0), stock(2, 1500)]);
    assert_eq!(record.sim().winners().as_ref(), Some(&winners));
    let replay = crate::replay::Replay::decode(&record.finish().encode()).unwrap();
    assert_eq!(replay.play(db).unwrap().digest(), replay.digests.last().unwrap().1);
}

/// Seats `(player, team)`; P1's cruiser at (2000,2000), P2's frigate astern.
fn fixture(seats: &[(u8, u8)]) -> (Sim, EntityId, EntityId) {
    let db = sta_content::fake::db();
    let (cruiser, frigate) = (db.key("fx_cruiser").unwrap(), db.key("fx_frigate").unwrap());
    let setup = GameSetup {
        seed: 7,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::new(db),
        players: seats
            .iter()
            .map(|&(id, team)| PlayerSetup {
                id: PlayerId(id),
                team: TeamId(team),
                race: "fx".into(),
                control: Control::Idle,
            })
            .collect(),
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let a = sim
        .spawn_def(cruiser, PlayerId(1), p(2000, 2000), ahead)
        .unwrap();
    let t = sim
        .spawn_def(frigate, PlayerId(2), p(2000, 2350), ahead)
        .unwrap();
    for &(id, _) in seats.iter().filter(|s| s.0 > 2) {
        sim.spawn_def(frigate, PlayerId(id), p(6000, 6000), ahead)
            .unwrap();
    }
    (sim, a, t)
}

fn attack(a: EntityId, t: EntityId) -> Vec<Command> {
    vec![Command {
        player: PlayerId(1),
        seq: 0,
        kind: CommandKind::Order(Order::Attack {
            units: vec![a],
            target: t,
        }),
    }]
}

/// Run well past the kill; returns `(destroyed tick, eliminations)`.
fn run(sim: &mut Sim, a: EntityId, t: EntityId, ticks: u64) -> (Option<u64>, Vec<(u64, PlayerId)>) {
    let (mut dead, mut elim) = (None, Vec::new());
    for tick in 0..ticks {
        let out = sim.step(&if tick == 0 { attack(a, t) } else { vec![] });
        for e in &out.events {
            match e {
                SimEvent::Destroyed { id, .. } if *id == t => dead = Some(tick),
                SimEvent::PlayerEliminated { player } => elim.push((tick, *player)),
                _ => {}
            }
        }
    }
    (dead, elim)
}

#[test]
fn last_unit_killed_eliminates_once() {
    let (mut sim, a, t) = fixture(&[(1, 1), (2, 2)]);
    assert_eq!(sim.winners(), None);
    let (dead, elim) = run(&mut sim, a, t, 1500);
    let dead = dead.expect("the frigate dies");
    assert_eq!(elim, vec![(dead, PlayerId(2))]);
    assert!(sim.is_eliminated(PlayerId(2)) && !sim.is_eliminated(PlayerId(1)));
    assert_eq!(sim.winners(), Some(vec![PlayerId(1)]));
    // Commands of the eliminated seat are rejected.
    let cmd = Command {
        player: PlayerId(2),
        seq: 1,
        kind: CommandKind::Order(Order::Stop { units: vec![] }),
    };
    let out = sim.step(&[cmd]);
    assert!(out.events.contains(&SimEvent::Rejected {
        player: PlayerId(2),
        seq: 1
    }));
    assert_eq!(crate::unit_status_tests::digest_before_crew(&sim), 0x8ed0_6fd5_65be_9495);
    assert_eq!(
        sim.digest(),
        0x1384_6e2a_d625_13f3,
        "digest after elimination"
    );
}

#[test]
fn ally_alive_means_game_continues_for_that_team_only() {
    // P1 and P3 allied against P2.
    let (mut sim, a, t) = fixture(&[(1, 1), (2, 2), (3, 1)]);
    let (_, elim) = run(&mut sim, a, t, 1500);
    assert_eq!(elim.len(), 1);
    assert_eq!(sim.winners(), Some(vec![PlayerId(1), PlayerId(3)]));
}

#[test]
fn two_teams_left_is_not_over() {
    // P3 is a third party: killing P2 leaves teams 1 and 3.
    let (mut sim, a, t) = fixture(&[(1, 1), (2, 2), (3, 3)]);
    let (_, elim) = run(&mut sim, a, t, 1500);
    assert_eq!(elim.len(), 1);
    assert_eq!(sim.winners(), None);
}

#[test]
fn seat_with_a_surviving_unit_is_not_eliminated() {
    let (mut sim, a, t) = fixture(&[(1, 1), (2, 2)]);
    let frigate = sim.unit(t).unwrap().def;
    sim.spawn_def(
        frigate,
        PlayerId(2),
        p(6000, 6000),
        (Fixed::ZERO, Fixed::ONE),
    )
    .unwrap();
    let (dead, elim) = run(&mut sim, a, t, 1500);
    assert!(dead.is_some());
    assert!(elim.is_empty());
    assert_eq!(sim.winners(), None);
}

/// A station under construction is no craft yet: it keeps nobody in the match.
#[test]
fn seat_with_only_a_construction_site_left_is_eliminated() {
    let (mut sim, a, t) = fixture(&[(1, 1), (2, 2)]);
    let station = sim.content().unwrap().key("fx_station").unwrap();
    let site = sim.spawn_def(station, PlayerId(2), p(6000, 6000), (Fixed::ZERO, Fixed::ONE)).unwrap();
    sim.units.get_mut(site).unwrap().progress = Some(Fixed::from_f64(0.5));
    let (dead, elim) = run(&mut sim, a, t, 1500);
    assert_eq!(elim, vec![(dead.expect("the frigate dies"), PlayerId(2))]);
}

#[test]
fn rec_round_trips() {
    let (mut sim, a, t) = fixture(&[(1, 1), (2, 2)]);
    run(&mut sim, a, t, 1500);
    let r = sim.objectives.seats.to_rec();
    assert_eq!(r.eliminated, vec![2]);
    assert_eq!(
        super::Victory::from_rec(&r).eliminated(),
        sim.objectives.seats.eliminated()
    );
}

#[test]
fn the_view_shows_who_is_eliminated() {
    let (mut sim, a, t) = fixture(&[(1, 1), (2, 2)]);
    run(&mut sim, a, t, 1500);
    let view = sim.step(&[]).view;
    let flags: Vec<_> = view.players.iter().map(|p| (p.id, p.eliminated)).collect();
    assert_eq!(flags, vec![(PlayerId(1), false), (PlayerId(2), true)]);
}

#[test]
fn mission_allies_on_different_teams_win_together_only_when_mutual() {
    use crate::command::Edit;
    use crate::view::Relation;
    let rel = |from: u8, to: u8| Command {
        player: PlayerId::SCRIPT,
        seq: 0,
        kind: CommandKind::Edit(Edit::SetRelation { from: PlayerId(from), to: PlayerId(to), relation: Relation::Ally }),
    };
    // Seats 1 and 3 are on different teams; P2 dies. One-sided Ally: no winners.
    let (mut sim, a, t) = fixture(&[(1, 1), (2, 2), (3, 3)]);
    sim.step(&[rel(1, 3)]);
    run(&mut sim, a, t, 1500);
    assert!(sim.is_eliminated(PlayerId(2)));
    assert_eq!(sim.winners(), None);
    sim.step(&[rel(3, 1)]);
    assert_eq!(sim.winners(), Some(vec![PlayerId(1), PlayerId(3)]));
}

use sta_content::Profile;

const ORIGINALS: [Profile; 5] =
    [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// Seats `(player, team)` with one crewed ship each, in seat order.
fn crewed(profile: Profile, seats: &[(u8, u8)]) -> (Sim, Vec<EntityId>) {
    let unit = |name, class| {
        let mut def = sta_content::UnitDef::new(name, class);
        def.hull = Fixed::from_int(100);
        def.crew = Fixed::from_int(20);
        def.maximum_crew = Some(def.crew);
        def
    };
    // Native has no derelicts of its own; a mount that turns crew losses on gives it some.
    let features = if profile == Profile::Native { Profile::Sta2Classic } else { profile }.features();
    let content = Arc::new(sta_content::ContentDb::builder().profile(profile).features(features)
        .unit(unit("ship", "craft")).unit(unit("base", "starbase")).build().unwrap());
    let key = content.key("ship").unwrap();
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 7, content, map: Arc::new(sta_content::MapDef::empty()),
        players: seats.iter().map(|&(id, team)| PlayerSetup {
            id: PlayerId(id), team: TeamId(team), race: String::new(), control: Control::Idle,
        }).collect(),
        options: GameOptions::default(),
    });
    let ships = seats.iter().map(|&(id, _)| {
        sim.spawn_def(key, PlayerId(id), p(4000 * i32::from(id), 2000), (Fixed::ZERO, Fixed::ONE)).unwrap()
    }).collect();
    (sim, ships)
}

/// Sets a unit's crew; the seats eliminated on that tick.
fn crew(sim: &mut Sim, id: EntityId, crew: i32) -> Vec<PlayerId> {
    let out = sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::UnitCrew(id, Fixed::from_int(crew))) }]);
    assert_eq!(sim.is_derelict(id), Some(crew == 0), "{:?}", sim.content.as_ref().unwrap().profile());
    out.events.iter().filter_map(|e| match e { SimEvent::PlayerEliminated { player } => Some(*player), _ => None }).collect()
}

#[test]
fn a_seat_left_with_derelicts_alone_loses_at_once_in_every_original() {
    for profile in ORIGINALS {
        let (mut sim, ships) = crewed(profile, &[(1, 1), (2, 2)]);
        let base = sim.content.as_ref().unwrap().key("base").unwrap();
        let base = sim.spawn_def(base, PlayerId(2), p(8000, 6000), (Fixed::ZERO, Fixed::ONE)).unwrap();
        assert!(crew(&mut sim, ships[1], 0).is_empty(), "{profile:?}: the station is crewed");
        for _ in 0..30 {
            sim.step(&[]);
        }
        assert_eq!(sim.winners(), None, "{profile:?}: a derelict and a crewed station stay in");
        assert_eq!(crew(&mut sim, base, 0), [PlayerId(2)], "{profile:?}: a derelict station does not count either");
        assert_eq!(sim.winners(), Some(vec![PlayerId(1)]), "{profile:?}");
    }
    let (mut sim, ships) = crewed(Profile::Native, &[(1, 1), (2, 2)]);
    assert!(crew(&mut sim, ships[1], 0).is_empty());
    assert_eq!(sim.winners(), None, "Native keeps its rule");
}

#[test]
fn a_seat_with_a_derelict_and_one_crewed_ship_stays_in() {
    for profile in ORIGINALS {
        let (mut sim, ships) = crewed(profile, &[(1, 1), (2, 2)]);
        let key = sim.unit(ships[1]).unwrap().def;
        let second = sim.spawn_def(key, PlayerId(2), p(8000, 6000), (Fixed::ZERO, Fixed::ONE)).unwrap();
        assert!(crew(&mut sim, ships[1], 0).is_empty());
        for _ in 0..30 {
            sim.step(&[]);
        }
        assert!(!sim.is_eliminated(PlayerId(2)) && sim.winners().is_none(), "{profile:?}");
        assert_eq!(crew(&mut sim, second, 0), [PlayerId(2)], "{profile:?}");
    }
}

/// While others still fight, a seat of derelicts is only left out: re-crewed, it counts again.
#[test]
fn a_re_crewed_derelict_brings_its_seat_back() {
    for profile in ORIGINALS {
        let (mut sim, ships) = crewed(profile, &[(1, 1), (2, 2), (3, 3)]);
        assert!(crew(&mut sim, ships[1], 0).is_empty(), "{profile:?}");
        let order = player_order(2, 1, Order::Stop { units: vec![ships[1]] });
        let refused = SimEvent::Rejected { player: PlayerId(2), seq: 1 };
        assert!(!sim.step(&[order]).events.contains(&refused), "{profile:?}: it keeps its orders");

        let mut back = sim.clone();
        assert!(crew(&mut back, ships[1], 10).is_empty());
        assert_eq!(crew(&mut back, ships[2], 0), [], "{profile:?}: two crewed seats left");
        assert_eq!(back.winners(), None);

        assert_eq!(crew(&mut sim, ships[2], 0), [PlayerId(2), PlayerId(3)], "{profile:?}: one crewed seat left");
        assert_eq!(sim.winners(), Some(vec![PlayerId(1)]));
        crew(&mut sim, ships[1], 10);
        assert_eq!(sim.winners(), Some(vec![PlayerId(1)]), "{profile:?}: the match stays over");
    }
}

#[test]
fn derelicts_end_no_mission_and_no_match_without_a_crewed_seat() {
    for profile in ORIGINALS {
        let (mut sim, ships) = crewed(profile, &[(1, 1), (2, 2)]);
        sim.scripted_mission = true;
        assert!(crew(&mut sim, ships[1], 0).is_empty(), "{profile:?}: the script decides");

        let (mut sim, ships) = crewed(profile, &[(1, 1), (2, 2)]);
        let both: Vec<_> = ships.iter().enumerate().map(|(i, &id)| Command {
            player: PlayerId::SCRIPT, seq: i as u32, kind: CommandKind::Edit(Edit::UnitCrew(id, Fixed::ZERO)),
        }).collect();
        sim.step(&both);
        assert_eq!(sim.winners(), None, "{profile:?}: nobody has won");
        assert!(sim.objectives.seats.eliminated().is_empty());
    }
}

/// A result still warping in has no side: it does not keep its seat in, and does not end it either.
#[test]
fn a_seat_with_only_a_result_warping_in_is_left_out_until_it_arrives() {
    use crate::warp_in::{Flight, Phase, WarpIns};
    let warping = |seats: &[(u8, u8)]| {
        let (mut sim, ships) = crewed(Profile::Fo4, seats);
        let key = sim.unit(ships[0]).unwrap().def;
        let result = sim.spawn_def(key, crate::world::NEUTRAL, p(-9000, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let flight = Flight { owner: PlayerId(2), phase: Phase::Holding { until: 60 }, tested: false, speed_set: false };
        sim.warp_ins = WarpIns::from_rows(vec![(result, flight)], |_, _| true).unwrap();
        (sim, ships, result)
    };
    let kill = |id| Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Hull(id, Fixed::ZERO)) };

    let (mut sim, ships, result) = warping(&[(1, 1), (2, 2), (3, 3)]);
    sim.step(&[kill(ships[1])]);
    for _ in 0..90 {
        sim.step(&[]);
    }
    assert!(!sim.units.contains(ships[1]) && !sim.is_eliminated(PlayerId(2)));
    assert_eq!(sim.unit(result).unwrap().owner, PlayerId(2), "it arrives");
    assert_eq!(crew(&mut sim, ships[2], 0), [], "and counts");

    let (mut sim, ships, _) = warping(&[(1, 1), (2, 2)]);
    sim.step(&[kill(ships[1])]);
    sim.step(&[]);
    assert!(sim.is_eliminated(PlayerId(2)));
    assert_eq!(sim.winners(), Some(vec![PlayerId(1)]));
}

#[test]
fn armada_one_multiplayer_leaves_derelicts_out() {
    let mut ship = sta_content::UnitDef::new("ship", "craft");
    ship.hull = Fixed::from_int(100);
    ship.crew = Fixed::from_int(20);
    ship.maximum_crew = Some(ship.crew);
    let content = Arc::new(sta_content::ContentDb::builder().profile(Profile::Sta1Classic)
        .features(Profile::Sta1Classic.features()).unit(ship).build().unwrap());
    let play = |mode, teams, ships: usize| {
        let (cfg, mut spawn) = armada_one_setup(mode, teams);
        for command in &mut spawn {
            if let CommandKind::Edit(Edit::Spawn { odf, .. }) = &mut command.kind {
                *odf = content.key("ship").unwrap();
            }
        }
        let mut sim = Sim::from_setup(&GameSetup { content: content.clone(), ..cfg });
        sim.step(&spawn[..ships]);
        assert_eq!(sim.winners(), None);
        let last = sim.units.iter().find(|u| usize::from(u.owner.0) == ships - 1).unwrap().id;
        crew(&mut sim, last, 0);
        sim
    };
    let sim = play(ArmadaOneDiplomacy::Teams, [0, 1, 2, 3], 2);
    assert_eq!(sim.winners(), Some(vec![PlayerId(0)]));
    // Allies that have not agreed to share the win: the derelict's seat waits with them.
    let sim = play(ArmadaOneDiplomacy::Alliances, [0, 0, 0, 3], 4);
    assert_eq!(sim.winners(), None);
    assert!(!sim.is_eliminated(PlayerId(3)));
}

/// Destroys a unit in play, as combat does: it dies out its phase. The ticks until it is gone.
fn destroy(sim: &mut Sim, id: EntityId) -> usize {
    let db = sim.content.clone().unwrap();
    assert!(sim.start_dying(&db, vec![(id, None)]).is_empty(), "every original has a dying phase");
    let mut ahead = sim.clone();
    (1..1000).find(|_| { ahead.step(&[]); !ahead.units.contains(id) }).expect("it goes")
}

fn empty(id: EntityId) -> Command {
    Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::UnitCrew(id, Fixed::ZERO)) }
}

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// Armada II family: with derelicts alone left nobody has won, also when one seat then loses its
/// last one. The match is decided once a derelict is crewed again; the state is saved and hashed.
#[test]
fn a_seat_that_loses_its_last_derelict_among_derelicts_makes_no_winner() {
    for profile in FAMILY {
        let (mut sim, ships) = crewed(profile, &[(1, 1), (2, 2)]);
        sim.step(&[empty(ships[0]), empty(ships[1])]);
        for _ in 0..destroy(&mut sim, ships[1]) {
            sim.step(&[]);
        }
        assert!(!sim.units.contains(ships[1]), "{profile:?}");
        assert_eq!((sim.winners(), sim.objectives.seats.eliminated()), (None, &[][..]), "{profile:?}: nobody has won");
        let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        assert_eq!(back.digest(), sim.digest(), "{profile:?}");
        for sim in [&mut sim, &mut back] {
            assert_eq!(crew(sim, ships[0], 10), [PlayerId(2)], "{profile:?}: decided");
            assert_eq!(sim.winners(), Some(vec![PlayerId(1)]), "{profile:?}");
        }
        assert_eq!(back.digest(), sim.digest(), "{profile:?}");
    }
}

/// One seat loses its last crewed ship on the tick the other's last ship becomes a derelict.
#[test]
fn a_last_ship_lost_as_the_other_seat_becomes_a_derelict_makes_no_winner() {
    for profile in FAMILY {
        let (mut sim, ships) = crewed(profile, &[(1, 1), (2, 2)]);
        for _ in 1..destroy(&mut sim, ships[0]) {
            sim.step(&[]);
        }
        assert!(sim.units.contains(ships[0]) && sim.winners().is_none(), "{profile:?}");
        sim.step(&[empty(ships[1])]);
        assert!(!sim.units.contains(ships[0]), "{profile:?}");
        assert_eq!((sim.winners(), sim.objectives.seats.undecided()), (None, &[PlayerId(1)][..]), "{profile:?}");
        // The derelict goes too: nothing is left to decide the match, so both seats are out.
        for _ in 0..destroy(&mut sim, ships[1]) {
            sim.step(&[]);
        }
        assert_eq!(sim.winners(), Some(vec![]), "{profile:?}: a draw");
        assert!(sim.objectives.seats.undecided().is_empty());
    }
}

/// Allies and an enemy: the enemy's loss gives allied derelicts no win either; the one crewed again
/// wins alone, as the seat still stranded then is out.
#[test]
fn allied_derelicts_do_not_win_until_one_is_crewed_again() {
    for profile in FAMILY {
        let (mut sim, ships) = crewed(profile, &[(1, 1), (2, 2), (3, 2)]);
        sim.step(&[empty(ships[1]), empty(ships[2])]);
        sim.step(&[]);
        // Seat 1 is in play alone here, so the two are out: the plain case.
        assert_eq!(sim.winners(), Some(vec![PlayerId(1)]), "{profile:?}");

        let (mut sim, ships) = crewed(profile, &[(1, 1), (2, 2), (3, 2)]);
        for _ in 1..destroy(&mut sim, ships[0]) {
            sim.step(&[]);
        }
        sim.step(&[empty(ships[1]), empty(ships[2])]);
        assert_eq!((sim.winners(), sim.objectives.seats.undecided()), (None, &[PlayerId(1)][..]), "{profile:?}");
        assert_eq!(crew(&mut sim, ships[1], 10), [PlayerId(1), PlayerId(3)], "{profile:?}");
        assert_eq!(sim.winners(), Some(vec![PlayerId(2)]), "{profile:?}");

        // A crewed ally keeps the pair in play: the enemy's loss is a win at once.
        let (mut sim, ships) = crewed(profile, &[(1, 1), (2, 2), (3, 2)]);
        for _ in 0..destroy(&mut sim, ships[0]) {
            sim.step(&[]);
        }
        assert_eq!(sim.winners(), Some(vec![PlayerId(2), PlayerId(3)]), "{profile:?}");
    }
}

/// A match mode that takes a seat out does so before the stranded seats are tested: a stranded ally
/// of the winner is never among the winners. With the winner stranded too, nobody wins.
#[test]
fn a_lost_planet_leaves_the_winners_stranded_ally_out_on_the_same_tick() {
    for profile in FAMILY {
        let (mut sim, ships) = crewed(profile, &[(1, 1), (2, 2), (3, 2)]);
        assert!(crew(&mut sim, ships[2], 0).is_empty(), "{profile:?}: two seats fight on");
        sim.objectives.defended_planets = vec![(PlayerId(1), None)];
        sim.step(&[]);
        assert_eq!(sim.winners(), Some(vec![PlayerId(2)]), "{profile:?}");

        let (mut sim, ships) = crewed(profile, &[(1, 1), (2, 2)]);
        sim.objectives.defended_planets = vec![(PlayerId(1), None)];
        let lost = |out: &crate::TickOutput| out.events.iter().filter(|e| matches!(e, SimEvent::DefendedPlanetLost { .. })).count();
        assert_eq!(lost(&sim.step(&[empty(ships[1])])), 1, "{profile:?}");
        assert_eq!(sim.winners(), None, "{profile:?}");
        assert_eq!(lost(&sim.step(&[])), 0, "{profile:?}: lost once");
    }
}

#[test]
fn bad_undecided_seats_are_refused() {
    let players = [(PlayerId(1), TeamId(1)), (PlayerId(2), TeamId(2))];
    for (seats, good) in [(vec![1, 2], true), (vec![2, 1], false), (vec![2, 2], false), (vec![7], false)] {
        let seats: Vec<_> = seats.into_iter().map(PlayerId).collect();
        let victory = super::Victory { undecided: seats.clone(), ..Default::default() };
        assert_eq!(victory.undecided_valid(&players), good, "{seats:?}");
    }
    let victory = super::Victory { eliminated: vec![PlayerId(2)], undecided: vec![PlayerId(2)], armada_one: None };
    assert!(!victory.undecided_valid(&players), "already eliminated");
}
