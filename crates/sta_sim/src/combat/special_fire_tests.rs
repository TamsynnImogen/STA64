//! The regular weapons' target while a commanded special is held (`Sim::special_fire_targets`):
//! a beneficial special never turns them on the unit it helps, except, in stock Armada II, on a
//! computer player's craft; a special that is not beneficial turns them on its target (read from
//! the executable and the three Fleet Operations hooks, static). Invented values.

use std::sync::Arc;

use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Edit, Order, Target};
use crate::event::{SimEvent, Target as Aim};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

/// A short-reach special on the caster, `beneficial` as asked; shield restoring (an ally's
/// special) or a sensor jammer (an enemy's).
fn special(effect: A2Effect, beneficial: bool) -> WeaponDef {
    let mut w = WeaponDef::new("fx_help", "fx_help", WeaponKind::Beam);
    w.base.special = Some(true);
    w.base.beneficial = Some(beneficial);
    w.range = n(60);
    w.energy_cost = n(30);
    w.shot_speed = n(1000);
    w.refire = 4;
    w.a2_special = Some(A2SpecialDef { effect, target: A2Target::Entity, duration: 7, flight: 100, max_targets: 1, hit_condition: 0, projectile: false });
    w
}

/// `allied_gun`: the regular weapon has `targetAlliedCraft` on, so it may fire at a friendly unit.
fn db(profile: Profile, help: WeaponDef, allied_gun: bool) -> ContentDb {
    let mut gun = WeaponDef::new("fx_gun", "phaser", WeaponKind::Beam);
    gun.base.targets.allied_craft = allied_gun.then_some(true);
    gun.range = n(500);
    gun.damage = n(1);
    gun.refire = 10;
    gun.duration = 2;
    let ship = |name: &str, mounts: &[&str]| {
        let mut u = UnitDef::new(name, "craft");
        u.race = "fx".into();
        u.hardpoints = mounts.iter().map(|&m| Hardpoint { weapon: DefRef::new(m), node: "hp01".into(), arc: None }).collect();
        // Slow, so the held special stays out of reach for the whole test.
        u.movement = MoveStats::from_f32(5.0, 1.5, 1.6, 1.6, 0.3);
        u.hull = n(100_000);
        u.crew = n(40);
        u.special_energy_max = n(200);
        u.system_hit_points = [n(100); 5];
        u.sensor = n(2000);
        u
    };
    let mut planet = UnitDef::new("fx_world", "planet");
    planet.planet_role = Some(sta_content::PlanetRole::Producer);
    planet.radius = n(25);
    ContentDb::builder().profile(profile).features(profile.features())
        .weapon(gun).weapon(help).unit(planet)
        .unit(ship("fx_caster", &["fx_gun", "fx_help"])).unit(ship("fx_other", &[]))
        .build().unwrap()
}

fn sim(db: ContentDb, computer: bool) -> Sim {
    sim_of(db, if computer { Control::Ai("test".into()) } else { Control::Idle })
}

fn sim_of(db: ContentDb, first: Control) -> Sim {
    let seat = |p: u8, control| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "fx".into(), control };
    Sim::from_setup(&GameSetup {
        seed: 3,
        content: Arc::new(db),
        map: Arc::new(MapDef::empty()),
        options: GameOptions::default(),
        players: vec![seat(0, first), seat(1, Control::Idle)],
    })
}

/// Caster (player 0) at the origin, its own unit `friend` 300 ahead, an enemy 300 to the side and,
/// when asked, a second enemy nearer; the special ordered at `aim` ("friend" or "enemy"). Whom the
/// caster's regular weapons fired at in five seconds, while the special is still held.
fn regular_targets(profile: Profile, help: WeaponDef, computer: bool, allied_gun: bool, aim: &str) -> (Vec<EntityId>, [EntityId; 3]) {
    regular_targets_at(profile, help, computer, allied_gun, aim, false, false)
}

/// [`regular_targets`], the caster first set to green alert when `green`, a planet across the
/// line to the enemy when `planet`.
fn regular_targets_at(profile: Profile, help: WeaponDef, computer: bool, allied_gun: bool, aim: &str, green: bool, planet: bool) -> (Vec<EntityId>, [EntityId; 3]) {
    let mut sim = sim(db(profile, help, allied_gun), computer);
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let (caster_def, other) = (db.key("fx_caster").unwrap(), db.key("fx_other").unwrap());
    let caster = sim.spawn_def(caster_def, PlayerId(0), at(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let friend = sim.spawn_def(other, PlayerId(0), at(0, 300), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let enemy = sim.spawn_def(other, PlayerId(1), at(300, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    // A second enemy, nearer and with no shields: the best-scoring pick of the idle rule.
    let bait = sim.spawn_def(other, PlayerId(1), at(-200, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    for id in [friend, enemy, bait] {
        let u = sim.units.get_mut(id).unwrap();
        u.flags = u.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    }
    sim.units.get_mut(enemy).unwrap().shields.now[0] = n(50);
    if planet {
        sim.spawn_def(db.key("fx_world").unwrap(), crate::world::NEUTRAL, at(150, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    }
    if green {
        let alert = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Alert { units: vec![caster], level: crate::command::AlertState::Green }) };
        WorldSource::step(&mut sim, &[alert]);
        assert!(!sim.opportunity_fire_allowed(caster), "{profile:?}: green holds fire");
    }
    let target = if aim == "friend" { friend } else { enemy };
    let order = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![caster], slot: 0, target: Target::Entity(target) }) };
    let mut fired = Vec::new();
    for i in 0..30 * 5 {
        let cmds = if i == 0 { vec![order.clone()] } else { Vec::new() };
        for e in WorldSource::step(&mut sim, &cmds).events {
            if let SimEvent::Fired { shooter, target: Aim::Entity(t), .. } = e
                && shooter == caster
                && !fired.contains(&t)
            {
                fired.push(t);
            }
        }
    }
    assert!(sim.scripted.a1_special_pending(caster), "{profile:?}: the special is still held");
    (fired, [friend, enemy, bait])
}

fn restore() -> A2Effect {
    A2Effect::RestoreShields(n(50))
}

/// A player's craft holding a beneficial special on its own unit fires its regular weapons at
/// the enemy the idle rule picks, never at the unit it helps, in every Armada II profile.
#[test]
fn a_beneficial_special_never_turns_a_players_regular_weapons_on_the_unit_it_helps() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for allied_gun in [false, true] {
            let (fired, [friend, _, bait]) = regular_targets(profile, special(restore(), true), false, allied_gun, "friend");
            assert!(!fired.contains(&friend), "{profile:?}: {fired:?}");
            assert_eq!(fired.first(), Some(&bait), "{profile:?}: the idle rule's pick");
        }
    }
}

/// Stock Armada II gives a computer player's craft its special's target as the regular weapons'
/// target even when the special is beneficial: a regular weapon that may fire at allies fires at
/// it, one that may not fires at nothing. The Fleet Operations hooks remove that case.
#[test]
fn a_stock_computer_players_craft_fires_at_its_special_target_fleet_ops_never() {
    let (fired, [friend, ..]) = regular_targets(Profile::Sta2Classic, special(restore(), true), true, true, "friend");
    assert_eq!(fired, [friend], "stock: the computer player's case");
    let (fired, _) = regular_targets(Profile::Sta2Classic, special(restore(), true), true, false, "friend");
    assert!(fired.is_empty(), "stock: on the friendly unit, which this weapon may not shoot: {fired:?}");
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for allied_gun in [false, true] {
            let (fired, [friend, _, bait]) = regular_targets(profile, special(restore(), true), true, allied_gun, "friend");
            assert!(!fired.contains(&friend), "{profile:?}: {fired:?}");
            assert_eq!(fired.first(), Some(&bait), "{profile:?}");
        }
    }
}

/// The computer player's case follows the seat's AI team flag, which a mission script may set on a human's seat, and not
/// the set-up (stock Armada II; read from the executable, static).
#[test]
fn a_seat_a_script_makes_a_computers_gets_the_computers_target_rule() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut sim = sim_of(db(profile, special(restore(), true), true), Control::Remote);
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let mut put = |name: &str, owner: u8, pos: Vec3| sim.spawn_def(db.key(name).unwrap(), PlayerId(owner), pos, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let caster = put("fx_caster", 0, at(0, 0));
        let friend = put("fx_other", 0, at(0, 300));
        let far = put("fx_other", 1, at(1500, 0));
        let bait = put("fx_other", 1, at(-200, 0));
        let stock = profile == Profile::Sta2Classic;
        let flag = |sim: &mut Sim, ai: bool| assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::AiTeam { seat: PlayerId(0), ai, lobby: false }));

        WorldSource::step(&mut sim, &[special_order(PlayerId(0), caster, 0, Target::Entity(friend))]);
        assert!(sim.special_fire_targets(&db).is_empty(), "{profile:?}: a human's");
        flag(&mut sim, true);
        assert_eq!(sim.special_fire_targets(&db), if stock { vec![(caster, friend)] } else { vec![] }, "{profile:?}: a computer's");

        flag(&mut sim, false);
        let attack = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![caster], target: far }) };
        WorldSource::step(&mut sim, &[attack]);
        assert_eq!(sim.beneficial_picks(&db), [(caster, Some(bait))], "{profile:?}: a human's");
        flag(&mut sim, true);
        assert_eq!(sim.beneficial_picks(&db), if stock { vec![] } else { vec![(caster, Some(bait))] }, "{profile:?}: a computer's");
    }
}

/// A special that is not beneficial makes its visible target the regular weapons' target, over a
/// better-scoring enemy nearer by, for a player's and a computer player's craft alike. Under Roots a craft that still
/// closes in on it fires at the better-scoring enemy instead.
#[test]
fn a_special_that_is_not_beneficial_turns_the_regular_weapons_on_its_target() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for computer in [false, true] {
            let (fired, [_, enemy, bait]) = regular_targets(profile, special(A2Effect::SensorJammer, false), computer, false, "enemy");
            let expected = if profile == Profile::Fo4 { bait } else { enemy };
            assert_eq!(fired, [expected], "{profile:?}, computer {computer}");
        }
    }
}

/// A craft that holds its fire (green alert) does not fire its regular weapons at its held
/// special's target either (STA64's choice; not traced in the original).
#[test]
fn a_craft_holding_fire_does_not_fire_at_its_special_target() {
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let (fired, _) = regular_targets_at(profile, special(A2Effect::SensorJammer, false), false, false, "enemy", true, false);
        assert!(fired.is_empty(), "{profile:?}: {fired:?}");
    }
}

/// A planet across the line from the caster to its special's target keeps the regular weapons
/// off that target: they pick as an idle craft does (the engine's blocked-path test in the
/// commanded-special target rule; read from the executable, static). Without the test, the
/// stock and both Fleet Operations 3.x and Evolution profiles fire at the special's target or at
/// nothing; Roots, which keeps firing at other enemies while closing in, reaches the idle pick
/// through that fallback either way.
#[test]
fn a_planet_across_the_line_keeps_the_regular_weapons_off_the_special_target() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (fired, [_, enemy, bait]) = regular_targets_at(profile, special(A2Effect::SensorJammer, false), false, false, "enemy", false, true);
        assert!(!fired.contains(&enemy), "{profile:?}: {fired:?}");
        assert_eq!(fired.first(), Some(&bait), "{profile:?}: the idle rule's pick");
    }
}

/// Caster (player 0, a computer player when `computer`) first ordered to use its special (on
/// its own unit 300 ahead, or on an enemy), then to attack an enemy beyond its guns' reach (900
/// to the side), with a second enemy at `bait` on the other side when given. Whom its regular
/// weapons fired at in five seconds after, the sim and [caster, far enemy, second enemy].
fn attack_after_special(profile: Profile, beneficial: bool, computer: bool, bait: Option<i32>) -> (Vec<EntityId>, Sim, [EntityId; 3]) {
    attack_after_special_flagged(profile, beneficial, computer, bait, false)
}

/// [`attack_after_special`], the caster's flag set by hand after the special when `flag` (as a
/// mission script's order on a computer player's craft would).
fn attack_after_special_flagged(profile: Profile, beneficial: bool, computer: bool, bait: Option<i32>, flag: bool) -> (Vec<EntityId>, Sim, [EntityId; 3]) {
    attack_after_special_with(profile, beneficial, computer, bait, flag, |_, _| {})
}

/// [`attack_after_special_flagged`], `prep` run on the sim and [caster, far enemy, second
/// enemy] before the first order.
fn attack_after_special_with(profile: Profile, beneficial: bool, computer: bool, bait: Option<i32>, flag: bool, prep: impl Fn(&mut Sim, [EntityId; 3])) -> (Vec<EntityId>, Sim, [EntityId; 3]) {
    let effect = if beneficial { restore() } else { A2Effect::SensorJammer };
    let mut sim = sim(db(profile, special(effect, beneficial), false), computer);
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let (caster_def, other) = (db.key("fx_caster").unwrap(), db.key("fx_other").unwrap());
    let caster = sim.spawn_def(caster_def, PlayerId(0), at(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let friend = sim.spawn_def(other, PlayerId(0), at(0, 300), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let far = sim.spawn_def(other, PlayerId(1), at(900, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    // Without a second enemy one is still spawned, beyond every scan range.
    let bait = sim.spawn_def(other, PlayerId(1), at(bait.unwrap_or(-20_000), 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    for id in [friend, far, bait] {
        let u = sim.units.get_mut(id).unwrap();
        u.flags = u.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    }
    prep(&mut sim, [caster, far, bait]);
    let aim = if beneficial { friend } else { far };
    let special = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![caster], slot: 0, target: Target::Entity(aim) }) };
    WorldSource::step(&mut sim, &[special]);
    if flag {
        sim.last_special_beneficial.set(caster, true);
    }
    let attack = Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::Attack { units: vec![caster], target: far }) };
    let mut fired = Vec::new();
    for i in 0..30 * 5 {
        let cmds = if i == 0 { vec![attack.clone()] } else { Vec::new() };
        for e in WorldSource::step(&mut sim, &cmds).events {
            if let SimEvent::Fired { shooter, target: Aim::Entity(t), .. } = e
                && shooter == caster
                && !fired.contains(&t)
            {
                fired.push(t);
            }
        }
    }
    (fired, sim, [caster, far, bait])
}

/// The caster's movement goal: toward the far enemy (`x > 0`), toward the second enemy
/// (`x < 0`), or none.
fn goal_x(sim: &Sim, caster: EntityId) -> Option<Fixed> {
    sim.units.get(caster).unwrap().target.map(|t| t.x)
}

const A2: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// After a beneficial commanded special, a later attack order's target fails the engine's
/// commanded-target test (the flag only the next commanded special overwrites). Out of reach,
/// the combat assessment's best enemy becomes the craft's current target: with that enemy in
/// reach the craft fires at it and stands, it does not close on its ordered target. After a
/// special that is not beneficial the craft holds for its ordered target and closes on it
/// (stock and Fleet Operations 3.x and Evolution fire at nothing meanwhile; Roots fires at the
/// enemy in reach either way). Read from the executable, static.
#[test]
fn after_a_beneficial_special_an_attack_order_out_of_reach_takes_the_best_enemy_and_stands() {
    for profile in A2 {
        let (fired, sim, [caster, far, bait]) = attack_after_special(profile, true, false, Some(-200));
        assert!(!fired.contains(&far), "{profile:?}: {fired:?}");
        assert_eq!(fired.first(), Some(&bait), "{profile:?}: the assessment's pick");
        assert!(goal_x(&sim, caster).is_none_or(|x| x <= Fixed::ZERO), "{profile:?}: does not close on the ordered target");
        let (fired, sim, [caster, ..]) = attack_after_special(profile, false, false, Some(-200));
        assert!(goal_x(&sim, caster).is_some_and(|x| x > Fixed::ZERO), "{profile:?}: closes on the ordered target");
        if profile != Profile::Fo4 {
            assert!(fired.is_empty(), "{profile:?}: holds for the ordered target: {fired:?}");
        }
    }
}

/// The best enemy need not be in reach: within the craft's scan range it becomes the current
/// target and the craft closes on it, not on its ordered target. With no enemy in scan range the
/// craft keeps closing on its ordered target.
#[test]
fn the_best_enemy_out_of_reach_is_approached_and_with_none_the_ordered_target_is() {
    for profile in A2 {
        let (fired, sim, [caster, far, _]) = attack_after_special(profile, true, false, Some(-800));
        assert!(!fired.contains(&far), "{profile:?}: {fired:?}");
        assert!(goal_x(&sim, caster).is_some_and(|x| x < Fixed::ZERO), "{profile:?}: closes on the best enemy");
        let (fired, sim, [caster, ..]) = attack_after_special(profile, true, false, None);
        assert!(fired.is_empty(), "{profile:?}: {fired:?}");
        assert!(goal_x(&sim, caster).is_some_and(|x| x > Fixed::ZERO), "{profile:?}: closes on the ordered target");
    }
}

/// A computer player fires its specials directly, never through a commanded special order, so
/// its special orders set no flag: its attack order holds for the ordered target as before.
#[test]
fn a_computer_players_special_order_sets_no_flag() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let (fired, sim, [caster, ..]) = attack_after_special(profile, true, true, Some(-200));
        assert!(!sim.last_special_beneficial.contains(caster), "{profile:?}");
        assert!(fired.is_empty(), "{profile:?}: {fired:?}");
    }
}

/// Stock Armada II keeps a computer player's craft on its ordered target whatever the flag;
/// the Fleet Operations hooks remove that case.
#[test]
fn a_flagged_stock_computer_players_craft_keeps_its_ordered_target_fleet_ops_does_not() {
    let (fired, _, _) = attack_after_special_flagged(Profile::Sta2Classic, true, true, Some(-200), true);
    assert!(fired.is_empty(), "stock computer player: {fired:?}");
    for profile in [Profile::Fo3, Profile::FleetOps4] {
        let (fired, _, [_, _, bait]) = attack_after_special_flagged(profile, true, true, Some(-200), true);
        assert_eq!(fired.first(), Some(&bait), "{profile:?}");
    }
}

/// A two-special caster: slot 0 beneficial (shield restoring, short reach), slot 1 not (a
/// sensor jammer); a friend 300 ahead and an enemy 300 to the side, both out of reach.
fn two_specials(profile: Profile) -> (Sim, EntityId, EntityId, EntityId) {
    let mut d = db(profile, special(restore(), true), false);
    let mut jam_def = WeaponDef::new("fx_jam", "fx_jam", WeaponKind::Beam);
    jam_def.base.special = Some(true);
    jam_def.base.beneficial = Some(false);
    jam_def.range = n(60);
    jam_def.energy_cost = n(30);
    jam_def.shot_speed = n(1000);
    jam_def.refire = 4;
    jam_def.a2_special = Some(A2SpecialDef { effect: A2Effect::SensorJammer, target: A2Target::Entity, duration: 7, flight: 100, max_targets: 1, hit_condition: 0, projectile: false });
    let mut caster = d.units().find(|u| u.odf == "fx_caster").unwrap().clone();
    caster.odf = "fx_two".into();
    caster.hardpoints.push(Hardpoint { weapon: DefRef::new("fx_jam"), node: "hp01".into(), arc: None });
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in d.weapons().cloned().chain([jam_def]) {
        b = b.weapon(w);
    }
    for u in d.units().cloned().chain([caster]) {
        b = b.unit(u);
    }
    d = b.build().unwrap();
    let mut sim = sim(d, false);
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let caster = sim.spawn_def(db.key("fx_two").unwrap(), PlayerId(0), at(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let friend = sim.spawn_def(db.key("fx_other").unwrap(), PlayerId(0), at(0, 300), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let enemy = sim.spawn_def(db.key("fx_other").unwrap(), PlayerId(1), at(300, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    (sim, caster, friend, enemy)
}

fn special_order(player: PlayerId, caster: EntityId, slot: u8, target: Target) -> Command {
    Command { player, seq: 0, kind: CommandKind::Order(Order::Special { units: vec![caster], slot, target }) }
}

/// The flag is written when the targeted order is stored, cast or held (both orders here stay
/// held, out of reach), by a player's or a script's order alike; a later special that is not
/// beneficial clears it; an order with no target leaves it alone.
#[test]
fn the_flag_follows_the_last_targeted_commanded_special() {
    for profile in A2 {
        let (mut sim, caster, friend, enemy) = two_specials(profile);
        WorldSource::step(&mut sim, &[special_order(PlayerId(0), caster, 0, Target::Entity(friend))]);
        assert!(sim.last_special_beneficial.contains(caster), "{profile:?}: set by a held order");
        WorldSource::step(&mut sim, &[special_order(PlayerId(0), caster, 1, Target::None)]);
        assert!(sim.last_special_beneficial.contains(caster), "{profile:?}: an order with no target sets nothing");
        WorldSource::step(&mut sim, &[special_order(PlayerId(0), caster, 1, Target::Entity(enemy))]);
        assert!(!sim.last_special_beneficial.contains(caster), "{profile:?}: cleared by a special that is not beneficial");
        WorldSource::step(&mut sim, &[special_order(PlayerId::SCRIPT, caster, 0, Target::Entity(friend))]);
        assert!(sim.last_special_beneficial.contains(caster), "{profile:?}: a script's order sets it too");
    }
}

/// The flag survives a snapshot and is in the digest, goes with its craft, and is never set in
/// Native or Armada I.
#[test]
fn the_last_special_flag_is_saved_goes_with_its_craft_and_only_the_armada_two_family_sets_it() {
    let (_, mut sim, [caster, ..]) = attack_after_special(Profile::Fo4, true, false, Some(-200));
    assert!(sim.last_special_beneficial.contains(caster));
    let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert!(back.last_special_beneficial.contains(caster));
    assert_eq!(back.digest(), sim.digest());
    sim.despawn(caster, None);
    assert!(sim.last_special_beneficial.is_empty(), "removed with its craft");
    for profile in [Profile::Native, Profile::Sta1Classic] {
        let (_, sim, _) = attack_after_special(profile, true, false, Some(-200));
        assert!(sim.last_special_beneficial.is_empty(), "{profile:?}");
    }
}

/// A snapshot whose last-special rows are out of order, name an unknown entity or come from a
/// profile outside the Armada II family is refused.
#[test]
fn bad_last_special_rows_are_refused() {
    use crate::snapshot::chain;
    let with_rows = |sim: &Sim, rows: &[EntityId]| {
        let out = chain::with(&sim.snapshot(), chain::LAST_BENEFICIAL, chain::enc(&rows.to_vec()));
        Sim::from_snapshot(&out, sim.content.clone())
    };
    let (sim, caster, friend, _) = two_specials(Profile::Fo4);
    let (a, b) = (caster.min(friend), caster.max(friend));
    assert!(with_rows(&sim, &[a, b]).is_ok(), "a well-formed record loads");
    assert!(with_rows(&sim, &[b, a]).is_err(), "out of order");
    assert!(with_rows(&sim, &[EntityId(9_999)]).is_err(), "unknown entity");
    let (sim, caster, ..) = two_specials(Profile::Native);
    assert!(with_rows(&sim, &[caster]).is_err(), "outside the Armada II family");
}

/// A change of owner keeps the flag: the engine builds a craft's process, which holds the flag,
/// only when the craft is created or loaded, and a capture or another owner change goes through
/// the team change alone (stock and the three Fleet Operations hooks; read from the executable
/// and the hooks, static).
#[test]
fn a_change_of_owner_keeps_the_last_special_flag() {
    for profile in A2 {
        let (_, mut sim, [caster, ..]) = attack_after_special(profile, true, false, Some(-200));
        assert!(sim.last_special_beneficial.contains(caster), "{profile:?}");
        assert!(sim.transfer_owner(PlayerId::SCRIPT, caster, PlayerId(1)), "{profile:?}");
        assert_eq!(sim.units.get(caster).map(|u| u.owner), Some(PlayerId(1)), "{profile:?}");
        assert!(sim.last_special_beneficial.contains(caster), "{profile:?}: kept across the owner change");
    }
}

/// The combat assessment may pick the ordered target itself: then the craft acts as if it had
/// no flag and closes on its ordered target.
#[test]
fn an_ordered_target_that_outscores_the_other_enemy_stays_the_target() {
    for profile in A2 {
        let shielded = |sim: &mut Sim, [_, _, bait]: [EntityId; 3]| {
            for s in sim.units.get_mut(bait).unwrap().shields.now.iter_mut() {
                *s = Fixed::from_int(10_000);
            }
        };
        let (_, sim, [caster, far, bait]) = attack_after_special_with(profile, true, false, Some(-200), false, shielded);
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let score = |id| crate::combat::targeting::score(&db, sim.units.get(id).unwrap());
        assert!(score(far) > score(bait), "{profile:?}: the ordered target scores higher");
        assert_eq!(sim.weapons.beneficial_pick(caster), None, "{profile:?}");
        assert!(goal_x(&sim, caster).is_some_and(|x| x > Fixed::ZERO), "{profile:?}: closes on the ordered target");
    }
}

/// At green alert the engine's pick gives no target at all: the craft fires at nothing, not
/// even an enemy in reach, and keeps closing on its ordered target. At yellow, without a recent
/// hit, the other enemy is still its current target (it does not close on the ordered target)
/// but its weapons hold.
#[test]
fn green_alert_fires_at_nothing_and_closes_on_the_order_yellow_holds_fire_at_the_pick() {
    for profile in A2 {
        let green = |sim: &mut Sim, [caster, ..]: [EntityId; 3]| {
            assert!(sim.edit_alert(caster, crate::command::AlertState::Green));
        };
        let (fired, sim, [caster, ..]) = attack_after_special_with(profile, true, false, Some(-200), false, green);
        assert!(fired.is_empty(), "{profile:?}: green {fired:?}");
        assert_eq!(sim.weapons.beneficial_pick(caster), Some(None), "{profile:?}");
        assert!(goal_x(&sim, caster).is_some_and(|x| x > Fixed::ZERO), "{profile:?}: green closes on the ordered target");
        let yellow = |sim: &mut Sim, [caster, ..]: [EntityId; 3]| {
            assert!(sim.edit_alert(caster, crate::command::AlertState::Yellow));
        };
        let (fired, sim, [caster, _, bait]) = attack_after_special_with(profile, true, false, Some(-200), false, yellow);
        assert!(fired.is_empty(), "{profile:?}: yellow {fired:?}");
        assert_eq!(sim.weapons.beneficial_pick(caster), Some(Some(bait)), "{profile:?}");
        assert!(goal_x(&sim, caster).is_none_or(|x| x <= Fixed::ZERO), "{profile:?}: yellow does not close on the ordered target");
    }
}

/// An ordered target within the weapons' reach, seen, an enemy and not behind a planet stays
/// the target while the flag is on.
#[test]
fn an_ordered_target_in_reach_is_kept() {
    for profile in A2 {
        let near = |sim: &mut Sim, [_, far, _]: [EntityId; 3]| {
            sim.units.get_mut(far).unwrap().pos = at(300, 0);
        };
        let (fired, sim, [caster, far, _]) = attack_after_special_with(profile, true, false, Some(-200), false, near);
        assert_eq!(fired.first(), Some(&far), "{profile:?}: {fired:?}");
        assert_eq!(sim.weapons.beneficial_pick(caster), None, "{profile:?}");
    }
}

/// An ordered target in reach gives way to the other enemy while it is behind a planet, or
/// marked invalid for the craft's team (the engine's valid-target test).
#[test]
fn an_ordered_target_in_reach_behind_a_planet_or_marked_invalid_gives_way() {
    for profile in A2 {
        let behind_planet = |sim: &mut Sim, [_, far, _]: [EntityId; 3]| {
            sim.units.get_mut(far).unwrap().pos = at(300, 0);
            let db = Arc::clone(sim.content.as_ref().unwrap());
            sim.spawn_def(db.key("fx_world").unwrap(), crate::world::NEUTRAL, at(150, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        };
        let (fired, sim, [caster, far, bait]) = attack_after_special_with(profile, true, false, Some(-200), false, behind_planet);
        assert!(!fired.contains(&far), "{profile:?}: planet {fired:?}");
        assert_eq!(sim.weapons.beneficial_pick(caster), Some(Some(bait)), "{profile:?}: planet");
        // A mark lasts one update: set it, then take the picks at once.
        let near = |sim: &mut Sim, [_, far, _]: [EntityId; 3]| {
            sim.units.get_mut(far).unwrap().pos = at(300, 0);
        };
        let (_, mut sim, [caster, far, bait]) = attack_after_special_with(profile, true, false, Some(-200), false, near);
        let db = Arc::clone(sim.content.as_ref().unwrap());
        assert!(!sim.beneficial_picks(&db).iter().any(|r| r.0 == caster), "{profile:?}: unmarked, kept");
        sim.invalid_targets.mark_now(far, PlayerId(0));
        assert!(sim.beneficial_picks(&db).contains(&(caster, Some(bait))), "{profile:?}: marked");
    }
}

/// At yellow alert the ordered target in reach is kept only while its own current target is
/// this craft; otherwise the other enemy takes its place.
#[test]
fn at_yellow_an_ordered_target_in_reach_is_kept_only_while_it_targets_the_craft() {
    for profile in A2 {
        let yellow_near = |sim: &mut Sim, [caster, far, _]: [EntityId; 3]| {
            assert!(sim.edit_alert(caster, crate::command::AlertState::Yellow));
            sim.units.get_mut(far).unwrap().pos = at(300, 0);
        };
        let (_, sim, [caster, _, bait]) = attack_after_special_with(profile, true, false, Some(-200), false, yellow_near);
        assert_eq!(sim.weapons.beneficial_pick(caster), Some(Some(bait)), "{profile:?}: not targeted by it");
        let targeted = |sim: &mut Sim, ids @ [caster, far, _]: [EntityId; 3]| {
            yellow_near(sim, ids);
            // An armed ordered target (the plain one has no weapon and refuses an attack order).
            let armed = sim.content.as_ref().unwrap().key("fx_caster").unwrap();
            sim.units.get_mut(far).unwrap().def = armed;
            let attack = Command { player: PlayerId::SCRIPT, seq: 9, kind: CommandKind::Order(Order::Attack { units: vec![far], target: caster }) };
            WorldSource::step(sim, &[attack]);
            assert_eq!(sim.weapons.attack_of(far), Some(caster));
        };
        let (fired, sim, [caster, far, _]) = attack_after_special_with(profile, true, false, Some(-200), false, targeted);
        assert_eq!(sim.weapons.beneficial_pick(caster), None, "{profile:?}: targeted by it");
        assert_eq!(fired.first(), Some(&far), "{profile:?}: {fired:?}");
    }
}

/// The assessment skips the planet test: an enemy behind a planet is still picked. Its reach is
/// measured in three dimensions: an enemy within reach on the map plane but far above is not.
/// At yellow with a recent hit the pick is fired at.
#[test]
fn the_assessment_ignores_planets_measures_in_three_dimensions_and_yellow_fires_after_a_hit() {
    for profile in A2 {
        let planet = |sim: &mut Sim, _: [EntityId; 3]| {
            let db = Arc::clone(sim.content.as_ref().unwrap());
            sim.spawn_def(db.key("fx_world").unwrap(), crate::world::NEUTRAL, at(-100, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        };
        let (_, sim, [caster, _, bait]) = attack_after_special_with(profile, true, false, Some(-200), false, planet);
        assert_eq!(sim.weapons.beneficial_pick(caster), Some(Some(bait)), "{profile:?}: behind a planet");
        let high = |sim: &mut Sim, [_, _, bait]: [EntityId; 3]| {
            sim.units.get_mut(bait).unwrap().pos.y = Fixed::from_int(5_000);
        };
        // With the other enemy out of reach above, the ordered target is the assessment's pick.
        let (fired, sim, [caster, _, bait]) = attack_after_special_with(profile, true, false, Some(-200), false, high);
        assert!(!fired.contains(&bait), "{profile:?}: {fired:?}");
        assert_eq!(sim.weapons.beneficial_pick(caster), None, "{profile:?}: out of reach above");
        assert!(goal_x(&sim, caster).is_some_and(|x| x > Fixed::ZERO), "{profile:?}: closes on the ordered target");
        let hit = |sim: &mut Sim, [caster, ..]: [EntityId; 3]| {
            assert!(sim.edit_alert(caster, crate::command::AlertState::Yellow));
            let now = sim.tick;
            sim.alerts.stamp(caster, now);
        };
        let (fired, _, [_, _, bait]) = attack_after_special_with(profile, true, false, Some(-200), false, hit);
        assert_eq!(fired.first(), Some(&bait), "{profile:?}: yellow after a hit");
    }
}
