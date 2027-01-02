use sta_content::bio_pulse::BioPulseDef;
use sta_content::{A2SpecialDef, MoveStats, WeaponDef, WeaponKind};

use super::*;
use crate::WorldSource;
use crate::command::{Command, CommandKind};
use crate::movement::approach_tests;

const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

fn fx(n: i32) -> Fixed {
    Fixed::from_int(n)
}

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: fx(x), y: Fixed::ZERO, z: fx(z) }
}

/// 3 supporters at least, 5 at most; 30 damage a second a ship, 30 energy a second; 15 ticks of charge.
fn content(profile: Profile) -> ContentDb {
    let shot = |name: &str| {
        let mut w = WeaponDef::new(name, "phaser", WeaponKind::Beam);
        w.bio_pulse_shot = true;
        w.range = fx(620);
        w.duration = 400;
        w
    };
    let mut pulse = WeaponDef::new("pulse", "biopulse", WeaponKind::Beam);
    pulse.range = fx(620);
    pulse.multi_ship = true;
    pulse.initial_shot_delay_modifier = Some(Fixed::ZERO);
    pulse.a2_special = Some(A2SpecialDef {
        effect: A2Effect::Stock(StockSpecial::Beam { effect: Beam::BioPulse { charge: 15, rate: fx(30) }, drain: fx(30), reach: fx(620) }),
        target: A2Target::Entity, duration: Tick::MAX, flight: Tick::MAX, max_targets: 1, hit_condition: 0, projectile: false,
    });
    let rows = [("lead", 1, 1), ("mate", 3, 5)].map(|(class, min, max)| sta_content::def::MultiShipRow { class: class.into(), min, max }).into();
    pulse.bio_pulse = Some(BioPulseDef { rows, behind: fx(130), radius: fx(170), support_shot: Some("charge".into()), main_shot: Some("ray".into()) });
    let mut other = WeaponDef::new("other", "other", WeaponKind::Beam);
    other.base.special = Some(true);
    other.a2_special = Some(A2SpecialDef { effect: A2Effect::Myotron, target: A2Target::Immediate, duration: 30, flight: 0, max_targets: 1, hit_condition: 0, projectile: false });
    let ship = |name: &str, speed: f32, armed: bool| {
        let mut u = UnitDef::new(name, "craft");
        u.movement = MoveStats::from_f32(speed, 1.0, 1.0, 1.0, 1.0);
        u.hull = fx(5000);
        u.radius = fx(25);
        u.special_energy_max = fx(60);
        // The supporters have the pulse in another slot than the main unit.
        let arms: &[&str] = if !armed { &[] } else if name == "mate" { &["other", "pulse"] } else { &["pulse"] };
        u.hardpoints = arms.iter().map(|&arm| sta_content::Hardpoint { weapon: sta_content::DefRef::new(arm), node: "hp01".into(), arc: None }).collect();
        u
    };
    let mut planet = UnitDef::new("rock", "planet");
    planet.radius = fx(150);
    let mut murk = UnitDef::new("murk", "nebula_obj");
    murk.radius = fx(300);
    murk.special_hazard = Some(sta_content::stock_special::Hazard { radius: fx(300), damage: Fixed::ZERO, lifetime: Tick::from(u32::MAX), storm: None });
    murk.nebula_pathing = Some(sta_content::NebulaPathing { cost: Some(-1), planned: true, build_inside: false, cost_authoritative: false });
    ContentDb::builder().profile(profile).features(profile.features())
        .unit(ship("lead", 120.0, true)).unit(ship("mate", 90.0, true)).unit(ship("prey", 0.0, false)).unit(ship("hare", 200.0, false)).unit(planet).unit(murk)
        .weapon(pulse).weapon(other).weapon(shot("charge")).weapon(shot("ray")).build().unwrap()
}

fn put(sim: &mut Sim, name: &str, owner: PlayerId, at: Vec3) -> EntityId {
    let def = sim.content().unwrap().key(name).unwrap();
    sim.spawn_def(def, owner, at, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn give(sim: &mut Sim, order: Order) -> crate::TickOutput {
    sim.step(&[Command { player: P1, seq: 0, kind: CommandKind::Order(order) }])
}

/// A main unit at the origin, `mates` supporters beside it, and a target `away` ahead.
fn scene(profile: Profile, mates: i32, away: i32) -> (Sim, EntityId, Vec<EntityId>, EntityId) {
    let mut sim = approach_tests::sim(content(profile));
    let lead = put(&mut sim, "lead", P1, v(0, 0));
    let team = (0..mates).map(|i| put(&mut sim, "mate", P1, v(120 * (i + 1), -60))).collect();
    let prey = put(&mut sim, "prey", P2, v(0, away));
    (sim, lead, team, prey)
}

fn order(units: &[EntityId], target: EntityId) -> Order {
    Order::Special { units: units.to_vec(), slot: 0, target: Target::Entity(target) }
}

/// Everything `sim` fires until `stop` says so: (tick, shooter, weapon name, target).
fn fired(sim: &mut Sim, ticks: u32, mut stop: impl FnMut(&Sim) -> bool) -> Vec<(u32, EntityId, String, Target)> {
    let db = sim.content.clone().unwrap();
    let mut out = Vec::new();
    for tick in 0..ticks {
        for e in sim.step(&[]).events {
            if let SimEvent::Fired { shooter, weapon, target, .. } = e {
                out.push((tick, shooter, db.weapon(weapon).unwrap().odf.clone(), target));
            }
        }
        if stop(sim) {
            break;
        }
    }
    out
}

fn stage(sim: &Sim) -> Option<Stage> {
    sim.specials.a2.pulses.first().map(|pulse| pulse.stage)
}

fn run_to(sim: &mut Sim, ticks: u32, wanted: Stage) {
    for _ in 0..ticks {
        if stage(sim) == Some(wanted) {
            return;
        }
        sim.step(&[]);
    }
    panic!("{wanted:?} not reached: {:?}", stage(sim));
}

fn hull(sim: &Sim, id: EntityId) -> Fixed {
    sim.unit(id).unwrap().hull[0]
}

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// The group forms up, flies in, charges the main unit from its circle, and only then is the target hurt, by every ship
/// of the group, until the main unit's energy is gone.
#[test]
fn the_group_forms_a_circle_charges_its_main_unit_and_hurts_the_target() {
    for profile in FAMILY {
        let (mut sim, lead, team, prey) = scene(profile, 4, 2500);
        let all: Vec<EntityId> = std::iter::once(lead).chain(team.iter().copied()).collect();
        give(&mut sim, order(&all, prey));
        assert_eq!(stage(&sim), Some(Stage::Gather), "{profile:?}");
        let pulse = &sim.specials.a2.pulses[0];
        assert_eq!(pulse.ships.iter().map(|ship| ship.slot).collect::<Vec<_>>(), [Some(0), Some(1), Some(1), Some(1), Some(1)], "each in its own slot");
        assert!(sim.specials.a2.effects.is_empty() && sim.specials.a2.cooling.is_empty(), "the other special in the main unit's slot is not cast");
        run_to(&mut sim, 1500, Stage::Close);
        let (at, db) = (sim.unit(lead).unwrap().pos, sim.content.clone().unwrap());
        assert_eq!(at, Vec3::ZERO, "the main unit waits where it stands");
        for id in &team {
            let p = sim.unit(*id).unwrap().pos;
            let across = p.x.to_f32().abs();
            assert!((p.z.to_f32() + 130.0).abs() < 60.0 && across < 230.0, "{profile:?}: {p:?} is no place behind the main unit");
        }
        assert_eq!((hull(&sim, prey), sim.specials.energy_left(lead, db.unit(sim.unit(lead).unwrap().def).unwrap())), (fx(5000), fx(60)), "nothing is spent yet");
        let shots = fired(&mut sim, 3000, |sim| stage(sim) == Some(Stage::Fire));
        let (charge, main): (Vec<_>, Vec<_>) = shots.iter().partition(|shot| shot.2 == "charge");
        assert_eq!(charge.iter().map(|shot| shot.1).collect::<std::collections::BTreeSet<_>>(), team.iter().copied().collect(), "{profile:?}");
        assert!(charge.iter().all(|shot| shot.3 == Target::Entity(lead) && shot.0 == charge[0].0));
        assert_eq!(main.len(), 1, "{profile:?}");
        assert_eq!((main[0].1, main[0].2.as_str(), main[0].3, main[0].0 - charge[0].0), (lead, "ray", Target::Entity(prey), 14), "{profile:?}");
        let away = (sim.unit(prey).unwrap().pos.z - sim.unit(lead).unwrap().pos.z).to_f32();
        assert!((430.0..=620.0).contains(&away), "{profile:?}: stands {away} away");
        assert_eq!(hull(&sim, prey), fx(5000));
        // 60 energy at one a tick; five ships at one hull a tick each.
        for tick in 1..=60 {
            sim.step(&[]);
            assert_eq!(hull(&sim, prey), fx(5000 - 5 * tick), "{profile:?} tick {tick}");
            if tick < 60 && crate::combat::weapons::lands_at_end(profile, db.features(), db.weapon(db.key("ray").unwrap()).unwrap()) {
                assert_eq!(sim.weapons.beams_rec().len(), 5, "{profile:?} tick {tick}: every beam stands");
            }
        }
        assert!(sim.specials.a2.pulses.is_empty() && sim.weapons.beams_rec().is_empty(), "the pulse ends with the energy, and its beams with it");
        sim.step(&[]);
        assert_eq!(hull(&sim, prey), fx(4700));
        assert!(all.iter().all(|&id| sim.autonomy.levels(id) == crate::autonomy::ENGINE_DEFAULT), "the ships are free again");
    }
}

/// A lost supporter sends the others back to new places, firing or not; with too few left the pulse is over.
#[test]
fn a_lost_ship_forms_the_group_again_and_too_few_end_it() {
    let (mut sim, lead, team, prey) = scene(Profile::Sta2Classic, 4, 500);
    sim.specials.write_energy(&sim.units, &sim.content.clone().unwrap(), lead, fx(60));
    give(&mut sim, order(&[&[lead], &team[..]].concat(), prey));
    run_to(&mut sim, 3000, Stage::Fire);
    sim.step(&[]);
    sim.despawn(team[1], None);
    let before = hull(&sim, prey);
    sim.step(&[]);
    assert_eq!((stage(&sim), sim.specials.a2.pulses[0].ships.len()), (Some(Stage::Gather), 4));
    assert!(before - hull(&sim, prey) <= fx(5), "no damage while it forms up");
    run_to(&mut sim, 3000, Stage::Fire);
    let before = hull(&sim, prey);
    sim.step(&[]);
    assert_eq!(before - hull(&sim, prey), fx(4), "four ships are left");
    sim.despawn(team[0], None);
    sim.step(&[]);
    sim.step(&[]);
    assert!(sim.specials.a2.pulses.is_empty());
}

/// Another order to one ship lets every ship go, also a stop; the one with the order keeps its way. So does the
/// target's loss.
#[test]
fn another_order_or_the_targets_loss_ends_the_pulse() {
    for stop in [false, true] {
        let (mut sim, lead, team, prey) = scene(Profile::Sta2Classic, 3, 3000);
        give(&mut sim, order(&[&[lead], &team[..]].concat(), prey));
        run_to(&mut sim, 1500, Stage::Close);
        let away = v(-3000, 0);
        give(&mut sim, if stop { Order::Stop { units: vec![team[0]] } } else { Order::move_to(vec![team[0]], away, false) });
        assert!(sim.specials.a2.pulses.is_empty());
        assert_eq!(sim.unit(team[0]).unwrap().target.is_some(), !stop);
        assert!([lead, team[1], team[2]].iter().all(|&id| sim.unit(id).unwrap().target.is_none() && sim.group_of(id).is_none()));
    }
    let (mut sim, lead, team, prey) = scene(Profile::Sta2Classic, 3, 3000);
    give(&mut sim, order(&[&[lead], &team[..]].concat(), prey));
    sim.despawn(prey, None);
    sim.step(&[]);
    sim.step(&[]);
    assert!(sim.specials.a2.pulses.is_empty());
}

/// Places in a planet, in a nebula, over the map's edge and out of reach of a ship that cannot move do not hold the pulse up.
#[test]
fn a_place_nobody_can_reach_does_not_hold_the_pulse_up() {
    // A planet right behind the main unit covers the places, or a nebula no route leads through.
    for what in ["rock", "murk"] {
        let (mut sim, lead, team, prey) = scene(Profile::Sta2Classic, 4, 550);
        put(&mut sim, what, PlayerId(0), v(0, -260));
        give(&mut sim, order(&[&[lead], &team[..]].concat(), prey));
        run_to(&mut sim, 4000, Stage::Fire);
    }

    // The map ends just behind it.
    let (mut sim, lead, team, prey) = scene(Profile::Sta2Classic, 4, 550);
    sim.bounds = Some((v(-5000, -70), v(5000, 5000)));
    give(&mut sim, order(&[&[lead], &team[..]].concat(), prey));
    run_to(&mut sim, 4000, Stage::Fire);

    // One supporter's engines are down: near, it takes part from where it is; far, the others go on without it.
    for (at, ships) in [(v(-300, 0), 5), (v(-2500, 0), 4)] {
        let (mut sim, lead, mut team, prey) = scene(Profile::Sta2Classic, 3, 550);
        let lame = put(&mut sim, "mate", P1, at);
        let unit = sim.units.get_mut(lame).unwrap();
        unit.stats.max_speed = Fixed::ZERO;
        team.push(lame);
        give(&mut sim, order(&[&[lead], &team[..]].concat(), prey));
        run_to(&mut sim, 6000, Stage::Fire);
        assert_eq!(sim.specials.a2.pulses[0].ships.len(), ships);
    }

    // With too few left the ships are let go.
    let (mut sim, lead, team, prey) = scene(Profile::Sta2Classic, 3, 550);
    let unit = sim.units.get_mut(team[2]).unwrap();
    (unit.stats.max_speed, unit.pos) = (Fixed::ZERO, v(-2500, 0));
    give(&mut sim, order(&[&[lead], &team[..]].concat(), prey));
    for _ in 0..(40 * TICK_HZ) {
        sim.step(&[]);
    }
    assert!(sim.specials.a2.pulses.is_empty());
}

/// A target that moved off is followed; a main unit that cannot get there gives up.
#[test]
fn a_target_that_moves_off_is_followed() {
    for lame in [false, true] {
        let (mut sim, lead, team, _) = scene(Profile::Sta2Classic, 3, 30_000);
        let hare = put(&mut sim, "hare", P2, v(0, 1500));
        give(&mut sim, order(&[&[lead], &team[..]].concat(), hare));
        if lame {
            sim.units.get_mut(lead).unwrap().stats.max_speed = Fixed::ZERO;
        }
        sim.step(&[Command { player: P2, seq: 0, kind: CommandKind::Order(Order::move_to(vec![hare], v(0, 4500), false)) }]);
        let mut fires = false;
        for _ in 0..6000 {
            sim.step(&[]);
            fires |= stage(&sim) == Some(Stage::Fire);
        }
        assert_eq!(fires, !lame);
        assert!(sim.specials.a2.pulses.is_empty());
    }
}

/// An order to the main unit alone, as a computer player or a script gives it, takes the supporters beside it; an order to
/// supporters alone, or with too few about, is refused and nothing moves.
#[test]
fn the_main_unit_alone_takes_the_supporters_beside_it() {
    let (mut sim, lead, team, prey) = scene(Profile::Fo4, 4, 800);
    sim.ai_seats.push(P1);
    give(&mut sim, order(&[lead], prey));
    assert_eq!(sim.specials.a2.pulses[0].ships.len(), 5);
    run_to(&mut sim, 4000, Stage::Fire);

    let (mut sim, _, _, prey) = scene(Profile::Fo4, 4, 800);
    give(&mut sim, order(&team, prey));
    assert!(sim.specials.a2.pulses.is_empty());

    let (mut sim, lead, _, prey) = scene(Profile::Fo4, 2, 800);
    give(&mut sim, order(&[lead], prey));
    assert!(sim.specials.a2.pulses.is_empty() && sim.unit(lead).unwrap().target.is_none());
}

/// Two main units with seven supporters: each takes the least number first, the one left over joins the first group.
#[test]
fn a_selection_makes_as_many_groups_as_it_can() {
    let (mut sim, lead, mut team, prey) = scene(Profile::Sta2Classic, 4, 800);
    let other = put(&mut sim, "lead", P1, v(3000, 0));
    team.extend((0..3).map(|i| put(&mut sim, "mate", P1, v(3100 + 100 * i, 0))));
    give(&mut sim, order(&[&[lead, other], &team[..]].concat(), prey));
    let groups: Vec<(EntityId, usize)> = sim.specials.a2.pulses.iter().map(|pulse| (pulse.main(), pulse.ships.len())).collect();
    assert_eq!(groups, [(other, 5), (lead, 4)]);
    // Pressed again without a target it is switched off.
    give(&mut sim, Order::Special { units: vec![lead], slot: 0, target: Target::None });
    assert_eq!(sim.specials.a2.pulses.len(), 1);
}

/// A save taken at any stage goes on exactly as the game it was taken from.
#[test]
fn a_save_at_any_stage_goes_on_alike() {
    let (mut sim, lead, team, prey) = scene(Profile::Sta2Classic, 3, 1500);
    give(&mut sim, order(&[&[lead], &team[..]].concat(), prey));
    let mut seen = Vec::new();
    for _ in 0..4000 {
        let Some(now) = stage(&sim).map(|stage| std::mem::discriminant(&stage)) else { break };
        if !seen.contains(&now) {
            seen.push(now);
            let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
            let mut live = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
            assert_eq!(loaded.specials.a2.pulses, sim.specials.a2.pulses);
            for _ in 0..40 {
                assert_eq!(live.step(&[]).view.digest, loaded.step(&[]).view.digest);
            }
        }
        sim.step(&[]);
    }
    assert_eq!(seen.len(), 5);
}

/// A ship lost on the way: the others stop, leave their formation move and take new places around the standing main unit.
#[test]
fn a_ship_lost_on_the_way_stops_the_group_to_form_again() {
    let (mut sim, lead, team, prey) = scene(Profile::Sta2Classic, 4, 4000);
    give(&mut sim, order(&[&[lead], &team[..]].concat(), prey));
    run_to(&mut sim, 1500, Stage::Close);
    for _ in 0..30 {
        sim.step(&[]);
    }
    sim.despawn(team[1], None);
    sim.step(&[]);
    assert_eq!(stage(&sim), Some(Stage::Gather));
    assert!(sim.unit(lead).unwrap().target.is_none() && sim.group_of(lead).is_none(), "the main unit stands while the others gather");
    run_to(&mut sim, 6000, Stage::Fire);
}

/// A save between a ship's or the target's loss and the next step loads.
#[test]
fn a_save_right_after_a_loss_loads() {
    for lose in 0..3 {
        let (mut sim, lead, team, prey) = scene(Profile::Sta2Classic, 4, 1500);
        give(&mut sim, order(&[&[lead], &team[..]].concat(), prey));
        sim.despawn([lead, team[0], prey][lose], None);
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        for _ in 0..20 {
            sim.step(&[]);
            loaded.step(&[]);
            assert_eq!(loaded.specials.a2.pulses, sim.specials.a2.pulses, "{lose}");
        }
        assert_eq!(sim.specials.a2.pulses.len(), usize::from(lose == 1));
    }
}

/// The main unit's weapon keeps the rules of any special's order: its first wait, and the targets it may fire at.
#[test]
fn a_new_ships_wait_and_a_refused_target_hold_the_order_back() {
    let change = |edit: &dyn Fn(&mut WeaponDef)| {
        let base = content(Profile::Sta2Classic);
        let mut pulse = base.weapon(base.key("pulse").unwrap()).unwrap().clone();
        edit(&mut pulse);
        let mut db = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features()).weapon(pulse);
        for name in ["other", "charge", "ray"] {
            db = db.weapon(base.weapon(base.key(name).unwrap()).unwrap().clone());
        }
        for name in ["lead", "mate", "prey"] {
            db = db.unit(base.unit(base.key(name).unwrap()).unwrap().clone());
        }
        let mut sim = approach_tests::sim(db.build().unwrap());
        let lead = put(&mut sim, "lead", P1, v(0, 0));
        let team: Vec<EntityId> = (0..3).map(|i| put(&mut sim, "mate", P1, v(120 * (i + 1), -60))).collect();
        let prey = put(&mut sim, "prey", P2, v(0, 800));
        give(&mut sim, order(&[&[lead], &team[..]].concat(), prey));
        sim.specials.a2.pulses.len()
    };
    assert_eq!(change(&|_| {}), 1);
    assert_eq!(change(&|w| (w.refire, w.initial_shot_delay_modifier) = (300, Some(Fixed::ONE))), 0, "not yet ready");
    assert_eq!(change(&|w| w.valid_targets = Some(sta_content::def::Lookup { base: Fixed::ZERO, ..Default::default() })), 0, "no valid target");
}

/// Ships that stand in their places are not idle: under fire they keep to the pulse and do not go for the attacker.
#[test]
fn ships_under_fire_keep_to_the_pulse() {
    for profile in FAMILY {
        // The ships have a gun besides: without one they answer nobody.
        let base = content(profile);
        let mut gun = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
        gun.range = fx(400);
        gun.damage = fx(1);
        gun.refire = 30;
        let mut db = ContentDb::builder().profile(profile).features(profile.features()).weapon(gun);
        for name in ["pulse", "other", "charge", "ray"] {
            db = db.weapon(base.weapon(base.key(name).unwrap()).unwrap().clone());
        }
        for name in ["lead", "mate", "prey"] {
            let mut unit = base.unit(base.key(name).unwrap()).unwrap().clone();
            unit.sensor = fx(3000);
            if name != "prey" {
                unit.hardpoints.push(sta_content::Hardpoint { weapon: sta_content::DefRef::new("gun"), node: "hp02".into(), arc: None });
            }
            db = db.unit(unit);
        }
        let mut sim = approach_tests::sim(db.build().unwrap());
        let lead = put(&mut sim, "lead", P1, v(0, 0));
        let mut all = vec![lead];
        all.extend((0..3).map(|i| put(&mut sim, "mate", P1, v(120 * (i + 1), -60))));
        let prey = put(&mut sim, "prey", P2, v(0, 500));
        let foe = put(&mut sim, "prey", P2, v(900, 300));
        for &id in &all {
            sim.autonomy.give(id, [2, 0]);
        }
        sim.step(&[]);
        sim.engagement.note_hit(all[1], sim.clock, foe);
        sim.step(&[]);
        assert!(sim.weapons.attack_of(all[1]).is_some(), "{profile:?}: an idle ship goes for it");
        give(&mut sim, order(&all, prey));
        let mut seen = Vec::new();
        for _ in 0..4000 {
            let Some(now) = stage(&sim).map(|stage| std::mem::discriminant(&stage)) else { break };
            if !seen.contains(&now) {
                seen.push(now);
            }
            // Also where the player raises the autonomy meanwhile.
            for &id in &all {
                sim.autonomy.give(id, [2, 0]);
                sim.engagement.note_hit(id, sim.clock, foe);
            }
            sim.step(&[]);
            assert!(all.iter().all(|&id| sim.weapons.attack_of(id).is_none()) || stage(&sim).is_none(), "{profile:?}");
        }
        assert_eq!(seen.len(), 5, "{profile:?}: it went through to the fire");
    }
}

/// A third row's ships take part as well, and its minimum counts.
#[test]
fn every_row_of_ships_counts() {
    let base = content(Profile::Sta2Classic);
    let mut pulse = base.weapon(base.key("pulse").unwrap()).unwrap().clone();
    pulse.bio_pulse.as_mut().unwrap().rows.push(sta_content::def::MultiShipRow { class: "aide".into(), min: 1, max: 1 });
    let mut aide = base.unit(base.key("mate").unwrap()).unwrap().clone();
    aide.odf = "aide".into();
    let mut db = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features()).weapon(pulse).unit(aide);
    for name in ["other", "charge", "ray"] {
        db = db.weapon(base.weapon(base.key(name).unwrap()).unwrap().clone());
    }
    for name in ["lead", "mate", "prey"] {
        db = db.unit(base.unit(base.key(name).unwrap()).unwrap().clone());
    }
    let mut sim = approach_tests::sim(db.build().unwrap());
    let mut ships = vec![put(&mut sim, "lead", P1, v(0, 0))];
    ships.extend((0..3).map(|i| put(&mut sim, "mate", P1, v(120 * (i + 1), -60))));
    let prey = put(&mut sim, "prey", P2, v(0, 800));
    give(&mut sim, order(&ships, prey));
    assert!(sim.specials.a2.pulses.is_empty(), "the third row is not filled");
    ships.push(put(&mut sim, "aide", P1, v(-200, 0)));
    give(&mut sim, order(&ships, prey));
    assert_eq!(sim.specials.a2.pulses[0].ships.len(), 5);
    sim.despawn(ships[4], None);
    sim.step(&[]);
    assert!(sim.specials.a2.pulses.is_empty());
}
