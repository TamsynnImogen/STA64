//! Computer players cloak for long moves and for scouting (`super::super::computer_cloak`). Invented values.

use super::*;
use crate::command::MoveMode;
use sta_content::{MapDef, Profile, Rules};
use sta_core::TICK_HZ;

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
const SECOND: u64 = TICK_HZ as u64;

/// Hard seats always roll a cloak, easy ones never, for moves of more than 1000.
const HEADER: &str = "float EASY_AI_CLOAK_PERCENT = 0;\nfloat HARD_AI_CLOAK_PERCENT = 100;\nfloat cfg_MIN_MOVE_DISTANCE_FOR_CLOAK = 1000;\n";

/// The fixture content with the profile's own switches and [`HEADER`].
fn content(profile: Profile) -> Arc<ContentDb> {
    let base = content_in(profile);
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons().cloned() {
        b = b.weapon(w);
    }
    for u in base.units().cloned() {
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap().with_rules(Rules::from_header(HEADER).0))
}

/// Seat 1 under `control`, its ally seat 3 and the enemy seat 2 idle.
fn sim_of(profile: Profile, control: Control) -> Sim {
    let seat = |id: u8, team: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(team), race: "fx".into(), control };
    Sim::from_setup(&GameSetup {
        seed: 3, map: Arc::new(MapDef::empty()), content: content(profile), options: GameOptions::default(),
        players: vec![seat(1, 1, control), seat(2, 2, Control::Idle), seat(3, 1, Control::Idle)],
    })
}

fn hard() -> Control {
    Control::Ai("skirmish_hard".into())
}

fn put(sim: &mut Sim, odf: &str, seat: u8, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    sim.spawn_def(key, PlayerId(seat), at, AHEAD).unwrap()
}

fn give(order: Order) -> [Command; 1] {
    [Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(order) }]
}

fn go(units: &[EntityId], x: i32) -> [Command; 1] {
    give(Order::Move { units: units.to_vec(), to: v(x, 0), queue: false, mode: Some(MoveMode::Formation) })
}

/// The level of the seat sets the chance; a human's craft and a move no farther than the header's distance roll
/// nothing. The Native and Armada I profiles have no such rule.
#[test]
fn a_computers_craft_cloaks_for_a_long_move_by_its_level() {
    for profile in Profile::ALL {
        let rule = FAMILY.contains(&profile);
        for (control, far, cloaks) in [
            (hard(), 1100, rule), (hard(), 1000, false), (Control::Ai("skirmish_easy".into()), 1100, false), (Control::Human, 1100, false),
        ] {
            let what = format!("{profile:?} {control:?} {far}");
            let mut sim = sim_of(profile, control);
            let (c, plain) = (put(&mut sim, "fx_cloaker", 1, v(0, 0)), put(&mut sim, "fx_frigate", 1, v(0, 3000)));
            run(&mut sim, &go(&[c], far), 1);
            assert_eq!(sim.specials.cloak_state(c).is_some(), cloaks, "{what}");
            run(&mut sim, &go(&[plain], 5000), 1);
            assert_eq!(sim.specials.cloak_state(plain), None, "{what}: no cloak to engage");
        }
    }
}

/// A move at warp rolls too, a queued leg does not.
#[test]
fn a_warp_move_rolls_and_a_queued_leg_does_not() {
    for profile in FAMILY {
        let mut sim = sim_of(profile, hard());
        let c = put(&mut sim, "fx_cloaker", 1, v(0, 0));
        run(&mut sim, &go(&[c], 900), 1);
        run(&mut sim, &give(Order::Move { units: vec![c], to: v(5000, 0), queue: true, mode: None }), 1);
        assert_eq!(sim.specials.cloak_state(c), None, "{profile:?}: queued");
        run(&mut sim, &give(Order::MoveWarp { units: vec![c], to: v(5000, 0), queue: false, mode: None }), 1);
        assert!(sim.specials.cloak_state(c).is_some(), "{profile:?}: at warp");
    }
}

/// A script's go command after a ship rolls as a move does, by the gap between the two bounding spheres.
#[test]
fn a_go_command_after_a_ship_rolls_by_the_distance_to_it() {
    for profile in Profile::ALL {
        let rule = FAMILY.contains(&profile);
        for (control, gap, cloaks) in [(hard(), 1010, rule), (hard(), 990, false), (Control::Human, 1010, false)] {
            let mut sim = sim_of(profile, control);
            let c = put(&mut sim, "fx_cloaker", 1, v(0, 0));
            let radius = |sim: &Sim, id| sim.class_radius(sim.unit(id).unwrap().def);
            let lead = put(&mut sim, "fx_frigate", 1, v(0, 0));
            let radii = radius(&sim, c) + radius(&sim, lead);
            // Armada I and Native move to the ship's middle, which is farther off than the gap.
            sim.units.get_mut(lead).unwrap().pos.x = Fixed::from_int(gap) + radii;
            let go = CommandKind::ScriptOrder(Order::Follow { units: vec![c], target: lead, warp: false });
            run(&mut sim, &[Command { player: PlayerId(1), seq: 0, kind: go }], 1);
            assert_eq!(sim.specials.cloak_state(c).is_some(), cloaks, "{profile:?} {gap}");
        }
    }
}

/// A craft an enemy hit within the last second (Roots: three) does not roll.
#[test]
fn a_craft_under_fire_does_not_cloak_for_its_move() {
    for profile in FAMILY {
        let quiet = if profile == Profile::Fo4 { 3 * SECOND } else { SECOND };
        for (age, cloaks) in [(quiet - 5, false), (quiet + 5, true)] {
            let mut sim = sim_of(profile, hard());
            let c = put(&mut sim, "fx_cloaker", 1, v(0, 0));
            run(&mut sim, &[], 200);
            let now = sim.clock;
            sim.alerts.stamp(c, now - age);
            run(&mut sim, &go(&[c], 5000), 1);
            assert_eq!(sim.specials.cloak_state(c).is_some(), cloaks, "{profile:?}: hit {age} ticks ago");
        }
    }
}

/// Scouting: in the Armada II family a computer's craft roll and a human's stay as they are; under the Native profile
/// every craft cloaks to scout. Armada I's scouts fly by its own rule (`orders::a1_scout`).
#[test]
fn a_scout_order_rolls_for_a_computers_craft_only() {
    for profile in FAMILY.into_iter().chain([Profile::Native]) {
        let family = FAMILY.contains(&profile);
        for (control, cloaks) in [(hard(), true), (Control::Ai("skirmish_easy".into()), !family), (Control::Human, !family)] {
            let what = format!("{profile:?} {control:?}");
            let mut sim = sim_of(profile, control);
            let c = put(&mut sim, "fx_cloaker", 1, v(0, 0));
            run(&mut sim, &give(Order::Scout { units: vec![c] }), 3);
            assert_eq!(sim.specials.cloak_state(c).is_some(), cloaks, "{what}");
        }
    }
}

/// In a formation only the leader rolls; a computer's followers cloak while its cloak is on, in whatever way it came
/// on. A human's do not.
#[test]
fn followers_cloak_with_their_leader() {
    for profile in FAMILY {
        for (control, follows) in [(hard(), true), (Control::Human, false)] {
            let mut sim = sim_of(profile, control);
            let ships = [put(&mut sim, "fx_cloaker", 1, v(0, 0)), put(&mut sim, "fx_cloaker", 1, v(-200, 200))];
            // Too short to roll for.
            run(&mut sim, &go(&ships, 900), 1);
            assert!(ships.iter().all(|&id| sim.specials.cloak_state(id).is_none()), "{profile:?}");
            let leader = sim.groups.of_entity(ships[0]).expect("a group").leader;
            let follower = ships.into_iter().find(|&id| id != leader).unwrap();
            run(&mut sim, &[cloak(1, leader, true)], 2);
            assert!(sim.specials.cloak_state(leader).is_some(), "{profile:?}");
            assert_eq!(sim.specials.cloak_state(follower).is_some(), follows, "{profile:?}");
        }
    }
}

/// Roots: a cloaked craft on a move shows itself while an ally in the square of its scanner range is under attack.
#[test]
fn roots_cloaked_craft_show_themselves_for_an_ally_under_attack() {
    for profile in FAMILY {
        for (x, near) in [(-100, true), (-4000, false)] {
            let mut sim = sim_of(profile, hard());
            let (c, ally) = (put(&mut sim, "fx_cloaker", 1, v(0, 0)), put(&mut sim, "fx_frigate", 3, v(x, 0)));
            run(&mut sim, &go(&[c], 8000), 45);
            assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?}");
            let now = sim.clock;
            sim.alerts.stamp(ally, now);
            run(&mut sim, &[], 2);
            let shown = sim.specials.cloak_state(c) != Some(CloakState::Cloaked);
            assert_eq!(shown, profile == Profile::Fo4 && near, "{profile:?}: ally at {x}");
        }
    }
}

/// An attack without a target lifts the cloak in Roots only; one on a target does in every profile of the family.
#[test]
fn only_roots_decloaks_for_an_attack_without_a_target() {
    for profile in FAMILY {
        for free in [true, false] {
            let mut sim = sim_of(profile, hard());
            let c = put(&mut sim, "fx_cloaker", 1, v(0, 0));
            run(&mut sim, &[cloak(1, c, true)], 40);
            // It comes last: an idle craft would show itself for it.
            let foe = put(&mut sim, "fx_frigate", 2, v(400, 0));
            assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?}");
            let attack = if free { Order::AttackAny { units: vec![c] } } else { Order::Attack { units: vec![c], target: foe } };
            run(&mut sim, &give(attack), 5);
            let shown = sim.specials.cloak_state(c) != Some(CloakState::Cloaked);
            assert_eq!(shown, !free || profile == Profile::Fo4, "{profile:?}, free: {free}");
        }
    }
}

/// The Fleet Operations cloak that takes weapons and shields has no recloak wait on a computer's craft.
#[test]
fn a_computers_full_fleet_cloak_engages_again_at_once() {
    for profile in FLEET_PROFILES {
        for shields_off in [true, false] {
            for (control, exempt) in [(hard(), shields_off), (Control::Human, false)] {
                let base = content(profile);
                let mut b = ContentDb::builder().profile(profile).features(profile.features());
                for mut w in base.weapons().cloned() {
                    if w.odf == "fx_cloak_cool" {
                        w.fleet_cloak.as_mut().unwrap().disable_shields = shields_off;
                    }
                    b = b.weapon(w);
                }
                for u in base.units().cloned() {
                    b = b.unit(u);
                }
                let mut sim = sim_of(profile, control.clone());
                sim.content = Some(Arc::new(b.build().unwrap()));
                let c = put(&mut sim, "fx_cloaker_cool", 1, v(0, 0));
                run(&mut sim, &[cloak(1, c, true)], 40);
                run(&mut sim, &[cloak(1, c, false)], 40);
                assert_eq!(sim.specials.cloak_state(c), None, "{profile:?}");
                run(&mut sim, &[cloak(1, c, true)], 2);
                assert_eq!(sim.specials.cloak_state(c).is_some(), exempt, "{profile:?} {control:?}, shields off: {shields_off}");
            }
        }
    }
}

/// A loaded match keeps the levels, so its craft go on cloaking alike.
#[test]
fn a_snapshot_keeps_the_computer_levels() {
    let mut sim = sim_of(Profile::Sta2Classic, hard());
    let c = put(&mut sim, "fx_cloaker", 1, v(0, 0));
    run(&mut sim, &[], 5);
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(sim.content().unwrap().clone())).unwrap();
    assert_eq!(loaded.ai_levels, sim.ai_levels);
    for s in [&mut sim, &mut loaded] {
        run(s, &go(&[c], 5000), 1);
        assert!(s.specials.cloak_state(c).is_some());
    }
    assert_eq!(sim.step(&[]).view.digest, loaded.step(&[]).view.digest);
}
