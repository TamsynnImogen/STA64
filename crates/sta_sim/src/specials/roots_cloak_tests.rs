//! Roots' engine switches on the stock cloak (#1739): every spawn engages a device whose
//! `stepSize` reads zero, and one `avoidanceClass` fires its regular weapons from a full cloak.

use super::*;
use crate::command::Edit;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_content::{MapDef, MapObject, Profile};

/// The class the Roots executable exempts from its fully-cloaked test (the rule's constant).
const FIRES_FROM_CLOAK: i32 = super::super::cloak_rules::ROOTS_FIRE_FROM_CLOAK_CLASS;

/// The fixture content under `profile`, with the plain cloaker's device spawning cloaked
/// (`cloak_when_built`, which the loader sets for Roots content whose `stepSize` reads zero) and
/// the plain cloaker's `avoidanceClass` set to `class`.
fn content(profile: Profile, class: Option<i32>) -> Arc<ContentDb> {
    content_decloaking(profile, class, false)
}

/// As [`content`], with `attack_decloaks` and the idle assist set to `decloaks`.
fn content_decloaking(profile: Profile, class: Option<i32>, decloaks: bool) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let (units, weapons) = fixture::defs();
    let (stock_units, stock_weapons) = fixture::stock_defs();
    let mut features = fake.features().clone();
    (features.attack_decloaks, features.idle_assist) = (decloaks, decloaks);
    let mut b = sta_content::ContentDb::builder().profile(profile).features(features);
    for mut w in fake.weapons().cloned().chain(weapons).chain(stock_weapons) {
        w.cloak_when_built = w.odf == "fx_cloak_plain";
        // As the originals' cloaking devices do.
        w.base.cloak_enable = (w.odf == "fx_cloak_plain").then_some(true).or(w.base.cloak_enable);
        b = b.weapon(w);
    }
    for mut u in fake.units().cloned().chain(units).chain(stock_units) {
        if u.odf == "fx_cloaker_plain" {
            u.stats.avoidance_class = class;
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

fn setup(db: &Arc<ContentDb>, map: MapDef) -> GameSetup {
    let seat = |id: u8| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    GameSetup { seed: 3, map: Arc::new(map), content: Arc::clone(db), players: vec![seat(1), seat(2)], options: GameOptions::default() }
}

/// After the engage the device's timer runs and the unit is fully cloaked.
fn cloaks_fully(sim: &mut Sim, id: EntityId) -> bool {
    run(sim, &[], 31);
    sim.specials.cloak_state(id) == Some(CloakState::Cloaked) && sim.unit(id).unwrap().flags.contains(UnitFlags::CLOAKED)
}

#[test]
fn roots_cloaks_map_objects_by_step_size() {
    for profile in Profile::ALL {
        let db = content(profile, None);
        let mut map = MapDef::empty();
        for odf in ["fx_cloaker_plain", "fx_cloaker"] {
            map.objects.push(MapObject { odf: odf.into(), owner: Some(1), pos: v(0, 0), heading: AHEAD, label: None, initial: None });
        }
        let mut sim = Sim::from_setup(&setup(&db, map));
        let ids: Vec<EntityId> = sim.units.iter().map(|u| u.id).collect();
        let [plain, other] = ids[..] else { panic!("two map objects: {ids:?}") };
        let roots = profile == Profile::Fo4;
        assert_eq!(sim.specials.cloak_state(plain).is_some(), roots, "{profile:?}: engaging as the map loads");
        assert!(sim.specials.cloak_state(other).is_none(), "{profile:?}: a device with a nonzero stepSize stays off");
        // A normal engage: the cost is paid.
        let full = Fixed::from_int(600);
        assert_eq!(sim.specials.energy_of(plain).is_some_and(|e| e < full), roots, "{profile:?}");
        assert_eq!(cloaks_fully(&mut sim, plain), roots, "{profile:?}");
    }
}

#[test]
fn roots_cloaks_script_spawns_by_step_size() {
    for profile in Profile::ALL {
        let db = content(profile, None);
        let mut sim = Sim::from_setup(&setup(&db, MapDef::empty()));
        let key = db.key("fx_cloaker_plain").unwrap();
        let id = sim.units.next_id();
        assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Spawn { odf: key, player: PlayerId(2), pos: v(0, 0), heading: AHEAD }));
        let roots = profile == Profile::Fo4;
        assert_eq!(sim.specials.cloak_state(id).is_some(), roots, "{profile:?}");
        assert_eq!(cloaks_fully(&mut sim, id), roots, "{profile:?}");
    }
}

#[test]
fn roots_starting_units_cloak_by_step_size() {
    for profile in [Profile::Fo4, Profile::Sta2Classic] {
        let db = content(profile, None);
        let mut sim = Sim::from_setup(&setup(&db, MapDef::empty()));
        let id = sim.units.next_id();
        let start = sta_content::StartPos { slot: 1, pos: v(0, 0), heading: AHEAD };
        let loadout = sta_content::Loadout { units: vec![db.key("fx_cloaker_plain").unwrap()], stock: Default::default(), crew: None, source: "default".into() };
        sim.place_start(PlayerId(1), &start, &loadout);
        assert_eq!(sim.specials.cloak_state(id).is_some(), profile == Profile::Fo4, "{profile:?}");
    }
}

#[test]
fn roots_fire_from_cloak_class_fires_its_regular_weapons_and_stays_cloaked() {
    for profile in Profile::ALL {
        for class in [Some(FIRES_FROM_CLOAK), Some(5), None] {
            let (mut sim, c, e, _) = scene_with(world_with(content(profile, class)), "fx_cloaker", 3000);
            // The plain cloaker with this class, uncloaked, beside the scene's own cloaker.
            let db = sim.content().unwrap().clone();
            let id = sim.spawn_def(db.key("fx_cloaker_plain").unwrap(), PlayerId(1), v(0, 100), AHEAD).unwrap();
            let _ = c;
            run(&mut sim, &[cloak(1, id, true)], 40);
            assert_eq!(sim.specials.cloak_state(id), Some(CloakState::Cloaked), "{profile:?} {class:?}");
            sim.units.get_mut(e).unwrap().pos = v(300, 100);
            let attack = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![id], target: e }) };
            let ev = run(&mut sim, &[attack], 3);
            let fires = profile == Profile::Fo4 && class == Some(FIRES_FROM_CLOAK);
            assert_eq!(!fired_by(&ev, id).is_empty(), fires, "{profile:?} {class:?}: {ev:?}");
            assert_eq!(!sim.unit(id).unwrap().flags.contains(UnitFlags::WEAPONS_OFF), fires, "{profile:?} {class:?}");
            // Neither the shots nor the attack order decloak it (`attack_decloaks` is off in this
            // content), and it stays hidden.
            assert!(cloak_events(&ev).iter().all(|(_, on)| *on), "{profile:?} {class:?}: no decloak");
            assert_eq!(sim.specials.cloak_state(id), Some(CloakState::Cloaked), "{profile:?} {class:?}");
            assert!(!sees(&sim.view(), 2, id), "{profile:?} {class:?}: the enemy does not see it");
        }
    }
}

/// The stock device in Roots holds the weapons of a craft with an attack order only under the full cloak; elsewhere also
/// while it engages and disengages. Without an order the craft fires in none of these states, in no game.
#[test]
fn a_changing_cloak_holds_the_weapons_except_for_an_order_in_roots() {
    for (profile, roots) in DECLOAKING {
        for ordered in [true, false] {
            let fires = roots && ordered;
            // In this content an attack order decloaks nothing.
            let (mut sim, _, e, _) = scene_with(world_with(content(profile, None)), "fx_cloaker", 3000);
            let db = sim.content().unwrap().clone();
            let id = sim.spawn_def(db.key("fx_cloaker_plain").unwrap(), PlayerId(1), v(0, 100), AHEAD).unwrap();
            sim.units.get_mut(e).unwrap().pos = v(300, 100);
            let mut orders = if ordered { vec![order(Order::Attack { units: vec![id], target: e })] } else { vec![] };
            // In Roots it spawns engaging (this content's device reads stepSize 0).
            orders.extend((!roots).then(|| cloak(1, id, true)));
            let ev = run(&mut sim, &orders, 20);
            assert!(matches!(sim.specials.cloak_state(id), Some(CloakState::Engaging(_))), "{profile:?}");
            assert_eq!(!fired_by(&ev, id).is_empty(), fires, "{profile:?}, ordered {ordered}: engaging");
            assert!(cloaks_fully(&mut sim, id), "{profile:?}");
            let ev = run(&mut sim, &[], 60);
            assert!(fired_by(&ev, id).is_empty(), "{profile:?}, ordered {ordered}: fully cloaked");
            let ev = run(&mut sim, &[cloak(1, id, false)], 20);
            assert!(matches!(sim.specials.cloak_state(id), Some(CloakState::Disengaging(_))), "{profile:?}");
            assert_eq!(!fired_by(&ev, id).is_empty(), fires, "{profile:?}, ordered {ordered}: disengaging");
        }
    }
}

/// #1739 `attack_decloaks` (measured on stock Armada II): an attack order given to a fully cloaked
/// craft starts its decloak at once; one given while engaging decloaks it on the tick after the
/// engage completes (the enemy is in range). The device's own `cloakEnable` does not keep the cloak. Roots' fire-from-cloak class keeps its cloak; without the switch nothing
/// decloaks.
#[test]
fn an_attack_order_decloaks_a_cloaked_craft_except_the_roots_fire_from_cloak_class() {
    for (profile, class, decloaks) in [
        (Profile::Sta2Classic, None, true),
        (Profile::Fo3, None, true),
        (Profile::FleetOps4, None, true),
        (Profile::Fo4, Some(5), true),
        (Profile::Fo4, Some(FIRES_FROM_CLOAK), false),
    ] {
        for switch in [true, false] {
            let (mut sim, _, e, _) = scene_with(world_with(content_decloaking(profile, class, switch)), "fx_cloaker", 3000);
            let db = sim.content().unwrap().clone();
            let attack = |id| Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![id], target: e }) };
            let expect = decloaks && switch;
            // Fully cloaked, then ordered. The enemy comes near only then: a Roots craft would fight it while it cloaks.
            let id = sim.spawn_def(db.key("fx_cloaker_plain").unwrap(), PlayerId(1), v(0, 100), AHEAD).unwrap();
            if profile != Profile::Fo4 {
                run(&mut sim, &[cloak(1, id, true)], 1);
            }
            assert!(cloaks_fully(&mut sim, id), "{profile:?} {class:?}");
            sim.units.get_mut(e).unwrap().pos = v(500, 0);
            run(&mut sim, &[attack(id)], 1);
            assert_eq!(matches!(sim.specials.cloak_state(id), Some(CloakState::Disengaging(_))), expect, "{profile:?} {class:?} {switch}: ordered while cloaked");
            // Ordered while engaging: cloaks, then decloaks on the next tick.
            let late = sim.spawn_def(db.key("fx_cloaker_plain").unwrap(), PlayerId(1), v(0, -100), AHEAD).unwrap();
            if profile != Profile::Fo4 {
                run(&mut sim, &[cloak(1, late, true)], 1);
            }
            run(&mut sim, &[attack(late)], 1);
            assert!(matches!(sim.specials.cloak_state(late), Some(CloakState::Engaging(_))), "{profile:?} {class:?} {switch}");
            let mut seen_cloaked = false;
            for _ in 0..40 {
                run(&mut sim, &[], 1);
                seen_cloaked |= sim.specials.cloak_state(late) == Some(CloakState::Cloaked);
                if matches!(sim.specials.cloak_state(late), Some(CloakState::Disengaging(_))) {
                    break;
                }
            }
            assert!(seen_cloaked, "{profile:?} {class:?} {switch}: the engage completes first");
            assert_eq!(matches!(sim.specials.cloak_state(late), Some(CloakState::Disengaging(_))), expect, "{profile:?} {class:?} {switch}: ordered while engaging");
        }
    }
}

/// The Armada II family, and whether an attack without a named enemy decloaks there.
const DECLOAKING: [(Profile, bool); 4] = [(Profile::Sta2Classic, false), (Profile::Fo3, false), (Profile::FleetOps4, false), (Profile::Fo4, true)];

/// A fully cloaked craft of seat 1 at the origin and an enemy `gap` ahead of it.
fn cloaked_before_an_enemy(profile: Profile, gap: i32) -> (Sim, EntityId, EntityId) {
    // Out of reach while the craft cloaks: a Roots craft would fight it until the cloak is full.
    let (mut sim, _, enemy, _) = scene_with(world_with(content_decloaking(profile, None, true)), "fx_cloaker", 3000);
    let key = sim.content().unwrap().key("fx_cloaker_plain").unwrap();
    let craft = sim.spawn_def(key, PlayerId(1), v(0, 100), AHEAD).unwrap();
    if profile != Profile::Fo4 {
        run(&mut sim, &[cloak(1, craft, true)], 1);
    }
    assert!(cloaks_fully(&mut sim, craft), "{profile:?}");
    sim.units.get_mut(enemy).unwrap().pos = v(gap, 0);
    (sim, craft, enemy)
}

fn order(order: Order) -> Command {
    Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(order) }
}

fn shows_itself(sim: &Sim, id: EntityId) -> bool {
    sim.specials.cloak_state(id) != Some(CloakState::Cloaked)
}

/// Ordered to attack from afar, a craft flies in under its cloak and drops it in weapon range.
#[test]
fn a_cloaked_craft_closes_in_before_an_attack_order_decloaks_it() {
    for (profile, _) in DECLOAKING {
        let (mut sim, craft, enemy) = cloaked_before_an_enemy(profile, 2500);
        run(&mut sim, &[order(Order::Attack { units: vec![craft], target: enemy })], 1);
        let from = sim.unit(craft).unwrap().pos;
        for _ in 0..3000 {
            if shows_itself(&sim, craft) {
                break;
            }
            run(&mut sim, &[], 1);
        }
        let db = sim.content().unwrap().clone();
        let (u, t) = (sim.unit(craft).unwrap(), sim.unit(enemy).unwrap());
        // The enemy is a ship: one more of its radii (see `closed_in_under_cloak`).
        let range = crate::movement::approach::attack_range(&db, db.unit(u.def).unwrap()).unwrap() + db.unit(t.def).unwrap().class_radius();
        assert!(shows_itself(&sim, craft), "{profile:?}: in range");
        assert!(!crate::movement::approach::out_of_reach(&db, u, t, range), "{profile:?}");
        assert!(crate::movement::approach::out_of_reach(&db, u, t, range - Fixed::from_int(50)), "{profile:?}: as soon as it is there");
        assert!(crate::combat::weapons::flat(from, u.pos).1 > Fixed::from_int(1000), "{profile:?}: it flew there under the cloak");
    }
}

/// With an ordered attack pattern the craft does not wait for its weapon range, except in Roots.
#[test]
fn an_ordered_attack_pattern_decloaks_from_afar() {
    for (profile, roots) in DECLOAKING {
        let (mut sim, craft, enemy) = cloaked_before_an_enemy(profile, 2500);
        sim.attack_modes.insert(craft, crate::command::AttackMode::Circle);
        sim.weapons.set_attack(craft, enemy);
        run(&mut sim, &[], 1);
        assert_eq!(shows_itself(&sim, craft), !roots, "{profile:?}");
    }
}

/// An enemy that no order names leaves the cloak on: one found under an attack without a target or a search and
/// destroy, and one taken up while idle; not in Roots. The attacker an idle craft turns on is named.
#[test]
fn only_a_named_enemy_decloaks_an_attacker_except_in_roots() {
    for (profile, any) in DECLOAKING {
        for (what, hunts) in [("attack without a target", false), ("search and destroy", true)] {
            let (mut sim, craft, enemy) = cloaked_before_an_enemy(profile, 500);
            let units = vec![craft];
            run(&mut sim, &[order(if hunts { Order::SearchAndDestroy { units } } else { Order::AttackAny { units } })], 2);
            assert_eq!(sim.weapons.attack_of(craft), Some(enemy), "{profile:?}, {what}");
            assert_eq!(shows_itself(&sim, craft), any, "{profile:?}, {what}");
        }
        for named in [false, true] {
            let (mut sim, craft, enemy) = cloaked_before_an_enemy(profile, 500);
            sim.attack_own_pick(craft, crate::watchdog::OwnPick { enemy, named });
            run(&mut sim, &[], 1);
            assert_eq!(shows_itself(&sim, craft), any || named, "{profile:?}, own pick, named {named}");
        }
    }
}

/// Roots: an attack without a target decloaks also while there is no enemy.
#[test]
fn a_roots_attack_without_an_enemy_decloaks() {
    for (profile, any) in DECLOAKING {
        let (mut sim, craft, enemy) = cloaked_before_an_enemy(profile, 500);
        sim.retire(enemy);
        let db = sim.content().unwrap().clone();
        sim.scripted.attack_on_without_a_target(craft);
        assert_eq!(sim.weapons.attack_of(craft), None);
        sim.decloak_attackers(&db, &[]);
        assert_eq!(shows_itself(&sim, craft), any, "{profile:?}");
    }
}

/// Without an attack order a craft can cloak in front of an enemy, also one that fires at it: what it
/// fights on the way there is no attack that would decloak it. It stays cloaked.
#[test]
fn a_craft_without_an_order_cloaks_before_an_enemy_and_stays_cloaked() {
    for (profile, _) in DECLOAKING {
        for fires in [false, true] {
            let (mut sim, _, enemy, _) = scene_with(world_with(content_decloaking(profile, None, true)), "fx_cloaker", 500);
            let key = sim.content().unwrap().key("fx_cloaker_plain").unwrap();
            let craft = sim.spawn_def(key, PlayerId(1), v(0, 100), AHEAD).unwrap();
            if !fires {
                assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Weapons(enemy, false)));
            }
            let attack = Command { player: PlayerId(2), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![enemy], target: craft }) };
            // In Roots it engages as it is built, elsewhere by the order.
            let mut orders = vec![attack];
            orders.extend((profile != Profile::Fo4).then(|| cloak(1, craft, true)));
            let mut hit = false;
            for tick in 0..31 {
                run(&mut sim, if tick == 0 { &orders } else { &[] }, 1);
                hit |= sim.engagement.hit_of(craft).is_some();
                assert_eq!(sim.weapons.attack_of(craft), None, "{profile:?}, fires {fires}, tick {tick}");
            }
            assert_eq!(hit, fires, "{profile:?}: the enemy hits it while it cloaks");
            assert_eq!(sim.specials.cloak_state(craft), Some(CloakState::Cloaked), "{profile:?}, fires {fires}");
            for tick in 0..300 {
                run(&mut sim, &[], 1);
                assert!(!shows_itself(&sim, craft), "{profile:?}, fires {fires}, {tick} ticks later");
            }
        }
    }
}

/// An idle craft under a full cloak turns on the enemy that hit it, not on one that hit an ally, also when both were hit.
#[test]
fn a_cloaked_craft_hit_while_idle_turns_on_its_own_attacker() {
    for (profile, _) in DECLOAKING {
        for (own, allys) in [(true, false), (false, true), (true, true)] {
            let (mut sim, craft, enemy) = cloaked_before_an_enemy(profile, 500);
            // The ally has the lower id, so it is looked at first.
            let ally = sim.units.iter().find(|u| u.owner == PlayerId(3)).unwrap().id;
            assert!(ally < craft);
            let db = sim.content().unwrap().clone();
            let other = sim.spawn_def(db.key("fx_frigate").unwrap(), PlayerId(2), v(400, 300), AHEAD).unwrap();
            let hit = |target, by| SimEvent::Hit {
                target, by, weapon: sta_content::ContentKey::NONE, facing: 0, shield: Fixed::ONE, hull: Fixed::ZERO, at: Vec3::ZERO,
            };
            let hits: Vec<SimEvent> = [own.then(|| hit(craft, enemy)), allys.then(|| hit(ally, other))].into_iter().flatten().collect();
            let clock = sim.clock;
            sim.engagement.record(Some(&db), clock, &hits);
            sim.assist_idle();
            assert_eq!(sim.weapons.attack_of(craft), own.then_some(enemy), "{profile:?}, itself {own}, the ally {allys}");
        }
    }
}

/// The switch that lets `cloakEnable` weapons fire from a full cloak changes nothing for the attack order: it still
/// decloaks their craft.
#[test]
fn an_attack_order_decloaks_with_the_cloak_fire_switch_on() {
    for (profile, _) in DECLOAKING {
        let base = content_decloaking(profile, None, true);
        let mut features = base.features().clone();
        features.weapon_cloak_fire = true;
        let mut b = sta_content::ContentDb::builder().profile(profile).features(features);
        for mut w in base.weapons().cloned() {
            w.base.cloak_enable = Some(true);
            b = b.weapon(w);
        }
        for u in base.units().cloned() {
            b = b.unit(u);
        }
        let (mut sim, _, enemy, _) = scene_with(world_with(Arc::new(b.build().unwrap())), "fx_cloaker", 3000);
        let key = sim.content().unwrap().key("fx_cloaker_plain").unwrap();
        let craft = sim.spawn_def(key, PlayerId(1), v(0, 100), AHEAD).unwrap();
        if profile != Profile::Fo4 {
            run(&mut sim, &[cloak(1, craft, true)], 1);
        }
        assert!(cloaks_fully(&mut sim, craft), "{profile:?}");
        sim.units.get_mut(enemy).unwrap().pos = v(500, 0);
        run(&mut sim, &[order(Order::Attack { units: vec![craft], target: enemy })], 1);
        assert!(shows_itself(&sim, craft), "{profile:?}");
    }
}

/// The Armada II family's point defence does not read the cloak's own weapon hold, in any cloak
/// state (bench r3 measured it on Roots for the full cloak; the rule is the hook class's and the
/// engine's, static); Armada I keeps the hold.
#[test]
fn point_defence_does_not_read_the_cloak_hold_in_the_armada_ii_family() {
    for profile in [Profile::Fo4, Profile::Sta2Classic, Profile::Fo3, Profile::Sta1Classic] {
        let db = content(profile, None);
        let mut sim = Sim::from_setup(&setup(&db, MapDef::empty()));
        let id = sim.spawn_def(db.key("fx_cloaker_plain").unwrap(), PlayerId(2), v(0, 0), AHEAD).unwrap();
        let family = profile.is_armada2();
        sim.specials.cloak.insert(id, CloakState::Engaging(1));
        sim.specials.muted.insert(id, ());
        assert_eq!(sim.specials.point_defence_under_cloak(&db, sim.unit(id).unwrap(), &sim.subsystems), family, "{profile:?}: engaging");
        sim.specials.cloak.insert(id, CloakState::Cloaked);
        assert_eq!(sim.specials.point_defence_under_cloak(&db, sim.unit(id).unwrap(), &sim.subsystems), family, "{profile:?}");
        sim.specials.muted.remove(id);
        assert!(!sim.specials.point_defence_under_cloak(&db, sim.unit(id).unwrap(), &sim.subsystems), "{profile:?}: not muted by the cloak");
    }
}

/// [`content`] with a point-defence mount on the plain cloaker, and a weapons system on it and on the
/// one whose cloak leaves the weapons on (invented values). In the Fleet Operations profiles the mount is the hook's ordnance defence.
fn content_with_point_defence(profile: Profile) -> Arc<ContentDb> {
    let base = content(profile, None);
    let mut b = sta_content::ContentDb::builder().profile(profile).features(base.features().clone());
    for mut w in base.weapons().cloned() {
        w.ordnance_defence |= w.odf == "fx_pd" && profile.has_fo_hook();
        b = b.weapon(w);
    }
    for mut u in base.units().cloned() {
        if u.odf == "fx_cloaker_plain" {
            u.hardpoints.push(sta_content::Hardpoint { weapon: sta_content::DefRef::new("fx_pd"), node: "hp03".into(), arc: None });
        }
        if matches!(u.odf.as_str(), "fx_cloaker_plain" | "fx_cloaker_cool_open") {
            u.system_hit_points[crate::combat::damage::system(crate::command::Subsystem::Weapons)] = Fixed::from_int(40);
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

/// Bench r3 (Roots, measured), through the point-defence step: a plain cloaker, fully cloaked
/// with its weapons held, shoots down a torpedo on its way to it with the Fleet Operations
/// ordnance defence, and not with stock Armada II's point defence, which STA64 runs untoggled
/// here and so keeps under the hold. With its weapons system destroyed or switched off by a
/// script the mount stays silent in Roots too.
#[test]
fn roots_point_defence_shoots_torpedoes_down_under_a_full_cloak() {
    use crate::command::Subsystem;
    for (profile, case) in [(Profile::Fo4, ""), (Profile::Sta2Classic, ""), (Profile::Fo4, "destroyed"), (Profile::Fo4, "switched off")] {
        let db = content_with_point_defence(profile);
        let mut sim = Sim::from_setup(&setup(&db, MapDef::empty()));
        let boat = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(2000, 2000), AHEAD).unwrap();
        let id = sim.spawn_def(db.key("fx_cloaker_plain").unwrap(), PlayerId(2), v(2000, 2800), AHEAD).unwrap();
        let attack = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![boat], target: id }) };
        let mut cmds = vec![attack];
        if profile != Profile::Fo4 {
            cmds.push(cloak(2, id, true));
        }
        let mut ev = run(&mut sim, &cmds, 32);
        assert_eq!(sim.specials.cloak_state(id), Some(CloakState::Cloaked), "{profile:?} {case}");
        assert!(sim.unit(id).unwrap().flags.contains(UnitFlags::WEAPONS_OFF), "{profile:?} {case}: the cloak holds the weapons");
        assert!(sim.weapons.shots_in_flight() > 0, "{profile:?} {case}: a torpedo is on its way");
        match case {
            "destroyed" => assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::SubsystemDamage(id, Subsystem::Weapons, Fixed::from_int(100)))),
            "switched off" => assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Weapons(id, false))),
            _ => {}
        }
        ev.extend(run(&mut sim, &[], 60));
        let shot_down = !fired_by(&ev, id).is_empty();
        assert_eq!(shot_down, profile == Profile::Fo4 && case.is_empty(), "{profile:?} {case}");
        assert_eq!(sim.specials.cloak_state(id), Some(CloakState::Cloaked), "{profile:?} {case}: still cloaked");
    }
}

/// The fixture with the plain cloaker's device keeping or dropping the shields and the cloaker's
/// `shieldDelay` at two seconds (invented values).
fn content_with_cloak_shields(profile: Profile, keeps: bool) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let (units, weapons) = fixture::defs();
    let (stock_units, stock_weapons) = fixture::stock_defs();
    let mut b = sta_content::ContentDb::builder().profile(profile).features(fake.features().clone());
    for mut w in fake.weapons().cloned().chain(weapons).chain(stock_weapons) {
        w.cloak_keeps_shields = keeps && w.odf == "fx_cloak_plain";
        b = b.weapon(w);
    }
    for mut u in fake.units().cloned().chain(units).chain(stock_units) {
        if u.odf == "fx_cloaker_plain" {
            u.transport.shield_delay = Some(Fixed::from_int(2));
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

/// The Armada II family's stock cloak holds the shields at zero from the engage to the end of the
/// decloak, and gives the recorded value back in one step after the generator's short off-time
/// plus `shieldDelay`; Roots only with a nonzero `unsafeCloakDistance`, Native never.
#[test]
fn the_stock_cloak_holds_the_shields_and_returns_them_after_the_delay() {
    let hz = u64::from(sta_core::TICK_HZ);
    for (profile, keeps, held) in [
        (Profile::Sta2Classic, false, true),
        (Profile::Fo3, false, true),
        (Profile::FleetOps4, false, true),
        (Profile::Fo4, false, true),
        (Profile::Fo4, true, false),
        (Profile::Native, false, false),
    ] {
        let db = content_with_cloak_shields(profile, keeps);
        let mut sim = Sim::from_setup(&setup(&db, MapDef::empty()));
        let id = sim.spawn_def(db.key("fx_cloaker_plain").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        sim.units.get_mut(id).unwrap().shields.now[0] = Fixed::from_int(100);
        let shields = |sim: &Sim| sim.unit(id).unwrap().shields.now[0];
        run(&mut sim, &[cloak(1, id, true)], hz + 1);
        assert_eq!(sim.specials.cloak_state(id), Some(CloakState::Cloaked), "{profile:?}");
        assert_eq!(shields(&sim) == Fixed::ZERO, held, "{profile:?} {keeps}: under the cloak");
        run(&mut sim, &[cloak(1, id, false)], hz + 1);
        assert_eq!(sim.specials.cloak_state(id), None, "{profile:?}");
        run(&mut sim, &[], 3 * hz - 3);
        assert_eq!(shields(&sim) == Fixed::ZERO, held, "{profile:?} {keeps}: still waiting");
        run(&mut sim, &[], 4);
        assert!(shields(&sim) >= Fixed::from_int(100), "{profile:?} {keeps}: back at the recorded value");
    }
}

/// A craft whose shields a disabling nebula already recorded keeps that first record when its
/// stock cloak engages on top: the cloak's own value (taken later, lower) does not replace it.
#[test]
fn a_cloak_on_top_of_a_nebula_keeps_the_first_recorded_shields() {
    let hz = u64::from(sta_core::TICK_HZ);
    let db = content_with_cloak_shields(Profile::Sta2Classic, false);
    let mut sim = Sim::from_setup(&setup(&db, MapDef::empty()));
    let id = sim.spawn_def(db.key("fx_cloaker_plain").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    // What a disabling nebula leaves: the value on entry recorded, the shields since lower.
    sim.nebula_shields.down(id, [Fixed::from_int(120), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO], 2 * hz, sim.clock + hz);
    sim.units.get_mut(id).unwrap().shields.now[0] = Fixed::from_int(30);
    run(&mut sim, &[cloak(1, id, true)], hz + 1);
    run(&mut sim, &[cloak(1, id, false)], hz + 1);
    run(&mut sim, &[], 3 * hz + 1);
    let shields = sim.unit(id).unwrap().shields.now[0];
    assert!(shields >= Fixed::from_int(120) && shields < Fixed::from_int(121), "the first record: {shields:?}");
}

/// The immediate cloak puts a stock device in the same state as a finished engage, so its shield
/// hold applies from the tick after the jump and returns as after a normal cloak (read from the
/// executables, static); Roots only with a nonzero `unsafeCloakDistance`.
#[test]
fn an_immediate_cloak_holds_the_shields_as_a_finished_engage_does() {
    let hz = u64::from(sta_core::TICK_HZ);
    for (profile, keeps, held) in [(Profile::Sta2Classic, false, true), (Profile::Fo4, false, true), (Profile::Fo4, true, false)] {
        let db = content_with_cloak_shields(profile, keeps);
        let mut sim = Sim::from_setup(&setup(&db, MapDef::empty()));
        let id = sim.spawn_def(db.key("fx_cloaker_plain").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        run(&mut sim, &[], 1);
        sim.units.get_mut(id).unwrap().shields.now[0] = Fixed::from_int(100);
        let shields = |sim: &Sim| sim.unit(id).unwrap().shields.now[0];
        let jump = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::ImmediateCloak(id)) };
        run(&mut sim, &[jump], 2);
        assert_eq!(sim.specials.cloak_state(id), Some(CloakState::Cloaked), "{profile:?}");
        assert_eq!(shields(&sim) == Fixed::ZERO, held, "{profile:?} {keeps}: under the cloak");
        run(&mut sim, &[cloak(1, id, false)], hz + 1);
        run(&mut sim, &[], 3 * hz + 1);
        assert!(shields(&sim) >= Fixed::from_int(100), "{profile:?} {keeps}: back at the recorded value");
    }
}

/// Weapons a script switches off under a cloak stay off when the cloak lifts, and come back when the
/// script switches them on; one switched back on under the cloak fires again after it. Native ends the
/// switch with the cloak.
#[test]
fn weapons_a_script_switched_off_under_a_cloak_stay_off_after_it() {
    let hz = u64::from(sta_core::TICK_HZ);
    for profile in Profile::ALL {
        for back_on_under_cloak in [false, true] {
            let db = content_with_cloak_shields(profile, false);
            let mut sim = Sim::from_setup(&setup(&db, MapDef::empty()));
            let id = sim.spawn_def(db.key("fx_cloaker_plain").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
            let switch = |on| Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Weapons(id, on)) };
            let off = |sim: &Sim| sim.unit(id).unwrap().flags.contains(UnitFlags::WEAPONS_OFF);
            run(&mut sim, &[cloak(1, id, true)], hz + 1);
            assert_eq!(sim.specials.cloak_state(id), Some(CloakState::Cloaked), "{profile:?}");
            run(&mut sim, &[switch(false)], 2);
            if back_on_under_cloak {
                run(&mut sim, &[switch(true)], 2);
            }
            assert!(off(&sim), "{profile:?}: held under the cloak");
            let mut sim = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
            run(&mut sim, &[cloak(1, id, false)], 2 * hz);
            assert_eq!(sim.specials.cloak_state(id), None, "{profile:?}");
            assert_eq!(off(&sim), !back_on_under_cloak && profile != Profile::Native, "{profile:?} back on {back_on_under_cloak}");
            run(&mut sim, &[switch(true)], 2);
            assert!(!off(&sim), "{profile:?}: the script switches them on");
        }
    }
}

/// A script switching weapons on under a Fleet Operations cloak that leaves them on follows the ordinary
/// rule: a destroyed weapons system stays off, a whole one comes back.
#[test]
fn a_script_does_not_switch_on_destroyed_weapons_under_a_cloak_that_leaves_them_on() {
    use crate::command::Subsystem;
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for destroyed in [false, true] {
            let db = content_with_point_defence(profile);
            let mut sim = Sim::from_setup(&setup(&db, MapDef::empty()));
            let id = sim.spawn_def(db.key("fx_cloaker_cool_open").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
            let off = |sim: &Sim| sim.unit(id).unwrap().flags.contains(UnitFlags::WEAPONS_OFF);
            run(&mut sim, &[cloak(1, id, true)], u64::from(sta_core::TICK_HZ) + 1);
            assert_eq!(sim.specials.cloak_state(id), Some(CloakState::Cloaked), "{profile:?}");
            assert!(!off(&sim), "{profile:?}: the cloak leaves the weapons on");
            if destroyed {
                assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::SubsystemDamage(id, Subsystem::Weapons, Fixed::from_int(100))));
            } else {
                assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Weapons(id, false)));
            }
            run(&mut sim, &[], 1);
            assert!(off(&sim), "{profile:?} destroyed {destroyed}");
            assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Weapons(id, true)));
            assert!(!destroyed || off(&sim), "{profile:?}: a destroyed system does not come on at once");
            run(&mut sim, &[], 1);
            assert_eq!(off(&sim), destroyed, "{profile:?} destroyed {destroyed}");
        }
    }
}
