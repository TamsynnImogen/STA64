//! What stands still on a paused craft ([`super::Specials::update_skipped`]) and what runs on. Invented names and values.

use std::sync::Arc;

use sta_content::lifecycle::{ReplaceClass, ReplaceDef, ReplaceEntry};
use sta_content::stock_special::StockSpecial;
use sta_content::{
    A1SpecialDef, A1SpecialKind, A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile, ResourceWeaponDef, UnitDef,
    WeaponDef, WeaponKind,
};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::CloakState;
use crate::combat::boarding::Party;
use crate::command::{Command, CommandKind, Order, Subsystem, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::event::SimEvent;
use crate::view::{Relation, UnitFlags};
use crate::{Sim, WorldSource};

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
/// Ticks of every pause here.
const PAUSE: u64 = 60;
/// Ticks until `fx_changer` replaces itself.
const CHANGE: u64 = 100;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: Fixed::ZERO }
}

fn db(profile: Profile) -> Arc<ContentDb> {
    let mut cloak = WeaponDef::new("fx_cloak", "cloakingdevice", WeaponKind::Beam);
    cloak.effect_ticks = 30;
    let mut halt = WeaponDef::new("fx_halt", "cannonimp", WeaponKind::Projectile);
    let mut data = A1SpecialDef::new(A1SpecialKind::Stasis);
    (data.radius, data.duration_ticks) = (n(100), PAUSE as u32);
    halt.a1_special = Some(data);
    halt.base.special = Some(true);
    (halt.range, halt.initial_shot_delay_modifier) = (n(1000), Some(Fixed::ZERO));
    let mut tool = WeaponDef::new("fx_tool", "phaser", WeaponKind::Beam);
    tool.range = n(200);
    let mut gun = WeaponDef::new("fx_gun", "phaser", WeaponKind::Beam);
    (gun.range, gun.damage, gun.refire, gun.initial_shot_delay_modifier) = (n(300), Fixed::ONE, 40, Some(Fixed::ZERO));
    let mut boost = WeaponDef::new("fx_boost", "speed_boost", WeaponKind::Beam);
    boost.a2_special = Some(A2SpecialDef {
        effect: A2Effect::Stock(StockSpecial::SpeedBoost { multiplier: n(2) }),
        target: A2Target::Immediate, duration: 0, projectile: false, flight: 1, max_targets: 1, hit_condition: 0,
    });
    let mut song = WeaponDef::new("fx_song", "deathchant", WeaponKind::Projectile);
    song.ordnance_effect = Some(sta_content::weapon::OrdnanceEffect::Chant {
        fire: n(2), repair: Fixed::ONE, damage: Fixed::ONE, speed: Fixed::ONE, duration: 40,
    });
    let mut mint = WeaponDef::new("fx_mint", "resourceweapon", WeaponKind::Beam);
    mint.resource = Some(ResourceWeaponDef {
        add: [n(30), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO], crew: Fixed::ZERO, one_time: false, always_player: true, always_ai: true,
    });
    let mut change = WeaponDef::new("fx_change", "replaceweapon", WeaponKind::Beam);
    let class = ReplaceClass { odf: "fx_inert".into(), weight: 1, offset: [Fixed::ZERO; 3] };
    change.replace = Some(ReplaceDef {
        instant: [true; 3], delay: CHANGE, mode: 0, required_officers: None, entries: vec![ReplaceEntry { condition: None, classes: vec![class] }],
        options: sta_content::lifecycle::ReplaceOptions { cycle: 5000, ..Default::default() },
    });
    let ship = |name: &str, class: &str, mounts: &[&str]| {
        let mut u = UnitDef::new(name, class);
        u.race = "fx".into();
        u.hardpoints = mounts.iter().map(|&m| Hardpoint { weapon: DefRef::new(m), node: "hp01".into(), arc: None }).collect();
        u.movement = MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
        u.system_hit_points = [n(100); 5];
        u.repair.system_times = [Some(Fixed::ONE); 5];
        u.repair.repair_rate = Some(Fixed::ONE);
        u.repair.recycles_in_place = Some(true);
        u.stats.health_rate = Some(n(5));
        u.casualty.life_support_loss = Fixed::ONE;
        (u.shields.max, u.shields.recharge) = (n(100), Fixed::ONE);
        (u.hull, u.sensor) = (n(1000), n(1000));
        (u.special_energy_max, u.special_energy_rate) = (n(200), Fixed::ONE);
        (u.crew, u.maximum_crew) = (n(100), Some(n(100)));
        (u.facility, u.has_crew) = (Some(true), Some(true));
        u
    };
    let mut wide = ship("fx_wide", "craft", &[]);
    wide.radius = n(20);
    let mut slow = ship("fx_slow", "craft", &[]);
    slow.build.ticks = 3000;
    // Mends far less than a point by itself here; a repair ship's beam works at a multiple of the same rate.
    let mut inert = ship("fx_inert", "craft", &[]);
    inert.stats.health_rate = Some(Fixed::from_f64(0.01));
    Arc::new(ContentDb::builder().profile(profile).features(profile.features())
        .weapon(cloak).weapon(halt).weapon(tool).weapon(gun).weapon(boost).weapon(mint).weapon(change).weapon(song)
        .unit(ship("fx_armed", "craft", &["fx_gun"])).unit(ship("fx_booster", "craft", &["fx_boost"]))
        .unit(ship("fx_minter", "craft", &["fx_mint"])).unit(ship("fx_changer", "craft", &["fx_change"]))
        .unit(ship("fx_ship", "craft", &["fx_cloak"])).unit(ship("fx_halter", "craft", &["fx_halt"]))
        .unit(ship("fx_mender", "repairship", &["fx_tool"])).unit(slow).unit(inert).unit(wide).build().unwrap())
}

fn scene(profile: Profile) -> (Sim, Arc<ContentDb>) {
    let db = db(profile);
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(1), seat(2), seat(3)], options: GameOptions::default(),
    });
    sim.economy.set_personnel(PlayerId(1), Some(n(500)), None);
    (sim, db)
}

fn spawn(sim: &mut Sim, name: &str, player: u8, x: i32) -> EntityId {
    let key = sim.content().unwrap().key(name).unwrap();
    sim.spawn_def(key, PlayerId(player), at(x), (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn steps(sim: &mut Sim, count: u64) {
    for _ in 0..count {
        sim.step(&[]);
    }
}

fn edit(sim: &mut Sim, id: EntityId, f: impl FnOnce(&mut crate::world::Entity)) {
    f(sim.units.get_mut(id).unwrap());
}

/// A part of a craft's own update: what starts it, and what shows whether it went on.
struct Part {
    name: &'static str,
    class: &'static str,
    start: fn(&mut Sim, &ContentDb, EntityId, EntityId),
    read: fn(&Sim, EntityId, EntityId) -> String,
}

/// The ticks left of every wait of the weapons of `id`.
fn waits(sim: &Sim, id: EntityId) -> String {
    let mut sim = sim.clone();
    let now = sim.clock;
    let left: Vec<i64> = sim.weapons.waits().chain(sim.specials.weapon_waits()).filter(|(of, _)| *of == id)
        .map(|(_, until)| *until as i64 - now as i64).filter(|&left| left > 0).collect();
    assert!(left.len() < 2, "{left:?}");
    format!("{left:?}")
}

/// `start` and `read` get the craft that is paused and another one of the same team.
const PARTS: &[Part] = &[
    Part {
        name: "hull", class: "fx_ship",
        start: |sim, _, id, _| edit(sim, id, |u| u.hull[0] = n(500)),
        read: |sim, id, _| format!("{:?}", sim.units.get(id).unwrap().hull[0]),
    },
    Part {
        name: "shields", class: "fx_ship",
        start: |sim, _, id, _| edit(sim, id, |u| u.shields.now[0] = n(1)),
        read: |sim, id, _| format!("{:?}", sim.units.get(id).unwrap().shields.now[0]),
    },
    Part {
        name: "special energy", class: "fx_ship",
        start: |sim, db, id, _| assert!(sim.specials.set_energy(&sim.units, db, id, n(10))),
        read: |sim, id, _| format!("{:?}", sim.specials.energy_of(id)),
    },
    Part {
        name: "engaging cloak", class: "fx_ship",
        start: |sim, _, id, _| assert!(sim.specials.cloak.insert(id, CloakState::Engaging(20)).is_none()),
        read: |sim, id, _| format!("{:?}", sim.specials.cloak_state(id)),
    },
    Part {
        name: "recloak wait", class: "fx_ship",
        start: |sim, _, id, _| sim.specials.set_recloak(id, 500),
        read: |sim, id, _| format!("{:?}", sim.specials.recloak.get(id)),
    },
    Part {
        name: "system repair", class: "fx_ship",
        start: |sim, _, id, _| assert!(sim.edit_subsystem_damage(id, Subsystem::Sensors, n(50))),
        read: |sim, id, _| format!("{:?}", sim.subsystem_state(id, Subsystem::Sensors).unwrap().1),
    },
    Part {
        name: "lost life support", class: "fx_ship",
        start: |sim, _, id, _| assert!(sim.edit_subsystem_switch(id, Subsystem::LifeSupport, false)),
        read: |sim, id, _| format!("{:?}", sim.units.get(id).unwrap().crew),
    },
    Part {
        name: "recrew", class: "fx_ship",
        start: |sim, _, id, _| {
            edit(sim, id, |u| u.crew = Some([n(20), n(100)]));
            assert!(sim.order_recrew(PlayerId(1), &[id], Some(true)));
        },
        read: |sim, id, _| format!("{:?}", sim.units.get(id).unwrap().crew),
    },
    Part {
        name: "spin", class: "fx_ship",
        start: |sim, _, id, _| edit(sim, id, |u| {
            u.flags = u.flags.with(UnitFlags::ENGINES_OFF, true);
            u.omega = Fixed::ONE;
        }),
        read: |sim, id, _| format!("{:?}", sim.units.get(id).unwrap().heading),
    },
    Part {
        name: "recycling", class: "fx_slow",
        start: |sim, _, id, _| assert!(sim.apply_decommission(PlayerId(1), &[id], None)),
        read: |sim, id, _| format!("{:?}", sim.recycles.job_of(id).unwrap().left),
    },
    Part {
        name: "repair ship at work", class: "fx_mender",
        start: |sim, _, id, other| {
            edit(sim, other, |u| u.hull[0] = n(100));
            sim.repairs.set_beam(id, other, false);
        },
        // Whole points: the beam's, not the target's own.
        read: |sim, _, other| format!("{}", sim.units.get(other).unwrap().hull[0].to_f32() as i32),
    },
    Part {
        name: "reload", class: "fx_armed",
        start: |sim, _, id, _| sim.weapons.delay_mount(sim.clock, id, 1, 0, 500),
        read: |sim, id, _| waits(sim, id),
    },
    Part {
        name: "wait of a special weapon", class: "fx_booster",
        start: |sim, _, id, _| sim.specials.a2.set_cooldown_for_test(id, 0, sim.clock + 500),
        read: |sim, id, _| waits(sim, id),
    },
    Part {
        name: "wait of an older special weapon", class: "fx_halter",
        start: |sim, _, id, _| sim.specials.a1.seed_wait(id, 0, sim.clock + 500),
        read: |sim, id, _| waits(sim, id),
    },
    Part {
        name: "reload of a granted weapon", class: "fx_ship",
        start: |sim, db, id, _| {
            let gun = db.key("fx_gun").unwrap();
            sim.specials.fleet_cool_extra(id, gun, sim.clock + 500);
        },
        read: |sim, id, _| waits(sim, id),
    },
    Part {
        name: "income of a resource weapon", class: "fx_minter",
        start: |_, _, _, _| {},
        read: |sim, _, _| format!("{:?}", sim.economy.stock_of(PlayerId(1))),
    },
    Part {
        name: "timed effect on it", class: "fx_ship",
        start: |sim, db, id, other| sim.specials.begin_chant(id, other, db.key("fx_song").unwrap(), sim.clock + 40),
        read: |sim, id, _| format!("{:?}", sim.specials.a2_chant(sim.content.as_ref().unwrap(), id, sim.clock)),
    },
    Part {
        name: "lifetime of a clone", class: "fx_ship",
        start: |sim, _, id, _| sim.specials.a1.clone_until_for_test(id, sim.clock + 500),
        read: |sim, id, _| format!("{:?}", sim.specials.a1.view(sim.clock, &sim.units, None).statuses.iter()
            .find(|s| s.unit == id && s.kind == super::a1::StatusKind::Clone).map(|s| s.until.unwrap() - sim.clock)),
    },
];

fn part(profile: Profile, part: &Part) -> (Sim, EntityId, EntityId) {
    let (mut sim, db) = scene(profile);
    let id = spawn(&mut sim, part.class, 1, 0);
    let other = spawn(&mut sim, "fx_inert", 1, 60);
    (part.start)(&mut sim, &db, id, other);
    steps(&mut sim, 1);
    (sim, id, other)
}

#[test]
fn a_paused_craft_keeps_everything_of_its_own_update() {
    for profile in FAMILY {
        // Stock Armada II grants no weapons.
        for p in PARTS.iter().filter(|p| p.name != "reload of a granted weapon" || profile.has_fo_hook()) {
            let (mut sim, id, other) = part(profile, p);
            let what = format!("{profile:?}: {}", p.name);
            let read = |sim: &Sim| (p.read)(sim, id, other);
            let mut free = sim.clone();
            let before = read(&sim);
            steps(&mut free, PAUSE - 1);
            assert_ne!(read(&free), before, "{what}: does nothing even when free");
            sim.specials.a1.pause(id, sim.clock + PAUSE);
            steps(&mut sim, PAUSE / 2);
            let mut sim = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("loads");
            steps(&mut sim, PAUSE / 2 - 1);
            assert_eq!(read(&sim), before, "{what}: went on");
            steps(&mut sim, PAUSE);
            assert_ne!(read(&sim), before, "{what}: did not go on afterwards");
        }
    }
}

/// Armada I (interim) and Native (ours): the craft stops, the rest runs on.
#[test]
fn outside_the_family_the_pool_refills_during_a_pause() {
    for profile in [Profile::Native, Profile::Sta1Classic] {
        let p = PARTS.iter().find(|p| p.name == "special energy").unwrap();
        let (mut sim, id, other) = part(profile, p);
        let before = (p.read)(&sim, id, other);
        sim.specials.a1.pause(id, sim.clock + PAUSE);
        steps(&mut sim, PAUSE / 2);
        assert_ne!((p.read)(&sim, id, other), before, "{profile:?}");
    }
}

/// The boarders' way is counted by the craft they board.
#[test]
fn a_party_does_not_reach_a_paused_craft() {
    for profile in FAMILY {
        let (mut sim, _) = scene(profile);
        let (carrier, target) = (spawn(&mut sim, "fx_ship", 2, 0), spawn(&mut sim, "fx_ship", 1, 60));
        sim.transports.send(Party {
            arrive: sim.clock + 10, seq: 0, target, size: n(5), strength: Fixed::ONE, race: "fx".into(), team: PlayerId(2), source: carrier,
        });
        let coming = |sim: &Sim| sim.has_incoming_hostile_party(target, PlayerId(1));
        let mut free = sim.clone();
        steps(&mut free, 12);
        assert!(!coming(&free), "{profile:?}: does not arrive even when free");
        sim.specials.a1.pause(target, sim.clock + PAUSE);
        steps(&mut sim, PAUSE);
        assert!(coming(&sim), "{profile:?}: arrived during the pause");
        steps(&mut sim, 12);
        assert!(!coming(&sim), "{profile:?}: never arrives");
    }
}

/// A craft paused at warp or on its way into it goes on at the speed and the place in its ramp it had.
#[test]
fn a_pause_keeps_a_warp() {
    use crate::movement::approach_tests as warp;
    for profile in FAMILY {
        for warm_up in [None, Some(60)] {
            let mut sim = warp::sim(warp::db(profile, Some(1100)));
            let key = sim.content().unwrap().key("st_seer").unwrap();
            let ahead = (Fixed::ZERO, Fixed::ONE);
            let ship = sim.spawn_def(key, PlayerId(1), Vec3::ZERO, ahead).unwrap();
            let to = Vec3 { z: n(20_000), ..Vec3::ZERO };
            sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::MoveWarp { units: vec![ship], to, queue: false, mode: None }) }]);
            let ramped = |sim: &Sim| sim.approach_warp.ramp(ship).is_some();
            for _ in 0..300 {
                if ramped(&sim) {
                    break;
                }
                sim.step(&[]);
            }
            assert!(ramped(&sim), "{profile:?}: never warps");
            // `None`: on its way in.
            steps(&mut sim, warm_up.unwrap_or(2));
            let mut free = sim.clone();
            let (pos, speed) = (sim.units.get(ship).unwrap().pos, sim.units.get(ship).unwrap().speed);
            sim.specials.a1.pause(ship, sim.clock + PAUSE);
            steps(&mut sim, PAUSE);
            let held = sim.units.get(ship).unwrap();
            assert_eq!((held.pos, held.speed), (pos, speed), "{profile:?}, {warm_up:?}");
            let mut sim = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("loads");
            for _ in 0..20 {
                sim.step(&[]);
                free.step(&[]);
                let place = |sim: &Sim| (sim.units.get(ship).unwrap().pos, sim.units.get(ship).unwrap().speed, sim.approach_warp.phase(ship));
                assert_eq!(place(&sim), place(&free), "{profile:?}, {warm_up:?}: flies on as if there had been no pause");
            }
        }
    }
}

/// The weapon a ship carries pauses whom the made shot pauses: everybody but the shooter and its allies.
#[test]
fn a_ships_own_temporal_weapon_holds_neutral_and_cloaked_craft_too() {
    for (profile, all) in FAMILY.map(|p| (p, true)).into_iter().chain([(Profile::Sta1Classic, false)]) {
        let (mut sim, _) = scene(profile);
        let caster = spawn(&mut sim, "fx_halter", 1, 0);
        let own = spawn(&mut sim, "fx_ship", 1, 380);
        let enemy = spawn(&mut sim, "fx_ship", 2, 400);
        let hidden = spawn(&mut sim, "fx_ship", 2, 420);
        let neutral = spawn(&mut sim, "fx_ship", 3, 440);
        let away = spawn(&mut sim, "fx_ship", 2, 900);
        for (from, to) in [(1, 3), (3, 1)] {
            assert!(sim.set_relation(PlayerId(from), PlayerId(to), Relation::Neutral));
        }
        edit(&mut sim, hidden, |u| u.flags = u.flags.with(UnitFlags::CLOAKED, true));
        sim.specials.cloak.insert(hidden, CloakState::Cloaked);
        steps(&mut sim, 1);
        let mut events = sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![caster], slot: 0, target: Target::Point(at(400)) }) }]).events;
        for _ in 0..30 {
            if sim.specials.stasis(enemy, sim.clock) {
                break;
            }
            events.extend(sim.step(&[]).events);
        }
        let warnings: Vec<_> = events.iter().filter_map(|e| match e {
            SimEvent::PauseLanded { owner, at, .. } => Some((*owner, *at)),
            _ => None,
        }).collect();
        // Armada I's own warning is not read.
        assert_eq!(warnings, vec![(PlayerId(1), at(400)); usize::from(all)], "{profile:?}: the computer warns once");
        let held = [caster, own, enemy, hidden, neutral, away].map(|id| sim.specials.stasis(id, sim.clock));
        assert_eq!(held, [false, false, true, all, all, false], "{profile:?}");
    }
}

/// A ship that has just fired is held: it fires again as much later as the pause was long, saved in the middle or not.
#[test]
fn a_pause_puts_the_next_shot_off_by_its_length() {
    for (profile, held) in FAMILY.map(|p| (p, true)).into_iter().chain([(Profile::Sta1Classic, false), (Profile::Native, false)]) {
        let (mut sim, _) = scene(profile);
        let ship = spawn(&mut sim, "fx_armed", 1, 0);
        let target = spawn(&mut sim, "fx_ship", 2, 100);
        sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![ship], target }) }]);
        let next = |sim: &mut Sim| (1..400).find(|_| {
            sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == ship))
        }).expect("fires");
        next(&mut sim);
        let free = next(&mut sim.clone());
        sim.specials.a1.pause(ship, sim.clock + PAUSE);
        let mut saved = sim.clone();
        steps(&mut saved, PAUSE / 2);
        let mut saved = Sim::from_snapshot(&saved.snapshot(), saved.content.clone()).expect("loads");
        let shots = [next(&mut sim), PAUSE / 2 + next(&mut saved)];
        // Outside the family the reload runs on, and the shot comes as soon as the ship is free.
        let expected = if held { free + PAUSE } else { free.max(PAUSE + 1) };
        assert_eq!(shots, [expected; 2], "{profile:?}: {free} without a pause");
    }
}

/// A replacement weapon's delay stands still with the other weapons' waits.
#[test]
fn a_pause_puts_a_replacement_off_by_its_length() {
    for profile in FAMILY {
        let (mut sim, _) = scene(profile);
        let ship = spawn(&mut sim, "fx_changer", 1, 0);
        let gone = |sim: &mut Sim| (1..400).find(|_| {
            sim.step(&[]);
            sim.units.get(ship).is_none()
        }).expect("is replaced");
        steps(&mut sim, 1);
        let free = gone(&mut sim.clone());
        sim.replacements.seed_wait(ship, 0, sim.clock + 50);
        let ready = sim.replacements.ready_at(ship, 0).unwrap();
        sim.specials.a1.pause(ship, sim.clock + PAUSE);
        steps(&mut sim, PAUSE / 2);
        let mut sim = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("loads");
        assert_eq!(sim.replacements.ready_at(ship, 0), Some(ready + PAUSE / 2), "{profile:?}: reload");
        assert_eq!(PAUSE / 2 + gone(&mut sim), free + PAUSE, "{profile:?}");
    }
}

/// Nobody pushes a paused craft away; whoever overlaps it gives way by itself.
#[test]
fn a_paused_craft_is_not_pushed_and_the_other_gives_way() {
    for profile in FAMILY {
        let (mut sim, _) = scene(profile);
        let (ship, other) = (spawn(&mut sim, "fx_wide", 1, 0), spawn(&mut sim, "fx_wide", 1, 10));
        let place = |sim: &Sim, id| sim.units.get(id).unwrap().pos;
        let mut free = sim.clone();
        steps(&mut free, PAUSE / 2);
        assert_ne!(place(&free, ship), at(0), "{profile:?}: not pushed even when free");
        sim.specials.a1.pause(ship, sim.clock + PAUSE);
        steps(&mut sim, PAUSE / 2);
        assert_eq!(place(&sim, ship), at(0), "{profile:?}");
        let (from, to) = (at(0), place(&sim, other));
        assert!(crate::world::distance_squared(from, to) > crate::world::distance_squared(at(0), at(35)), "{profile:?}: {to:?}");
    }
}

/// An asteroid field does not push a paused craft out either.
#[test]
fn a_field_does_not_push_a_paused_craft_out() {
    for profile in FAMILY {
        let (mut sim, _) = scene(profile);
        sim.regions.push(sta_content::Region {
            kind: sta_content::RegionKind::AsteroidField, odf: "fx_rocks".into(), shape: sta_content::RegionShape::Sphere { centre: at(20), radius: n(60) },
        });
        let ship = spawn(&mut sim, "fx_wide", 1, 0);
        sim.units.get_mut(ship).unwrap().pos = at(0);
        let mut free = sim.clone();
        free.push_out_of_fields();
        assert_ne!(free.units.get(ship).unwrap().pos, at(0), "{profile:?}: not pushed even when free");
        sim.specials.a1.pause(ship, sim.clock + PAUSE);
        sim.push_out_of_fields();
        assert_eq!(sim.units.get(ship).unwrap().pos, at(0), "{profile:?}");
    }
}

/// The idle time after which a granted cannon starts its delay cycle anew stands still too.
#[test]
fn a_pause_puts_off_a_granted_cannons_idle_time() {
    for profile in FAMILY {
        let (mut sim, db) = scene(profile);
        let ship = spawn(&mut sim, "fx_ship", 1, 0);
        let gun = db.key("fx_gun").unwrap();
        sim.specials.add_fleet_extra_weapon(ship, gun, 5000);
        let mut place = crate::combat::weapons::CannonProgress::default();
        place.reset_at = Some(sim.clock + 500);
        sim.specials.set_granted_cycle(ship, gun, place);
        sim.specials.a1.pause(ship, sim.clock + PAUSE);
        steps(&mut sim, PAUSE / 2);
        assert_eq!(waits(&sim, ship), "[500]", "{profile:?}");
        steps(&mut sim, PAUSE);
        assert_eq!(waits(&sim, ship), format!("[{}]", 500 - PAUSE / 2), "{profile:?}");
    }
}

/// A craft held while it dies stays that much longer.
#[test]
fn a_paused_craft_stays_in_its_dying_phase() {
    for profile in FAMILY {
        let (mut sim, db) = scene(profile);
        let ship = spawn(&mut sim, "fx_ship", 1, 0);
        sim.units.get_mut(ship).unwrap().hull[0] = Fixed::ZERO;
        sim.start_dying(&db, vec![(ship, None)]);
        assert!(sim.dying.contains(ship), "{profile:?}: the fixture");
        let gone = |sim: &mut Sim| (1..600).find(|_| {
            sim.step(&[]);
            sim.units.get(ship).is_none()
        }).expect("goes");
        let free = gone(&mut sim.clone());
        sim.specials.a1.pause(ship, sim.clock + PAUSE);
        assert_eq!(gone(&mut sim), free + PAUSE, "{profile:?}");
    }
}
