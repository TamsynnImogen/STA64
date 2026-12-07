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
        0x6abb_ed3b_d007_26ef,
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

#[test]
fn rec_round_trips() {
    let (mut sim, a, t) = fixture(&[(1, 1), (2, 2)]);
    run(&mut sim, a, t, 1500);
    let r = sim.victory.to_rec();
    assert_eq!(r.eliminated, vec![2]);
    assert_eq!(
        super::Victory::from_rec(&r).eliminated(),
        sim.victory.eliminated()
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
