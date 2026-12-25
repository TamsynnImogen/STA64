//! What an explosion's ring does to the craft it reaches, and what those craft make of it: who the hit
//! names, what registers, the distance, phase-cloaked craft and the rows per target class. On authored
//! data only (every name and value invented).

use std::sync::Arc;

use sta_content::def::{BlastRows, GroundOrdnance};
use sta_content::{ContentDb, DefRef, Hardpoint, Lookup, MapDef, OrdnanceCrewLoss, Profile, SelfDestructBlast, UnitDef, WeaponDef, WeaponKind};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use super::Blast;
use crate::command::{Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, SimEvent, WorldSource};

const ARMADA2: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, y: i32) -> Vec3 {
    Vec3 { x: n(x), y: n(y), z: Fixed::ZERO }
}

fn blast() -> SelfDestructBlast {
    SelfDestructBlast { damage: n(60), radius_factor: Fixed::ONE, rate: n(300), variance: Fixed::ZERO, crew_loss: OrdnanceCrewLoss::default(), rows: None }
}

/// `bomb`: a craft whose self-destruct explosion has `rule`; `ship`, `soft` and the phase-cloaking
/// `ghost`: craft without shields; `shell`: artillery whose explosion has `rule`, with `edit` applied.
fn world(profile: Profile, rule: &SelfDestructBlast, edit: impl Fn(&mut WeaponDef)) -> Sim {
    world_with(profile, rule, edit, |_| {})
}

fn world_with(profile: Profile, rule: &SelfDestructBlast, edit: impl Fn(&mut WeaponDef), switch: impl Fn(&mut sta_content::Features)) -> Sim {
    let mut features = profile.features();
    switch(&mut features);
    let craft = |name: &str| {
        let mut u = UnitDef::new(name, "craft");
        u.hull = n(1000);
        u.crew = n(1000);
        u.maximum_crew = Some(n(1000));
        u.special_energy_max = n(1000);
        u
    };
    let mut bomb = craft("bomb");
    bomb.self_destruct_blast = Some(rule.clone());
    let mut ghost = craft("ghost");
    ghost.hardpoints = vec![Hardpoint { weapon: DefRef::new("phase"), node: "hp01".into(), arc: None }];
    let mut shielded = craft("shielded");
    shielded.shields = sta_content::ShieldDef { max: n(5000), ..Default::default() };
    let mut shell = WeaponDef::new("shell", "artillery", WeaponKind::Projectile);
    shell.ground_ordnance = Some(GroundOrdnance { explosion: "boom".into(), radius: n(200), life: 180, blast: Some(rule.clone()) });
    edit(&mut shell);
    let db = ContentDb::builder().profile(profile).features(features)
        .weapon(shell).weapon(WeaponDef::new("phase", "phasecloakdevice", WeaponKind::Beam))
        .unit(bomb).unit(ghost).unit(shielded).unit(craft("ship")).unit(craft("soft")).build().unwrap();
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 3,
        content: Arc::new(db),
        map: Arc::new(MapDef::empty()),
        options: GameOptions::default(),
        players: vec![seat(0), seat(1)],
    })
}

fn put(sim: &mut Sim, name: &str, owner: u8, pos: Vec3) -> EntityId {
    let key = sim.content.as_ref().unwrap().key(name).unwrap();
    sim.spawn_def(key, PlayerId(owner), pos, (Fixed::ONE, Fixed::ZERO)).unwrap()
}

/// A ring at the origin: an artillery round's from `source`, or (no weapon) the self-destruct's of a
/// `bomb` that is already gone, as a latinum load's or a mine array's is stored too.
fn ring(sim: &mut Sim, artillery: bool, source: EntityId) {
    let db = sim.content.clone().unwrap();
    let (def, weapon) = if artillery { (ContentKey::NONE, db.key("shell").unwrap()) } else { (db.key("bomb").unwrap(), ContentKey::NONE) };
    sim.specials.a2.blasts.push(Blast { source, def, weapon, at: Vec3::ZERO, radius: n(200), reached: Fixed::ZERO });
}

/// Steps for a second; every hit.
fn hits(sim: &mut Sim) -> Vec<(EntityId, EntityId, ContentKey)> {
    (0..TICK_HZ).flat_map(|_| sim.step(&[]).events).filter_map(|e| match e {
        SimEvent::Hit { target, by, weapon, .. } => Some((target, by, weapon)),
        _ => None,
    }).collect()
}

fn hull_lost(sim: &Sim, id: EntityId) -> Fixed {
    n(1000) - sim.unit(id).unwrap().hull[0]
}

/// The ring of a self-destruct (and so of a latinum load and a mine array) hurts what it reaches, but nobody
/// registers the hit: no enemy-hit time and no attacker to answer. An artillery round's does both, for an enemy
/// only. Before: every ring registered as its source's attack.
#[test]
fn only_an_artillery_ring_registers_with_the_craft_it_hits() {
    for profile in Profile::ALL {
        for artillery in [false, true] {
            let mut sim = world(profile, &blast(), |_| {});
            let gun = put(&mut sim, "ship", 0, at(3000, 0));
            let friend = put(&mut sim, "ship", 0, at(-50, 0));
            let enemy = put(&mut sim, "ship", 1, at(50, 0));
            ring(&mut sim, artillery, gun);
            let hits = hits(&mut sim);
            let by = if artillery { gun } else { EntityId::NONE };
            for target in [friend, enemy] {
                assert!(hits.contains(&(target, by, ContentKey::NONE)), "{profile:?}, artillery {artillery}: {hits:?}");
            }
            assert!(hits.iter().all(|h| (h.1, h.2) == (by, ContentKey::NONE)), "{profile:?}, artillery {artillery}");
            let now = sim.clock;
            assert_eq!(sim.alerts.since_hit(enemy, now).is_some(), artillery, "{profile:?}, artillery {artillery}");
            assert_eq!(sim.alerts.since_hit(friend, now), None, "{profile:?}, artillery {artillery}: no enemy's hit");
            if !artillery {
                assert_eq!(sim.engagement.hit_of(enemy), None, "{profile:?}: no attacker");
                assert_eq!(sim.engagement.hit_of(friend), None, "{profile:?}: no attacker");
            }
            assert!(hull_lost(&sim, enemy) > Fixed::ZERO && hull_lost(&sim, friend) > Fixed::ZERO, "{profile:?}: both are hurt");
        }
    }
}

/// `registerTargetHit = 0` on the launcher silences its shots, not the ring its round leaves: the ring names no
/// ordnance (read from the hooks, static).
#[test]
fn an_artillery_ring_registers_whatever_its_launcher_says() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut sim = world(profile, &blast(), |shell| shell.fleet_policy.suppress_retaliation = true);
        let db = sim.content.clone().unwrap();
        let gun = put(&mut sim, "ship", 0, at(3000, 0));
        let enemy = put(&mut sim, "ship", 1, at(50, 0));
        let shot = SimEvent::Hit { target: enemy, by: gun, weapon: db.key("shell").unwrap(), facing: 0, shield: Fixed::ZERO, hull: Fixed::ONE, at: Vec3::ZERO };
        assert_eq!(shot.registered_hit(Some(&db)), None, "{profile:?}: the shot itself");
        ring(&mut sim, true, gun);
        hits(&mut sim);
        assert!(sim.alerts.since_hit(enemy, sim.clock).is_some(), "{profile:?}: the ring");
    }
}

/// The launcher's damage channels are its shots' rule, not the ring's (read from the executables, static).
/// Before: a launcher that may not hurt hulls left a ring that did not either.
#[test]
fn a_launchers_damage_channels_do_not_reach_its_ring() {
    for profile in ARMADA2 {
        let lost = |edit: &dyn Fn(&mut WeaponDef)| {
            let mut sim = world(profile, &blast(), edit);
            let gun = put(&mut sim, "ship", 0, at(3000, 0));
            let enemy = put(&mut sim, "ship", 1, at(50, 0));
            ring(&mut sim, true, gun);
            hits(&mut sim);
            hull_lost(&sim, enemy)
        };
        let plain = lost(&|_| {});
        let one = || Lookup { base: Fixed::ONE, ..Lookup::default() };
        let barred = lost(&|shell| {
            shell.damage_controls = Some(Box::new(sta_content::def::WeaponDamageControls {
                can_damage_shields: false, can_damage_hull: false, shield: one(), hull: one(),
            }));
        });
        assert!(plain > Fixed::ZERO, "{profile:?}");
        assert_eq!(barred, plain, "{profile:?}");
    }
}

/// Nor does its shield bypass: the ring's damage meets the shields. Before: a launcher whose shots pass the shields
/// left a ring that passed them too.
#[test]
fn a_launchers_shield_bypass_does_not_reach_its_ring() {
    for profile in ARMADA2.into_iter().chain([Profile::Native]) {
        let mut sim = world(profile, &blast(), |shell| {
            shell.uni_ordnance = Some(Box::new(sta_content::def::UniOrdnanceDef {
                damage_mode: 1, rolls: 0, effects: Default::default(), drain_rates: [Fixed::ZERO; 4], extra_weapon: None,
                extra_timer_reset: true, boarding_rate: Fixed::ZERO, boarding_subtract: false,
            }));
        });
        let gun = put(&mut sim, "ship", 0, at(3000, 0));
        let enemy = put(&mut sim, "shielded", 1, at(50, 0));
        let before = sim.unit(enemy).unwrap().shields.now;
        ring(&mut sim, true, gun);
        hits(&mut sim);
        let after = sim.unit(enemy).unwrap().shields.now;
        assert!(after.iter().zip(&before).any(|(a, b)| a < b), "{profile:?}: the shields take it");
        assert_eq!(hull_lost(&sim, enemy), Fixed::ZERO, "{profile:?}");
    }
}

/// A repulsion wave is an explosion without a team: the craft it reaches register no attack (Armada II family: read from
/// the executable, static; Native as well, by choice). Before: they answered its caster. Armada I, not read, keeps that.
#[test]
fn a_repulsion_wave_registers_only_in_armada_i() {
    use sta_content::{A2Effect, A2SpecialDef, A2Target, stock_special::StockSpecial};
    for profile in Profile::ALL {
        let mut wave = WeaponDef::new("push", "push", WeaponKind::Beam);
        wave.a2_special = Some(A2SpecialDef {
            effect: A2Effect::Stock(StockSpecial::Repulsion { force: n(60), cone_cos: Some(Fixed::ZERO) }),
            target: A2Target::Point, duration: 7, flight: 1, max_targets: 1, hit_condition: 0, projectile: false,
        });
        let plain = WeaponDef::new("plain", "phaser", WeaponKind::Beam);
        let db = ContentDb::builder().profile(profile).weapon(wave).weapon(plain).build().unwrap();
        let hit = |weapon: &str| SimEvent::Hit {
            target: EntityId(1), by: EntityId(2), weapon: db.key(weapon).unwrap(), facing: 0, shield: Fixed::ZERO, hull: Fixed::ONE, at: Vec3::ZERO,
        };
        let caster = (profile == Profile::Sta1Classic).then_some((EntityId(1), EntityId(2)));
        assert_eq!(hit("push").registered_hit(Some(&db)), caster, "{profile:?}");
        assert_eq!(hit("plain").registered_hit(Some(&db)), Some((EntityId(1), EntityId(2))), "{profile:?}");
    }
}

/// A hit on a phase-cloaked craft in its dying phase takes nothing off the phase, as the damage routine returns first
/// (read from the executables, static); Native counts it. Before: it counted everywhere.
#[test]
fn a_hit_on_a_phase_cloaked_dying_craft_shortens_nothing_outside_native() {
    use crate::command::Edit;
    use crate::specials::CloakState;
    for profile in Profile::ALL {
        for cloaked in [false, true] {
            let mut sim = world_with(profile, &blast(), |_| {}, |features| features.dying_phase = true);
            let db = sim.content.clone().unwrap();
            let ghost = put(&mut sim, "ghost", 1, at(50, 0));
            let kill = Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::Damage(ghost, n(1_000_000))) };
            sim.step(&[kill]);
            assert!(sim.is_dying(ghost), "{profile:?}");
            if cloaked {
                sim.specials.cloak.insert(ghost, CloakState::Cloaked);
            }
            assert_eq!(sim.specials.phased(&db, sim.units.get(ghost).unwrap()), cloaked, "{profile:?}");
            let from = sim.events.len();
            sim.events.push(SimEvent::Hit {
                target: ghost, by: EntityId::NONE, weapon: ContentKey::NONE, facing: 0, shield: Fixed::ZERO, hull: Fixed::ONE, at: Vec3::ZERO,
            });
            let counts = !cloaked || profile == Profile::Native;
            assert_eq!(sim.hits_on_dying(&db, from), if counts { vec![ghost] } else { Vec::new() }, "{profile:?}, cloaked {cloaked}");
        }
    }
}

/// The distance to a ring's middle is the one in space, for every ring: a craft high above it takes less, and one
/// higher than the ring reaches nothing. Before: only an artillery ring looked at the height.
#[test]
fn height_counts_for_every_ring() {
    for profile in Profile::ALL {
        for artillery in [false, true] {
            let mut sim = world(profile, &blast(), |_| {});
            let gun = put(&mut sim, "ship", 0, at(3000, 0));
            let (level, above, out) = (put(&mut sim, "ship", 1, at(60, 0)), put(&mut sim, "ship", 1, at(-60, 80)), put(&mut sim, "ship", 1, at(0, 260)));
            ring(&mut sim, artillery, gun);
            for _ in 0..TICK_HZ {
                for id in [level, above, out] {
                    // Craft drift back to the plane by themselves: hold their heights.
                    sim.units.get_mut(id).unwrap().pos.y = if id == level { Fixed::ZERO } else if id == above { n(80) } else { n(260) };
                }
                sim.step(&[]);
            }
            let reached = [level, above, out].map(|id| hull_lost(&sim, id));
            assert!(reached[0] > reached[1] && reached[1] > Fixed::ZERO, "{profile:?}, artillery {artillery}: {reached:?}");
            assert_eq!(reached[2], Fixed::ZERO, "{profile:?}, artillery {artillery}: above the ring's reach");
        }
    }
}

/// A ring passes a phase-cloaked craft over: no damage, and no hit it could register (read from the executables,
/// static). Before: the hit was sent, without damage, and stamped the craft.
#[test]
fn a_ring_passes_a_phase_cloaked_craft_over() {
    for profile in Profile::ALL {
        let mut sim = world(profile, &blast(), |_| {});
        let gun = put(&mut sim, "ship", 0, at(3000, 0));
        let ghost = put(&mut sim, "ghost", 1, at(50, 0));
        let plain = put(&mut sim, "ghost", 1, at(-50, 0));
        let cloak = Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::Cloak { units: vec![ghost], on: true }) };
        sim.step(&[cloak]);
        let db = sim.content.clone().unwrap();
        for _ in 0..(20 * TICK_HZ) {
            if sim.specials.phased(&db, sim.units.get(ghost).unwrap()) {
                break;
            }
            sim.step(&[]);
        }
        assert!(sim.specials.phased(&db, sim.units.get(ghost).unwrap()), "{profile:?}: phased");
        ring(&mut sim, true, gun);
        let hits = hits(&mut sim);
        assert!(sim.specials.phased(&db, sim.units.get(ghost).unwrap()), "{profile:?}: still phased");
        assert!(hits.iter().any(|h| h.0 == plain), "{profile:?}: the uncloaked one is hit");
        assert!(hits.iter().all(|h| h.0 != ghost), "{profile:?}: {hits:?}");
        assert_eq!(sim.alerts.since_hit(ghost, sim.clock), None, "{profile:?}");
    }
}

/// A shockwave's damage and crew keys take the row for the class of the craft they hit, in Armada I and the Armada
/// II family alike (read from the executables, static). Before: the rows were ignored.
#[test]
fn a_ring_takes_the_row_for_the_targets_class() {
    let table = |value: i32| Lookup { rows: vec![(Arc::from("soft"), n(value))].into(), ..Lookup::default() };
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let lost = |rule: &SelfDestructBlast| {
            let mut sim = world(profile, rule, |_| {});
            let (hard, soft) = (put(&mut sim, "ship", 1, at(60, 0)), put(&mut sim, "soft", 1, at(-60, 0)));
            ring(&mut sim, false, EntityId(4000));
            for _ in 0..TICK_HZ {
                sim.step(&[]);
            }
            let row = |id: EntityId| {
                let u = sim.unit(id).unwrap();
                (n(1000) - u.hull[0]) + (n(1000) - u.crew.map_or(n(1000), |c| c[0]))
            };
            (row(hard), row(soft))
        };
        let (hard, soft) = lost(&blast());
        assert!(hard > Fixed::ZERO && soft > Fixed::ZERO, "{profile:?}");
        let rows = BlastRows { damage: table(0), ..BlastRows::default() };
        let (hard_rows, soft_rows) = lost(&SelfDestructBlast { rows: Some(Arc::new(rows)), ..blast() });
        assert!(hard_rows > Fixed::ZERO, "{profile:?}: no row for it, the plain value");
        assert_eq!(soft_rows, Fixed::ZERO, "{profile:?}: its own row");
    }
}
