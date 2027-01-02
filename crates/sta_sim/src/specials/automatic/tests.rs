use std::sync::Arc;

use sta_content::{A2Effect, A2SpecialDef, A2Target, DefRef, Hardpoint, MapDef, Profile, WeaponDef, WeaponKind};
use sta_core::{TeamId, Vec3};

use super::*;
use crate::command::{AutonomyKind, AutonomyLevel, Command, CommandKind, Edit, Order};
use crate::setup::{Control, GameOptions, PlayerSetup};
use crate::{SimEvent, TickOutput, WorldSource};

fn scene(profile: Profile, control: Control, bypass: bool) -> (Sim, Arc<ContentDb>, [EntityId; 2], EntityId) {
    scene_with_effect(profile, control, bypass, A2Effect::Polaron, A2Target::Entity)
}

fn scene_with_effect(profile: Profile, control: Control, bypass: bool, effect: A2Effect, target: A2Target) -> (Sim, Arc<ContentDb>, [EntityId; 2], EntityId) {
    scene_with_weapon(profile, control, bypass, effect, target, |_| {})
}

fn scene_with_weapon(profile: Profile, control: Control, bypass: bool, effect: A2Effect, target: A2Target, edit: impl FnOnce(&mut WeaponDef)) -> (Sim, Arc<ContentDb>, [EntityId; 2], EntityId) {
    scene_with(profile, control, bypass, effect, target, edit, |_, _| {})
}

/// [`scene_with_weapon`], with `build` editing the casters' class and adding weapons to the content.
fn scene_with(
    profile: Profile, control: Control, bypass: bool, effect: A2Effect, target: A2Target, edit: impl FnOnce(&mut WeaponDef),
    build: impl FnOnce(&mut UnitDef, &mut Vec<WeaponDef>),
) -> (Sim, Arc<ContentDb>, [EntityId; 2], EntityId) {
    scene_on(profile, control, bypass, effect, target, edit, build, |_, _| {}, MapDef::empty())
}

/// [`scene_with`], with `enemy` editing the enemy's class and adding units to the content, on `map`.
#[allow(clippy::too_many_arguments)]
fn scene_on(
    profile: Profile, control: Control, bypass: bool, effect: A2Effect, target: A2Target, edit: impl FnOnce(&mut WeaponDef),
    build: impl FnOnce(&mut UnitDef, &mut Vec<WeaponDef>), enemy_build: impl FnOnce(&mut UnitDef, &mut Vec<UnitDef>), map: MapDef,
) -> (Sim, Arc<ContentDb>, [EntityId; 2], EntityId) {
    let mut weapon = WeaponDef::new("automatic", "launcher", WeaponKind::Projectile);
    weapon.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    weapon.range = Fixed::from_int(360);
    if !matches!(effect, A2Effect::Regeneration(_)) {
        weapon.refire = Tick::from(TICK_HZ) * 20;
    }
    weapon.a2_special = Some(A2SpecialDef {
        target,
        effect,
        duration: 1,
        flight: 1,
        max_targets: 1,
        hit_condition: if matches!(effect, A2Effect::RestoreShields(_)) { 1 } else { 2 },
        projectile: false,
    });
    edit(&mut weapon);
    let mut user = UnitDef::new("caster", "craft");
    user.hull = Fixed::from_int(1000);
    user.sensor = Fixed::from_int(1000);
    user.special_energy_max = Fixed::from_int(100);
    if profile.is_armada2() {
        user.shields.max = Fixed::from_int(1000);
    }
    user.stats.always_use_special_weapons = Some(bypass);
    user.hardpoints.push(Hardpoint { weapon: DefRef::new("automatic"), node: "hp01".into(), arc: None });
    let mut extra = Vec::new();
    build(&mut user, &mut extra);
    let mut enemy = UnitDef::new("target", "craft");
    enemy.hull = user.hull;
    enemy.sensor = user.sensor;
    enemy.shields = user.shields;
    let mut units = Vec::new();
    enemy_build(&mut enemy, &mut units);
    // The object a field-creating special places.
    let mut field = UnitDef::new("field_fixture", "ionstorm_obj");
    field.special_hazard = Some(sta_content::stock_special::Hazard { radius: Fixed::from_int(50), damage: Fixed::ONE, lifetime: 5, storm: None });
    let mut builder = ContentDb::builder().profile(profile).features(profile.features()).weapon(weapon);
    for weapon in extra {
        builder = builder.weapon(weapon);
    }
    for unit in units {
        builder = builder.unit(unit);
    }
    let db = Arc::new(builder.unit(user).unit(enemy).unit(field).build().unwrap());
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 905,
        content: db.clone(),
        map: Arc::new(map),
        options: GameOptions::default(),
        players: vec![
            PlayerSetup { id: PlayerId(0), team: TeamId(0), control, race: "test".into() },
            PlayerSetup { id: PlayerId(1), team: TeamId(1), control: Control::Idle, race: "test".into() },
        ],
    });
    let key = db.key("caster").unwrap();
    let spawn = |sim: &mut Sim, key, owner, x, z| sim.spawn_def(
        key, PlayerId(owner), Vec3::from_f32([x, 0.0, z]), (Fixed::ZERO, Fixed::ONE),
    ).unwrap();
    let casters = [
        spawn(&mut sim, key, 0, -100.0, 0.0),
        spawn(&mut sim, key, 0, 100.0, 0.0),
    ];
    let foe = spawn(&mut sim, db.key("target").unwrap(), 1, 0.0, 200.0);
    (sim, db, casters, foe)
}

#[test]
fn shield_inversion_uses_special_energy_reserve_and_enemy_shields() {
    let (mut sim, db, [ready, low_energy], _) = scene_with_effect(
        Profile::Sta2Classic, Control::Ai("skirmish".into()), true,
        A2Effect::ShieldInversion(Fixed::from_int(50)), A2Target::Entity,
    );
    sim.units.get_mut(ready).unwrap().shields.now[0] = Fixed::ZERO;
    sim.specials.ensure_pool(low_energy, db.unit(db.key("caster").unwrap()).unwrap());
    *sim.specials.energy_mut(low_energy).unwrap() = Fixed::from_int(29);
    assert_eq!(casts(&sim.step(&[])), [ready]);
}

#[test]
fn regeneration_reacts_to_a_recent_hit_and_stays_active() {
    let (mut sim, _, [wounded, quiet], _) = scene_with_effect(
        Profile::Sta2Classic, Control::Ai("skirmish".into()), true,
        A2Effect::Regeneration(Fixed::from_int(100)), A2Target::Immediate,
    );
    for caster in [wounded, quiet] {
        sim.units.get_mut(caster).unwrap().shields.now[0] = Fixed::from_int(300);
    }
    assert!(casts(&sim.step(&[])).is_empty());
    sim.alerts.stamp(wounded, sim.clock);
    let out = sim.step(&[]);
    assert_eq!(casts(&out), [wounded]);
    for _ in 0..4 {
        let out = sim.step(&[]);
        assert!(casts(&out).is_empty());
        assert!(out.view.a1_specials.active.binary_search(&(wounded, 0)).is_ok());
    }
}

#[test]
fn shield_remodulation_covers_an_ally_with_half_shields_under_fire() {
    let (mut sim, _, [caster, ally], _) = scene_with_weapon(
        Profile::Sta2Classic, Control::Ai("skirmish".into()), true, A2Effect::Remodulate, A2Target::Entity,
        |w| w.base.targets.allied_craft = Some(true),
    );
    sim.units.get_mut(ally).unwrap().shields.now[0] = Fixed::from_int(500);
    assert!(casts(&sim.step(&[])).is_empty());
    sim.alerts.stamp(ally, sim.clock);
    let result = sim.step(&[]);
    assert_eq!(casts(&result), [caster]);
    assert!(result.events.iter().any(|event| matches!(event,
        SimEvent::Fired { shooter, target: Target::Entity(target), .. } if *shooter == caster && *target == ally)));
}

#[test]
fn a_black_hole_creator_waits_until_alone_against_an_enemy_with_more_shields() {
    let (mut sim, _, [caster, ally], enemy) = scene_with_effect(
        Profile::Sta2Classic, Control::Ai("skirmish".into()), true,
        A2Effect::Stock(sta_content::stock_special::StockSpecial::Singularity {
            radius: Fixed::from_int(380), start: Fixed::ZERO, growth: 30, shrink: 30, centred: false,
            model: sta_content::stock_special::ModelScale { initial: Fixed::ZERO, max: Fixed::ONE, visual: Fixed::ONE },
        }), A2Target::Immediate,
    );
    assert!(casts(&sim.step(&[])).is_empty());
    assert!(sim.despawn(ally, None));
    sim.units.get_mut(enemy).unwrap().shields.now[0] = Fixed::from_int(700);
    assert!(casts(&sim.step(&[])).is_empty());
    sim.units.get_mut(caster).unwrap().shields.now[0] = Fixed::from_int(400);
    assert_eq!(casts(&sim.step(&[])), [caster]);
}

#[test]
fn armada_two_team_selection_favors_a_badly_damaged_caster() {
    let (mut sim, _, [_, wounded], _) = scene(Profile::Sta2Classic, Control::Ai("skirmish".into()), false);
    sim.units.get_mut(wounded).unwrap().hull[0] = Fixed::from_int(150);
    for _ in 0..=DEFAULT_READY + 1 {
        assert!(casts(&sim.step(&[])).is_empty());
    }
    assert_eq!(sim.automatic_specials.get(PlayerId(0)).queued.unwrap().caster, wounded);
    assert_eq!(casts(&sim.step(&[])), [wounded]);
}

fn policy(policy: SpecialWeaponPolicy) -> Command {
    Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::SpecialWeaponPolicy(PlayerId(0), policy)) }
}

fn casts(out: &TickOutput) -> Vec<EntityId> {
    out.events.iter().filter_map(|event| match event {
        SimEvent::Fired { shooter, .. } => Some(*shooter),
        _ => None,
    }).collect()
}

#[test]
fn both_stock_games_save_the_pending_team_winner_and_resume_at_the_authored_interval() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
        let (mut sim, db, casters, _) = scene(profile, Control::Ai("skirmish".into()), false);
        let interval = policy(SpecialWeaponPolicy::Interval(Fixed::ONE));
        assert!(casts(&sim.step(&[interval])).is_empty());
        for _ in 1..=DEFAULT_READY {
            assert!(casts(&sim.step(&[])).is_empty());
        }
        // Editing the interval leaves the running timer alone. Once it
        // expires both craft claim one team slot, and the winner is saved.
        assert!(casts(&sim.step(&[])).is_empty());
        let queued = sim.automatic_specials.get(PlayerId(0)).queued.unwrap();
        assert_eq!(queued.caster, casters[0]);
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        let fire_at = sim.clock;
        for clock in fire_at..=(fire_at + Tick::from(TICK_HZ) + 2) {
            let live = sim.step(&[]);
            let resumed = restored.step(&[]);
            assert_eq!(resumed.view.digest, live.view.digest, "{profile:?} {clock}");
            assert_eq!(casts(&resumed), casts(&live));
            let expected = if clock == fire_at {
                vec![casters[0]]
            } else if clock == fire_at + Tick::from(TICK_HZ) + 2 {
                vec![casters[1]]
            } else {
                vec![]
            };
            assert_eq!(casts(&live), expected, "{profile:?} {clock}");
        }
    }
}

#[test]
fn allowing_multiple_or_using_an_always_special_class_bypasses_the_team_timer() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
        let (mut sim, _, casters, _) = scene(profile, Control::Ai("skirmish".into()), false);
        assert_eq!(casts(&sim.step(&[policy(SpecialWeaponPolicy::AllowMultiple(true))])), casters);
        assert!(sim.automatic_specials.get(PlayerId(0)).queued.is_none());
        let (mut by_class, _, casters, _) = scene(profile, Control::Ai("skirmish".into()), true);
        assert_eq!(casts(&by_class.step(&[])), casters);
    }
}

/// An Armada I computer player passes over a special none of whose nodes reaches the enemy, so it does not hold the
/// team's turn for a shot that would be refused.
#[test]
fn armada_one_chooses_a_targeted_special_only_where_a_node_reaches() {
    for (nodes, cast) in [(vec![Vec3::ZERO], true), (vec![Vec3::from_f32([0.0, 0.0, -300.0])], false), (Vec::new(), false)] {
        let (mut sim, _, casters, _) = scene_with(
            Profile::Sta1Classic, Control::Ai("skirmish".into()), true,
            A2Effect::ShieldInversion(Fixed::from_int(50)), A2Target::Entity, |_| {},
            |user, _| {
                user.hit_hardpoints.resolved = true;
                if !nodes.is_empty() {
                    user.hit_hardpoints.origins.push((0, nodes.clone()));
                }
            },
        );
        assert_eq!(casts(&sim.step(&[])), if cast { casters.to_vec() } else { Vec::new() }, "{nodes:?}");
        assert!(sim.automatic_specials.get(PlayerId(0)).queued.is_none());
    }
}

/// A computer player's new craft fires no special before its first wait (`shotDelay` here) is over, alone or through
/// the team's timer.
#[test]
fn a_new_crafts_automatic_special_waits_its_first_wait() {
    const WAIT: Tick = 20 * TICK_HZ as Tick;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for bypass in [true, false] {
            let (mut sim, _, casters, _) = scene_with_weapon(
                profile, Control::Ai("skirmish".into()), bypass, A2Effect::Polaron, A2Target::Entity,
                |w| w.initial_shot_delay_modifier = Some(Fixed::ONE),
            );
            for tick in 0..WAIT {
                assert!(casts(&sim.step(&[])).is_empty(), "{profile:?}, bypass {bypass}: at {tick}");
            }
            let fired: Vec<_> = (0..5).flat_map(|_| casts(&sim.step(&[]))).collect();
            assert!(fired.contains(&casters[0]), "{profile:?}, bypass {bypass}: {fired:?}");
        }
    }
}

#[test]
fn commanded_specials_are_independent_of_cadence_and_a2_autonomy() {
    let (mut sim, _, casters, foe) = scene(Profile::Sta2Classic, Control::Human, false);
    let send = |kind| Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(kind) };
    assert!(casts(&sim.step(&[])).is_empty());
    let explicit = send(Order::Special { units: vec![casters[0]], slot: 0, target: Target::Entity(foe) });
    assert_eq!(casts(&sim.step(&[explicit])), [casters[0]]);
    let high = send(Order::Autonomy { units: vec![casters[1]], kind: AutonomyKind::SpecialWeapon, level: AutonomyLevel::High });
    assert_eq!(casts(&sim.step(&[high])), [casters[1]]);
}

#[test]
fn native_difficulty_scales_the_team_timer() {
    for (name, scale, until) in [("skirmish_easy", Timing::Easy, 300), ("skirmish_hard", Timing::Hard, 37)] {
        let (sim, _, _, _) = scene(Profile::Sta2Classic, Control::RemoteAi(name.into()), false);
        let team = sim.automatic_specials.get(PlayerId(0));
        assert_eq!(team.timing, scale);
        assert_eq!(team.ready_after, until);
        assert_eq!(sim.autonomy.levels(sim.units.iter().next().unwrap().id)[1], 2);
    }
}

/// A campaign mission's level times every seat's wait, whoever plays it; the header's factors count, and a fixed level
/// of a start location outside a campaign.
#[test]
fn a_campaign_missions_level_scales_every_teams_timer() {
    let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let ready = |header: &str, level, start_levels: Vec<(u8, AiDifficulty)>, control: Control| {
        let (rules, warnings) = sta_content::Rules::from_header(header);
        assert!(warnings.is_empty(), "{warnings:?}");
        let content = Arc::new(ContentDb::builder().profile(Profile::Sta2Classic).build().unwrap().with_rules(rules));
        let teams = Teams::from_setup(&GameSetup {
            seed: 1, map: Arc::new(MapDef { start_levels, ..MapDef::empty() }), content,
            players: vec![seat(0, Control::Human), seat(1, control)],
            options: GameOptions { campaign_difficulty: level, ..GameOptions::default() },
        });
        [0, 1].map(|id| teams.get(PlayerId(id)).ready_after)
    };
    let hard_ai = || Control::Ai("skirmish_hard".into());
    assert_eq!(ready("", Some(Difficulty::Easy), vec![], hard_ai()), [300, 300], "the mission's level, not the team's");
    assert_eq!(ready("", Some(Difficulty::Hardcore), vec![], Control::Idle), [37, 37]);
    assert_eq!(ready("", None, vec![], hard_ai()), [150, 37], "a skirmish: the team's own");
    assert_eq!(ready("", None, vec![(1, AiDifficulty::Easy)], Control::Idle), [150, 300]);
    let header = "float DEFAULT_SPECIAL_WEAPON_FIRE_MODIFIER = 3.0;\nfloat HARD_SPECIAL_WEAPON_FIRE_MODIFIER = 1.0;\n";
    assert_eq!(ready(header, Some(Difficulty::Normal), vec![], Control::Idle), [450, 450]);
    assert_eq!(ready(header, None, vec![], hard_ai()), [450, 150]);
}

/// `combat::invalid_target`: the enemy picks of an automatic special pass over a target marked
/// invalid for the caster's team, unless the weapon sets `ignoreValidAsTarget`.
#[test]
fn automatic_specials_pass_over_a_marked_enemy_unless_the_weapon_ignores_the_mark() {
    for profile in [Profile::Sta2Classic] {
        for ignores in [None, Some(true)] {
            let (mut sim, _, [first, _], foe) = scene_with_weapon(
                profile, Control::Ai("skirmish".into()), true, A2Effect::Polaron, A2Target::Entity,
                |w| w.base.ignore_valid_as_target = ignores,
            );
            sim.invalid_targets.mark_now(foe, PlayerId(0));
            let cast = casts(&sim.step(&[]));
            assert_eq!(cast.contains(&first), ignores.is_some(), "{profile:?} ignoreValidAsTarget {ignores:?}");
        }
        // The other team's mark does not matter.
        let (mut sim, _, [first, _], foe) = scene(profile, Control::Ai("skirmish".into()), true);
        sim.invalid_targets.mark_now(foe, PlayerId(1));
        assert!(casts(&sim.step(&[])).contains(&first), "{profile:?}");
    }
}

/// Armada II family: a derelict fills none of the enemy slots of an automatic special, whether it is cast at a
/// unit or at a place, unless the caster is on search and destroy.
#[test]
fn automatic_specials_pass_over_a_derelict() {
    for profile in ARMADA_TWO {
        for (derelict, hunting) in [(false, false), (true, false), (true, true)] {
            let name = format!("{profile:?} derelict {derelict} search and destroy {hunting}");
            let expected = !derelict || hunting;
            let hunt = |sim: &mut Sim, caster| if hunting {
                sim.scripted = crate::orders::Scripted::from_rows(vec![(caster, crate::orders::Job::SearchAndDestroy)]).unwrap();
            };
            let (mut sim, _, [first, _], foe) = scene_with_weapon(
                profile, Control::Ai("skirmish".into()), true, A2Effect::Polaron, A2Target::Entity, |_| {},
            );
            sim.subsystems.edit(foe, |r| r.derelict = derelict);
            hunt(&mut sim, first);
            assert_eq!(casts(&sim.step(&[])).contains(&first), expected, "{name}: at a unit");

            // The crewed enemies stand out of reach, so only the derelict could be the near one.
            let (mut sim, db, [first, _], foe) = scene_with_weapon(
                profile, Control::Ai("skirmish".into()), true, growing_field(), A2Target::Point, located(Some(true)),
            );
            crowd(&mut sim, &db, foe, [[-100.0, 400.0], [-100.0, 410.0]]);
            sim.subsystems.edit(foe, |r| r.derelict = derelict);
            hunt(&mut sim, first);
            assert_eq!(point_casts(&sim.step(&[])).iter().any(|cast| cast.0 == first), expected, "{name}: at a place");

            // The crewed enemies in reach are marked invalid, so only the derelict could be the shielded one.
            let (mut sim, db, [first, _], foe) = temporal_scene(profile, true, Some(true), 4.0);
            for marked in &crowd(&mut sim, &db, foe, [[0.0, 260.0], [60.0, 230.0]])[1..] {
                sim.invalid_targets.mark_now(*marked, PlayerId(0));
            }
            sim.subsystems.edit(foe, |r| r.derelict = derelict);
            hunt(&mut sim, first);
            sim.alerts.stamp(first, sim.clock);
            assert_eq!(temporal_utility_of(&sim, &db, first).is_some(), expected, "{name}: temporal");
        }
    }
}

/// `validTargets`: the computer's special passes over a target its table leaves out (read from the hooks and the
/// executable, static).
#[test]
fn automatic_specials_pass_over_a_class_the_table_leaves_out() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (base, cast) in [(Fixed::ZERO, false), (Fixed::ONE, true)] {
            let (mut sim, _, [first, _], _) = scene_with_weapon(
                profile, Control::Ai("skirmish".into()), true, A2Effect::Polaron, A2Target::Entity,
                |w| w.valid_targets = Some(sta_content::Lookup { base, rows: Vec::new().into() }),
            );
            assert_eq!(casts(&sim.step(&[])).contains(&first), cast, "{profile:?} base {base:?}");
        }
    }
}

/// The engineering team helps no craft its table leaves out, ordered or by the computer.
#[test]
fn an_engineering_team_passes_over_a_class_the_table_leaves_out() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (control, ordered) in [(Control::Ai("skirmish".into()), false), (Control::Idle, true)] {
            for (base, helped) in [(Fixed::ZERO, false), (Fixed::ONE, true)] {
                let (mut sim, _, [first, second], _) = scene_with_weapon(
                    profile, control.clone(), true, A2Effect::Polaron, A2Target::Entity, |w| {
                        w.a2_special = None;
                        w.a1_special = Some(sta_content::A1SpecialDef {
                            kind: sta_content::A1SpecialKind::EngineeringTeam, duration_ticks: 0, flight_ticks: 0, radius: Fixed::ZERO,
                            limit: 1, bonus_damage: Fixed::ZERO, reflect_missile: false, reflect_beam: false, reflect_chance: None,
                            hit_condition: 1, shields_returned: Fixed::ONE, detect_class: 0,
                        });
                        w.base.targets.allied_craft = Some(true);
                        w.valid_targets = Some(sta_content::Lookup { base, rows: Vec::new().into() });
                    },
                );
                sim.units.get_mut(second).unwrap().shields.now[0] = Fixed::from_int(100);
                let order = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special {
                    units: vec![first], slot: 0, target: Target::Entity(second),
                }) };
                sim.step(if ordered { std::slice::from_ref(&order) } else { &[] });
                let shields = sim.units.get(second).unwrap().shields.now[0];
                assert_eq!(shields >= Fixed::from_int(1000), helped, "{profile:?} ordered {ordered} base {base:?}: {shields:?}");
            }
        }
    }
}

/// The Fleet Operations hooks and Roots keep the stock Armada II choice: their computer craft use
/// their specials too.
#[test]
fn the_hook_games_choose_specials_as_stock_armada_two() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, _, casters, _) = scene(profile, Control::Ai("skirmish".into()), true);
        assert_eq!(casts(&sim.step(&[])), casters, "{profile:?}");
        let (mut sim, _, [_, wounded], _) = scene(profile, Control::Ai("skirmish".into()), false);
        sim.units.get_mut(wounded).unwrap().hull[0] = Fixed::from_int(150);
        for _ in 0..=DEFAULT_READY + 1 {
            assert!(casts(&sim.step(&[])).is_empty(), "{profile:?}");
        }
        assert_eq!(casts(&sim.step(&[])), [wounded], "{profile:?}");
    }
    let (mut sim, _, _, _) = scene(Profile::Native, Control::Ai("skirmish".into()), true);
    assert!(casts(&sim.step(&[])).is_empty());
}

/// A field launcher with `AItargetLocation` as `flagged` says.
fn located(flagged: Option<bool>) -> impl FnOnce(&mut WeaponDef) {
    move |w| {
        w.base.targets.ai_location = flagged;
        w.stock_object = Some("field_fixture".into());
    }
}

fn growing_field() -> A2Effect {
    A2Effect::Stock(sta_content::stock_special::StockSpecial::Field {
        kind: sta_content::stock_special::FieldKind::Ultritium, growth: 10, shrink: 0, scale: Fixed::ONE,
    })
}

/// Three enemies around the single foe of [`scene`], all owned by seat 1.
fn crowd(sim: &mut Sim, db: &ContentDb, first: EntityId, at: [[f32; 2]; 2]) -> Vec<EntityId> {
    let key = db.key("target").unwrap();
    let mut foes = vec![first];
    for [x, z] in at {
        foes.push(sim.spawn_def(key, PlayerId(1), Vec3::from_f32([x, 0.0, z]), (Fixed::ZERO, Fixed::ONE)).unwrap());
    }
    foes
}

fn point_casts(out: &TickOutput) -> Vec<(EntityId, Vec3)> {
    out.events.iter().filter_map(|event| match event {
        SimEvent::Fired { shooter, target: Target::Point(at), .. } => Some((*shooter, *at)),
        _ => None,
    }).collect()
}

/// Armada II family: a point-target special with `AItargetLocation` is scored without a unit target
/// and cast at the mean position of the assessed enemies; without the key the computer scores its
/// unit picks and casts it at the first best one, here the threatening enemy.
#[test]
fn a_location_special_is_cast_at_the_mean_enemy_position() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for flagged in [None, Some(true)] {
            let (mut sim, db, [first, second], foe) = scene_with_weapon(
                profile, Control::Ai("skirmish".into()), true, growing_field(), A2Target::Point,
                located(flagged),
            );
            let foes = crowd(&mut sim, &db, foe, [[0.0, 260.0], [60.0, 230.0]]);
            let n = Fixed::from_int(foes.len() as i32);
            let sum = foes.iter().map(|id| sim.units.get(*id).unwrap().pos)
                .fold(Vec3::ZERO, |a, b| Vec3 { x: a.x + b.x, y: a.y + b.y, z: a.z + b.z });
            let centre = Vec3 { x: sum.x / n, y: sum.y / n, z: sum.z / n };
            let cast = point_casts(&sim.step(&[]));
            let at = if flagged.is_some() { centre } else { sim.units.get(foe).unwrap().pos };
            let expected = vec![(first, at), (second, at)];
            assert_eq!(cast, expected, "{profile:?} AItargetLocation {flagged:?}");
        }
    }
}

/// A Fleet Operations cannon with an object-making beam, read from its files, is cast so too, and its object stands there.
#[test]
fn a_fleet_operations_cannon_makes_its_object_amid_the_enemies() {
    let files = [("automatic.odf", "classLabel = \"cannonimp\"\nspecial = 1\ntargetLocation = 1\nneedTarget = 1\nAItargetLocation = 1\n\
        range = 360\nshotDelay = 20\ninitialShotDelayModifier = 0\nordName = \"beam\"\n"),
        ("beam.odf", "classLabel = \"utribeam\"\nobjectName = \"field_fixture\"\nspecialEnergyCost = 40\nlifeSpan = 1\n")];
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (loaded, _) = sta_content::odf::load_with(profile, &sta_content::Overrides::default(), &["automatic".to_owned()], &mut |file, layer| {
            files.iter().find(|(name, _)| layer == 0 && name.eq_ignore_ascii_case(file)).map(|(_, text)| (*text).to_owned())
        }).unwrap();
        let cannon = loaded.weapon(loaded.key("automatic").unwrap()).unwrap().clone();
        let (mut sim, db, [first, second], foe) = scene_with_weapon(
            profile, Control::Ai("skirmish".into()), true, growing_field(), A2Target::Point,
            |w| { *w = cannon; w.initial_shot_delay_modifier = Some(Fixed::ZERO); },
        );
        let foes = crowd(&mut sim, &db, foe, [[0.0, 260.0], [60.0, 230.0]]);
        let sum = foes.iter().map(|id| sim.units.get(*id).unwrap().pos.x).fold(Fixed::ZERO, |a, b| a + b);
        let cast = point_casts(&sim.step(&[]));
        assert_eq!(cast.iter().map(|(id, at)| (*id, at.x)).collect::<Vec<_>>(), [first, second].map(|id| (id, sum / Fixed::from_int(3))), "{profile:?}");
        sim.step(&[]);
        let made: Vec<_> = sim.units.iter().filter(|u| Some(u.def) == db.key("field_fixture")).map(|u| (u.owner, u.pos.x)).collect();
        assert_eq!(made, vec![(sim.units.get(first).unwrap().owner, cast[0].1.x); 2], "{profile:?}");
        let def = db.unit(sim.units.get(first).unwrap().def).unwrap();
        assert_eq!(sim.specials.energy_left(first, def), Fixed::from_int(60), "{profile:?}: paid");
    }
}

/// The location score needs at least three assessed enemies, and the nearest of them within the
/// weapon's range, surface to surface.
#[test]
fn a_location_special_waits_for_a_crowd_within_reach() {
    let (mut sim, db, _, foe) = scene_with_weapon(
        Profile::Sta2Classic, Control::Ai("skirmish".into()), true, growing_field(), A2Target::Point, located(Some(true)),
    );
    crowd(&mut sim, &db, foe, [[0.0, 260.0], [0.0, 280.0]]);
    let (mut few, _, _, _) = scene_with_weapon(
        Profile::Sta2Classic, Control::Ai("skirmish".into()), true, growing_field(), A2Target::Point, located(Some(true)),
    );
    assert!(point_casts(&few.step(&[])).is_empty(), "one enemy");
    let (mut far, db, _, foe) = scene_with_weapon(
        Profile::Sta2Classic, Control::Ai("skirmish".into()), true, growing_field(), A2Target::Point,
        |w| { located(Some(true))(w); w.range = Fixed::from_int(150); },
    );
    crowd(&mut far, &db, foe, [[0.0, 260.0], [0.0, 280.0]]);
    assert!(point_casts(&far.step(&[])).is_empty(), "nearest enemy out of reach");
    assert_eq!(point_casts(&sim.step(&[])).len(), 2);
}

/// A temporal (stasis) launcher aimed at points, with `AItargetLocation` as `flagged`.
fn temporal(flagged: Option<bool>) -> impl FnOnce(&mut WeaponDef) {
    move |w| {
        w.a2_special = None;
        let mut data = sta_content::A1SpecialDef::new(sta_content::A1SpecialKind::Stasis);
        data.radius = Fixed::from_int(100);
        data.duration_ticks = 10;
        w.a1_special = Some(data);
        w.base.targets.location = Some(true);
        w.base.targets.ai_location = flagged;
    }
}

/// [`scene`] with a temporal launcher on both casters and enemies of `power` each.
fn temporal_scene(profile: Profile, bypass: bool, flagged: Option<bool>, power: f64) -> (Sim, Arc<ContentDb>, [EntityId; 2], EntityId) {
    scene_on(
        profile, Control::Ai("skirmish".into()), bypass, growing_field(), A2Target::Point, temporal(flagged), |_, _| {},
        move |enemy, _| enemy.attack_power = Some(Fixed::from_f64(power)), MapDef::empty(),
    )
}

/// Armada II family: a temporal weapon with `AItargetLocation` is cast at the mean position of the
/// assessed enemies once its caster is under fire and their summed `attackPower` is above the minimum;
/// without the key, or with the caster unharmed, the computer does not cast it.
#[test]
fn a_temporal_location_special_is_cast_under_fire_at_the_mean_enemy_position() {
    for profile in ARMADA_TWO {
        let (mut sim, db, [first, second], foe) = temporal_scene(profile, true, Some(true), 1.0);
        let foes = crowd(&mut sim, &db, foe, [[0.0, 260.0], [60.0, 230.0]]);
        assert!(point_casts(&sim.step(&[])).is_empty(), "{profile:?}: not under fire");
        sim.alerts.stamp(first, sim.clock);
        sim.alerts.stamp(second, sim.clock);
        let n = Fixed::from_int(foes.len() as i32);
        let sum = foes.iter().map(|id| sim.units.get(*id).unwrap().pos)
            .fold(Vec3::ZERO, |a, b| Vec3 { x: a.x + b.x, y: a.y + b.y, z: a.z + b.z });
        let centre = Vec3 { x: sum.x / n, y: sum.y / n, z: sum.z / n };
        assert_eq!(point_casts(&sim.step(&[])), [(first, centre), (second, centre)], "{profile:?}");

        let (mut unflagged, _, casters, _) = temporal_scene(profile, true, None, 4.0);
        for caster in casters {
            unflagged.alerts.stamp(caster, unflagged.clock);
        }
        assert!(point_casts(&unflagged.step(&[])).is_empty(), "{profile:?}: without the key");
    }
}

/// The summed enemy `attackPower` must be strictly above the minimum, and a shielded enemy pick
/// must exist (an enemy marked invalid for the caster's team does not count).
#[test]
fn a_temporal_location_special_needs_enemy_power_and_a_valid_shielded_pick() {
    let (mut weak, _, casters, _) = temporal_scene(Profile::Fo4, true, Some(true), 1.5);
    for caster in casters {
        weak.alerts.stamp(caster, weak.clock);
    }
    assert!(point_casts(&weak.step(&[])).is_empty(), "power at the minimum");
    let (mut marked, _, casters, foe) = temporal_scene(Profile::Fo4, true, Some(true), 2.0);
    for caster in casters {
        marked.alerts.stamp(caster, marked.clock);
    }
    marked.invalid_targets.mark_now(foe, PlayerId(0));
    assert!(point_casts(&marked.step(&[])).is_empty(), "the only enemy marked invalid");
    let (mut strong, _, casters, _) = temporal_scene(Profile::Fo4, true, Some(true), 2.0);
    for caster in casters {
        strong.alerts.stamp(caster, strong.clock);
    }
    assert_eq!(point_casts(&strong.step(&[])).len(), 2);
}

/// A caster with little crew left scores the fixed high score, above the power-based score of an
/// unharmed one: it wins its team's single cast.
#[test]
fn a_temporal_location_special_prefers_a_caster_low_on_crew() {
    for profile in ARMADA_TWO {
        let (mut sim, _, [first, second], _) = temporal_scene(profile, false, Some(true), 4.0);
        for caster in [first, second] {
            sim.alerts.stamp(caster, sim.clock);
            sim.units.get_mut(caster).unwrap().crew = Some([Fixed::from_int(100), Fixed::from_int(100)]);
        }
        sim.units.get_mut(second).unwrap().crew = Some([Fixed::from_int(20), Fixed::from_int(100)]);
        let mut cast = Vec::new();
        for _ in 0..=DEFAULT_READY + 2 {
            for caster in [first, second] {
                sim.alerts.stamp(caster, sim.clock);
            }
            cast = point_casts(&sim.step(&[])).into_iter().map(|(caster, _)| caster).collect();
            if !cast.is_empty() {
                break;
            }
        }
        assert_eq!(cast, [second], "{profile:?}");
    }
}

/// A spread group whose nearest enemy is within reach but whose mean position lies beyond the cast
/// range of the caster's centre: the Armada II family computer still scores the weapon and casts it at
/// that point (the original fires at the point with no distance test).
#[test]
fn a_temporal_location_special_casts_at_a_mean_position_beyond_its_cast_range() {
    for profile in ARMADA_TWO {
        let (mut sim, db, [first, second], foe) = temporal_scene(profile, true, Some(true), 1.0);
        let foes = crowd(&mut sim, &db, foe, [[0.0, 900.0], [0.0, 950.0]]);
        sim.alerts.stamp(first, sim.clock);
        sim.alerts.stamp(second, sim.clock);
        let n = Fixed::from_int(foes.len() as i32);
        let sum = foes.iter().map(|id| sim.units.get(*id).unwrap().pos)
            .fold(Vec3::ZERO, |a, b| Vec3 { x: a.x + b.x, y: a.y + b.y, z: a.z + b.z });
        let centre = Vec3 { x: sum.x / n, y: sum.y / n, z: sum.z / n };
        let weapon = db.weapon(db.key("automatic").unwrap()).unwrap();
        let caster = sim.units.get(first).unwrap().pos;
        assert!(!crate::specials::a1::in_range(caster, centre, weapon.range), "{profile:?}: the mean lies beyond the range");
        // Three enemies of power one: twice the power above the minimum, over the power.
        let score = Fixed::from_int(2) * Fixed::from_f64(1.5) / Fixed::from_int(3);
        assert_eq!(temporal_utility_of(&sim, &db, first), Some((score, Target::Point(centre))), "{profile:?}");
        assert_eq!(point_casts(&sim.step(&[])), [(first, centre), (second, centre)], "{profile:?}: cast at once, no approach");
    }
}

/// The computer's score of the fixture temporal weapon for `caster`, as [`utility_of`] builds its situation.
fn temporal_utility_of(sim: &Sim, db: &ContentDb, caster: EntityId) -> Option<(Fixed, Target)> {
    let unit = sim.units.get(caster).unwrap();
    let situation = Situation {
        caster: unit,
        enemies: sim.units.iter().filter(|u| u.owner != unit.owner && u.kind == EntityKind::Craft).collect(),
        allies: sim.units.iter().filter(|u| u.owner == unit.owner && u.id != caster && u.kind == EntityKind::Craft).collect(),
        scan: Fixed::from_int(1000),
    };
    let weapon = db.weapon(db.key("automatic").unwrap()).unwrap();
    let def = db.unit(unit.def).unwrap();
    sim.automatic_a1_utility(db, &situation, crate::specials::nodes::Mounted { def, mount: 0, weapon }, weapon.a1_special.unwrap())
}

/// A caster whose hull is below a quarter scores the fixed high score too (above the fraction that
/// raises a badly damaged caster's team score, so only the temporal score decides).
#[test]
fn a_temporal_location_special_prefers_a_caster_low_on_hull() {
    for profile in ARMADA_TWO {
        let (mut sim, _, [first, second], _) = temporal_scene(profile, false, Some(true), 4.0);
        sim.units.get_mut(second).unwrap().hull[0] = Fixed::from_int(240);
        let mut cast = Vec::new();
        for _ in 0..=DEFAULT_READY + 2 {
            for caster in [first, second] {
                sim.alerts.stamp(caster, sim.clock);
            }
            cast = point_casts(&sim.step(&[])).into_iter().map(|(caster, _)| caster).collect();
            if !cast.is_empty() {
                break;
            }
        }
        assert_eq!(cast, [second], "{profile:?}");
    }
}

/// Armada I keeps its own special choice: no temporal location score.
#[test]
fn armada_one_gives_a_temporal_special_no_location_score() {
    let (mut sim, _, casters, _) = temporal_scene(Profile::Sta1Classic, true, Some(true), 4.0);
    for _ in 0..3 {
        for caster in casters {
            sim.alerts.stamp(caster, sim.clock);
        }
        assert!(point_casts(&sim.step(&[])).is_empty());
    }
}

const ARMADA_TWO: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn as_class(class: &'static str) -> impl FnOnce(&mut UnitDef, &mut Vec<WeaponDef>) {
    move |user, _| user.class = sta_content::ClassLabel::new(class)
}

fn raise_autonomy(units: &[EntityId]) -> Command {
    Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Autonomy {
        units: units.to_vec(), kind: AutonomyKind::SpecialWeapon, level: AutonomyLevel::High,
    }) }
}

/// Two computer stations of class `class` with high special-weapon autonomy (a computer player's
/// stations keep the class default, low in the fixture).
fn computer_stations(profile: Profile, class: &'static str) -> (Sim, Arc<ContentDb>, [EntityId; 2], EntityId) {
    let (mut sim, db, casters, foe) = scene_with(
        profile, Control::Ai("skirmish".into()), true, A2Effect::Polaron, A2Target::Entity, |_| {}, as_class(class),
    );
    for id in casters {
        assert_eq!(sim.units.get(id).unwrap().kind, EntityKind::Station);
        sim.autonomy.set_for_test(id, [2, 2]);
    }
    (sim, db, casters, foe)
}

/// Armada II family, a station with no attack under way: stock Armada II's computer player casts
/// only from a sensor array, the Fleet Operations hooks and Roots from every station. An attack
/// order lifts the test; a human player's idle stations never cast on their own, while its ships do.
#[test]
fn idle_stations_cast_by_game_and_never_for_a_human_player() {
    for profile in ARMADA_TWO {
        let hook = profile.has_fo_hook();
        for (class, casts_idle) in [("starbase", hook), ("sensor", true)] {
            let (mut sim, _, casters, _) = computer_stations(profile, class);
            let expected = if casts_idle { casters.to_vec() } else { vec![] };
            assert_eq!(casts(&sim.step(&[])), expected, "{profile:?} idle {class}");
        }
        let (mut sim, _, [attacking, idle], foe) = computer_stations(profile, "starbase");
        sim.weapons.set_attack(attacking, foe);
        let expected = if hook { vec![attacking, idle] } else { vec![attacking] };
        assert_eq!(casts(&sim.step(&[])), expected, "{profile:?} attacking starbase");
        for class in ["starbase", "sensor"] {
            let (mut sim, _, casters, _) = scene_with(
                profile, Control::Human, false, A2Effect::Polaron, A2Target::Entity, |_| {}, as_class(class),
            );
            assert!(casts(&sim.step(&[raise_autonomy(&casters)])).is_empty(), "{profile:?} human {class}");
            assert!(casts(&sim.step(&[])).is_empty(), "{profile:?} human {class}");
        }
        let (mut sim, _, casters, _) = scene(profile, Control::Human, false);
        assert_eq!(casts(&sim.step(&[raise_autonomy(&casters)])), casters, "{profile:?} human craft");
    }
}

/// What the craft of [`a_craft_on_its_way_chooses_only_near_the_end_of_its_course`] is doing.
#[derive(Debug, Clone, Copy)]
enum Doing {
    Standing,
    /// On a move to this far away, with a further leg to that far.
    Moving(i32, Option<i32>),
    /// Guarding a craft this far away.
    Guarding(i32),
    /// On a patrol, on its way to the first point, of these two.
    Patrolling(i32, i32),
    /// Following the leader of a formation that is on a move to this far away.
    Following(i32),
    /// On an attack, its course ending this far away.
    Attacking(i32),
}

/// Armada II family, high special weapon autonomy, a player's craft or a computer player's: on a move or a guard it
/// chooses a special only within 750 of the end of its course, on a patrol of its last point, in a formation of the end
/// of its leader's course, its slot counted in; one that stands or attacks always chooses, however far
/// the enemy it sees is. Before: outside an attack only with an enemy within 750.
#[test]
fn a_craft_on_its_way_chooses_only_near_the_end_of_its_course() {
    use Doing::*;
    let to = |z: i32| Vec3 { x: Fixed::from_int(-100), y: Fixed::ZERO, z: Fixed::from_int(z) };
    for profile in ARMADA_TWO {
        for control in [Control::Human, Control::Ai("skirmish".into())] {
            for (doing, chooses) in [
                (Standing, true), (Moving(-2000, None), false), (Moving(-600, None), true), (Moving(-600, Some(-2000)), false),
                (Guarding(-3000), false), (Guarding(-300), true), (Attacking(-2000), true),
                (Patrolling(-300, -3000), false), (Patrolling(-3000, -300), true), (Following(-3000), false), (Following(-300), true),
            ] {
                let tag = format!("{profile:?} {control:?} {doing:?}");
                let (mut sim, _, [craft, other], foe) = scene_with(
                    profile, control.clone(), true, A2Effect::Polaron, A2Target::Entity, |w| w.range = Fixed::from_int(1000),
                    |user, _| user.movement = sta_content::MoveStats::default(),
                );
                for id in [craft, other] {
                    sim.autonomy.set_for_test(id, [0, 0]);
                }
                // In the scan and the weapon's range, further than 750.
                sim.units.get_mut(foe).unwrap().pos = to(850);
                sim.units.get_mut(other).unwrap().pos = to(if let Guarding(z) = doing { z } else { -5000 });
                if let Guarding(_) = doing {
                    let guard = Order::Guard { units: vec![craft], ward: other };
                    for order in [vec![Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(guard) }], vec![], vec![]] {
                        assert!(casts(&sim.step(&order)).is_empty(), "{tag}: low autonomy");
                    }
                }
                let mut craft = craft;
                if let Following(z) = doing {
                    let beside = sim.units.get(craft).unwrap().pos;
                    sim.units.get_mut(other).unwrap().pos = Vec3 { x: beside.x + Fixed::from_int(100), ..beside };
                    let order = Order::Move { units: vec![craft, other], to: to(-3000), queue: false, mode: Some(crate::command::MoveMode::Formation) };
                    assert!(casts(&sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order) }])).is_empty(), "{tag}");
                    let leader = sim.groups.of_entity(craft).unwrap_or_else(|| panic!("{tag}: no group")).leader;
                    craft = if leader == craft { other } else { craft };
                    // A group breaks up near its destination, so only the leader's own course ends there.
                    sim.movement.set_waypoints(leader, vec![to(z)]);
                }
                let unit = sim.units.get_mut(craft).unwrap();
                match doing {
                    Moving(z, _) | Attacking(z) => unit.target = Some(to(z)),
                    Patrolling(first, last) => {
                        unit.target = Some(to(first));
                        sim.movement.set_waypoints(craft, vec![to(last)]);
                        let patrol = Job::Patrol { points: vec![to(first), to(last)], leg: 0, by_script: true };
                        sim.scripted = crate::orders::Scripted::from_rows(vec![(craft, patrol)]).unwrap();
                    }
                    Standing | Guarding(_) | Following(_) => {}
                }
                if let Moving(_, Some(then)) = doing {
                    sim.movement.push_waypoint(craft, to(then));
                }
                if let Attacking(_) = doing {
                    sim.weapons.set_attack(craft, foe);
                }
                sim.autonomy.set_for_test(craft, [0, 2]);
                assert_eq!(casts(&sim.step(&[])), if chooses { vec![craft] } else { vec![] }, "{tag}");
            }
        }
    }
}

/// #2400: the idle-station rule follows the controller's idle routine in the Armada II family. A
/// human player's station that names the craft controller casts on its own as a ship does; a ship
/// that names the starbase controller takes the idle-station rule and does not.
#[test]
fn the_idle_station_rule_follows_the_starbase_controller() {
    use sta_content::Controller;
    let named = |class: &'static str, controller: Controller| move |user: &mut UnitDef, _: &mut Vec<WeaponDef>| {
        user.class = sta_content::ClassLabel::new(class);
        user.controller = Some(controller);
    };
    for profile in ARMADA_TWO {
        for (class, controller, own) in [
            ("starbase", Controller::Craft, true),
            ("craft", Controller::Starbase, false),
            ("craft", Controller::Craft, true),
            ("starbase", Controller::Starbase, false),
        ] {
            let (mut sim, _, casters, _) = scene_with(
                profile, Control::Human, false, A2Effect::Polaron, A2Target::Entity, |_| {}, named(class, controller),
            );
            let expected = if own { casters.to_vec() } else { vec![] };
            assert_eq!(casts(&sim.step(&[raise_autonomy(&casters)])), expected, "{profile:?} {class} naming {controller:?}");
        }
    }
}

/// Fleet Operations 3.x, 4.0 and Roots: a cease-fire holds the computer's special-weapon casts,
/// both the immediate ones and a team's queued one, unless the weapon sets `overrideCeaseFire`.
#[test]
fn a_cease_fire_holds_automatic_casts_unless_the_weapon_overrides_it() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for overrides in [false, true] {
            let (mut sim, _, casters, _) = scene_with_weapon(
                profile, Control::Ai("skirmish".into()), true, A2Effect::Polaron, A2Target::Entity,
                |w| w.fleet_policy.override_cease_fire = overrides,
            );
            sim.fleet_ops4.rules.cease_fire_until = sim.clock + 100;
            let expected = if overrides { casters.to_vec() } else { vec![] };
            assert_eq!(casts(&sim.step(&[])), expected, "{profile:?} overrideCeaseFire {overrides}");
            // The team's queued cast is held when it comes due.
            let (mut sim, _, _, _) = scene_with_weapon(
                profile, Control::Ai("skirmish".into()), false, A2Effect::Polaron, A2Target::Entity,
                |w| w.fleet_policy.override_cease_fire = overrides,
            );
            while sim.automatic_specials.get(PlayerId(0)).queued.is_none() {
                assert!(casts(&sim.step(&[])).is_empty(), "{profile:?}");
            }
            sim.fleet_ops4.rules.cease_fire_until = sim.clock + 100;
            assert_eq!(casts(&sim.step(&[])).len(), usize::from(overrides), "{profile:?} queued, overrideCeaseFire {overrides}");
        }
    }
}

/// A second special, switched on by an order, of weapon class `class`.
fn with_regeneration(class: &'static str) -> impl FnOnce(&mut UnitDef, &mut Vec<WeaponDef>) {
    move |user, extra| {
        let mut regenerate = WeaponDef::new("regenerate", "photontorpedo", WeaponKind::Projectile);
        // As the parser leaves a launcher with an ordnance: `class` is the ordnance's.
        regenerate.launcher = sta_content::ClassLabel::new(class);
        regenerate.a2_special = Some(A2SpecialDef {
            target: A2Target::Immediate, effect: A2Effect::Regeneration(Fixed::from_int(100)), duration: 1, flight: 1,
            max_targets: 1, hit_condition: 2, projectile: false,
        });
        extra.push(regenerate);
        user.hardpoints.push(Hardpoint { weapon: DefRef::new("regenerate"), node: "hp02".into(), arc: None });
    }
}

/// Armada II family: a craft with a special in use chooses no other. The Fleet Operations hooks
/// and Roots pass over the utility, replacement, resource and cloak-control classes.
#[test]
fn a_special_in_use_stops_the_choice_except_the_hook_classes() {
    for profile in ARMADA_TWO {
        for (class, blocks) in [("launcher", true), ("utilityweapon", !profile.has_fo_hook())] {
            let (mut sim, _, [busy, other], _) = scene_with(
                profile, Control::Ai("skirmish".into()), true, A2Effect::Polaron, A2Target::Entity, |_| {},
                with_regeneration(class),
            );
            // A regeneration runs while the shields are below full.
            sim.units.get_mut(busy).unwrap().shields.now[0] = Fixed::from_int(300);
            let order = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special {
                units: vec![busy], slot: 1, target: Target::None,
            }) };
            assert_eq!(casts(&sim.step(&[order])), [busy, other], "{profile:?} {class}: the order and the other craft's choice");
            assert!(sim.specials.a2.active_slots(sim.clock).any(|row| row == (busy, 1)), "{profile:?} {class}");
            let expected = if blocks { vec![] } else { vec![busy] };
            assert_eq!(casts(&sim.step(&[])), expected, "{profile:?} {class}");
        }
    }
}

/// The computer's score of the fixture weapon for `caster`, against every other seat's unit as an
/// enemy and its own seat's as allies.
fn utility_of(sim: &Sim, db: &ContentDb, caster: EntityId) -> Option<(Fixed, Target)> {
    let unit = sim.units.get(caster).unwrap();
    let situation = Situation {
        caster: unit,
        enemies: sim.units.iter().filter(|u| u.owner != unit.owner && u.kind == EntityKind::Craft).collect(),
        allies: sim.units.iter().filter(|u| u.owner == unit.owner && u.id != caster && u.kind == EntityKind::Craft).collect(),
        scan: Fixed::from_int(1000),
    };
    let weapon = db.weapon(db.key("automatic").unwrap()).unwrap();
    let def = db.unit(unit.def).unwrap();
    let dip = sim.diplomacy();
    sim.automatic_a2_utility(db, &situation, crate::specials::nodes::Mounted { def, mount: 0, weapon }, weapon.a2_special.unwrap(), dip, &mut sim.rng.clone())
}

fn score_of(sim: &Sim, db: &ContentDb, caster: EntityId) -> Fixed {
    utility_of(sim, db, caster).map_or(Fixed::ZERO, |(score, _)| score)
}

fn close(a: Fixed, b: f64) -> bool {
    (f64::from(a.to_f32()) - b).abs() < 1e-5
}

fn set_energy(sim: &mut Sim, db: &ContentDb, unit: EntityId, energy: f64) {
    sim.specials.ensure_pool(unit, db.unit(db.key("caster").unwrap()).unwrap());
    *sim.specials.energy_mut(unit).unwrap() = Fixed::from_f64(energy);
}

fn set_crew(sim: &mut Sim, unit: EntityId, now: i32, max: i32) {
    sim.units.get_mut(unit).unwrap().crew = Some([Fixed::from_int(now), Fixed::from_int(max)]);
}

fn holding_beam(party: i32, interval_seconds: u64) -> A2Effect {
    A2Effect::HoldingBeam { delay: 0, interval: interval_seconds * Tick::from(TICK_HZ), party: Fixed::from_int(party) }
}

/// An enemy class worth `value`.
fn worth(value: f64) -> impl FnOnce(&mut UnitDef, &mut Vec<UnitDef>) {
    move |enemy, _| enemy.stats.intrinsic_value = Some(Fixed::from_f64(value))
}

fn holding_scene(profile: Profile, control: Control, effect: A2Effect, edit: impl FnOnce(&mut WeaponDef)) -> (Sim, Arc<ContentDb>, [EntityId; 2], EntityId) {
    let (mut sim, db, casters, foe) = scene_on(
        profile, control, true, effect, A2Target::Entity, edit, |_, _| {}, worth(0.4), MapDef::empty(),
    );
    for unit in casters {
        set_crew(&mut sim, unit, 100, 100);
    }
    set_crew(&mut sim, foe, 50, 100);
    sim.units.get_mut(foe).unwrap().shields.now[0] = Fixed::from_int(500);
    (sim, db, casters, foe)
}

/// Stock Armada II and Fleet Operations 3.x: the holding beam scores the target's shield fraction
/// times 1.1 less its crew fraction times its `intrinsicValue`, behind its gates: a hero, a caster
/// below a fifth of its special energy or below its race's red crew level, or a crewless target
/// score nothing, and so does a target without shields.
#[test]
fn the_stock_holding_beam_weighs_shields_crew_and_intrinsic_value() {
    for profile in [Profile::Sta2Classic, Profile::Fo3] {
        let ai = || Control::Ai("skirmish".into());
        let (mut sim, db, [caster, _], foe) = holding_scene(profile, ai(), holding_beam(0, 1), |_| {});
        let (score, target) = utility_of(&sim, &db, caster).unwrap();
        assert!(close(score, 0.5 * 0.6 * 0.4), "{profile:?} {score:?}");
        assert_eq!(target, Target::Entity(foe));
        set_energy(&mut sim, &db, caster, 19.0);
        assert_eq!(score_of(&sim, &db, caster), Fixed::ZERO, "{profile:?} energy below a fifth");
        set_energy(&mut sim, &db, caster, 20.0);
        assert!(score_of(&sim, &db, caster) > Fixed::ZERO, "{profile:?} energy at a fifth");
        set_crew(&mut sim, caster, 20, 100);
        assert_eq!(score_of(&sim, &db, caster), Fixed::ZERO, "{profile:?} caster crew below red");
        set_crew(&mut sim, caster, 100, 100);
        sim.units.get_mut(foe).unwrap().crew = None;
        assert_eq!(score_of(&sim, &db, caster), Fixed::ZERO, "{profile:?} crewless target");

        // A target with its shields down scores zero and is never held.
        let (mut sim, db, [caster, _], foe) = holding_scene(profile, ai(), holding_beam(0, 1), |_| {});
        sim.units.get_mut(foe).unwrap().shields.now[0] = Fixed::ZERO;
        assert_eq!(score_of(&sim, &db, caster), Fixed::ZERO, "{profile:?} unshielded");
        assert!(casts(&sim.step(&[])).is_empty(), "{profile:?} unshielded");

        let (sim, db, [caster, _], _) = scene_on(
            profile, ai(), true, holding_beam(0, 1), A2Target::Entity, |_| {}, |_, _| {},
            |enemy, _| enemy.stats.is_hero = Some(true), MapDef::empty(),
        );
        assert_eq!(score_of(&sim, &db, caster), Fixed::ZERO, "{profile:?} hero");
    }
}

/// Fleet Operations 4.0 and Roots: the holding beam scores the boarding party per second times 20
/// over the target's crew, at most one, and a beam with no boarding party one, whatever the
/// target's `intrinsicValue`. A caster no computer player controls scores 0.75 in 4.0, nothing in
/// Roots; with a `specialEnergyCost` the caster needs more than a fifth of its special energy.
#[test]
fn the_hook_holding_beam_weighs_the_boarding_party_against_the_crew() {
    for profile in [Profile::FleetOps4, Profile::Fo4] {
        let ai = || Control::Ai("skirmish".into());
        let (mut sim, db, [caster, _], foe) = holding_scene(profile, ai(), holding_beam(0, 1), |_| {});
        assert_eq!(score_of(&sim, &db, caster), Fixed::ONE, "{profile:?} no boarding party");
        sim.units.get_mut(foe).unwrap().shields.now[0] = Fixed::ZERO;
        assert_eq!(score_of(&sim, &db, caster), Fixed::ONE, "{profile:?} shields do not count");

        let (mut sim, db, [caster, _], foe) = holding_scene(profile, ai(), holding_beam(5, 2), |_| {});
        assert!(close(score_of(&sim, &db, caster), 5.0 / 2.0 * 20.0 / 50.0), "{profile:?}");
        set_crew(&mut sim, foe, 10, 100);
        assert_eq!(score_of(&sim, &db, caster), Fixed::ONE, "{profile:?} capped at one");
        set_crew(&mut sim, caster, 25, 100);
        assert_eq!(score_of(&sim, &db, caster), Fixed::ZERO, "{profile:?} caster crew at red");

        let (mut sim, db, [caster, _], _) = holding_scene(profile, ai(), holding_beam(5, 2), |w| w.energy_cost = Fixed::from_int(10));
        set_energy(&mut sim, &db, caster, 20.0);
        assert_eq!(score_of(&sim, &db, caster), Fixed::ZERO, "{profile:?} energy at a fifth with a cost");
        let (mut sim, db, [caster, _], _) = holding_scene(profile, ai(), holding_beam(5, 2), |_| {});
        set_energy(&mut sim, &db, caster, 20.0);
        assert!(score_of(&sim, &db, caster) > Fixed::ZERO, "{profile:?} energy at a fifth without a cost");

        let (sim, db, [caster, _], _) = holding_scene(profile, Control::Human, holding_beam(5, 2), |_| {});
        let expected = if profile == Profile::FleetOps4 { Fixed::from_f64(0.75) } else { Fixed::ZERO };
        assert_eq!(score_of(&sim, &db, caster), expected, "{profile:?} human caster");
    }
}

fn tech_beam() -> A2Effect {
    A2Effect::Stock(sta_content::stock_special::StockSpecial::Beam {
        effect: sta_content::stock_special::Beam::TechAssimilation { time: 300 }, drain: Fixed::ZERO, reach: Fixed::ZERO,
    })
}

/// Every Armada II family game: the tech-assimilation beam scores the target's `intrinsicValue` when
/// it carries an `assimilatable` weapon the caster lacks, while the caster has a free extra slot.
#[test]
fn the_tech_assimilation_beam_scores_a_target_with_a_weapon_to_take() {
    for profile in ARMADA_TWO {
        for (slots, carries, expected) in [(1, true, Some(0.4)), (0, true, None), (1, false, None)] {
            let (sim, db, [caster, _], foe) = scene_on(
                profile, Control::Ai("skirmish".into()), true, tech_beam(), A2Target::Entity, |_| {},
                move |user, extra| {
                    user.stats.max_extra_weapons = Some(slots);
                    let mut gun = WeaponDef::new("takeable", "phaser", WeaponKind::Beam);
                    gun.assimilatable = carries.then(|| "tech".to_owned());
                    gun.a2_special = Some(A2SpecialDef {
                        target: A2Target::Entity, effect: A2Effect::Damage, duration: 1, flight: 1, max_targets: 1, hit_condition: 2, projectile: false,
                    });
                    extra.push(gun);
                },
                |enemy, _| {
                    enemy.stats.intrinsic_value = Some(Fixed::from_f64(0.4));
                    enemy.hardpoints.push(Hardpoint { weapon: DefRef::new("takeable"), node: "hp01".into(), arc: None });
                },
                MapDef::empty(),
            );
            let got = utility_of(&sim, &db, caster);
            match expected {
                Some(value) => {
                    let (score, target) = got.unwrap();
                    assert!(close(score, value), "{profile:?} {slots} {carries}");
                    assert_eq!(target, Target::Entity(foe));
                }
                None => assert!(got.is_none_or(|(score, _)| score == Fixed::ZERO), "{profile:?} {slots} {carries}"),
            }
        }
    }
}

/// Armada II family: on equal scores the first candidate is kept, here the ally with the lowest
/// shield fraction over the one with the most shield points, whatever their ids.
#[test]
fn equal_scores_keep_the_first_candidate() {
    for profile in ARMADA_TWO {
        let (mut sim, db, [caster, strong], _) = scene_with_weapon(
            profile, Control::Ai("skirmish".into()), true, A2Effect::Remodulate, A2Target::Entity,
            |w| w.base.targets.allied_craft = Some(true),
        );
        let weak = sim.spawn_def(db.key("caster").unwrap(), PlayerId(0), Vec3::from_f32([-100.0, 0.0, 100.0]), (Fixed::ZERO, Fixed::ONE)).unwrap();
        assert!(weak > strong);
        let unit = sim.units.get_mut(strong).unwrap();
        unit.shields.max = Fixed::from_int(2000);
        unit.shields.now[0] = Fixed::from_int(900);
        sim.units.get_mut(weak).unwrap().shields.now[0] = Fixed::from_int(400);
        for ally in [strong, weak] {
            sim.alerts.stamp(ally, sim.clock);
        }
        assert_eq!(utility_of(&sim, &db, caster).unwrap().1, Target::Entity(weak), "{profile:?}");
    }
}

/// Armada II family: the remodulation goes to allies only with `targetAlliedCraft`; a weapon that
/// targets enemy craft instead takes the enemy picks.
#[test]
fn the_allied_flag_picks_allies_whatever_the_effect() {
    let (mut sim, db, [caster, ally], foe) = scene_with_weapon(
        Profile::Sta2Classic, Control::Ai("skirmish".into()), true, A2Effect::Remodulate, A2Target::Entity,
        |w| w.base.targets.enemy_craft = Some(true),
    );
    for unit in [ally, foe] {
        sim.units.get_mut(unit).unwrap().shields.now[0] = Fixed::from_int(400);
        sim.alerts.stamp(unit, sim.clock);
    }
    assert_eq!(utility_of(&sim, &db, caster).unwrap().1, Target::Entity(foe));
}

/// Roots: the weakest-ally pick passes over a cloaked ally, so the remodulation goes to the ally
/// with the most shield points; the other games keep the cloaked one.
#[test]
fn roots_remodulation_passes_over_a_cloaked_weakest_ally() {
    for profile in ARMADA_TWO {
        let (mut sim, db, [caster, cloaked], _) = scene_with_weapon(
            profile, Control::Ai("skirmish".into()), true, A2Effect::Remodulate, A2Target::Entity,
            |w| w.base.targets.allied_craft = Some(true),
        );
        let other = sim.spawn_def(db.key("caster").unwrap(), PlayerId(0), Vec3::from_f32([-100.0, 0.0, 100.0]), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let unit = sim.units.get_mut(cloaked).unwrap();
        unit.shields.now[0] = Fixed::from_int(300);
        unit.flags = unit.flags.with(UnitFlags::CLOAKED, true);
        sim.units.get_mut(other).unwrap().shields.now[0] = Fixed::from_int(450);
        for ally in [cloaked, other] {
            sim.alerts.stamp(ally, sim.clock);
        }
        let expected = if profile == Profile::Fo4 { other } else { cloaked };
        assert_eq!(utility_of(&sim, &db, caster).unwrap().1, Target::Entity(expected), "{profile:?}");
    }
}

/// Roots: a remodulation that needs no target is cast at its own carrier when that is hit and at
/// half shields or below; the other games never cast it.
#[test]
fn roots_casts_an_untargeted_remodulation_on_its_carrier() {
    for profile in ARMADA_TWO {
        let (mut sim, _, [caster, other], _) = scene_with_effect(
            profile, Control::Ai("skirmish".into()), true, A2Effect::Remodulate, A2Target::Immediate,
        );
        sim.units.get_mut(caster).unwrap().shields.now[0] = Fixed::from_int(500);
        assert!(casts(&sim.step(&[])).is_empty(), "{profile:?} not hit");
        sim.alerts.stamp(caster, sim.clock);
        let out = sim.step(&[]);
        if profile == Profile::Fo4 {
            assert_eq!(casts(&out), [caster], "{profile:?}");
            assert!(out.events.iter().any(|event| matches!(event,
                SimEvent::Fired { shooter, target: Target::Entity(target), .. } if *shooter == caster && *target == caster)));
        } else {
            assert!(!casts(&out).contains(&caster), "{profile:?}");
        }
        assert!(!casts(&out).contains(&other), "{profile:?} full shields");
    }
}

/// Armada II family: a team's waiting cast prefers a caster under an attack order (x1.2) on equal
/// scores, as it prefers one below a fifth of its hull (x1.5).
#[test]
fn an_attacking_caster_wins_the_team_slot_on_equal_scores() {
    for profile in ARMADA_TWO {
        let (mut sim, _, [_, attacking], foe) = scene(profile, Control::Ai("skirmish".into()), false);
        sim.weapons.set_attack(attacking, foe);
        while sim.automatic_specials.get(PlayerId(0)).queued.is_none() {
            assert!(casts(&sim.step(&[])).is_empty(), "{profile:?}");
        }
        assert_eq!(sim.automatic_specials.get(PlayerId(0)).queued.unwrap().caster, attacking, "{profile:?}");
    }
}

/// Armada II family: a unit-target special with `AItargetLocation` is never cast by the computer.
#[test]
fn a_unit_special_with_ai_location_is_never_cast() {
    for profile in ARMADA_TWO {
        let (mut sim, _, _, _) = scene_with_weapon(
            profile, Control::Ai("skirmish".into()), true, A2Effect::Polaron, A2Target::Entity,
            |w| w.base.targets.ai_location = Some(true),
        );
        assert!(casts(&sim.step(&[])).is_empty(), "{profile:?}");
    }
}

fn repulsion_wave() -> A2Effect {
    let n = Fixed::from_int;
    let wave = sta_content::stock_special::PushWave { cone_cos: Fixed::ZERO, end: n(1000), rate: n(100), damage: n(1) };
    A2Effect::Stock(sta_content::stock_special::StockSpecial::Repulsion { force: Fixed::from_int(5), wave: Some(wave) })
}

/// Armada II family: a point special without `AItargetLocation`, here a repulsion wave, is cast at the
/// enemy unit it picks.
#[test]
fn a_point_special_without_ai_location_is_cast_at_an_enemy() {
    for profile in ARMADA_TWO {
        let (mut sim, db, [first, _], foe) = scene_with_weapon(
            profile, Control::Ai("skirmish".into()), true, repulsion_wave(), A2Target::Point, |_| {},
        );
        let at = sim.units.get(foe).unwrap().pos;
        // Enemy shields over allied shields, halved.
        assert_eq!(utility_of(&sim, &db, first), Some((Fixed::from_f64(0.5), Target::Entity(foe))), "{profile:?}");
        assert!(point_casts(&sim.step(&[])).contains(&(first, at)), "{profile:?}");
    }
}

/// Armada II family: the repulsion wave with `AItargetLocation` scores the enemies' shields over the
/// allies' and aims at the enemies' mean position; it waits while the allies outnumber the enemies,
/// and alone it scores highest.
#[test]
fn the_repulsion_wave_location_score_weighs_shields_and_numbers() {
    for profile in ARMADA_TWO {
        let (mut sim, db, [first, _], foe) = scene_with_weapon(
            profile, Control::Ai("skirmish".into()), true, repulsion_wave(), A2Target::Point, located(Some(true)),
        );
        let at = sim.units.get(foe).unwrap().pos;
        assert_eq!(utility_of(&sim, &db, first), Some((Fixed::from_f64(0.5), Target::Point(at))), "{profile:?}");
        sim.spawn_def(db.key("caster").unwrap(), PlayerId(0), Vec3::from_f32([0.0, 0.0, -100.0]), (Fixed::ZERO, Fixed::ONE)).unwrap();
        assert_eq!(utility_of(&sim, &db, first), None, "{profile:?} outnumbered");
        let (mut sim, db, [first, second_alone], _) = scene_with_weapon(
            profile, Control::Ai("skirmish".into()), true, repulsion_wave(), A2Target::Point, located(Some(true)),
        );
        assert!(sim.despawn(second_alone, None));
        let (score, _) = utility_of(&sim, &db, first).unwrap();
        assert!(score > Fixed::from_int(1000), "{profile:?} no allied shields");
    }
}

/// Armada II family: the growing-field cannon weighs the crowd's `attackPower` by 0.1, Roots by 0.2,
/// besides its random part.
#[test]
fn roots_doubles_the_field_cannon_crowd_weight() {
    let score = |profile| {
        let (mut sim, db, [first, _], foe) = scene_with_weapon(
            profile, Control::Ai("skirmish".into()), true, growing_field(), A2Target::Point, located(Some(true)),
        );
        crowd(&mut sim, &db, foe, [[0.0, 260.0], [60.0, 230.0]]);
        score_of(&sim, &db, first) - utility::growing_field_draw(&mut sim.rng.clone())
    };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        assert!(close(score(profile), 3.0 * 0.5 * 0.1), "{profile:?}");
    }
    assert!(close(score(Profile::Fo4), 3.0 * 0.5 * 0.2));
}

/// A `nebula_obj` definition from ODF text, as the content loader makes one.
fn nebula_def(odf: &str) -> UnitDef {
    let text = format!("classLabel = \"nebula_obj\"\nunitName = \"{odf}\"\ncraft_speed_coefficient = 1\n");
    let stems = [odf.to_owned()];
    let (db, _) = sta_content::odf::load_with(Default::default(), &Default::default(), &stems, &mut |_, version| (version == 0).then(|| text.clone())).unwrap();
    db.units().next().unwrap().clone()
}

fn nebula_flux() -> A2Effect {
    A2Effect::Stock(sta_content::stock_special::StockSpecial::NebulaFlux { radius: Fixed::from_int(50), damage: Fixed::ONE })
}

/// Armada II family: the nebula flux with `AItargetLocation` aims at an enemy within its reach that
/// sits in a nebula, and is not cast while none does.
#[test]
fn the_nebula_flux_aims_at_an_enemy_in_a_nebula() {
    use sta_content::{Region, RegionKind, RegionShape};
    for profile in ARMADA_TWO {
        for inside in [false, true] {
            let mut map = MapDef::empty();
            let centre = if inside { Vec3::from_f32([0.0, 0.0, 200.0]) } else { Vec3::from_f32([3000.0, 0.0, 3000.0]) };
            map.regions = vec![Region { kind: RegionKind::Nebula, odf: "test_nebula".into(), shape: RegionShape::Sphere { centre, radius: Fixed::from_int(100) } }];
            let (sim, db, [first, _], foe) = scene_on(
                profile, Control::Ai("skirmish".into()), true, nebula_flux(), A2Target::Point, located(Some(true)), |_, _| {},
                |_, units| units.push(nebula_def("test_nebula")), map,
            );
            let at = sim.units.get(foe).unwrap().pos;
            let expected = inside.then_some((Fixed::ONE, Target::Point(at)));
            assert_eq!(utility_of(&sim, &db, first), expected, "{profile:?} in a nebula {inside}");
        }
    }
}

/// Armada I (its tie rule is not read): on equal scores the candidate with the lowest id is kept,
/// here over the first (threatening) candidate.
#[test]
fn armada_one_keeps_the_lowest_id_on_equal_scores() {
    let (mut sim, db, [caster, _], low) = scene_on(
        Profile::Sta1Classic, Control::Ai("skirmish".into()), true, A2Effect::Polaron, A2Target::Entity, |_| {}, |_, _| {},
        |enemy, units| {
            enemy.stats.intrinsic_value = Some(Fixed::from_f64(0.5));
            let mut worthy = enemy.clone();
            worthy.odf = "worthy".into();
            worthy.stats.intrinsic_value = Some(Fixed::from_f64(0.75));
            units.push(worthy);
        },
        MapDef::empty(),
    );
    let high = sim.spawn_def(db.key("worthy").unwrap(), PlayerId(1), Vec3::from_f32([0.0, 0.0, 250.0]), (Fixed::ZERO, Fixed::ONE)).unwrap();
    assert!(high > low);
    // Both score a half; the damaged, more valuable one is the threat pick and comes first.
    let unit = sim.units.get_mut(high).unwrap();
    unit.hull[0] = unit.hull[1] / Fixed::from_int(2);
    assert_eq!(utility_of(&sim, &db, caster), Some((Fixed::from_f64(0.5), Target::Entity(low))));
}

/// Roots: a remodulation that needs a target, ordered without one, is refused; only one with
/// `needTarget = 0` remodulates its carrier.
#[test]
fn roots_refuses_a_targeted_remodulation_ordered_without_a_target() {
    let (mut sim, _, [caster, _], _) = scene_with_weapon(
        Profile::Fo4, Control::Human, false, A2Effect::Remodulate, A2Target::Entity,
        |w| w.base.targets.allied_craft = Some(true),
    );
    let order = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special {
        units: vec![caster], slot: 0, target: Target::None,
    }) };
    assert!(casts(&sim.step(&[order])).is_empty());
}

/// A micro drain with no tick of life cast by automatic casting (after the tick's special-shot update) leaves no shot
/// behind: the snapshot after that tick loads and runs on as the live match (#2333).
#[test]
fn a_zero_life_micro_drain_cast_automatically_leaves_a_snapshot_that_loads() {
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let (mut sim, db, _, _) = scene_with_weapon(
            profile, Control::Ai("skirmish".into()), true,
            A2Effect::MicroDrain { system: 0, per_second: Fixed::from_int(40) }, A2Target::Immediate,
            |w| {
                w.a2_special.as_mut().unwrap().flight = 0;
                w.a2_special.as_mut().unwrap().projectile = true;
            },
        );
        assert!(!casts(&sim.step(&[])).is_empty(), "{profile:?}: cast automatically");
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap_or_else(|e| panic!("{profile:?}: {e:?}"));
        for _ in 0..5 {
            assert_eq!(restored.step(&[]).view.digest, sim.step(&[]).view.digest, "{profile:?}");
        }
    }
}

mod area;
mod damage;
mod point_defence;
mod threat_peak;

/// Armada II family: the idle routine of a computer player's station asks no autonomy, the attack routine does.
#[test]
fn an_idle_computer_station_chooses_a_special_whatever_its_autonomy() {
    for profile in ARMADA_TWO {
        let (mut sim, _, casters, foe) = computer_stations(profile, "sensor");
        for id in casters {
            sim.autonomy.set_for_test(id, [0, 0]);
        }
        sim.weapons.set_attack(casters[0], foe);
        assert_eq!(casts(&sim.step(&[])), [casters[1]], "{profile:?}");
    }
}

/// Armada II family: the idle routine of a computer player's station does not ask whether the station is special
/// forces either. One with an attack under way keeps the autonomy test.
#[test]
fn an_idle_computer_station_chooses_a_special_though_it_is_special_forces() {
    for profile in ARMADA_TWO {
        let (mut sim, _, casters, foe) = computer_stations(profile, "sensor");
        for id in casters {
            sim.switches.edit(id, |s| s.special_forces = true);
        }
        sim.autonomy.set_for_test(casters[0], [0, 0]);
        sim.weapons.set_attack(casters[0], foe);
        assert_eq!(casts(&sim.step(&[])), [casters[1]], "{profile:?}");
    }
}

/// Armada II family: a special at an enemy has no score with the enemy's centre beyond its `range`, though its shot
/// would reach the hull.
#[test]
fn an_enemy_special_asks_for_its_range_centre_to_centre() {
    for profile in ARMADA_TWO {
        for (range, chosen) in [(200, false), (230, true)] {
            let (sim, db, [caster, _], foe) = scene_on(
                profile, Control::Ai("skirmish".into()), true, A2Effect::Polaron, A2Target::Entity,
                |w| w.range = Fixed::from_int(range), |_, _| {}, |enemy, _| enemy.radius = Fixed::from_int(60), MapDef::empty(),
            );
            assert!(sim.a2_special_in_reach(&db, caster, 0, Target::Entity(foe)), "{profile:?} {range}: the shot reaches");
            assert_eq!(utility_of(&sim, &db, caster).is_some(), chosen, "{profile:?} {range}");
        }
    }
}

/// Armada II family: the shares of disabled systems count the enemies not marked invalid for the caster's team only.
#[test]
fn a_disabling_field_leaves_marked_enemies_out_of_its_picks() {
    for profile in ARMADA_TWO {
        let (mut sim, db, [caster, _], foe) = scene_with_effect(
            profile, Control::Ai("skirmish".into()), true, A2Effect::Myotron, A2Target::Immediate,
        );
        let disabled = crowd(&mut sim, &db, foe, [[0.0, 240.0], [0.0, 280.0]])[1..].to_vec();
        for id in disabled {
            let unit = sim.units.get_mut(id).unwrap();
            unit.flags = unit.flags.with(UnitFlags::WEAPONS_OFF, true);
        }
        sim.invalid_targets.mark_now(foe, PlayerId(0));
        // Of the three picks, all disabled, the first counts against: two in three, times three enemies in five.
        assert!(close(score_of(&sim, &db, caster), 2.0 / 3.0 * 3.0 / 5.0), "{profile:?}");
    }
}

fn ion_storm() -> A2Effect {
    A2Effect::Stock(sta_content::stock_special::StockSpecial::Field {
        kind: sta_content::stock_special::FieldKind::IonStorm, growth: 0, shrink: 0, scale: Fixed::ONE,
    })
}

/// Armada II family: an ion storm goes at a station whatever is near, at a craft only amid three enemies, by their
/// power over twice the allies' less a half, plus a draw up to a half.
#[test]
fn an_ion_storm_is_chosen_at_a_station_or_amid_a_crowd() {
    for profile in ARMADA_TWO {
        let make = |class: &'static str| scene_on(
            profile, Control::Ai("skirmish".into()), true, ion_storm(), A2Target::Point, located(None), |_, _| {},
            move |enemy, _| enemy.class = sta_content::ClassLabel::new(class), MapDef::empty(),
        );
        let (mut sim, _, [caster, _], foe) = make("starbase");
        let at = sim.units.get(foe).unwrap().pos;
        assert_eq!(sim.units.get(foe).unwrap().kind, EntityKind::Station);
        assert!(point_casts(&sim.step(&[])).contains(&(caster, at)), "{profile:?}: at a station");

        let (mut sim, db, [caster, _], foe) = make("craft");
        assert_eq!(utility_of(&sim, &db, caster), None, "{profile:?}: one craft");
        crowd(&mut sim, &db, foe, [[0.0, 240.0], [0.0, 280.0]]);
        // The target's half and three halves, over twice one ally's half.
        let score = score_of(&sim, &db, caster);
        assert!(score >= Fixed::from_f64(1.4999) && score <= Fixed::from_f64(2.0001), "{profile:?}: {score:?}");
    }
}

/// Armada II family: a point shot the computer fires at a unit follows it.
#[test]
fn an_automatic_point_shot_at_a_unit_follows_it() {
    for profile in ARMADA_TWO {
        let (mut sim, db, _, foe) = scene_on(
            profile, Control::Ai("skirmish".into()), true, ion_storm(), A2Target::Point,
            |w| {
                located(None)(w);
                w.shot_speed = Fixed::from_int(200);
                w.a2_special.as_mut().unwrap().flight = 0;
            },
            |_, _| {}, |enemy, _| enemy.class = sta_content::ClassLabel::new("starbase"), MapDef::empty(),
        );
        assert_eq!(point_casts(&sim.step(&[])).len(), 2, "{profile:?}");
        let moved = Vec3::from_f32([0.0, 0.0, 900.0]);
        sim.units.get_mut(foe).unwrap().pos = moved;
        let storm = db.key("field_fixture");
        for _ in 0..60 {
            sim.step(&[]);
            if sim.units.iter().any(|unit| Some(unit.def) == storm) {
                break;
            }
        }
        let made: Vec<_> = sim.units.iter().filter(|unit| Some(unit.def) == storm).map(|unit| unit.pos.z).collect();
        assert!(!made.is_empty() && made.iter().all(|&z| z == moved.z), "{profile:?}: {made:?}");
    }
}

fn stock(effect: sta_content::stock_special::StockSpecial) -> A2Effect {
    A2Effect::Stock(effect)
}

fn aura(effect: sta_content::stock_special::Aura) -> A2Effect {
    stock(sta_content::stock_special::StockSpecial::Aura { effect, interval: 15 })
}

/// Armada II family: the ranged object affectors ask for special energy; the cloak enhancer then counts the cloaked
/// allies, the other two weigh the enemies' power against the allies'.
#[test]
fn the_ranged_affectors_score_the_craft_around_them() {
    use sta_content::stock_special::Aura;
    for profile in ARMADA_TWO {
        let make = |effect, range: i32| scene_with_weapon(
            profile, Control::Ai("skirmish".into()), true, aura(effect), A2Target::Immediate, move |w| w.range = Fixed::from_int(range),
        );
        // No enemy within its own range is asked for.
        let (mut sim, db, [caster, ally], _) = make(Aura::Weapons { damage: Fixed::ONE, range: Fixed::ONE }, 50);
        assert_eq!(utility_of(&sim, &db, caster), Some((Fixed::ONE, Target::None)), "{profile:?}: at most one");
        set_energy(&mut sim, &db, caster, 20.0);
        assert_eq!(utility_of(&sim, &db, caster), None, "{profile:?}: short of energy");
        set_energy(&mut sim, &db, caster, 100.0);
        sim.units.get_mut(ally).unwrap().owner = PlayerId(1);
        assert_eq!(utility_of(&sim, &db, caster), None, "{profile:?}: no ally");

        let (mut sim, db, [caster, _], foe) = make(Aura::Sensors { fraction: Fixed::ONE }, 50);
        assert_eq!(score_of(&sim, &db, caster), Fixed::ONE, "{profile:?}: scrambler");
        sim.units.get_mut(foe).unwrap().pos = Vec3::from_f32([-100.0, 0.0, 900.0]);
        assert_eq!(utility_of(&sim, &db, caster), None, "{profile:?}: the enemy is too far");

        let (mut sim, db, casters, _) = make(Aura::Cloak, 300);
        assert_eq!(score_of(&sim, &db, casters[0]), Fixed::ZERO, "{profile:?}: nobody cloaked");
        for id in casters {
            let unit = sim.units.get_mut(id).unwrap();
            unit.flags = unit.flags.with(UnitFlags::CLOAKED, true);
        }
        assert!(close(score_of(&sim, &db, casters[0]), 0.6), "{profile:?}: two cloaked");
    }
}

/// Armada II family: the quantum effect is for a craft outnumbered, the drones for one whose target has shields up or
/// whose own are nearly gone.
#[test]
fn the_quantum_effect_and_the_drones_have_scores_of_their_own() {
    use sta_content::stock_special::StockSpecial;
    for profile in ARMADA_TWO {
        let quantum = stock(StockSpecial::QuantumSingularity { min: Fixed::ONE, max: Fixed::ONE, step: Fixed::ONE, sectors: Fixed::ONE });
        let (mut sim, db, [caster, _], foe) = scene_with_effect(profile, Control::Ai("skirmish".into()), true, quantum, A2Target::Immediate);
        assert_eq!(utility_of(&sim, &db, caster), None, "{profile:?}: one to one");
        crowd(&mut sim, &db, foe, [[0.0, 240.0], [0.0, 280.0]]);
        let score = score_of(&sim, &db, caster);
        assert!(score >= Fixed::from_f64(0.7499) && score <= Fixed::ONE, "{profile:?}: {score:?}");

        let drones = stock(StockSpecial::Drones);
        let (mut sim, db, [caster, _], foe) = scene_with_effect(profile, Control::Ai("skirmish".into()), true, drones, A2Target::Entity);
        sim.units.get_mut(foe).unwrap().shields.now[0] = Fixed::from_int(500);
        assert!(close(score_of(&sim, &db, caster), 0.5), "{profile:?}: half its shields");
        sim.units.get_mut(caster).unwrap().shields.now[0] = Fixed::from_int(200);
        assert_eq!(score_of(&sim, &db, caster), Fixed::ONE, "{profile:?}: own shields nearly gone");
    }
}

/// Armada II family: a craft blows itself up only as a wreck in all but name, without engines, hull and crew, among
/// more enemies than allies.
#[test]
fn a_craft_blows_itself_up_only_when_nothing_is_left_of_it() {
    for profile in ARMADA_TWO {
        let (mut sim, db, [caster, _], foe) = scene_with_effect(
            profile, Control::Ai("skirmish".into()), true, A2Effect::SelfDestruct(Fixed::from_int(100)), A2Target::Immediate,
        );
        crowd(&mut sim, &db, foe, [[0.0, 240.0], [0.0, 280.0]]);
        set_crew(&mut sim, caster, 5, 100);
        let unit = sim.units.get_mut(caster).unwrap();
        unit.hull[0] = Fixed::from_int(40);
        assert_eq!(utility_of(&sim, &db, caster), None, "{profile:?}: engines on");
        let unit = sim.units.get_mut(caster).unwrap();
        unit.flags = unit.flags.with(UnitFlags::ENGINES_OFF, true);
        // Three enemies over one ally and itself, in quarters.
        assert!(close(score_of(&sim, &db, caster), 0.375), "{profile:?}");
        sim.units.get_mut(caster).unwrap().hull[0] = Fixed::from_int(500);
        assert_eq!(utility_of(&sim, &db, caster), None, "{profile:?}: hull holds");
    }
}

/// A computer player's special at a target is no command: the craft keeps its orders, where one a player orders is
/// followed by an attack (`switchToAttack`).
#[test]
fn an_automatic_special_at_a_target_leaves_the_crafts_orders() {
    // A regular weapon too, not ready in the first tick: without one no craft takes the attack.
    let armed = |user: &mut UnitDef, extra: &mut Vec<WeaponDef>| {
        let mut gun = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
        (gun.damage, gun.range, gun.refire) = (Fixed::from_int(10), Fixed::from_int(360), Tick::from(TICK_HZ) * 20);
        extra.push(gun);
        user.hardpoints.push(Hardpoint { weapon: DefRef::new("gun"), node: "hp01".into(), arc: None });
    };
    // An attack it was ordered to make, not one an idle craft took up on its own.
    let ordered = |sim: &Sim, id| sim.weapons.attack_of(id).filter(|&enemy| !sim.watchdog.own_picks_rec().iter().any(|&(craft, pick)| (craft, pick.enemy) == (id, enemy)));
    for profile in ARMADA_TWO {
        let (mut sim, _, casters, _) = scene_with(profile, Control::Ai("skirmish".into()), true, A2Effect::Polaron, A2Target::Entity, |_| {}, armed);
        assert_eq!(casts(&sim.step(&[])), casters, "{profile:?}");
        assert!(casters.iter().all(|&id| sim.scripted.job(id).is_none() && ordered(&sim, id).is_none()), "{profile:?}: automatic");

        let (mut sim, _, [first, _], foe) = scene_with(profile, Control::Human, false, A2Effect::Polaron, A2Target::Entity, |_| {}, armed);
        let special = Order::Special { units: vec![first], slot: 0, target: Target::Entity(foe) };
        sim.step(&[Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(special) }]);
        assert_eq!(ordered(&sim, first), Some(foe), "{profile:?}: ordered");
    }
}
