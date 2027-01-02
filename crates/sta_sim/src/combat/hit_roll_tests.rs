//! SIM-73: the hit roll and per-target damage, through the whole sim on the
//! fake content with authored weapon keys.

use std::sync::Arc;

use sta_content::{ContentDb, Features, Lookup, WeaponDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Edit, Order};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

fn table(base: f64, rows: &[(&str, f64)]) -> Lookup {
    Lookup { base: Fixed::from_f64(base), rows: rows.iter().map(|(n, v)| (Arc::<str>::from(*n), Fixed::from_f64(*v))).collect() }
}

/// `fake::db()` with the two switches set and `patch` applied to every weapon.
fn db(hit_roll: bool, target_damage: bool, patch: impl Fn(&mut WeaponDef)) -> ContentDb {
    db_with(
        |f| {
            f.weapon_hit_roll = hit_roll;
            f.weapon_target_damage = target_damage;
        },
        patch,
        |_| {},
    )
}

/// `fake::db()` with `switches` applied to its features and the patches to every weapon and unit.
fn db_with(switches: impl Fn(&mut Features), weapon: impl Fn(&mut WeaponDef), unit: impl Fn(&mut sta_content::UnitDef)) -> ContentDb {
    let fake = sta_content::fake::db();
    let mut features: Features = fake.features().clone();
    switches(&mut features);
    let mut b = ContentDb::builder().profile(fake.profile()).features(features);
    for u in fake.units() {
        let mut u = u.clone();
        unit(&mut u);
        b = b.unit(u);
    }
    for w in fake.weapons() {
        let mut w = w.clone();
        weapon(&mut w);
        b = b.weapon(w);
    }
    b.build().unwrap()
}

/// As [`db`], with only the target-mask switch as given.
fn masks(on: bool, weapon: impl Fn(&mut WeaponDef), unit: impl Fn(&mut sta_content::UnitDef)) -> ContentDb {
    db_with(|f| f.weapon_target_masks = on, weapon, unit)
}

/// A cruiser ordered to attack `target_def`, 300 units ahead, both at rest.
/// Returns `(shots fired, hits, damage of the first hit)` of the cruiser over
/// `ticks` ticks, and the final digest.
fn fight(db: ContentDb, target_def: &str, ticks: u64) -> (usize, usize, Option<Fixed>, u64) {
    fight_with(db, target_def, ticks, |_, _, _| {})
}

/// As [`fight`], with `prep(sim, target, tick)` run before every step.
fn fight_with(db: ContentDb, target_def: &str, ticks: u64, prep: impl Fn(&mut Sim, EntityId, u64)) -> (usize, usize, Option<Fixed>, u64) {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let (cruiser, target) = (db.key("fx_cruiser").unwrap(), db.key(target_def).unwrap());
    let setup = GameSetup { seed: 7, map: Arc::new(sta_content::MapDef::empty()), content: Arc::new(db), players: vec![seat(1), seat(2)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let shooter: EntityId = sim.spawn_def(cruiser, PlayerId(1), v(2000, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let target: EntityId = sim.spawn_def(target, PlayerId(2), v(2000, 2300), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) };
    let (mut fired, mut hits, mut first) = (0, 0, None);
    for t in 0..ticks {
        prep(&mut sim, target, t);
        let cmds = if t == 0 { vec![order.clone()] } else { Vec::new() };
        for e in sim.step(&cmds).events {
            match e {
                SimEvent::Fired { shooter: s, .. } if s == shooter => fired += 1,
                SimEvent::Hit { by, shield, hull, .. } if by == shooter => {
                    hits += 1;
                    first.get_or_insert(shield + hull);
                }
                _ => {}
            }
        }
    }
    (fired, hits, first, sim.digest())
}

const TICKS: u64 = 600;

#[test]
fn switches_off_change_nothing_whatever_the_keys_say() {
    let plain = fight(db(false, false, |_| {}), "fx_frigate", TICKS);
    let keyed = fight(
        db(false, false, |w| {
            w.base.hit_chance = Some(table(0.0, &[]));
            w.base.damage_base = Some(table(5.0, &[("fx_frigate", 1.0)]));
        }),
        "fx_frigate",
        TICKS,
    );
    assert!(plain.0 > 3 && plain.1 > 3, "the cruiser fires and hits");
    assert_eq!(plain, keyed, "same shots, hits, damage and digest");
}

#[test]
fn a_zero_chance_never_hits_a_craft_that_can_move() {
    let (fired, hits, ..) = fight(db(true, false, |w| w.base.hit_chance = Some(table(0.0, &[]))), "fx_frigate", TICKS);
    assert!(fired > 3, "{fired} shots");
    assert_eq!(hits, 0);
}

/// Every shot that misses is told as missed right after its `Fired`, in the same tick and for the same mount and
/// target, so the drawing can fly it past; a shot that hits is not.
#[test]
fn a_miss_is_told_after_its_fired_and_a_hit_is_not() {
    let told = |chance: f64| {
        let db = db(true, false, |w| w.base.hit_chance = Some(table(chance, &[])));
        let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
        let (cruiser, frigate) = (db.key("fx_cruiser").unwrap(), db.key("fx_frigate").unwrap());
        let setup = GameSetup { seed: 7, map: Arc::new(sta_content::MapDef::empty()), content: Arc::new(db), players: vec![seat(1), seat(2)], options: GameOptions::default() };
        let mut sim = Sim::from_setup(&setup);
        let shooter: EntityId = sim.spawn_def(cruiser, PlayerId(1), v(2000, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let target: EntityId = sim.spawn_def(frigate, PlayerId(2), v(2000, 2300), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) };
        let (mut fired, mut missed) = (0, 0);
        for t in 0..TICKS {
            let cmds = if t == 0 { vec![order.clone()] } else { Vec::new() };
            // The mount and weapon of the cruiser's last `Fired` at the target that no `ShotMissed` has answered yet.
            let mut open = None;
            for e in sim.step(&cmds).events {
                match e {
                    SimEvent::Fired { shooter: s, weapon, hardpoint, target: crate::command::Target::Entity(at) } if s == shooter && at == target => {
                        fired += 1;
                        open = Some((weapon, hardpoint));
                    }
                    SimEvent::ShotMissed { shooter: s, weapon, hardpoint, target: at } => {
                        assert_eq!((s, at), (shooter, target));
                        assert_eq!(open.take(), Some((weapon, hardpoint)), "tick {t}: a miss follows its own `Fired`");
                        missed += 1;
                    }
                    _ => {}
                }
            }
        }
        (fired, missed)
    };
    let (fired, missed) = told(0.0);
    assert!(fired > 3, "{fired} shots");
    assert_eq!(missed, fired, "every shot at a craft that can move misses and says so");
    let (fired, missed) = told(2.0);
    assert!(fired > 3, "{fired} shots");
    assert_eq!(missed, 0, "a shot that hits is not told as missed");
}

#[test]
fn the_row_for_the_target_replaces_the_base_chance() {
    let patch = |w: &mut WeaponDef| w.base.hit_chance = Some(table(0.0, &[("other.odf", 0.0), ("FX_Frigate.odf", 2.0)]));
    let (fired, hits, ..) = fight(db(true, false, patch), "fx_frigate", TICKS);
    assert!(fired > 3 && hits > 0, "{fired} shots, {hits} hits");
    // Every beam hits on its tick; a torpedo still in flight at the end is the only shortfall.
    assert!(fired - hits <= 2, "{fired} shots, {hits} hits");
}

#[test]
fn the_target_at_rest_takes_its_stop_modifier() {
    let patch = |w: &mut WeaponDef| {
        w.base.hit_chance = Some(table(0.0, &[]));
        w.base.to_hit.to_hit_stop = Some(Fixed::from_int(2));
        // The moving-state terms do not count for units at rest.
        w.base.to_hit.to_hit_impulse = Some(Fixed::from_int(-5));
        w.base.to_hit.impulse_to_hit = Some(Fixed::from_int(-5));
    };
    let (fired, hits, ..) = fight(db(true, false, patch), "fx_frigate", TICKS);
    assert!(fired > 3 && fired - hits <= 2, "{fired} shots, {hits} hits");
    let never = |w: &mut WeaponDef| {
        w.base.hit_chance = Some(table(1.0, &[]));
        w.base.to_hit.stop_to_hit = Some(Fixed::from_int(-2));
    };
    assert_eq!(fight(db(true, false, never), "fx_frigate", TICKS).1, 0, "the shooter at rest takes its own stop modifier");
}

#[test]
fn a_target_that_cannot_move_is_always_hit() {
    // Exactly as with the switch off: no draw is made for it.
    let rolled = fight(db(true, false, |w| w.base.hit_chance = Some(table(0.0, &[]))), "fx_station", TICKS);
    let plain = fight(db(false, false, |w| w.base.hit_chance = Some(table(0.0, &[]))), "fx_station", TICKS);
    assert!(rolled.1 > 3, "{} hits", rolled.1);
    assert_eq!((rolled.0, rolled.1, rolled.2), (plain.0, plain.1, plain.2));
}

#[test]
fn a_half_chance_hits_some_and_misses_some_and_repeats() {
    let run = || fight(db(true, false, |w| w.base.hit_chance = Some(table(0.5, &[]))), "fx_frigate", 3000);
    let (fired, hits, _, digest) = run();
    assert!(hits > fired / 5 && hits < fired * 4 / 5, "{fired} shots, {hits} hits");
    assert_eq!(run().3, digest, "the roll is deterministic");
}

#[test]
fn a_damage_row_for_the_target_replaces_the_plain_damage() {
    let plain = fight(db(false, true, |_| {}), "fx_frigate", TICKS).2.unwrap();
    let rowed = fight(db(false, true, |w| w.base.damage_base = Some(table(99.0, &[("fx_frigate.odf", 1.0)]))), "fx_frigate", TICKS).2.unwrap();
    assert_eq!(rowed, Fixed::ONE);
    assert!(plain > Fixed::ONE);
    // A table with no row for this target leaves the plain value.
    let other = fight(db(false, true, |w| w.base.damage_base = Some(table(99.0, &[("fx_station.odf", 1.0)]))), "fx_frigate", TICKS).2.unwrap();
    assert_eq!(other, plain);
}

#[test]
fn the_keys_are_digested_only_under_their_switch() {
    let chance = |w: &mut WeaponDef| w.base.hit_chance = Some(table(0.5, &[("fx_frigate", 0.25)]));
    let rows = |w: &mut WeaponDef| w.base.damage_base = Some(table(9.0, &[("fx_frigate", 1.0)]));
    // Off: the keys are typed only and the pinned fake hash holds.
    assert_eq!(db(false, false, chance).hash(), sta_content::fake::db().hash());
    assert_eq!(db(false, false, rows).hash(), sta_content::fake::db().hash());
    // On: a key the rule reads moves the hash; the other rule's key does not.
    assert_ne!(db(true, false, chance).hash(), db(true, false, |_| {}).hash());
    assert_eq!(db(true, false, rows).hash(), db(true, false, |_| {}).hash());
    assert_ne!(db(false, true, rows).hash(), db(false, true, |_| {}).hash());
    assert_eq!(db(false, true, chance).hash(), db(false, true, |_| {}).hash());
    let modifier = |w: &mut WeaponDef| w.base.to_hit.to_hit_stop = Some(Fixed::ONE);
    assert_ne!(db(true, false, modifier).hash(), db(true, false, |_| {}).hash());
}

#[test]
fn the_mask_switch_off_changes_nothing() {
    let plain = fight(masks(false, |_| {}, |_| {}), "fx_frigate", TICKS);
    let keyed = fight(masks(false, |w| w.base.targets.enemy_craft = Some(false), |u| u.stats.can_only_attack_planets = Some(true)), "fx_frigate", TICKS);
    // (The digests differ: the switch and a weapon's masks are part of the content.)
    let events = |r: (usize, usize, Option<Fixed>, u64)| (r.0, r.1, r.2);
    assert_eq!(events(plain), events(keyed));
    // On, with no key set: the defaults allow enemy craft and stations, as before.
    assert_eq!(events(fight(masks(true, |_| {}, |_| {}), "fx_frigate", TICKS)), events(plain));
    assert_eq!(events(fight(masks(true, |_| {}, |_| {}), "fx_station", TICKS)), events(fight(masks(false, |_| {}, |_| {}), "fx_station", TICKS)));
}

#[test]
fn a_weapon_that_may_not_target_enemy_craft_does_not_fire() {
    let no_craft = |w: &mut WeaponDef| w.base.targets.enemy_craft = Some(false);
    assert_eq!(fight(masks(true, no_craft, |_| {}), "fx_frigate", TICKS).0, 0);
    // The same flag is asked of an enemy station too.
    assert_eq!(fight(masks(true, no_craft, |_| {}), "fx_station", TICKS).0, 0);
    // `targetLocation` lifts every mask.
    let located = |w: &mut WeaponDef| {
        w.base.targets.enemy_craft = Some(false);
        w.base.targets.location = Some(true);
    };
    assert!(fight(masks(true, located, |_| {}), "fx_frigate", TICKS).0 > 3);
}

#[test]
fn enemy_buildings_and_planets_only_limit_the_weapon() {
    let no_buildings = |w: &mut WeaponDef| w.base.targets.enemy_buildings = Some(false);
    assert_eq!(fight(masks(true, no_buildings, |_| {}), "fx_station", TICKS).0, 0);
    assert!(fight(masks(true, no_buildings, |_| {}), "fx_frigate", TICKS).0 > 3, "craft are still targets");
    let planets_only = |w: &mut WeaponDef| w.base.targets.enemy_planets_only = Some(true);
    assert_eq!(fight(masks(true, planets_only, |_| {}), "fx_frigate", TICKS).0, 0);
}

#[test]
fn a_shooter_that_only_attacks_planets_fires_at_nothing_else() {
    let only = |u: &mut sta_content::UnitDef| u.stats.can_only_attack_planets = Some(true);
    assert_eq!(fight(masks(true, |_| {}, only), "fx_frigate", TICKS).0, 0);
}

#[test]
fn the_units_mask_keys_are_digested_under_their_switch_and_a_weapons_always() {
    let weapon = |w: &mut WeaponDef| w.base.targets.enemy_buildings = Some(false);
    let unit = |u: &mut sta_content::UnitDef| u.stats.can_attack_planets = Some(true);
    assert_eq!(masks(false, |_| {}, unit).hash(), sta_content::fake::db().hash());
    assert_ne!(masks(false, weapon, |_| {}).hash(), sta_content::fake::db().hash(), "the specials ask a weapon's masks without it");
    assert_ne!(masks(true, weapon, |_| {}).hash(), masks(true, |_| {}, |_| {}).hash());
    assert_ne!(masks(true, |_| {}, unit).hash(), masks(true, |_| {}, |_| {}).hash());
}

/// All hits (shield + hull) of the cruiser on a frigate under the casualty model.
fn hit_amounts(target_damage: bool, weapon: impl Fn(&mut WeaponDef)) -> Vec<Fixed> {
    let db = db_with(
        |f| {
            f.crew_loss_on_hit = true;
            f.weapon_target_damage = target_damage;
        },
        weapon,
        |_| {},
    );
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let (cruiser, target) = (db.key("fx_cruiser").unwrap(), db.key("fx_station").unwrap());
    let setup = GameSetup { seed: 7, map: Arc::new(sta_content::MapDef::empty()), content: Arc::new(db), players: vec![seat(1), seat(2)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let shooter = sim.spawn_def(cruiser, PlayerId(1), v(2000, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let target = sim.spawn_def(target, PlayerId(2), v(2000, 2300), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) };
    let mut out = Vec::new();
    for t in 0..TICKS {
        let cmds = if t == 0 { vec![order.clone()] } else { Vec::new() };
        for e in sim.step(&cmds).events {
            if let SimEvent::Hit { by, shield, hull, .. } = e
                && by == shooter
            {
                out.push(shield + hull);
            }
        }
    }
    out
}

#[test]
fn a_variance_row_for_the_target_replaces_the_plain_spread() {
    let flat = |w: &mut WeaponDef| {
        w.damage_variance = Fixed::ZERO;
        w.base.damage_variance = Some(table(0.0, &[("fx_station.odf", 5.0)]));
    };
    let distinct = |v: &[Fixed]| {
        let mut v = v.to_vec();
        v.sort();
        v.dedup();
        v.len()
    };
    let off = hit_amounts(false, flat);
    let on = hit_amounts(true, flat);
    assert!(off.len() > 3 && on.len() > 3, "{off:?} {on:?}");
    // Per weapon kind the plain spread is zero, so off gives one amount per weapon.
    assert!(distinct(&on) > distinct(&off), "the row spreads the damage: {on:?} vs {off:?}");
}

#[test]
fn variance_rows_are_digested_only_under_their_switch_and_cloak_enable_always() {
    let rows = |w: &mut WeaponDef| w.base.damage_variance = Some(table(1.0, &[("fx_frigate", 3.0)]));
    let cloak = |w: &mut WeaponDef| w.base.cloak_enable = Some(true);
    assert_eq!(db(false, false, rows).hash(), sta_content::fake::db().hash());
    assert_ne!(db(false, true, rows).hash(), db(false, true, |_| {}).hash());
    let cloak_db = |on: bool, patch: &dyn Fn(&mut WeaponDef)| db_with(|f| f.weapon_cloak_fire = on, patch, |_| {});
    assert_ne!(cloak_db(false, &cloak).hash(), sta_content::fake::db().hash(), "the specials ask for it without the switch");
    assert_ne!(cloak_db(true, &cloak).hash(), cloak_db(true, &|_| {}).hash());
}

/// The fake content under `profile`, with that profile's own switch table, `weapon` applied to
/// every weapon. The station stands for one without a physics file: no movement control.
fn in_profile(profile: sta_content::Profile, weapon: impl Fn(&mut WeaponDef)) -> ContentDb {
    in_profile_with(profile, weapon, |u| {
        if u.odf == "fx_station" {
            u.movement_control = false;
        }
    })
}

/// [`in_profile`] with `unit` applied to every unit instead of the station's default.
fn in_profile_with(profile: sta_content::Profile, weapon: impl Fn(&mut WeaponDef), unit: impl Fn(&mut sta_content::UnitDef)) -> ContentDb {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for u in fake.units() {
        let mut u = u.clone();
        unit(&mut u);
        b = b.unit(u);
    }
    for w in fake.weapons() {
        let mut w = w.clone();
        weapon(&mut w);
        b = b.weapon(w);
    }
    b.build().unwrap()
}

/// The Fleet Operations engines keep the stock target rows, target masks and hit roll (Roots
/// with its own changes, below).
#[test]
fn the_fleet_operations_profiles_keep_the_stock_rows_masks_and_hit_roll() {
    use sta_content::Profile;
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let rowed = fight(in_profile(profile, |w| w.base.damage_base = Some(table(99.0, &[("fx_frigate.odf", 1.0)]))), "fx_frigate", TICKS);
        assert_eq!(rowed.2, Some(Fixed::ONE), "{profile:?}: the target's row");
        let no_craft = fight(in_profile(profile, |w| w.base.targets.enemy_craft = Some(false)), "fx_frigate", TICKS);
        assert_eq!(no_craft.0, 0, "{profile:?}: the mask holds fire");
        let (fired, hits, ..) = fight(in_profile(profile, |w| w.base.hit_chance = Some(table(0.0, &[]))), "fx_frigate", TICKS);
        assert!(fired > 3, "{profile:?}: {fired} shots");
        assert_eq!(hits, 0, "{profile:?}: a zero chance never hits");
    }
}

/// The shooter's seat, its ally and an enemy of both ([`duel`]).
const DUEL_SEATS: (PlayerId, PlayerId, PlayerId) = (PlayerId(1), PlayerId(2), PlayerId(3));

/// A cruiser of the first seat with a frigate of `owner` 300 units ahead.
fn duel(profile: sta_content::Profile, owner: PlayerId) -> (Sim, EntityId, EntityId) {
    duel_of(profile, owner, Control::Idle, false)
}

/// [`duel`] with the shooter's seat under `control`; in a `mission` an idle seat stands for a computer side.
fn duel_of(profile: sta_content::Profile, owner: PlayerId, control: Control, mission: bool) -> (Sim, EntityId, EntityId) {
    let (me, ally, enemy) = DUEL_SEATS;
    let db = in_profile(profile, |_| {});
    let seat = |id: PlayerId| PlayerSetup { id, team: TeamId(id.0), race: "fx".into(), control: if id == me { control.clone() } else { Control::Idle } };
    let (cruiser, frigate) = (db.key("fx_cruiser").unwrap(), db.key("fx_frigate").unwrap());
    let mut map = sta_content::MapDef::empty();
    if mission {
        map.mission = Some("fx_mission.lua".into());
    }
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 7, map: Arc::new(map), content: Arc::new(db),
        players: vec![seat(me), seat(ally), seat(enemy)], options: GameOptions::default(),
    });
    for (a, b) in [(me, ally), (ally, me)] {
        sim.set_relation(a, b, crate::view::Relation::Ally);
    }
    let shooter = sim.spawn_def(cruiser, me, v(2000, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let target = sim.spawn_def(frigate, owner, v(2000, 2300), (Fixed::ZERO, Fixed::ONE)).unwrap();
    // It outlives every test here.
    sim.units.get_mut(target).unwrap().hull = [Fixed::from_int(1_000_000); 2];
    (sim, shooter, target)
}

/// What `shooter` does to `target` in [`TICKS`] ticks after `commands`.
fn duel_damage(sim: &mut Sim, shooter: EntityId, target: EntityId, commands: &[Command]) -> Fixed {
    let mut damage = Fixed::ZERO;
    for t in 0..TICKS {
        for e in sim.step(if t == 0 { commands } else { &[] }).events {
            if let SimEvent::Hit { target: hit, by, shield, hull, .. } = e && hit == target && by == shooter {
                damage = damage + shield + hull;
            }
        }
    }
    damage
}

/// The Armada II family: an attack, ordered by a player or a script or picked by the craft itself, ends when
/// the attacker comes to see its target otherwise: taken by the attacker's side or its ally, showing the
/// attacker's colours, or its owner now an ally. One taken by another enemy stays the target, and so does an
/// own ship that was ordered attacked and has not changed.
#[test]
fn an_attack_ends_when_its_target_turns_friendly_in_the_armada_two_family() {
    use sta_content::Profile;
    let (me, ally, enemy) = DUEL_SEATS;
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Turn { Taken(PlayerId), Shows(PlayerId), Alliance, Nothing }
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for by in [Some(me), Some(PlayerId::SCRIPT), None] {
            for (owner, turn, ends) in [
                (enemy, Turn::Taken(me), true),
                (enemy, Turn::Taken(ally), true),
                (enemy, Turn::Shows(me), true),
                (enemy, Turn::Alliance, true),
                (enemy, Turn::Nothing, false),
                (me, Turn::Nothing, false),
                (me, Turn::Shows(me), false),
            ] {
                if by.is_none() && owner == me {
                    continue;
                }
                let what = format!("{profile:?}, by {by:?}, {owner:?}, {turn:?}");
                let (mut sim, shooter, target) = duel(profile, owner);
                let order: Vec<Command> = by.map(|player| Command { player, seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) }).into_iter().collect();
                assert!(duel_damage(&mut sim, shooter, target, &order) > Fixed::ZERO, "{what}: before");
                match turn {
                    Turn::Taken(to) => {
                        assert!(sim.transfer_owner(PlayerId::SCRIPT, target, to), "{what}");
                        assert!(sim.set_perceived_owner(target, to), "{what}");
                    }
                    Turn::Shows(as_owner) => assert!(sim.set_perceived_owner(target, as_owner), "{what}"),
                    Turn::Alliance => assert!(sim.set_relation(me, enemy, crate::view::Relation::Ally), "{what}"),
                    Turn::Nothing => {}
                }
                assert!(!ends || sim.weapons.attack_of(shooter).is_none(), "{what}: ends at once");
                // What was in flight or burning at the change still lands.
                for _ in 0..60 {
                    sim.step(&[]);
                }
                assert_eq!(duel_damage(&mut sim, shooter, target, &[]) == Fixed::ZERO, ends, "{what}: after");
            }
        }
    }
}

/// The Armada II family: an ordered target taken by another enemy looks no different and stays the target.
#[test]
fn an_attack_goes_on_when_another_enemy_takes_the_target() {
    use sta_content::Profile;
    let (me, former, enemy) = DUEL_SEATS;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, shooter, target) = duel(profile, enemy);
        assert!(sim.set_relation(me, former, crate::view::Relation::Enemy));
        let order = Command { player: me, seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) };
        sim.step(&[order]);
        assert!(sim.transfer_owner(PlayerId::SCRIPT, target, former) && sim.set_perceived_owner(target, former));
        assert_eq!(sim.weapons.attack_of(shooter), Some(target), "{profile:?}");
    }
}

/// The Armada II family: a script's change of the real owner alone leaves the target looking as it did, and the
/// attack goes on, ordered or picked, on a human's and a computer's seat (measured in Roots).
#[test]
fn an_attack_goes_on_when_only_the_real_owner_changes() {
    use sta_content::Profile;
    let (me, ally, enemy) = DUEL_SEATS;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for control in [Control::Human, Control::Ai("any".into())] {
            for by in [Some(me), Some(PlayerId::SCRIPT), None] {
                for to in [me, ally] {
                    let what = format!("{profile:?}, {control:?}, by {by:?}, to {to:?}");
                    let (mut sim, shooter, target) = duel_of(profile, enemy, control.clone(), true);
                    let order: Vec<Command> = by.map(|player| Command { player, seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) }).into_iter().collect();
                    assert!(duel_damage(&mut sim, shooter, target, &order) > Fixed::ZERO, "{what}: before");
                    sim.step(&[script(Edit::Team(target, to))]);
                    assert_eq!(sim.units.get(target).unwrap().owner, to, "{what}");
                    assert_eq!(sim.perceived_owner(target), Some(enemy), "{what}: still shows the enemy");
                    assert!(duel_damage(&mut sim, shooter, target, &[]) > Fixed::ZERO, "{what}: after");
                }
            }
        }
    }
}

/// The Armada II family: when its target loses its crew, by a script or by fire, the attack of a human's craft
/// ends, ordered or picked, and that of a computer's goes on (measured in Roots). A mission's computer side counts
/// as a computer, an idle seat elsewhere as a human, and the AI-team flag a script leaves on a seat decides.
#[test]
fn a_target_that_loses_its_crew_ends_only_a_humans_attack() {
    use sta_content::Profile;
    let (me, _, enemy) = DUEL_SEATS;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (control, mission, flag, ends) in [
            (Control::Human, true, None, true),
            (Control::Ai("any".into()), false, None, false),
            (Control::Idle, true, None, false),
            // A seat nobody or an agent plays outside a mission.
            (Control::Idle, false, None, true),
            (Control::Human, true, Some((true, false)), false),
            (Control::Idle, true, Some((false, true)), true),
        ] {
            for by in [Some(me), Some(PlayerId::SCRIPT), None] {
                for shot in [false, true] {
                    let what = format!("{profile:?}, {control:?}, mission {mission}, flag {flag:?}, by {by:?}, shot {shot}");
                    let (mut sim, shooter, target) = duel_of(profile, enemy, control.clone(), mission);
                    if let Some((ai, lobby)) = flag {
                        sim.step(&[script(Edit::AiTeam { seat: me, ai, lobby })]);
                    }
                    let order: Vec<Command> = by.map(|player| Command { player, seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) }).into_iter().collect();
                    assert!(duel_damage(&mut sim, shooter, target, &order) > Fixed::ZERO, "{what}: before");
                    if shot {
                        lose_crew_to_a_hit(&mut sim, target);
                    } else {
                        sim.step(&[script(Edit::UnitCrew(target, Fixed::ZERO))]);
                    }
                    assert!(sim.subsystems.get(target).is_some_and(|r| r.derelict), "{what}: derelict");
                    assert_eq!(sim.weapons.attack_of(shooter), (!ends).then_some(target), "{what}: ends at once");
                    for _ in 0..60 {
                        sim.step(&[]);
                    }
                    assert_eq!(duel_damage(&mut sim, shooter, target, &[]) == Fixed::ZERO, ends, "{what}: after");
                }
            }
        }
    }
}

/// Native keeps shooting. (Armada I ends every attack: `a1_derelict_tests`.)
#[test]
fn a_target_that_loses_its_crew_stays_the_target_in_native() {
    use sta_content::Profile;
    let (me, _, enemy) = DUEL_SEATS;
    for control in [Control::Human, Control::Idle] {
        let (mut sim, shooter, target) = duel_of(Profile::Native, enemy, control.clone(), true);
        sim.step(&[Command { player: me, seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) }]);
        lose_crew_to_a_hit(&mut sim, target);
        assert_eq!(sim.weapons.attack_of(shooter), Some(target), "{control:?}");
    }
}

/// An order on a unit that is a derelict already stands on a human's seat too: on one the map placed so, from the
/// first tick, and on one whose crew went earlier in the same batch. An order before the loss ends.
#[test]
fn an_order_on_a_unit_already_derelict_stands() {
    use sta_content::Profile;
    let (me, _, enemy) = DUEL_SEATS;
    let attack = |player, seq, shooter, target| Command { player, seq, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = in_profile(profile, |_| {});
        let cruiser = db.key("fx_cruiser").unwrap();
        let mut map = sta_content::MapDef::empty();
        let hull = Fixed::from_int(1_000_000);
        map.objects = vec![sta_content::MapObject {
            odf: "fx_frigate".into(), owner: Some(enemy.0), pos: v(2000, 2300), heading: (Fixed::ZERO, Fixed::ONE), label: None,
            initial: Some(sta_content::InitialState { crew: Fixed::ZERO, hull, max_hull: hull }),
        }];
        let seat = |id: PlayerId| PlayerSetup { id, team: TeamId(id.0), race: "fx".into(), control: Control::Human };
        let mut sim = Sim::from_setup(&GameSetup { seed: 7, map: Arc::new(map), content: Arc::new(db), players: vec![seat(me), seat(enemy)], options: GameOptions::default() });
        let target = sim.units.iter().next().expect("the map's frigate").id;
        assert!(sim.subsystems.get(target).is_some_and(|r| r.derelict), "{profile:?}");
        assert!(sim.subsystems.take_lost_crews().is_empty(), "{profile:?}: nothing waits after the setup");
        let shooter = sim.spawn_def(cruiser, me, v(2000, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();
        sim.step(&[attack(me, 0, shooter, target)]);
        assert_eq!(sim.weapons.attack_of(shooter), Some(target), "{profile:?}: the map's derelict");
        assert!(duel_damage(&mut sim, shooter, target, &[]) > Fixed::ZERO, "{profile:?}: the map's derelict");

        for (crew_first, stands) in [(true, true), (false, false)] {
            let (mut sim, shooter, target) = duel_of(profile, enemy, Control::Human, false);
            let crew = Command { player: PlayerId::SCRIPT, seq: u32::from(!crew_first), kind: CommandKind::Edit(Edit::UnitCrew(target, Fixed::ZERO)) };
            sim.step(&[crew, attack(PlayerId::SCRIPT, u32::from(crew_first), shooter, target)]);
            assert!(sim.subsystems.get(target).is_some_and(|r| r.derelict), "{profile:?}");
            assert_eq!(sim.weapons.attack_of(shooter), stands.then_some(target), "{profile:?}: crew first {crew_first}");
        }
    }
}

fn script(edit: Edit) -> Command {
    Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(edit) }
}

/// The casualty routine takes the whole crew, as a hit does, and the tick ends.
fn lose_crew_to_a_hit(sim: &mut Sim, target: EntityId) {
    let unit = sim.units.get_mut(target).unwrap();
    let crew = unit.crew.expect("the frigate has a crew")[1];
    let mut ctx = crate::combat::casualty::Ctx { upgrades: &Default::default(), subsystems: &mut sim.subsystems, rng: &mut sim.rng, switches: &sim.switches, colonies: &mut sim.colonies, holds: None };
    assert!(crate::combat::casualty::kill_crew(unit, &mut ctx, crew));
    sim.end_attacks_on_lost_crews();
}

/// The Armada II family: an attack order is carried out on any craft, whoever owns it or seems to, without the
/// `targetAllied...` keys: an own, an allied or a neutral one, an own one that shows an enemy, an enemy that shows
/// the shooter's colours, and a derelict; ordered by a player or a mission script. Without an order an ally is
/// left alone.
#[test]
fn an_ordered_target_takes_damage_whoever_owns_it_in_the_armada_two_family() {
    use sta_content::Profile;
    let (me, ally, enemy) = DUEL_SEATS;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (what, owner, shows, derelict) in [
            ("own", me, None, false),
            ("allied", ally, None, false),
            ("neutral", crate::world::NEUTRAL, None, false),
            ("own showing an enemy", me, Some(enemy), false),
            ("enemy showing us", enemy, Some(me), false),
            ("own derelict", me, None, true),
        ] {
            for by in [Some(me), Some(PlayerId::SCRIPT), None] {
                let (mut sim, shooter, target) = duel(profile, owner);
                if let Some(shows) = shows {
                    assert!(sim.set_perceived_owner(target, shows));
                }
                if derelict {
                    sim.subsystems.edit(target, |r| r.derelict = true);
                }
                let order = by.map(|player| Command { player, seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) });
                let damage = duel_damage(&mut sim, shooter, target, &order.into_iter().collect::<Vec<_>>());
                if by.is_some() {
                    assert!(damage > Fixed::ZERO, "{profile:?}: {what}, ordered by {by:?}");
                } else if shows != Some(enemy) {
                    assert_eq!(damage, Fixed::ZERO, "{profile:?}: {what}, no order");
                }
            }
        }
    }
}

/// Roots' `hitChanceMod` 1 or 2 rolls a target that cannot move as a stopped one; any other mode
/// keeps it always hit, and no other game reads the mode.
#[test]
fn roots_hit_chance_mode_rolls_a_target_that_cannot_move() {
    use sta_content::Profile;
    let zero = |mode: i32| move |w: &mut WeaponDef| {
        w.base.hit_chance = Some(table(0.0, &[]));
        w.base.hit_chance_mode = mode;
    };
    for mode in [0, 3] {
        let (fired, hits, ..) = fight(in_profile(Profile::Fo4, zero(mode)), "fx_station", TICKS);
        assert!(fired > 3 && hits > 3, "mode {mode}: {fired} shots, {hits} hits");
    }
    for mode in [1, 2] {
        let (fired, hits, ..) = fight(in_profile(Profile::Fo4, zero(mode)), "fx_station", TICKS);
        assert!(fired > 3, "mode {mode}: {fired} shots");
        assert_eq!(hits, 0, "mode {mode}: rolled at a zero chance");
        let stop = move |w: &mut WeaponDef| {
            zero(mode)(w);
            w.base.to_hit.to_hit_stop = Some(Fixed::from_int(2));
        };
        let (fired, hits, ..) = fight(in_profile(Profile::Fo4, stop), "fx_station", TICKS);
        assert!(fired > 3 && fired - hits <= 2, "mode {mode}: counted as stopped, {fired} shots, {hits} hits");
    }
    let (_, hits, ..) = fight(in_profile(Profile::FleetOps4, zero(1)), "fx_station", TICKS);
    assert!(hits > 3, "FO 4 off Roots has no mode");
}

/// The sensor scrambler lowers the chance except under Roots' mode 2 and up; Roots makes no draw at a
/// chance of one or more.
#[test]
fn roots_modes_two_and_up_ignore_the_scrambler_and_a_sure_hit_draws_nothing() {
    use sta_content::Profile;
    let weapon = |profile, mode| {
        let mut w = WeaponDef::new("gun", "phaser", sta_content::WeaponKind::Beam);
        w.base.hit_chance_mode = mode;
        ContentDb::builder().profile(profile).weapon(w).build().unwrap()
    };
    let half = Fixed::from_f64(0.5);
    let sure = Some(Fixed::ONE);
    let draws = std::cell::Cell::new(0);
    let draw = |at: Fixed| { draws.set(draws.get() + 1); at };
    // A scrambler of one half against a sure chance and a draw of 0.75.
    let at = Fixed::from_f64(0.75);
    for (profile, mode, misses, drawn) in [
        (Profile::Sta2Classic, 2, true, 1),
        (Profile::Fo4, 0, true, 1),
        (Profile::Fo4, 1, true, 1),
        (Profile::Fo4, 2, false, 0),
        (Profile::Fo4, 5, false, 0),
    ] {
        draws.set(0);
        let db = weapon(profile, mode);
        let w = db.weapons().next().unwrap();
        assert_eq!(crate::combat::hit_roll::misses(&db, w, sure, half, Fixed::ONE, || draw(at)), misses, "{profile:?} mode {mode}");
        assert_eq!(draws.get(), drawn, "{profile:?} mode {mode}: draws");
    }
    // Stock Armada II draws even at a sure chance; Roots does not.
    for (profile, drawn) in [(Profile::Sta2Classic, 1), (Profile::Fo4, 0)] {
        draws.set(0);
        let db = weapon(profile, 0);
        let w = db.weapons().next().unwrap();
        assert!(!crate::combat::hit_roll::misses(&db, w, sure, Fixed::ZERO, Fixed::ONE, || draw(at)), "{profile:?}");
        assert_eq!(draws.get(), drawn, "{profile:?}: draws");
    }
}

/// How the target is put out of action before each step, for the sure-hit tests.
#[derive(Debug, Clone, Copy)]
enum Crippled {
    No,
    EnginesOff,
    TimedDisable,
    Derelict,
}

fn cripple(how: Crippled) -> impl Fn(&mut Sim, EntityId, u64) {
    move |sim, target, tick| match how {
        Crippled::No => {}
        Crippled::EnginesOff => {
            if let Some(u) = sim.units.get_mut(target) {
                u.flags = u.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
            }
        }
        Crippled::TimedDisable if tick == 0 => {
            let until = sim.clock + 100_000;
            sim.specials.hold_a2_for_test(target, crate::command::Subsystem::Engines, until);
        }
        Crippled::TimedDisable => {}
        Crippled::Derelict => sim.subsystems.edit(target, |r| r.derelict = true),
    }
}

fn zero_chance(mode: i32) -> impl Fn(&mut WeaponDef) {
    move |w: &mut WeaponDef| {
        w.base.hit_chance = Some(table(0.0, &[]));
        w.base.hit_chance_mode = mode;
    }
}

/// Armada II family: a craft whose engines are offline, switched off or held by a timed disable,
/// is always hit, with no draw; the same craft with its engines online is rolled.
#[test]
fn a_target_with_its_engines_offline_is_always_hit() {
    use sta_content::Profile;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let (fired, hits, ..) = fight_with(in_profile(profile, zero_chance(0)), "fx_frigate", TICKS, cripple(Crippled::No));
        assert!(fired > 3, "{profile:?}: {fired} shots");
        assert_eq!(hits, 0, "{profile:?}: engines online, rolled at a zero chance");
        for how in [Crippled::EnginesOff, Crippled::TimedDisable] {
            let (fired, hits, ..) = fight_with(in_profile(profile, zero_chance(0)), "fx_frigate", TICKS, cripple(how));
            assert!(fired > 3 && fired - hits <= 2, "{profile:?} {how:?}: {fired} shots, {hits} hits");
        }
    }
}

/// A derelict is always hit: in the Armada II family and, checked first, in every Roots mode.
#[test]
fn a_derelict_target_is_always_hit_in_every_roots_mode() {
    use sta_content::Profile;
    for (profile, mode) in [(Profile::Sta2Classic, 0), (Profile::FleetOps4, 0), (Profile::Fo4, 0), (Profile::Fo4, 1), (Profile::Fo4, 2)] {
        let (fired, hits, ..) = fight_with(in_profile(profile, zero_chance(mode)), "fx_frigate", TICKS, cripple(Crippled::Derelict));
        assert!(fired > 3 && fired - hits <= 2, "{profile:?} mode {mode}: {fired} shots, {hits} hits");
    }
}

/// Roots: a target with its engines offline is always hit unless `hitChanceMod` is 1 or 2, which
/// roll it with the normal target term.
#[test]
fn roots_modes_one_and_two_roll_a_target_with_its_engines_offline() {
    use sta_content::Profile;
    for mode in [0, 3] {
        let (fired, hits, ..) = fight_with(in_profile(Profile::Fo4, zero_chance(mode)), "fx_frigate", TICKS, cripple(Crippled::EnginesOff));
        assert!(fired > 3 && fired - hits <= 2, "mode {mode}: {fired} shots, {hits} hits");
    }
    for mode in [1, 2] {
        let (fired, hits, ..) = fight_with(in_profile(Profile::Fo4, zero_chance(mode)), "fx_frigate", TICKS, cripple(Crippled::EnginesOff));
        assert!(fired > 3, "mode {mode}: {fired} shots");
        assert_eq!(hits, 0, "mode {mode}: rolled at a zero chance");
        // The target is at rest and can move: its stop term counts, as for any rolled target.
        let stop = move |w: &mut WeaponDef| {
            zero_chance(mode)(w);
            w.base.to_hit.to_hit_stop = Some(Fixed::from_int(2));
        };
        let (fired, hits, ..) = fight_with(in_profile(Profile::Fo4, stop), "fx_frigate", TICKS, cripple(Crippled::EnginesOff));
        assert!(fired > 3 && fired - hits <= 2, "mode {mode}: the target term, {fired} shots, {hits} hits");
    }
}

/// Roots: under a mode below 2, a negative weapon-enhancer range factor on the shooter raises the
/// chance by its magnitude; mode 2 and up, a positive factor and the other games ignore it.
#[test]
fn roots_takes_a_negative_weapon_enhancer_off_the_chance_below_mode_two() {
    use sta_content::Profile;
    let weapon = |profile, mode| {
        let mut w = WeaponDef::new("gun", "phaser", sta_content::WeaponKind::Beam);
        w.base.hit_chance_mode = mode;
        ContentDb::builder().profile(profile).weapon(w).build().unwrap()
    };
    let half = Some(Fixed::from_f64(0.5));
    let at = Fixed::from_f64(0.75);
    for (profile, mode, enhancer, misses) in [
        (Profile::Fo4, 0, -0.5, false),
        (Profile::Fo4, 1, -0.5, false),
        (Profile::Fo4, 2, -0.5, true),
        (Profile::Fo4, 0, 0.5, true),
        (Profile::Fo4, 0, 1.0, true),
        (Profile::Sta2Classic, 0, -0.5, true),
        (Profile::FleetOps4, 0, -0.5, true),
    ] {
        let db = weapon(profile, mode);
        let w = db.weapons().next().unwrap();
        let drawn = std::cell::Cell::new(false);
        let got = crate::combat::hit_roll::misses(&db, w, half, Fixed::ZERO, Fixed::from_f64(enhancer), || { drawn.set(true); at });
        assert_eq!(got, misses, "{profile:?} mode {mode} enhancer {enhancer}");
        // Raised to a sure chance, Roots makes no draw.
        assert_eq!(drawn.get(), misses, "{profile:?} mode {mode} enhancer {enhancer}: draw");
    }
}

/// Armada I and the native rules make no hit roll: the hit-roll keys still change nothing there,
/// whether the target's engines are offline or it is a derelict.
#[test]
fn armada_one_and_native_keep_no_hit_roll_for_crippled_targets() {
    use sta_content::Profile;
    for profile in [Profile::Sta1Classic, Profile::Native] {
        assert!(!profile.features().weapon_hit_roll, "{profile:?}");
        for how in [Crippled::No, Crippled::EnginesOff, Crippled::Derelict] {
            let plain = fight_with(in_profile(profile, |_| {}), "fx_frigate", TICKS, cripple(how));
            let keyed = fight_with(in_profile(profile, zero_chance(1)), "fx_frigate", TICKS, cripple(how));
            assert!(plain.0 > 3 && plain.1 > 3, "{profile:?} {how:?}: {plain:?}");
            assert_eq!(plain, keyed, "{profile:?} {how:?}");
        }
    }
}

const A2_FAMILY: [sta_content::Profile; 4] =
    [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4];

/// The cruiser standing still: no top speed, with or without a movement control.
fn still_cruiser(control: bool) -> impl Fn(&mut sta_content::UnitDef) {
    move |u| {
        if u.odf == "fx_cruiser" {
            u.movement = sta_content::MoveStats::STATIC;
            u.movement_control = control;
        }
    }
}

/// Armada II family: a shooter the engines give no movement control always hits (their zero
/// over zero), in every Roots mode; the target's own sure hits are unchanged.
#[test]
fn a_shooter_with_no_movement_control_always_hits() {
    for profile in A2_FAMILY {
        for mode in [0, 1, 2] {
            let db = in_profile_with(profile, zero_chance(mode), still_cruiser(false));
            let (fired, hits, ..) = fight(db, "fx_frigate", TICKS);
            assert!(fired > 3 && fired - hits <= 2, "{profile:?} mode {mode}: {fired} shots, {hits} hits");
        }
        // The same shooter with a control is rolled.
        let db = in_profile_with(profile, zero_chance(0), still_cruiser(true));
        let (fired, hits, ..) = fight(db, "fx_frigate", TICKS);
        assert!(fired > 3, "{profile:?}: {fired} shots");
        assert_eq!(hits, 0, "{profile:?}: a shooter with a control is rolled");
    }
    // Outside the family the rule stays: no top speed, no shooter terms, rolled.
    let native = db_with(|f| f.weapon_hit_roll = true, zero_chance(0), still_cruiser(false));
    assert_eq!(native.profile(), sta_content::Profile::Native);
    let (fired, hits, ..) = fight(native, "fx_frigate", TICKS);
    assert!(fired > 3, "Native: {fired} shots");
    assert_eq!(hits, 0, "Native: rolled");
}

/// Armada II family: a shooter with a movement control and no speed, however small its combat
/// speed, has a speed share of zero, so it takes its full stop modifier.
#[test]
fn a_shooter_with_a_control_and_no_speed_takes_its_stop_modifier() {
    for profile in A2_FAMILY {
        let stop = |w: &mut WeaponDef| {
            zero_chance(0)(w);
            w.base.to_hit.stop_to_hit = Some(Fixed::from_int(2));
            w.base.to_hit.impulse_to_hit = Some(Fixed::from_int(-5));
        };
        let (fired, hits, ..) = fight(in_profile_with(profile, stop, still_cruiser(true)), "fx_frigate", TICKS);
        assert!(fired > 3 && fired - hits <= 2, "{profile:?}: {fired} shots, {hits} hits");
    }
}

/// Armada II family: a target with a movement control and no speed is rolled with its full stop
/// modifier; one without a control is always hit (Roots modes 1 and 2: rolled as stopped).
#[test]
fn a_target_with_a_control_and_no_speed_is_rolled_as_stopped() {
    for profile in A2_FAMILY {
        let controlled = |u: &mut sta_content::UnitDef| {
            if u.odf == "fx_station" {
                u.movement_control = true;
            }
        };
        let (fired, hits, ..) = fight(in_profile_with(profile, zero_chance(0), controlled), "fx_station", TICKS);
        assert!(fired > 3, "{profile:?}: {fired} shots");
        assert_eq!(hits, 0, "{profile:?}: rolled at a zero chance");
        let stop = |w: &mut WeaponDef| {
            zero_chance(0)(w);
            w.base.to_hit.to_hit_stop = Some(Fixed::from_int(2));
        };
        // Compared with a sure chance: some profiles lose shots to the station's defences.
        let sure = fight(in_profile_with(profile, |w| w.base.hit_chance = Some(table(1.0, &[])), controlled), "fx_station", TICKS);
        assert!(sure.1 > 3, "{profile:?}: {} hits at a sure chance", sure.1);
        let (fired, hits, ..) = fight(in_profile_with(profile, stop, controlled), "fx_station", TICKS);
        assert_eq!((fired, hits), (sure.0, sure.1), "{profile:?}: the full stop term");
        // Without a control: always hit.
        let (fired, hits, ..) = fight(in_profile(profile, zero_chance(0)), "fx_station", TICKS);
        assert_eq!((fired, hits), (sure.0, sure.1), "{profile:?}: no control");
    }
}

/// Armada II family: the speed share divides by the combat speed (with the team's engine
/// upgrade), not by the impulse speed; elsewhere by the impulse speed. Invented values.
#[test]
fn the_speed_share_divides_by_the_combat_speed() {
    use sta_content::Profile;
    let weapon = |w: &mut WeaponDef| {
        w.base.hit_chance = Some(table(0.0, &[]));
        w.base.to_hit.to_hit_impulse = Some(Fixed::ONE);
    };
    let fast = |u: &mut sta_content::UnitDef| {
        if u.odf == "fx_frigate" {
            u.movement.max_speed = Fixed::from_int(40);
            u.movement.combat_speed = Fixed::from_int(80);
            u.movement_control = true;
        }
    };
    for (profile, want) in [(Profile::Sta2Classic, 0.5), (Profile::Fo4, 0.5), (Profile::Native, 1.0)] {
        let db = in_profile_with(profile, weapon, fast);
        let pos = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::ZERO };
        let at = |odf: &str| {
            let def = db.unit(db.key(odf).unwrap()).unwrap();
            crate::world::Entity::from_def(def, db.features(), PlayerId(1), pos, (Fixed::ZERO, Fixed::ONE))
        };
        let shooter = at("fx_cruiser");
        let mut target = at("fx_frigate");
        target.speed = Fixed::from_int(40);
        let w = db.weapons().next().unwrap();
        let chance = super::hit_roll::hit_chance(&db, w, &shooter, &target, super::hit_roll::TargetState::default());
        assert_eq!(chance, Some(Fixed::from_f64(want)), "{profile:?}");
    }
}

/// What each measure of speed makes of a moving and a fixed shooter, one that is no craft, and a moving target.
/// Invented values.
#[test]
fn the_roll_takes_a_unit_s_share_of_its_impulse_or_of_its_combat_speed() {
    use super::hit_roll::{TargetState, chance_by};
    use super::rules::{HitRollRules, SpeedShare};
    use crate::world::{Entity, EntityKind};
    let db = db_with(
        |f| f.weapon_hit_roll = true,
        |w| {
            w.base.hit_chance = Some(table(0.0, &[]));
            w.base.to_hit.impulse_to_hit = Some(Fixed::ONE);
            w.base.to_hit.to_hit_impulse = Some(Fixed::from_int(2));
        },
        |u| {
            u.movement.max_speed = Fixed::from_int(40);
            u.movement.combat_speed = Fixed::from_int(80);
            u.movement_control = u.odf != "fx_station";
        },
    );
    let at = |odf: &str, speed: i32| {
        let def = db.unit(db.key(odf).unwrap()).unwrap();
        let mut unit = Entity::from_def(def, db.features(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE));
        unit.speed = Fixed::from_int(speed);
        unit
    };
    let w = db.weapons().next().unwrap();
    let chance = |speed, shooter: &Entity, target: &Entity| {
        chance_by(&HitRollRules { speed, reads_hit_chance_mod: false, special_launchers: &[] }, &db, w, shooter, target, TargetState::default())
    };
    let (still, moving) = (at("fx_cruiser", 0), at("fx_cruiser", 40));
    let mut no_craft = at("fx_cruiser", 40);
    no_craft.kind = EntityKind::Resource;
    let half = Fixed::from_f64(0.5);
    for (shooter, target, of_impulse, of_combat_speed) in [
        (&moving, &still, Some(Fixed::ONE), Some(half)),
        (&still, &moving, Some(Fixed::from_int(2)), Some(Fixed::ONE)),
        (&no_craft, &still, Some(Fixed::ONE), Some(Fixed::ZERO)),
        (&at("fx_station", 0), &still, Some(Fixed::ZERO), None),
    ] {
        assert_eq!(chance(SpeedShare::OfImpulse, shooter, target), of_impulse);
        assert_eq!(chance(SpeedShare::OfCombatSpeed, shooter, target), of_combat_speed);
    }
}

#[test]
fn a_hit_chance_mod_that_counts_rolls_a_target_with_its_engines_offline() {
    use super::hit_roll::{TargetState, chance_by};
    use super::rules::{HitRollRules, SpeedShare};
    let db = db_with(|f| f.weapon_hit_roll = true, |w| w.base.hit_chance_mode = 1, |_| {});
    let def = db.unit(db.key("fx_cruiser").unwrap()).unwrap();
    let unit = crate::world::Entity::from_def(def, db.features(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE));
    let w = db.weapons().next().unwrap();
    let offline = TargetState { engines_online: false, derelict: false };
    let rolled = |reads_hit_chance_mod| {
        chance_by(&HitRollRules { speed: SpeedShare::OfImpulse, reads_hit_chance_mod, special_launchers: &[] }, &db, w, &unit, &unit, offline).is_some()
    };
    assert_eq!([false, true].map(rolled), [false, true]);
}

/// Armada II family: a miss leaves the ship only from a cannon or a launcher, under the hooks from their own cannon
/// too; every other weapon class fires nothing. Armada I and STA64's own content name no class.
#[test]
fn only_a_cannon_or_a_launcher_fires_on_a_miss() {
    use sta_content::{Profile, WeaponKind};
    for profile in Profile::ALL {
        let db = ContentDb::builder().profile(profile).unit(sta_content::UnitDef::new("u", "craft")).build().unwrap();
        let leaves = |class: &str| super::hit_roll::miss_leaves_the_ship(&db, &WeaponDef::new("w", class, WeaponKind::Projectile));
        let (family, hooks) = (profile.is_armada2(), profile.has_fo_hook());
        assert_eq!([leaves("cannon"), leaves("launcher"), leaves("cannonimp"), leaves("tractorbeam")], [family, family, hooks, false], "{profile:?}");
    }
}
