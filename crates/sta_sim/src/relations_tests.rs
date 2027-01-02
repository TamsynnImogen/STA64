//! Mission relations (SIM-63) against `fake::db()`.

use crate::command::{Command, CommandKind, Edit, Order};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::Relation;
use crate::{Sim, WorldSource, WorldView};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use std::sync::Arc;

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

/// Seats 1 and 2 on different teams, 3 on a third. A cruiser each for 1 and 2,
/// 350 apart (inside weapon range); seat 3's frigate far away.
struct Fx {
    sim: Sim,
    a: EntityId,
    b: EntityId,
    far: EntityId,
}

fn fixture() -> Fx {
    fixture_with_teams([1, 2, 3])
}

fn fixture_with_teams(teams: [u8; 3]) -> Fx {
    let db = sta_content::fake::db();
    let (cruiser, frigate) = (db.key("fx_cruiser").unwrap(), db.key("fx_frigate").unwrap());
    let seat = |id: u8| PlayerSetup { id: PlayerId(id), team: TeamId(teams[usize::from(id) - 1]), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup {
        seed: 7,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::new(db),
        players: vec![seat(1), seat(2), seat(3)],
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let a = sim.spawn_def(cruiser, PlayerId(1), at(2000, 2000), AHEAD).unwrap();
    let b = sim.spawn_def(cruiser, PlayerId(2), at(2000, 2350), (Fixed::ZERO, -Fixed::ONE)).unwrap();
    let far = sim.spawn_def(frigate, PlayerId(3), at(9000, 9000), AHEAD).unwrap();
    Fx { sim, a, b, far }
}

fn rel(from: u8, to: u8, relation: Relation) -> Command {
    Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::SetRelation { from: PlayerId(from), to: PlayerId(to), relation }) }
}

fn attack(player: u8, shooter: EntityId, target: EntityId) -> Command {
    Command { player: PlayerId(player), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) }
}

/// Who fired over `ticks` ticks.
fn shooters(sim: &mut Sim, ticks: u32, first: &[Command]) -> Vec<EntityId> {
    let mut out = Vec::new();
    for i in 0..ticks {
        let o = sim.step(if i == 0 { first } else { &[] });
        for e in &o.events {
            if let SimEvent::Fired { shooter, .. } = e {
                out.push(*shooter);
            }
        }
    }
    out
}

fn sees(v: &WorldView, p: u8, id: EntityId) -> bool {
    v.visible_to(PlayerId(p)).iter().any(|u| u.id == id)
}

#[test]
fn untouched_game_keeps_team_relations_and_fires_both_ways() {
    let mut f = fixture();
    let v = f.sim.view();
    assert_eq!(v.players[0].relations, [(PlayerId(2), Relation::Enemy), (PlayerId(3), Relation::Enemy)]);
    let fired = shooters(&mut f.sim, 60, &[]);
    assert!(fired.contains(&f.a) && fired.contains(&f.b));
}

#[test]
fn neutral_stops_auto_fire_only_in_the_setters_direction() {
    let mut f = fixture();
    let fired = shooters(&mut f.sim, 60, &[rel(1, 2, Relation::Neutral)]);
    assert!(!fired.contains(&f.a), "seat 1 no longer picks seat 2");
    assert!(fired.contains(&f.b), "seat 2's own view is still Enemy");
    let v = f.sim.view();
    assert_eq!(v.players[0].relations[0], (PlayerId(2), Relation::Neutral));
    assert_eq!(v.players[1].relations[0], (PlayerId(1), Relation::Enemy));
}

#[test]
fn both_neutral_or_ally_means_no_shots_and_ally_needs_both_ways_for_sight() {
    for r in [Relation::Neutral, Relation::Ally] {
        let mut f = fixture();
        let fired = shooters(&mut f.sim, 60, &[rel(1, 2, r), rel(2, 1, r)]);
        assert!(fired.is_empty(), "{r:?}: {fired:?}");
    }
    // Vision: seat 3's frigate is out of everyone's sensor range except seat 3.
    let mut f = fixture();
    f.sim.step(&[rel(3, 1, Relation::Ally)]);
    assert!(!sees(&f.sim.view(), 1, f.far), "one-sided Ally shares nothing");
    f.sim.step(&[rel(1, 3, Relation::Ally)]);
    let v = f.sim.view();
    assert!(sees(&v, 1, f.far) && sees(&v, 3, f.a), "mutual Ally shares sight");
    assert!(!sees(&v, 2, f.far));
    f.sim.step(&[rel(1, 3, Relation::Enemy)]);
    assert!(!sees(&f.sim.view(), 1, f.far), "sight ends with the relation");
}

#[test]
fn setting_mid_combat_stops_and_resumes_fire() {
    let mut f = fixture();
    assert!(shooters(&mut f.sim, 40, &[]).contains(&f.a));
    assert!(!shooters(&mut f.sim, 40, &[rel(1, 2, Relation::Neutral)]).contains(&f.a));
    assert!(shooters(&mut f.sim, 40, &[rel(1, 2, Relation::Enemy)]).contains(&f.a));
}

#[test]
fn explicit_attack_is_allowed_on_a_neutral_and_dropped_when_the_view_changes() {
    let mut f = fixture();
    f.sim.step(&[rel(1, 2, Relation::Neutral)]);
    assert!(shooters(&mut f.sim, 60, &[attack(1, f.a, f.b)]).contains(&f.a), "no relation check on a commanded attack");
    assert_eq!(f.sim.weapons.attack_of(f.a), Some(f.b));
    f.sim.step(&[rel(1, 2, Relation::Ally)]);
    assert_eq!(f.sim.weapons.attack_of(f.a), None, "the view of the target changed");
    assert!(f.sim.units.get(f.a).unwrap().target.is_none(), "the approach goal ends with the order");
    assert!(!shooters(&mut f.sim, 40, &[]).contains(&f.a));
}

#[test]
fn rejected_edits_and_default_normalisation() {
    let mut f = fixture();
    let d0 = f.sim.digest();
    for bad in [rel(1, 1, Relation::Neutral), rel(1, 9, Relation::Neutral), rel(9, 1, Relation::Enemy)] {
        assert!(!f.sim.apply_edit(PlayerId::SCRIPT, match &bad.kind { CommandKind::Edit(e) => e, _ => unreachable!() }));
    }
    assert!(!f.sim.apply_edit(PlayerId(1), &Edit::SetRelation { from: PlayerId(1), to: PlayerId(2), relation: Relation::Neutral }), "players may not edit");
    assert_eq!(f.sim.digest(), d0);
    // Setting the default is a no-op for the digest; a real change is not.
    f.sim.step(&[rel(1, 2, Relation::Enemy)]);
    let mut g = fixture();
    g.sim.step(&[]);
    assert_eq!(f.sim.digest(), g.sim.digest());
    f.sim.step(&[rel(1, 2, Relation::Ally)]);
    g.sim.step(&[]);
    assert_ne!(f.sim.digest(), g.sim.digest());
    f.sim.step(&[rel(1, 2, Relation::Enemy)]);
    g.sim.step(&[]);
    assert_eq!(f.sim.digest(), g.sim.digest(), "back to the default is the untouched state");
}

#[test]
fn armada_one_communications_apply_directional_diplomacy_and_capped_gifts() {
    use sta_content::{ContentDb, CrewRules, Profile, Rules, UnitDef};
    let profile = Profile::Sta1Classic;
    let n = Fixed::from_int;
    let rules = Rules::from_header("int cfgMaxDilithium = 100;").0.with_crew(CrewRules {
        starting_capacity: Some(200), max_crew: Some(200), clamps_stock: true, races: Vec::new(),
    });
    let mut craft = UnitDef::new("test_scout", "craft");
    craft.hull = n(500);
    craft.crew = n(30);
    let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
        .unit(craft).build().unwrap().with_rules(rules));
    let [a, b] = [PlayerId(1), PlayerId(2)];
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 1,
        map: Arc::new(sta_content::MapDef::empty()),
        content: db.clone(),
        players: [a, b].map(|id| PlayerSetup { id, team: TeamId(id.0), race: "fx".into(), control: Control::Human }).into(),
        options: GameOptions::default(),
    });
    let kind = db.key("test_scout").unwrap();
    sim.spawn_def(kind, a, at(0, 0), AHEAD).unwrap();
    sim.spawn_def(kind, b, at(5000, 0), AHEAD).unwrap();
    sim.economy.set_stock(a, [n(80), n(0), n(0), n(0)]);
    sim.economy.set_stock(b, [n(90), n(0), n(0), n(0)]);
    sim.economy.edit_team_crew(a, n(75));
    sim.economy.edit_team_crew(b, n(140));
    let order = |seq, order| Command { player: a, seq, kind: CommandKind::Order(order) };
    let first = sim.step(&[
        order(1, Order::GiftResource { to: b, slot: 0, amount: n(200) }),
        order(2, Order::GiftResource { to: b, slot: 4, amount: n(75) }),
        order(3, Order::SetDiplomacy { to: b, relation: Relation::Ally }),
    ]);
    let giver = first.view.player(a).unwrap();
    let receiver = first.view.player(b).unwrap();
    assert_eq!((giver.resources[0], receiver.resources[0]), (n(0), n(100)));
    assert_eq!((giver.crew, receiver.crew), (Some(n(0)), Some(n(200))));
    assert_eq!(giver.relations, [(b, Relation::Ally)]);
    assert_eq!(receiver.relations, [(a, Relation::Enemy)]);
    assert!(!sim.gift_resource(a, b, 1, n(1)));
    assert!(!sim.set_diplomacy(a, a, Relation::Ally));
    assert!(!fixture().sim.set_diplomacy(a, b, Relation::Ally));
}

#[test]
fn armada_one_unit_gifts_allow_neutral_facilities_and_one_builder() {
    use sta_content::{ContentDb, Profile, UnitDef};
    let profile = Profile::Sta1Classic;
    let unit = |name, class| {
        let mut unit = UnitDef::new(name, class);
        unit.hull = Fixed::from_int(100);
        unit
    };
    let mut base = unit("base", "starbase");
    base.is_starbase = true;
    let db = Arc::new(ContentDb::builder().profile(profile)
        .unit(base).unit(unit("facility", "shipyard"))
        .unit(unit("rig", "constructionrig")).unit(unit("ship", "craft"))
        .build().unwrap());
    let [from, to] = [PlayerId(1), PlayerId(2)];
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 1,
        map: Arc::new(sta_content::MapDef::empty()),
        content: db.clone(),
        players: [from, to].map(|id| PlayerSetup { id, team: TeamId(id.0), race: "fx".into(), control: Control::Human }).into(),
        options: GameOptions::default(),
    });
    let mut spawn = |name, owner, x| sim.spawn_def(db.key(name).unwrap(), owner, at(x, 0), AHEAD).unwrap();
    let base = spawn("base", from, 0);
    let yard = spawn("facility", from, 500);
    let rig = spawn("rig", from, 1000);
    let other_rig = spawn("rig", from, 1500);
    let ship = spawn("ship", from, 2000);
    let owned_by_recipient = spawn("ship", to, 3000);
    assert!(sim.set_diplomacy(from, to, Relation::Ally));
    assert!(!sim.gift_units(from, to, &[ship]));
    assert!(sim.set_diplomacy(to, from, Relation::Neutral));
    assert!(sim.gift_units(from, to, &[other_rig, base, ship, owned_by_recipient, yard, rig, ship]));
    for id in [yard, rig, ship] {
        assert_eq!(sim.unit(id).unwrap().owner, to);
        assert_eq!(sim.perceived_owner(id), Some(to));
    }
    for id in [base, other_rig] {
        assert_eq!(sim.unit(id).unwrap().owner, from);
    }
    assert!(!sim.gift_units(from, to, &[other_rig]));
}

#[test]
fn snapshot_round_trip_continues_identically_and_replays_deterministically() {
    let cmds = [rel(1, 2, Relation::Neutral), rel(3, 1, Relation::Ally)];
    let run = |snap_at: Option<u32>| {
        let mut f = fixture();
        f.sim.step(&cmds);
        let mut sim = f.sim;
        for i in 0..80 {
            if snap_at == Some(i) {
                let bytes = sim.snapshot();
                sim = Sim::from_snapshot(&bytes, Some(Arc::new(sta_content::fake::db()))).unwrap();
            }
            sim.step(&[]);
        }
        sim.digest()
    };
    assert_eq!(run(None), run(None), "same commands, same digest");
    assert_eq!(run(None), run(Some(30)), "a snapshot mid-run continues identically");
}

#[test]
fn corrupt_relation_rows_are_refused() {
    use crate::relations::Relations;
    let players = [(PlayerId(1), TeamId(1)), (PlayerId(2), TeamId(2))];
    assert!(Relations::from_rows(&[(1, 2, 1)], &players).is_ok());
    for bad in [vec![(1, 2, 3)], vec![(1, 1, 1)], vec![(1, 5, 1)], vec![(1, 2, 0)], vec![(2, 1, 1), (1, 2, 1)], vec![(1, 2, 1), (1, 2, 2)]] {
        assert!(Relations::from_rows(&bad, &players).is_err(), "{bad:?}");
    }
}

#[test]
fn seats_of_one_team_can_be_set_against_each_other() {
    let mut f = fixture_with_teams([1, 1, 3]);
    assert!(shooters(&mut f.sim, 40, &[]).is_empty(), "teammates do not fight");
    let fired = shooters(&mut f.sim, 60, &[rel(1, 2, Relation::Enemy)]);
    assert!(fired.contains(&f.a) && !fired.contains(&f.b), "only the seat whose view changed engages");
}

#[test]
fn owners_that_are_not_seats_are_on_one_side() {
    use crate::relations::{Diplomacy, Relations};
    let rel = Relations::new();
    let none: [(PlayerId, TeamId); 0] = [];
    assert!(Diplomacy::new(&none, &rel).confirmed_ally(PlayerId(3), PlayerId(4)), "seatless sims keep the old cloak rule");
    let seats = [(PlayerId(1), TeamId(1))];
    let d = Diplomacy::new(&seats, &rel);
    assert!(!d.confirmed_ally(PlayerId(1), PlayerId(4)) && d.confirmed_ally(PlayerId(4), PlayerId(5)));
}

/// Who fired at whom over `ticks` ticks.
fn shots(sim: &mut Sim, ticks: u32) -> Vec<(EntityId, EntityId)> {
    let mut out = Vec::new();
    for _ in 0..ticks {
        for e in &sim.step(&[]).events {
            if let SimEvent::Fired { shooter, target: crate::event::Target::Entity(t), .. } = *e {
                out.push((shooter, t));
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// `replacementEnemyOfAll`: a flagged unit and every unit of a seat are enemies exactly when their
/// classes differ, whoever owns them; the seat relation decides for everyone else.
#[test]
fn an_enemy_of_all_unit_fights_every_other_class_and_spares_its_own() {
    let mut f = fixture();
    let frigate = f.sim.content().unwrap().key("fx_frigate").unwrap();
    let own = f.sim.spawn_def(frigate, PlayerId(1), at(2000, 1650), AHEAD).unwrap();
    let before = shots(&mut f.sim, 60);
    assert!(before.contains(&(f.a, f.b)) && before.contains(&(f.b, f.a)), "seats 1 and 2 are enemies: {before:?}");
    assert!(!before.iter().any(|&(s, t)| (s, t) == (f.a, own) || (s, t) == (own, f.a)), "one seat: {before:?}");

    let mut f = fixture();
    let own = f.sim.spawn_def(frigate, PlayerId(1), at(2000, 1650), AHEAD).unwrap();
    f.sim.enemy_of_all.insert(f.a);
    let fired = shots(&mut f.sim, 60);
    assert!(fired.contains(&(f.a, own)) && fired.contains(&(own, f.a)), "own side, other class: {fired:?}");
    assert!(!fired.iter().any(|&(s, t)| (s, t) == (f.a, f.b) || (s, t) == (f.b, f.a)), "one class on enemy seats: {fired:?}");
}

#[test]
fn the_unit_relations_read_the_flag_before_the_seats() {
    use crate::relations::{Diplomacy, EnemyOfAll, Side};
    let players = [(PlayerId(1), TeamId(1)), (PlayerId(2), TeamId(2))];
    let db = sta_content::fake::db();
    let (cruiser, frigate) = (db.key("fx_cruiser").unwrap(), db.key("fx_frigate").unwrap());
    let mut unlike = EnemyOfAll::new();
    unlike.insert(EntityId(1));
    let dip = Diplomacy::plain(&players).with_unlike(&unlike);
    let side = |id, owner, class| Side { id: EntityId(id), owner: PlayerId(owner), real: PlayerId(owner), class };
    let flagged = side(1, 1, cruiser);
    // Enemy, either way round.
    assert!(dip.units_enemy(flagged, side(2, 1, frigate)) && dip.units_enemy(side(2, 1, frigate), flagged));
    assert!(!dip.units_enemy(flagged, side(3, 2, cruiser)) && !dip.units_enemy(side(3, 2, cruiser), flagged));
    // An owner that is no seat keeps the seat relation: neutral, never an enemy.
    assert!(!dip.units_enemy(flagged, side(4, 9, frigate)) && !dip.units_enemy(side(4, 9, frigate), flagged));
    // Ally: asked of the flagged unit only.
    assert!(dip.units_ally(flagged, side(3, 2, cruiser)) && !dip.units_ally(flagged, side(2, 1, frigate)));
    assert!(dip.units_ally(side(2, 1, frigate), flagged), "the other unit's view is its seat's");
    assert!(!dip.units_ally(side(3, 2, cruiser), flagged));
    // The flag's test reads the real owner; the fallback the shown one.
    let shown_neutral = Side { owner: PlayerId(9), ..side(5, 2, frigate) };
    assert!(dip.units_enemy(flagged, shown_neutral), "a player's object shown as neutral is still of a player");
    let shown_player = Side { owner: PlayerId(1), ..side(6, 9, frigate) };
    assert!(!dip.units_enemy(flagged, shown_player), "a neutral object shown as the flagged unit's side keeps the seat relation");
    // Without the flag, the seats decide.
    let plain = Diplomacy::plain(&players);
    assert!(plain.units_enemy(flagged, side(3, 2, cruiser)) && !plain.units_enemy(flagged, side(2, 1, frigate)));
}

/// The player orders that pick their own targets read the unit relation too: an attack without a
/// target takes an own-side unit of another class when one side carries the flag.
#[test]
fn an_attack_without_a_target_picks_an_own_side_unit_of_another_class_from_the_flag() {
    for flagged in [false, true] {
        let mut f = fixture();
        assert!(f.sim.despawn(f.b, None));
        let frigate = f.sim.content().unwrap().key("fx_frigate").unwrap();
        let own = f.sim.spawn_def(frigate, PlayerId(1), at(2000, 1650), AHEAD).unwrap();
        if flagged {
            f.sim.enemy_of_all.insert(f.a);
        }
        let any = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::AttackAny { units: vec![own] }) };
        f.sim.step(&[any]);
        f.sim.step(&[]);
        assert_eq!(f.sim.weapons.attack_of(own), flagged.then_some(f.a), "flagged {flagged}");
    }
}

/// The answers of the seat lookup itself, on two seats of one team, one seat of another and an owner that is no seat.
#[test]
fn the_seat_lookup_answers_ally_enemy_self_and_no_seat() {
    use crate::relations::{Diplomacy, Relations};
    let seats = [(PlayerId(1), TeamId(1)), (PlayerId(2), TeamId(1)), (PlayerId(3), TeamId(2))];
    let (mate, foe, none) = (PlayerId(2), PlayerId(3), PlayerId(9));
    let rel = Relations::new();
    let d = Diplomacy::new(&seats, &rel);
    let me = PlayerId(1);
    assert_eq!((d.view(me, mate), d.confirmed(me, mate)), (Relation::Ally, Relation::Ally));
    assert!(d.confirmed_ally(me, mate) && !d.is_enemy(me, mate), "a seat of the same team");
    assert_eq!((d.view(me, foe), d.confirmed(me, foe)), (Relation::Enemy, Relation::Enemy));
    assert!(d.is_enemy(me, foe) && d.is_enemy(foe, me) && !d.confirmed_ally(me, foe), "a seat of another team");
    assert_eq!(d.view(me, me), Relation::Ally);
    assert!(d.confirmed_ally(me, me) && !d.is_enemy(me, me), "a seat is its own ally and never its own enemy");
    assert!(d.is_seat(me) && !d.is_seat(none));
    assert_eq!((d.view(me, none), d.view(none, me), d.confirmed(me, none)), (Relation::Neutral, Relation::Neutral, Relation::Neutral));
    assert!(!d.is_enemy(me, none) && !d.is_enemy(none, me) && !d.confirmed_ally(me, none), "an owner that is no seat is neither");
}

/// A relation set in one direction changes that seat's own view; the confirmed reading is the worse of the two views.
#[test]
fn the_seat_lookup_keeps_a_one_sided_relation_one_sided() {
    use crate::relations::{Diplomacy, Relations, default_view};
    let seats = [(PlayerId(1), TeamId(1)), (PlayerId(2), TeamId(1)), (PlayerId(3), TeamId(2))];
    let (a, mate, foe) = (PlayerId(1), PlayerId(2), PlayerId(3));
    let mut rel = Relations::new();
    rel.set(a, foe, Relation::Ally, default_view(&seats, a, foe));
    rel.set(mate, a, Relation::Neutral, default_view(&seats, mate, a));
    let d = Diplomacy::new(&seats, &rel);
    assert_eq!((d.view(a, foe), d.view(foe, a), d.confirmed(a, foe)), (Relation::Ally, Relation::Enemy, Relation::Enemy));
    assert!(!d.is_enemy(a, foe) && d.is_enemy(foe, a) && !d.confirmed_ally(a, foe), "only the other side still picks targets");
    assert_eq!((d.view(mate, a), d.view(a, mate), d.confirmed(a, mate)), (Relation::Neutral, Relation::Ally, Relation::Neutral));
    assert!(!d.is_enemy(mate, a) && !d.confirmed_ally(a, mate) && !d.confirmed_ally(mate, a), "neutral is no enemy and no confirmed ally");
    assert_eq!(Diplomacy::plain(&seats).view(a, foe), Relation::Enemy, "without the relations the teams decide");
}

/// `Sim::diplomacy` reads the match's own seats and relations.
#[test]
fn a_match_lends_its_seats_and_relations_as_one_lookup() {
    let mut sim = Sim::new(1);
    assert!(!sim.diplomacy().is_seat(PlayerId(1)), "no seats yet");
    sim.players = vec![(PlayerId(1), TeamId(1)), (PlayerId(2), TeamId(2))];
    assert!(sim.diplomacy().is_enemy(PlayerId(1), PlayerId(2)));
    assert!(sim.set_relation(PlayerId(1), PlayerId(2), Relation::Neutral));
    let d = sim.diplomacy();
    assert_eq!((d.view(PlayerId(1), PlayerId(2)), d.view(PlayerId(2), PlayerId(1))), (Relation::Neutral, Relation::Enemy));
}
