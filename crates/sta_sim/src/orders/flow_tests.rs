//! The COMBAT type bit, `warpEnable`, `switchToAttack` and `needTarget` (see [`super::flow`]),
//! on the approach scene's ships with invented specials.

use std::sync::Arc;

use sta_content::{
    A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, Profile, UnitDef, WeaponDef, WeaponKind,
};
use sta_core::{EntityId, Fixed, PlayerId, Vec3};

use super::Job;
use crate::world::EntityKind;
use crate::command::{Command, CommandKind, Order, Target};
use crate::movement::approach_tests;
use crate::{Sim, WorldSource};

const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);
const ME: PlayerId = PlayerId(1);
const THEM: PlayerId = PlayerId(2);

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

fn special(name: &str, effect: A2Effect, target: A2Target) -> WeaponDef {
    let mut w = WeaponDef::new(name, name, WeaponKind::Beam);
    w.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    w.base.special = Some(true);
    w.range = Fixed::from_int(400);
    w.energy_cost = Fixed::from_int(10);
    w.refire = 4;
    w.a2_special = Some(A2SpecialDef { effect, target, duration: 7, flight: 10, max_targets: 1, hit_condition: 0, projectile: false });
    w
}

/// The approach scene plus `st_caster` (a pulse gun, then specials `zap` at an enemy, `heal` at an
/// ally and `burst` on itself, slots 0 to 2), `st_mute` (the same without the COMBAT bit),
/// `st_pure` (the specials without the gun), `st_idle` (`st_caster` without a behaviour controller), `st_miner` (`st_caster` as a freighter whose weapon
/// for ships is `zap`) and `st_plain` (a target). `zap` is changed by `edit`.
fn db(profile: Profile, edit: impl Fn(&mut WeaponDef)) -> Arc<ContentDb> {
    let base = approach_tests::db(profile, Some(1100));
    let mut caster = base.units().find(|u| u.odf == "st_seer").unwrap().clone();
    caster.odf = "st_caster".into();
    caster.special_energy_max = Fixed::from_int(1000);
    for name in ["zap", "heal", "burst"] {
        caster.hardpoints.push(Hardpoint { weapon: DefRef::new(name), node: "hp02".into(), arc: None });
    }
    let mut mute: UnitDef = caster.clone();
    mute.odf = "st_mute".into();
    mute.combat_orders_refused = true;
    // No behaviour controller (`aiName` empty or unknown).
    let mut idle: UnitDef = caster.clone();
    idle.odf = "st_idle".into();
    idle.orders_refused = true;
    // Specials only: no regular weapon.
    let mut pure: UnitDef = caster.clone();
    pure.odf = "st_pure".into();
    pure.hardpoints.retain(|h| ["zap", "heal", "burst"].contains(&h.weapon.odf.as_str()));
    // A freighter whose weapon for ships is `zap`.
    let mut miner: UnitDef = caster.clone();
    miner.odf = "st_miner".into();
    miner.miner = true;
    miner.max_dilithium = Fixed::from_int(40);
    miner.weapon_for_ships = Some("zap".to_owned());
    // An object a weapon makes.
    let mut field = UnitDef::new("st_field", "u_ball_obj");
    field.special_hazard = Some(sta_content::stock_special::Hazard { radius: Fixed::from_int(50), damage: Fixed::ONE, lifetime: 5, storm: None });
    let mut zap = special("zap", A2Effect::Myotron, A2Target::Entity);
    edit(&mut zap);
    let mut b = ContentDb::builder().profile(base.profile()).features(base.features().clone());
    for w in base.weapons().cloned().chain([
        zap,
        special("heal", A2Effect::RestoreShields(Fixed::from_int(5)), A2Target::Entity),
        special("burst", A2Effect::ContainmentBreach, A2Target::Immediate),
    ]) {
        b = b.weapon(w);
    }
    for u in base.units().cloned().chain([caster, mute, pure, miner, idle, field]) {
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap().with_rules(base.rules().clone()))
}

struct Scene {
    sim: Sim,
    me: EntityId,
    enemy: EntityId,
    friend: EntityId,
}

fn scene(profile: Profile, caster: &str, edit: impl Fn(&mut WeaponDef)) -> Scene {
    let mut sim = approach_tests::sim_with(db(profile, edit));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let spawn = |sim: &mut Sim, odf: &str, p, at| sim.spawn_def(db.key(odf).unwrap(), p, at, AHEAD).unwrap();
    let me = spawn(&mut sim, caster, ME, v(0, 0));
    let enemy = spawn(&mut sim, "st_target", THEM, v(0, 150));
    let friend = spawn(&mut sim, "st_target", ME, v(150, 0));
    Scene { sim, me, enemy, friend }
}

fn order(player: PlayerId, o: Order) -> Command {
    Command { player, seq: 0, kind: CommandKind::Order(o) }
}

fn cast(s: &mut Scene, slot: u8, target: Target) {
    s.sim.step(&[order(ME, Order::Special { units: vec![s.me], slot, target })]);
}

fn attacking(s: &Scene) -> Option<EntityId> {
    s.sim.weapons.attack_of(s.me)
}

fn job(s: &Scene) -> Option<&Job> {
    s.sim.scripted.job(s.me)
}

#[test]
fn a_craft_without_the_combat_bit_refuses_the_four_attack_orders() {
    for (caster, takes) in [("st_caster", true), ("st_mute", false)] {
        let mut s = scene(Profile::Sta2Classic, caster, |_| {});
        let (me, enemy) = (s.me, s.enemy);
        s.sim.step(&[order(ME, Order::Attack { units: vec![me], target: enemy })]);
        assert_eq!(attacking(&s) == Some(enemy), takes, "attack, {caster}");
        s.sim.step(&[order(ME, Order::Stop { units: vec![me] })]);
        s.sim.step(&[order(ME, Order::SearchAndDestroy { units: vec![me] })]);
        assert_eq!(matches!(job(&s), Some(Job::SearchAndDestroy)), takes, "search and destroy, {caster}");
        // Orders that are not those four stay open to it: a move, and an attack without a target.
        s.sim.step(&[order(ME, Order::AttackAny { units: vec![me] })]);
        assert!(matches!(job(&s), Some(Job::AttackAny)), "{caster}");
    }
}

/// No behaviour controller: in a classic profile the unit carries out no order, a player's, a
/// computer player's or a script's; STA64's own profile keeps them. Another unit in the same
/// order still takes it.
#[test]
fn a_unit_without_a_controller_takes_no_orders_in_a_classic_profile() {
    for (profile, takes) in [(Profile::Sta2Classic, false), (Profile::Fo4, false), (Profile::Sta1Classic, false), (Profile::Native, true)] {
        let mut s = scene(profile, "st_idle", |_| {});
        let (me, enemy, friend) = (s.me, s.enemy, s.friend);
        let to = v(0, -500);
        let script = Command { player: ME, seq: 0, kind: CommandKind::ScriptOrder(Order::Move { units: vec![me], to, queue: false, mode: None }) };
        assert_eq!(s.sim.apply(&script), takes, "{profile:?}: a script's move");
        assert_eq!(s.sim.apply(&order(ME, Order::Attack { units: vec![me], target: enemy })), takes, "{profile:?}: an attack");
        assert_eq!(attacking(&s) == Some(enemy), takes, "{profile:?}: attacking");
        assert_eq!(s.sim.apply(&order(ME, Order::Stop { units: vec![me] })), takes, "{profile:?}: a stop");
        // The order still reaches the unit that has a controller.
        assert!(s.sim.apply(&order(ME, Order::Move { units: vec![me, friend], to, queue: false, mode: None })), "{profile:?}: a shared move");
    }
}

#[test]
fn the_fleet_operations_view_lists_a_craft_on_search_and_destroy() {
    for (profile, listed) in [(Profile::Sta2Classic, false), (Profile::Fo4, true)] {
        let mut s = scene(profile, "st_caster", |_| {});
        let me = s.me;
        s.sim.step(&[order(ME, Order::SearchAndDestroy { units: vec![me] })]);
        assert!(matches!(job(&s), Some(Job::SearchAndDestroy)), "{profile:?}: the order");
        assert_eq!(crate::WorldSource::view(&s.sim).target_tests.is_searching(me), listed, "{profile:?}: the view");
    }
}

#[test]
fn a_transport_attack_from_a_craft_without_the_combat_bit_is_refused() {
    let mut s = scene(Profile::Sta2Classic, "st_mute", |_| {});
    let c = order(ME, Order::Transport { units: vec![s.me], target: s.enemy, attack: true });
    assert!(!s.sim.apply_command(&c));
}

#[test]
fn a_switch_to_attack_special_at_an_enemy_becomes_an_attack_on_it() {
    // The target is the farther of two enemies, so an idle craft's own pick is not the answer.
    for (key, attacks) in [(None, true), (Some(false), false)] {
        let mut s = scene(Profile::Sta2Classic, "st_caster", |w| {
            w.base.switch_to_attack = key;
            w.base.need_target = Some(false);
        });
        let db = Arc::clone(s.sim.content.as_ref().unwrap());
        let far = s.sim.spawn_def(db.key("st_target").unwrap(), THEM, v(0, -300), AHEAD).unwrap();
        cast(&mut s, 0, Target::Entity(far));
        assert_eq!(attacking(&s) == Some(far), attacks, "switchToAttack {key:?}");
    }
}

#[test]
fn a_special_whose_ordnance_invalidates_the_target_attacks_without_one() {
    let mut s = scene(Profile::Sta2Classic, "st_caster", |w| w.base.force_invalidate_target = Some(true));
    let db = Arc::clone(s.sim.content.as_ref().unwrap());
    let far = s.sim.spawn_def(db.key("st_target").unwrap(), THEM, v(0, -300), AHEAD).unwrap();
    let enemy = s.enemy;
    cast(&mut s, 0, Target::Entity(enemy));
    assert!(matches!(job(&s), Some(Job::AttackAny)));
    // The cast marked its target for the caster's team (`combat::invalid_target`), so the attack
    // without a target takes the other enemy.
    assert_eq!(attacking(&s), Some(far));
}

#[test]
fn a_special_on_a_friend_attacks_without_a_target() {
    let mut s = scene(Profile::Sta2Classic, "st_caster", |_| {});
    let friend = s.friend;
    cast(&mut s, 1, Target::Entity(friend));
    // (An idle craft may have taken an attack row on the enemy near it by itself.)
    assert!(matches!(job(&s), Some(Job::AttackAny)));
}

#[test]
fn with_the_key_off_need_target_stops_the_craft_and_without_it_the_order_stays() {
    for (need_target, stops) in [(true, true), (false, false)] {
        let mut s = scene(Profile::Sta2Classic, "st_caster", |w| {
            w.base.switch_to_attack = Some(false);
            w.base.need_target = Some(need_target);
        });
        let (me, enemy) = (s.me, s.enemy);
        s.sim.step(&[order(ME, Order::Move { units: vec![me], to: v(900, 0), queue: false, mode: Default::default() })]);
        assert!(s.sim.unit(me).unwrap().target.is_some());
        cast(&mut s, 0, Target::Entity(enemy));
        assert_eq!(s.sim.unit(me).unwrap().target.is_none(), stops, "needTarget {need_target}");
        assert_eq!(attacking(&s), None);
        assert!(job(&s).is_none());
    }
}

#[test]
fn armada_one_keeps_its_specials_as_they_were() {
    let mut s = scene(Profile::Sta1Classic, "st_caster", |_| {});
    let enemy = s.enemy;
    cast(&mut s, 0, Target::Entity(enemy));
    assert!(job(&s).is_none());
}

#[test]
fn a_special_without_warp_enable_ends_a_warp_and_one_with_it_does_not() {
    for (warp_enable, ends) in [(None, true), (Some(false), true), (Some(true), false)] {
        let mut s = scene(Profile::Sta2Classic, "st_caster", |w| {
            w.base.warp_enable = warp_enable;
            w.base.switch_to_attack = Some(false);
        });
        let (me, enemy) = (s.me, s.enemy);
        // A warp move; the special at the enemy comes once the craft is at warp.
        s.sim.step(&[order(ME, Order::MoveWarp { units: vec![me], to: v(0, 6000), queue: false, mode: None })]);
        for _ in 0..60 {
            s.sim.step(&[]);
        }
        assert!(s.sim.scripted.is_warp(me) || s.sim.approach_warp.contains(me), "warping first");
        s.sim.unit_mut(enemy).unwrap().pos = s.sim.unit(me).unwrap().pos;
        cast(&mut s, 0, Target::Entity(enemy));
        let warping = s.sim.scripted.is_warp(me) || s.sim.approach_warp.contains(me);
        assert_eq!(warping, !ends, "warpEnable {warp_enable:?}");
    }
}

#[test]
fn a_ram_keeps_its_run_after_the_follow_up() {
    use sta_content::def::{FleetSpecial, FleetSpecialKind};
    // A ram is the craft's own run at its target: no attack or stop follows it, whatever the keys say.
    for (switch, need) in [(None, None), (Some(true), Some(true)), (Some(false), Some(true))] {
        let mut s = scene(Profile::Fo4, "st_caster", |w| {
            w.a2_special.as_mut().unwrap().effect = A2Effect::FleetOps(FleetSpecial {
                kind: FleetSpecialKind::Ram { probability: Fixed::ONE }, cost: [Fixed::ZERO; 4], crew_cost: Fixed::ZERO,
            });
            w.range = Fixed::ONE; // the target is out of reach: the run goes on
            w.base.switch_to_attack = switch;
            w.base.need_target = need;
        });
        let enemy = s.enemy;
        cast(&mut s, 0, Target::Entity(enemy));
        assert!(s.sim.specials.has_fleet_ram(), "switchToAttack {switch:?}, needTarget {need:?}");
        assert_eq!(attacking(&s), None);
    }
}

const ARMADA_2: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// Makes `zap` a special used without a target.
fn untargeted(w: &mut WeaponDef) {
    let special = w.a2_special.as_mut().unwrap();
    (special.effect, special.target) = (A2Effect::ContainmentBreach, A2Target::Immediate);
}

fn press(slot: u8, me: EntityId) -> Command {
    order(ME, Order::Special { units: vec![me], slot, target: Target::None })
}

/// The press that leaves the weapon of `me` as it is.
fn left_alone(slot: u8, me: EntityId) -> Command {
    order(ME, Order::SpecialPressed { units: vec![me], slot })
}

/// A press without a target, whether the special fires, is recharging or is left as it is: an
/// attack goes on without its target, a move goes on, and no order follows.
#[test]
fn a_press_without_a_target_forgets_the_ordered_target_and_leaves_a_move() {
    for profile in ARMADA_2 {
        for (name, recharging, given) in [("ready", false, press(2, EntityId(0))), ("recharging", true, press(2, EntityId(0))), ("left alone", false, left_alone(2, EntityId(0)))] {
            let case = format!("{profile:?}, {name}");
            let mut s = scene(profile, "st_caster", |_| {});
            let (me, enemy) = (s.me, s.enemy);
            let given = match given.kind {
                CommandKind::Order(Order::Special { .. }) => press(2, me),
                _ => left_alone(2, me),
            };
            if recharging {
                s.sim.step(&[press(2, me)]);
            }
            s.sim.apply_command(&order(ME, Order::Attack { units: vec![me], target: enemy }));
            assert_eq!(attacking(&s), Some(enemy), "{case}: attacks first");
            assert!(s.sim.apply_command(&given), "{case}");
            assert_eq!(attacking(&s), None, "{case}: the target is forgotten");
            assert!(matches!(job(&s), Some(Job::AttackAny)), "{case}: the attack goes on");

            s.sim.apply_command(&order(ME, Order::Move { units: vec![me], to: v(900, 0), queue: false, mode: None }));
            s.sim.apply_command(&given);
            assert!(s.sim.unit(me).unwrap().target.is_some() && job(&s).is_none(), "{case}: a move goes on");
        }
    }
}

/// A Fleet Operations cannon whose beam makes an object is a special like the Armada II one: its button, pressed or left
/// alone, does the same to an attack and to a warp.
#[test]
fn a_press_of_an_object_making_cannon_counts_as_an_order() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let after = |class: &str, alone: bool, warps: bool| {
            let files = [
                ("zap.odf", format!("classLabel = \"{class}\"\nspecial = 1\ntargetLocation = 1\nrange = 400\nshotDelay = 1\nordName = \"beam\"\n")),
                ("beam.odf", "classLabel = \"utribeam\"\nobjectName = \"st_field\"\nspecialEnergyCost = 10\nlifeSpan = 1\n".to_owned()),
            ];
            let (loaded, _) = sta_content::odf::load_with(profile, &sta_content::Overrides::default(), &["zap".to_owned()], &mut |file, layer| {
                files.iter().find(|(name, _)| layer == 0 && name.eq_ignore_ascii_case(file)).map(|(_, text)| text.clone())
            }).unwrap();
            let cannon = loaded.weapon(loaded.key("zap").unwrap()).unwrap();
            let mut s = scene(profile, "st_caster", |w| {
                *w = cannon.clone();
                w.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
            });
            let (me, enemy) = (s.me, s.enemy);
            if warps {
                s.sim.step(&[order(ME, Order::MoveWarp { units: vec![me], to: v(0, 6000), queue: false, mode: None })]);
                (0..60).for_each(|_| drop(s.sim.step(&[])));
                assert!(s.sim.scripted.is_warp(me), "{profile:?} {class}: warping first");
            } else {
                s.sim.apply_command(&order(ME, Order::Attack { units: vec![me], target: enemy }));
                assert_eq!(attacking(&s), Some(enemy), "{profile:?} {class}: attacks first");
            }
            let at = s.sim.unit(me).unwrap().pos;
            let given = if alone { left_alone(0, me) } else { order(ME, Order::Special { units: vec![me], slot: 0, target: Target::Point(at) }) };
            assert!(s.sim.apply_command(&given), "{profile:?} {class}, left alone {alone}: takes the press");
            assert_eq!(attacking(&s), None, "{profile:?} {class}, left alone {alone}: the ordered target is forgotten");
            assert!(!s.sim.scripted.is_warp(me), "{profile:?} {class}, left alone {alone}: the warp ends");
            format!("{:?}", job(&s))
        };
        for (alone, warps) in [(true, false), (true, true), (false, false), (false, true)] {
            assert_eq!(after("cannonimp", alone, warps), after("cannon", alone, warps), "{profile:?}, left alone {alone}, at warp {warps}");
        }
    }
}

/// A computer player fires its specials without this command: its craft keep their orders.
#[test]
fn a_computer_players_special_without_a_target_leaves_its_orders() {
    let mut s = scene(Profile::Fo4, "st_caster", |_| {});
    let (me, enemy) = (s.me, s.enemy);
    s.sim.ai_seats.push(ME);
    s.sim.apply_command(&order(ME, Order::Attack { units: vec![me], target: enemy }));
    assert!(s.sim.apply_command(&press(2, me)));
    assert_eq!(attacking(&s), Some(enemy));
    assert!(job(&s).is_none());
}

/// Armada I and STA64's own profile keep the order, and a press that leaves the weapon alone is
/// nothing to them.
#[test]
fn a_press_leaves_the_ordered_target_outside_the_armada_two_family() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let mut s = scene(profile, "st_caster", |_| {});
        let (me, enemy) = (s.me, s.enemy);
        s.sim.apply_command(&order(ME, Order::Attack { units: vec![me], target: enemy }));
        s.sim.apply_command(&press(2, me));
        assert!(!s.sim.apply_command(&left_alone(2, me)), "{profile:?}");
        assert_eq!(attacking(&s), Some(enemy), "{profile:?}");
    }
}

/// A press without a target ends the warp unless the weapon sets `warpEnable`, and the move goes
/// on at impulse speed.
#[test]
fn a_press_without_a_target_drops_the_warp_and_the_move_goes_on() {
    for (warp_enable, ends) in [(None, true), (Some(true), false)] {
        for alone in [false, true] {
            let case = format!("warpEnable {warp_enable:?}, left alone {alone}");
            let mut s = scene(Profile::Fo4, "st_caster", |w| {
                untargeted(w);
                w.base.warp_enable = warp_enable;
            });
            let me = s.me;
            let goal = v(0, 6000);
            s.sim.step(&[order(ME, Order::MoveWarp { units: vec![me], to: goal, queue: false, mode: None })]);
            for _ in 0..60 {
                s.sim.step(&[]);
            }
            assert!(s.sim.scripted.is_warp(me), "{case}: warping first");
            s.sim.apply_command(&if alone { left_alone(0, me) } else { press(0, me) });
            assert_eq!(s.sim.scripted.is_warp(me), !ends, "{case}");
            for _ in 0..60 {
                s.sim.step(&[]);
            }
            let unit = s.sim.unit(me).unwrap();
            assert_eq!(unit.target, Some(goal), "{case}: the move goes on");
            assert_eq!(unit.speed <= unit.stats.max_speed, ends, "{case}: at impulse speed");
        }
    }
}

/// A special that needs several ships and finds too few still counts as pressed.
#[test]
fn a_press_of_a_special_that_needs_several_ships_forgets_the_ordered_target() {
    for alone in [false, true] {
        let mut s = scene(Profile::Fo4, "st_caster", |w| {
            untargeted(w);
            w.multi_ship = true;
            w.energy_cost = Fixed::from_int(5000); // more than the craft has: nothing fires
        });
        let (me, enemy) = (s.me, s.enemy);
        s.sim.apply_command(&order(ME, Order::Attack { units: vec![me], target: enemy }));
        assert!(s.sim.apply_command(&if alone { left_alone(0, me) } else { press(0, me) }), "left alone {alone}");
        assert_eq!(attacking(&s), None, "left alone {alone}");
        assert!(matches!(job(&s), Some(Job::AttackAny)), "left alone {alone}");
    }
}

/// An attack at a point goes on without the point.
#[test]
fn a_press_without_a_target_ends_an_attack_at_a_point() {
    for alone in [false, true] {
        let mut s = scene(Profile::Fo4, "st_caster", |_| {});
        let me = s.me;
        s.sim.apply_command(&order(ME, Order::AttackPoint { units: vec![me], at: v(0, 900) }));
        assert!(matches!(job(&s), Some(Job::AttackPoint { .. })), "left alone {alone}: attacks the point first");
        assert!(s.sim.apply_command(&if alone { left_alone(2, me) } else { press(2, me) }));
        assert!(matches!(job(&s), Some(Job::AttackAny)), "left alone {alone}");
    }
}

/// A special order still waiting for its target ends with a press without one.
#[test]
fn a_press_without_a_target_drops_a_waiting_special() {
    for alone in [false, true] {
        let mut s = scene(Profile::Fo4, "st_caster", |_| {});
        let (me, enemy) = (s.me, s.enemy);
        s.sim.unit_mut(enemy).unwrap().pos = v(0, 3000);
        assert!(s.sim.apply_command(&order(ME, Order::Special { units: vec![me], slot: 0, target: Target::Entity(enemy) })));
        assert!(s.sim.scripted.a1_special_pending(me), "it waits first");
        assert!(s.sim.apply_command(&if alone { left_alone(2, me) } else { press(2, me) }));
        assert!(!s.sim.scripted.a1_special_pending(me));
        assert!(matches!(job(&s), Some(Job::AttackAny)), "left alone {alone}");
    }
}

/// A craft that cannot move takes a special order at a target out of reach and fires once the
/// target has come into reach.
#[test]
fn a_craft_that_cannot_move_waits_for_the_target_of_its_special() {
    for kind in [EntityKind::Craft, EntityKind::Station] {
        let mut s = scene(Profile::Fo4, "st_caster", |_| {});
        let (me, enemy) = (s.me, s.enemy);
        let unit = s.sim.unit_mut(me).unwrap();
        unit.stats.max_speed = Fixed::ZERO;
        unit.kind = kind;
        assert!(!unit.mobile(), "{kind:?}");
        s.sim.unit_mut(enemy).unwrap().pos = v(0, 3000);
        s.sim.step(&[order(ME, Order::Special { units: vec![me], slot: 0, target: Target::Entity(enemy) })]);
        for _ in 0..20 {
            s.sim.step(&[]);
        }
        assert!(s.sim.scripted.a1_special_pending(me), "{kind:?}: it waits");
        s.sim.unit_mut(enemy).unwrap().pos = v(0, 150);
        s.sim.step(&[]);
        assert!(!s.sim.scripted.a1_special_pending(me), "{kind:?}: it fired");
    }
}

/// A cease-fire turns a waiting special order into a stop and refuses a new one the same way. A
/// press without a target fires nothing but still counts as a command.
#[test]
fn a_cease_fire_stops_a_waiting_special() {
    for overrides in [false, true] {
        let mut s = scene(Profile::Fo4, "st_caster", |w| w.fleet_policy.override_cease_fire = overrides);
        let (me, enemy) = (s.me, s.enemy);
        s.sim.unit_mut(enemy).unwrap().pos = v(0, 3000);
        let special = order(ME, Order::Special { units: vec![me], slot: 0, target: Target::Entity(enemy) });
        s.sim.step(std::slice::from_ref(&special));
        assert!(s.sim.scripted.a1_special_pending(me), "it waits first");
        s.sim.fleet_ops4.rules.cease_fire_until = s.sim.clock + 100;
        s.sim.step(&[]);
        assert_eq!(s.sim.scripted.a1_special_pending(me), overrides);
        assert_eq!(s.sim.unit(me).unwrap().target.is_some(), overrides);
        s.sim.apply_command(&order(ME, Order::Move { units: vec![me], to: v(900, 0), queue: false, mode: None }));
        s.sim.apply_command(&special);
        assert_eq!(s.sim.scripted.a1_special_pending(me), overrides, "a new one");
        assert!(overrides || s.sim.unit(me).unwrap().target.is_none(), "the move ends");
        s.sim.apply_command(&order(ME, Order::Attack { units: vec![me], target: enemy }));
        s.sim.apply_command(&press(2, me));
        assert!(matches!(job(&s), Some(Job::AttackAny)), "the press counts");
    }
}

/// A cloak pressed during an attack: the attack goes on without its target, whatever
/// `switchToAttack` says, and does not bring the craft out of the cloak again, except in Roots
/// (measured on stock Armada II and Roots).
#[test]
fn a_craft_that_cloaks_in_an_attack_stays_cloaked_except_in_roots_and_a_move_goes_on() {
    for (profile, switch, attack_first) in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4].into_iter()
        .flat_map(|profile| [(None, true), (Some(false), true), (None, false), (Some(false), false)].map(|(switch, attack)| (profile, switch, attack)))
    {
        let case = format!("{profile:?}, switchToAttack {switch:?}, attack first {attack_first}");
        let mut s = scene(profile, "st_caster", |w| {
            w.class = sta_content::ClassLabel("cloakingdevice".into());
            w.a2_special = None;
            w.base.special = None;
            w.energy_cost = Fixed::ZERO;
            w.effect_ticks = 3;
            w.base.switch_to_attack = switch;
            w.base.need_target = None;
        });
        let (me, enemy) = (s.me, s.enemy);
        let first = if attack_first {
            Order::Attack { units: vec![me], target: enemy }
        } else {
            Order::Move { units: vec![me], to: v(900, 0), queue: false, mode: Default::default() }
        };
        s.sim.step(&[order(ME, first)]);
        // The device's mount is ready after its first refire.
        for _ in 0..10 {
            s.sim.step(&[]);
        }
        assert_eq!(attacking(&s) == Some(enemy), attack_first, "{case}");
        assert!(s.sim.apply_command(&press(0, me)), "{case}: the cloak engages");
        assert_eq!(matches!(job(&s), Some(Job::AttackAny)), attack_first, "{case}");
        assert_eq!(s.sim.unit(me).unwrap().target.is_some(), !attack_first, "{case}: the move goes on");
        for _ in 0..12 {
            s.sim.step(&[]);
        }
        let cloaked = s.sim.unit(me).unwrap().flags.contains(crate::view::UnitFlags::CLOAKED);
        assert_eq!(cloaked, profile != Profile::Fo4 || !attack_first, "{case}: it stays cloaked");
    }
}

/// A cloak pressed during an attack the craft took up itself leaves it cloaked in every game of the family (measured on
/// stock Armada II and Roots), also once the press has worn off.
#[test]
fn a_craft_that_cloaks_in_an_attack_of_its_own_stays_cloaked() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut s = scene(profile, "st_caster", |w| {
            w.class = sta_content::ClassLabel("cloakingdevice".into());
            w.a2_special = None;
            w.base.special = None;
            w.energy_cost = Fixed::ZERO;
            w.effect_ticks = 3;
            w.base.need_target = None;
        });
        let (me, enemy) = (s.me, s.enemy);
        // The device's mount is ready after its first refire.
        for _ in 0..10 {
            s.sim.step(&[]);
        }
        s.sim.attack_own_pick(me, crate::watchdog::OwnPick { enemy, named: true });
        assert!(s.sim.apply_command(&press(0, me)), "{profile:?}: the cloak engages");
        for _ in 0..60 {
            s.sim.step(&[]);
        }
        assert!(s.sim.unit(me).unwrap().flags.contains(crate::view::UnitFlags::CLOAKED), "{profile:?}");
    }
}

/// The attack without a target that follows a special needs the COMBAT type bit: the engine's
/// new-command check asks for it, and counts the specials as weapons, so a craft with only
/// specials takes it too (read from the executable, static).
#[test]
fn the_attack_without_a_target_after_a_special_needs_the_combat_bit() {
    for (caster, takes) in [("st_caster", true), ("st_pure", true), ("st_mute", false)] {
        let mut s = scene(Profile::Sta2Classic, caster, |_| {});
        let friend = s.friend;
        cast(&mut s, 1, Target::Entity(friend));
        assert_eq!(matches!(job(&s), Some(Job::AttackAny)), takes, "{caster}");
    }
}

/// Armada I and Native keep their specials as they were: a craft with only specials takes no
/// attack without a target after one (the rule read from the executable covers the Armada II
/// family only).
#[test]
fn a_specials_only_craft_takes_no_follow_up_attack_outside_the_armada_two_family() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let mut s = scene(profile, "st_pure", |_| {});
        let enemy = s.enemy;
        cast(&mut s, 0, Target::Entity(enemy));
        assert!(job(&s).is_none(), "{profile:?}");
        let friend = s.friend;
        cast(&mut s, 1, Target::Entity(friend));
        assert!(!matches!(job(&s), Some(Job::AttackAny)), "{profile:?}");
    }
}

/// A Mine order turned attack drops the freighter's warp: the attack command replaces its warp
/// move whatever `warpEnable` says, and a weapon without the key also clears the warp request
/// (read from the executable, static). No stop order runs for it: with `switchToAttack` and
/// `needTarget` off the freighter holds where the shot left it.
#[test]
fn a_converted_mine_shot_ends_the_warp_move_and_the_freighter_holds() {
    for warp_enable in [None, Some(true)] {
        let mut s = scene(Profile::Sta2Classic, "st_miner", |w| {
            w.base.warp_enable = warp_enable;
            w.base.switch_to_attack = Some(false);
            w.base.need_target = Some(false);
        });
        let (me, enemy) = (s.me, s.enemy);
        s.sim.step(&[order(ME, Order::MoveWarp { units: vec![me], to: v(0, 6000), queue: false, mode: None })]);
        for _ in 0..60 {
            s.sim.step(&[]);
        }
        assert!(s.sim.scripted.is_warp(me), "warping first");
        s.sim.unit_mut(enemy).unwrap().pos = s.sim.unit(me).unwrap().pos;
        s.sim.step(&[order(ME, Order::Mine { units: vec![me], node: enemy })]);
        let warping = s.sim.scripted.is_warp(me) || s.sim.approach_warp.phase(me) == Some(crate::movement::approach::IN_WARP);
        assert!(!warping, "warpEnable {warp_enable:?}");
        assert!(s.sim.unit(me).unwrap().target.is_none(), "warpEnable {warp_enable:?}: holds");
        assert_eq!(s.sim.economy.ship_attack(me), None, "warpEnable {warp_enable:?}: the shot ended the attack");
    }
}

/// A converted Mine attack that has to close on its target, with `warpEnable` on: the weapon
/// does not clear the warp request ([`crate::economy`]'s `leave_warp_for_ships_weapon` returns
/// early), so the warp ends through the later path, where the Mine order replaces the craft's
/// course and scripted orders, and the attack stays pending on its target (read from the
/// executable, static).
#[test]
fn a_converted_mine_attack_with_warp_enable_ends_the_warp_on_the_mine_path() {
    let mut s = scene(Profile::Sta2Classic, "st_miner", |w| {
        w.base.warp_enable = Some(true);
        w.base.switch_to_attack = Some(false);
        w.base.need_target = Some(false);
    });
    let (me, enemy) = (s.me, s.enemy);
    s.sim.step(&[order(ME, Order::MoveWarp { units: vec![me], to: v(0, 6000), queue: false, mode: None })]);
    for _ in 0..60 {
        s.sim.step(&[]);
    }
    assert!(s.sim.scripted.is_warp(me), "warping first");
    // The target is far ahead and out of reach: the converted attack has to approach it.
    s.sim.unit_mut(enemy).unwrap().pos = v(0, 5000);
    s.sim.step(&[order(ME, Order::Mine { units: vec![me], node: enemy })]);
    assert_eq!(s.sim.economy.ship_attack(me), Some(enemy), "the converted attack waits on its target");
    assert!(!s.sim.scripted.is_warp(me) && !s.sim.approach_warp.contains(me), "the warp ended with the old course");
}

/// A converted Mine attack is a commanded special the engine stores, so a freighter whose
/// weapon for ships is `beneficial` gets the last-special flag from its first tick, whoever owns
/// it (Armada II family; read from the executable, static).
#[test]
fn a_converted_mine_attack_with_a_beneficial_weapon_sets_the_last_special_flag() {
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let mut s = scene(profile, "st_miner", |w| w.base.beneficial = Some(true));
        let (me, enemy) = (s.me, s.enemy);
        s.sim.step(&[order(ME, Order::Mine { units: vec![me], node: enemy })]);
        s.sim.step(&[]);
        assert!(s.sim.last_special_beneficial.contains(me), "{profile:?}");
    }
}
