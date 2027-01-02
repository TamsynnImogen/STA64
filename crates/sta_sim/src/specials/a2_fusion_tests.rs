//! Fusing weapons: the gathering, the closing in, the ship they build and every way out. Invented content.

use std::sync::Arc;

use sta_content::def::MultiShipRow;
use sta_content::resources::METAL;
use sta_content::{
    A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, FederationWeaponDef, Hardpoint, MapDef, MoveStats, Profile, Region,
    RegionKind, RegionShape, ShieldDef, UnitDef, WeaponDef, WeaponKind,
};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use super::{Candidate, groups, offset};
use crate::command::{AlertState, Command, CommandKind, Order, Target};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

/// The seconds the invented weapons gather for.
const GATHER: u32 = 40;
const COST: i32 = 100;

fn n(value: i32) -> Fixed {
    Fixed::from_int(value)
}

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

fn ship(name: &str, weapons: &[&str], size: i32) -> UnitDef {
    let mut def = UnitDef::new(name, "craft");
    def.hardpoints = weapons.iter().map(|&w| Hardpoint { weapon: DefRef::new(w), node: "hp01".into(), arc: None }).collect();
    def.movement = MoveStats::from_f32(120.0, 1.5, 1.6, 1.6, 0.3);
    def.hull = n(200 * size);
    def.shields = ShieldDef { max: n(100 * size), recharge: Fixed::ZERO };
    def.crew = n(40 * size);
    def.sensor = n(2000);
    def.special_energy_max = n(200 * size);
    def.system_hit_points = [n(50 * size); 5];
    def
}

fn fusing(name: &str, combined: &str, saucer: bool, rows: &[(&str, usize, usize)]) -> WeaponDef {
    let mut weapon = WeaponDef::new(name, name, WeaponKind::Beam);
    weapon.base.special = Some(true);
    weapon.toggle = true;
    let effect = A2Effect::Fuse { initial: n(160), final_distance: n(40), gather: u64::from(GATHER * TICK_HZ), saucer, metal: n(COST) };
    weapon.a2_special = Some(A2SpecialDef { effect, target: A2Target::Immediate, duration: 0, flight: 0, max_targets: 1, hit_condition: 0, projectile: false });
    let rows = rows.iter().map(|&(class, min, max)| MultiShipRow { class: class.into(), min, max }).collect();
    weapon.federation = Some(FederationWeaponDef::Fuse { combined: combined.into(), rows });
    weapon
}

fn gun() -> WeaponDef {
    let mut gun = WeaponDef::new("gun", "gun", WeaponKind::Beam);
    gun.range = n(200);
    gun
}

/// A special shot at one enemy, in the ships' second special slot.
fn zap() -> WeaponDef {
    let mut zap = WeaponDef::new("zap", "zap", WeaponKind::Beam);
    zap.base.special = Some(true);
    zap.range = n(200);
    zap.a2_special = Some(A2SpecialDef { effect: A2Effect::Damage, target: A2Target::Entity, duration: 0, flight: 0, max_targets: 1, hit_condition: 0, projectile: false });
    zap
}

fn content(profile: Profile) -> Arc<ContentDb> {
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(ship("block", &["stack", "gun", "zap"], 1))
        .unit(ship("tower", &[], 8))
        .unit(ship("upper", &["join"], 1))
        .unit(ship("lower", &["join"], 3))
        .unit(ship("whole", &[], 4))
        .weapon(gun())
        .weapon(zap())
        .weapon(fusing("stack", "tower", false, &[("block", 4, 5)]))
        .weapon(fusing("join", "whole", true, &[("upper", 1, 1), ("lower", 1, 1)]))
        .build().unwrap();
    Arc::new(db)
}

fn world_on(profile: Profile, control: Control, map: MapDef) -> Sim {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "test".into(), control: control.clone() };
    let setup = GameSetup { seed: 5, content: content(profile), map: Arc::new(map), options: GameOptions::default(), players: vec![seat(0), seat(1)] };
    let mut sim = Sim::from_setup(&setup);
    sim.economy.set_stock(PlayerId(0), [n(1000); 4]);
    sim
}

fn world() -> Sim {
    world_on(Profile::Sta2Classic, Control::Idle, MapDef::empty())
}

fn metal(sim: &Sim) -> Fixed {
    sim.economy.stock_of(PlayerId(0))[METAL]
}

fn put(sim: &mut Sim, name: &str, pos: Vec3) -> EntityId {
    let key = sim.content.as_ref().unwrap().key(name).unwrap();
    sim.spawn_def(key, PlayerId(0), pos, (Fixed::ONE, Fixed::ZERO)).unwrap()
}

fn four(sim: &mut Sim) -> Vec<EntityId> {
    [(-300, 0), (250, 40), (0, 350), (60, -300)].map(|(x, z)| put(sim, "block", at(x, z))).into()
}

fn pair(sim: &mut Sim) -> Vec<EntityId> {
    vec![put(sim, "upper", at(-250, 0)), put(sim, "lower", at(250, 30))]
}

fn order(order: Order) -> Command {
    Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order) }
}

fn press(units: &[EntityId]) -> Command {
    order(Order::Special { units: units.into(), slot: 0, target: Target::None })
}

fn free(sim: &Sim, id: EntityId) -> bool {
    !sim.specials.a2.federation.fusing(id) && sim.unit(id).is_some_and(|u| u.target.is_none())
}

fn cancelled(events: &[SimEvent]) -> bool {
    events.iter().any(|e| matches!(e, SimEvent::FusionCancelled { .. }))
}

/// Steps until a fused ship appears, `seconds` at most.
fn fused(sim: &mut Sim, seconds: u32) -> Option<EntityId> {
    (0..seconds * TICK_HZ).find_map(|_| sim.step(&[]).events.iter().find_map(|e| match e {
        SimEvent::Transformed { new, .. } => Some(new[0]),
        _ => None,
    }))
}

/// Steps until the fusion is called off; the seconds it took.
fn until_cancelled(sim: &mut Sim, seconds: u32) -> Option<u32> {
    (0..seconds * TICK_HZ).find(|_| cancelled(&sim.step(&[]).events)).map(|tick| tick / TICK_HZ)
}

fn guided(sim: &Sim, id: EntityId) -> bool {
    sim.specials.fusion_guides(id)
}

#[test]
fn ships_gather_in_their_places_close_in_and_become_one() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for cube in [true, false] {
            let mut sim = world_on(profile, Control::Idle, MapDef::empty());
            let ships = if cube { four(&mut sim) } else { pair(&mut sim) };
            let out = sim.step(&[press(&ships)]);
            let leader = out.events.iter().find_map(|e| match e {
                SimEvent::FusionStarted { leader, .. } => Some(*leader),
                _ => None,
            }).expect("the ships set out");
            assert_eq!(metal(&sim), n(1000 - COST), "paid at the start");
            let stood = sim.unit(leader).unwrap().pos;
            let began = (0..GATHER * TICK_HZ).find(|_| {
                sim.step(&[]);
                guided(&sim, ships[0])
            });
            assert!(began.is_some(), "{profile:?}: all in place");
            let at_start = sim.unit(leader).unwrap().pos;
            if !cube {
                assert!(super::distance(stood, at_start) < n(25), "the leader waits where it stood: {stood:?} {at_start:?}");
            }
            // Ten units a second: no ship is faster.
            let mut before: Vec<_> = ships.iter().map(|&id| sim.unit(id).unwrap().pos).collect();
            let result = (0..60 * TICK_HZ).find_map(|_| {
                let out = sim.step(&[]);
                for (id, from) in ships.iter().zip(&mut before) {
                    if let Some(u) = sim.unit(*id) {
                        assert!(super::distance(u.pos, *from) <= n(10) / n(TICK_HZ as i32) + Fixed::from_f64(0.01), "{profile:?}");
                        *from = u.pos;
                    }
                }
                out.events.iter().find_map(|e| match e {
                    SimEvent::Transformed { new, .. } => Some(new[0]),
                    _ => None,
                })
            }).expect("one ship");
            assert!(ships.iter().all(|&id| sim.unit(id).is_none()));
            let middle = sim.unit(result).unwrap().pos;
            assert!(before.iter().all(|&p| super::distance(p, middle) < n(45)), "{profile:?}: in the middle of the closed formation");
            assert_eq!(metal(&sim), n(1000 - COST));
        }
    }
}

#[test]
fn the_places_are_the_cubes_corners_and_the_pairs_halves() {
    let spots: Vec<_> = (0..8).map(|k| offset(false, n(20), k)).collect();
    assert_eq!(spots[0], Vec3 { x: n(-10), y: n(-10), z: n(-10) });
    assert_eq!(spots[5], Vec3 { x: n(10), y: n(-10), z: n(10) });
    assert_eq!(offset(true, n(20), 0), Vec3 { x: Fixed::ZERO, y: n(10), z: n(10) });
    assert_eq!(offset(true, n(20), 1), Vec3 { x: Fixed::ZERO, y: n(-10), z: n(-10) });
    // Places past a formation's own keep clear of it.
    for saucer in [true, false] {
        let all: Vec<_> = (0..20).map(|k| offset(saucer, n(20), k)).collect();
        assert!(all.iter().enumerate().all(|(i, a)| all[..i].iter().all(|b| super::distance(*a, *b) >= n(20))));
    }
}

/// A solid on a place moves the ship's goal off it, as on any move; the ships gather all the same, or are free.
#[test]
fn an_obstacle_on_a_place_does_not_hold_the_ships() {
    for (x, z, radius) in [(0, 0, 60), (80, 80, 90), (-80, 120, 150), (160, 0, 120)] {
        let mut map = MapDef::empty();
        map.regions = vec![Region {
            kind: RegionKind::AsteroidField,
            odf: "field".into(),
            shape: RegionShape::Sphere { centre: at(x, z), radius: n(radius) },
        }];
        let mut sim = world_on(Profile::Sta2Classic, Control::Idle, map);
        assert!(!sim.obstacles().is_empty());
        // Nobody starts in the field.
        let ships = [(-400, 0), (400, 40), (0, 400), (60, -400)].map(|(x, z)| put(&mut sim, "block", at(x, z)));
        sim.step(&[press(&ships)]);
        let joined = fused(&mut sim, GATHER + 60);
        assert!(joined.is_some() || ships.iter().all(|&id| free(&sim, id)), "field at {x},{z}: somebody is held");
        assert!(joined.is_some(), "field at {x},{z}: the ships gather round it");
    }
}

#[test]
fn a_ship_lost_on_the_way_ends_the_fusion_and_frees_the_others() {
    let mut sim = world();
    let ships = four(&mut sim);
    sim.step(&[press(&ships)]);
    for _ in 0..30 {
        sim.step(&[]);
    }
    sim.retire(ships[2]);
    assert!(cancelled(&sim.step(&[]).events));
    assert_eq!(metal(&sim), n(1000), "the metal is back");
    let left = [ships[0], ships[1], ships[3]];
    assert!(left.iter().all(|&id| free(&sim, id)));
    // And they take orders.
    sim.step(&[order(Order::move_to(left.to_vec(), at(600, 600), false))]);
    assert!(left.iter().all(|&id| sim.unit(id).unwrap().target.is_some()));
}

#[test]
fn a_ship_lost_or_captured_while_they_close_in_ends_the_fusion() {
    for captured in [true, false] {
        let mut sim = world();
        let ships = four(&mut sim);
        sim.step(&[press(&ships)]);
        assert!((0..GATHER * TICK_HZ).any(|_| {
            sim.step(&[]);
            guided(&sim, ships[0])
        }));
        if captured {
            sim.units.get_mut(ships[1]).unwrap().owner = PlayerId(1);
        } else {
            sim.retire(ships[1]);
        }
        assert!(cancelled(&sim.step(&[]).events), "captured {captured}");
        assert!([0, 2, 3].iter().all(|&i| free(&sim, ships[i]) && !guided(&sim, ships[i])));
    }
}

#[test]
fn a_ship_above_the_minimum_may_be_lost() {
    let mut sim = world();
    let mut ships = four(&mut sim);
    ships.push(put(&mut sim, "block", at(-200, -200)));
    sim.step(&[press(&ships)]);
    assert!(ships.iter().all(|&id| sim.specials.a2.federation.fusing(id)), "one group of five");
    for _ in 0..30 {
        sim.step(&[]);
    }
    sim.retire(ships[3]);
    assert!(fused(&mut sim, GATHER + 60).is_some());
}

/// A stop does not call the fusion off; the ship just never arrives, until the time to gather is over.
#[test]
fn a_stopped_ship_lets_the_time_run_out() {
    let mut sim = world();
    let ships = pair(&mut sim);
    let out = sim.step(&[press(&ships)]);
    let leader = out.events.iter().find_map(|e| match e {
        SimEvent::FusionStarted { leader, .. } => Some(*leader),
        _ => None,
    }).unwrap();
    let other = ships.iter().copied().find(|&id| id != leader).unwrap();
    for _ in 0..30 {
        sim.step(&[]);
    }
    assert!(!cancelled(&sim.step(&[order(Order::Stop { units: vec![other] })]).events));
    let seconds = until_cancelled(&mut sim, 2 * GATHER).expect("it ends");
    assert!((GATHER - 3..=GATHER).contains(&seconds), "{seconds}");
    assert!(ships.iter().all(|&id| free(&sim, id)));
    assert_eq!(metal(&sim), n(1000));
}

/// Ships that wait in their places are not idle: under fire they keep to the fusion and do not go for the attacker.
#[test]
fn ships_under_fire_keep_to_the_fusion() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut sim = world_on(profile, Control::Idle, MapDef::empty());
        let ships = four(&mut sim);
        let foe = sim.content.as_ref().unwrap().key("tower").unwrap();
        let foe = sim.spawn_def(foe, PlayerId(1), at(500, 300), (Fixed::ONE, Fixed::ZERO)).unwrap();
        // Roots' idle ships answer only at high movement autonomy.
        for &id in &ships {
            let [_, special] = sim.autonomy.levels(id);
            sim.autonomy.give(id, [2, special]);
        }
        let now = sim.clock;
        sim.step(&[]);
        sim.engagement.note_hit(ships[0], now, foe);
        sim.step(&[]);
        assert_eq!(sim.weapons.attack_of(ships[0]), Some(foe), "{profile:?}: an idle ship goes for it");
        let out = sim.step(&[press(&ships)]);
        let begun = out.events.iter().any(|e| matches!(e, SimEvent::FusionStarted { .. }));
        assert!(begun && !cancelled(&out.events), "{profile:?}: begun {begun}");
        let joined = (0..(GATHER + 60) * TICK_HZ).any(|_| {
            for &id in &ships {
                if sim.unit(id).is_some() {
                    let now = sim.clock;
                    sim.engagement.note_hit(id, now, foe);
                }
            }
            let out = sim.step(&[]);
            assert!(!cancelled(&out.events), "{profile:?}: called off");
            out.events.iter().any(|e| matches!(e, SimEvent::Transformed { .. }))
        });
        assert!(joined, "{profile:?}");
    }
}

/// A special ordered at something far away takes a ship off its way: it is not in place where that takes it.
#[test]
fn a_ship_sent_off_by_another_special_is_not_in_place() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut sim = world_on(profile, Control::Idle, MapDef::empty());
        let ships = four(&mut sim);
        let foe = sim.content.as_ref().unwrap().key("tower").unwrap();
        let foe = sim.spawn_def(foe, PlayerId(1), at(1500, 1500), (Fixed::ONE, Fixed::ZERO)).unwrap();
        sim.step(&[press(&ships)]);
        sim.step(&[order(Order::Special { units: vec![ships[1]], slot: 1, target: Target::Entity(foe) })]);
        for _ in 0..(GATHER + 2) * TICK_HZ {
            sim.step(&[]);
            assert!(!guided(&sim, ships[0]), "{profile:?}: {:?}", sim.unit(ships[1]).unwrap().pos.to_f32());
        }
        assert!(ships.iter().all(|&id| !sim.specials.a2.federation.fusing(id)) && metal(&sim) == n(1000), "{profile:?}");
    }
}

/// A ship that cannot move does not hold the others for longer than the time to gather.
#[test]
fn a_ship_that_cannot_arrive_lets_the_time_run_out() {
    let mut sim = world();
    let ships = pair(&mut sim);
    sim.step(&[press(&ships)]);
    for &id in &ships {
        let u = sim.units.get_mut(id).unwrap();
        u.flags = u.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    }
    assert!(until_cancelled(&mut sim, GATHER + 2).is_some());
    assert!(ships.iter().all(|&id| !sim.specials.a2.federation.fusing(id)));
}

#[test]
fn another_order_to_one_ship_calls_it_off_for_all() {
    let mut sim = world();
    let ships = four(&mut sim);
    sim.step(&[press(&ships)]);
    sim.step(&[]);
    let out = sim.step(&[order(Order::move_to(vec![ships[1]], at(900, 0), false))]);
    assert!(cancelled(&out.events));
    assert!([0, 2, 3].iter().all(|&i| free(&sim, ships[i])));
    assert!(sim.unit(ships[1]).unwrap().target.is_some(), "it flies where it was sent");
    assert_eq!(metal(&sim), n(1000));
    // A stance is no order of that kind.
    let mut sim = world();
    let ships = four(&mut sim);
    sim.step(&[press(&ships)]);
    let out = sim.step(&[order(Order::Alert { units: ships.clone(), level: AlertState::Red })]);
    assert!(!cancelled(&out.events) && sim.specials.a2.federation.fusing(ships[0]));
}

#[test]
fn pressing_again_calls_it_off() {
    let mut sim = world();
    let ships = four(&mut sim);
    sim.step(&[press(&ships)]);
    sim.step(&[]);
    assert!(cancelled(&sim.step(&[press(&ships[..1])]).events));
    assert!(ships.iter().all(|&id| free(&sim, id)));
}

#[test]
fn too_little_metal_or_too_few_ships_start_nothing() {
    let mut sim = world();
    let ships = four(&mut sim);
    let out = sim.step(&[press(&ships[..3])]);
    assert!(out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "three are too few");
    sim.economy.spend(PlayerId(0), METAL as u8, n(950));
    let out = sim.step(&[press(&ships)]);
    assert!(cancelled(&out.events) && out.events.iter().any(|e| matches!(e, SimEvent::StartRefused { .. })));
    assert!(ships.iter().all(|&id| free(&sim, id)));
    assert_eq!(metal(&sim), n(50), "nothing is paid and nothing comes back");
}

/// An order of a computer player, a script or a bench scene names one ship; the nearest others that are free join it.
#[test]
fn an_order_to_one_ship_takes_the_nearest_others() {
    let order_by = |sim: &mut Sim, player, ship| {
        sim.step(&[Command { player, seq: 0, kind: CommandKind::Order(Order::Special { units: vec![ship], slot: 0, target: Target::None }) }]);
    };
    for by in [PlayerId(0), PlayerId::SCRIPT] {
        let mut sim = world();
        if by == PlayerId(0) {
            sim.ai_seats = vec![PlayerId(0)];
        }
        let ships = four(&mut sim);
        let far = put(&mut sim, "block", at(1500, 1500));
        order_by(&mut sim, by, ships[0]);
        assert!(!sim.specials.a2.federation.fusing(far));
        assert!(fused(&mut sim, GATHER + 60).is_some(), "{by:?}");
        assert!(sim.unit(far).is_some());
    }
}

#[test]
fn a_match_saved_at_any_point_plays_on_the_same() {
    for cube in [true, false] {
        let mut sim = world();
        let db = sim.content.clone().unwrap();
        let ships = if cube { four(&mut sim) } else { pair(&mut sim) };
        sim.step(&[press(&ships)]);
        let mut seen = (false, false);
        for tick in 0..(GATHER + 60) * TICK_HZ {
            let on = sim.specials.a2.federation.fusing(ships[0]);
            seen = (seen.0 | (on && !guided(&sim, ships[0])), seen.1 | guided(&sim, ships[0]));
            if tick % 20 == 0 {
                let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).expect("loads");
                assert_eq!(loaded.digest(), sim.digest());
                for _ in 0..3 {
                    assert_eq!(loaded.step(&[]).view.digest, sim.step(&[]).view.digest, "tick {tick}");
                }
            } else {
                sim.step(&[]);
            }
            if sim.unit(ships[0]).is_none() {
                break;
            }
        }
        assert_eq!(seen, (true, true));
        assert!(sim.unit(ships[0]).is_none(), "fused");
    }
}

/// Crews add up; hull, shields, energy and systems keep the share the ships had together; most votes decide the alert.
#[test]
fn the_fused_ship_has_what_its_ships_had() {
    let mut sim = world();
    let ships = four(&mut sim);
    for (i, &id) in ships.iter().enumerate() {
        let u = sim.units.get_mut(id).unwrap();
        u.hull[0] = n(if i == 0 { 40 } else { 200 });
        u.shields.now[0] = n(if i == 1 { 20 } else { 100 });
        u.crew.as_mut().unwrap()[0] = n(10 + i as i32);
        sim.edit_alert(id, if i == 3 { AlertState::Red } else { AlertState::Green });
    }
    sim.subsystems.edit(ships[2], |row| row.damage[1] = n(40).to_bits());
    sim.step(&[press(&ships)]);
    let id = fused(&mut sim, GATHER + 60).unwrap();
    let u = sim.unit(id).unwrap();
    let near = |a: Fixed, b: i32| (a - n(b)).abs() < n(2);
    assert!(near(u.hull[0], 1600 * 640 / 800), "{:?}", u.hull[0]);
    assert!(near(u.shields.now[0], 800 * 320 / 400), "{:?}", u.shields.now[0]);
    assert!((n(44)..=n(48)).contains(&u.crew.unwrap()[0]), "{:?}", u.crew.unwrap()[0]);
    assert_eq!(sim.alert_of(id), AlertState::Green);
    let damage = Fixed::from_bits(sim.subsystems.get(id).expect("hurt").damage[1]);
    assert!(damage > Fixed::ZERO && damage <= n(400 * 40 / 200), "{damage:?}");
}

#[test]
fn many_ships_make_several_groups() {
    let db = content(Profile::Sta2Classic);
    let (block, upper, lower) = (db.key("block").unwrap(), db.key("upper").unwrap(), db.key("lower").unwrap());
    let ship = |id: u32, def, x: i32| Candidate { id: EntityId(id), def, at: at(x, 0) };
    let row = |class: &str, min, max| MultiShipRow { class: class.into(), min, max };
    let ids = |made: Vec<Vec<Candidate>>| made.into_iter().map(|group| {
        let mut ids: Vec<_> = group.into_iter().map(|c| c.id.0).collect();
        ids.sort_unstable();
        ids
    }).collect::<Vec<_>>();
    // Two clusters of blocks, one ship over: the farthest starts, the one left over joins a group with room.
    let blocks: Vec<_> = [10, 20, 30, 40, 900, 910, 920, 930, 50].iter().enumerate().map(|(i, &x)| ship(i as u32 + 1, block, x)).collect();
    let made = ids(groups(&db, &[row("block", 4, 5)], blocks.clone()));
    assert_eq!(made.iter().map(Vec::len).sum::<usize>(), 9);
    assert!(made[0].starts_with(&[5, 6, 7, 8]) || made[0].ends_with(&[5, 6, 7, 8]), "{made:?}");
    // No room above the minimum: it stays out.
    let made = ids(groups(&db, &[row("block", 4, 4)], blocks));
    assert_eq!(made, [vec![5, 6, 7, 8], vec![1, 2, 3, 4]].to_vec());
    // Pairs take the nearest partner.
    let halves = vec![ship(1, upper, 0), ship(2, upper, 500), ship(3, lower, 480), ship(4, lower, 30), ship(5, lower, 90)];
    assert_eq!(ids(groups(&db, &[row("upper", 1, 1), row("lower", 1, 1)], halves)), [vec![2, 3], vec![1, 4]].to_vec());
}
