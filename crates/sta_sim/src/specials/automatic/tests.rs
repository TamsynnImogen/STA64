use std::sync::Arc;

use sta_content::{A2Effect, A2SpecialDef, A2Target, DefRef, Hardpoint, MapDef, WeaponDef, WeaponKind};
use sta_core::{TeamId, Vec3};

use super::*;
use crate::command::{AutonomyKind, AutonomyLevel, Command, CommandKind, Edit, Order};
use crate::setup::{GameOptions, PlayerSetup};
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
    let mut weapon = WeaponDef::new("automatic", "launcher", WeaponKind::Projectile);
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
    // The object a field-creating special places.
    let mut field = UnitDef::new("field_fixture", "ionstorm_obj");
    field.special_hazard = Some(sta_content::stock_special::Hazard { radius: Fixed::from_int(50), damage: Fixed::ONE, lifetime: 5, storm: None });
    let mut builder = ContentDb::builder().profile(profile).features(profile.features()).weapon(weapon);
    for weapon in extra {
        builder = builder.weapon(weapon);
    }
    let db = Arc::new(builder.unit(user).unit(enemy).unit(field).build().unwrap());
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 905,
        content: db.clone(),
        map: Arc::new(MapDef::empty()),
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
    let (mut sim, _, [caster, ally], _) = scene_with_effect(
        Profile::Sta2Classic, Control::Ai("skirmish".into()), true, A2Effect::Remodulate, A2Target::Entity,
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

fn crowd_field_cannon() -> A2Effect {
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
/// and cast at the mean position of the assessed enemies; without the key the computer never casts it.
#[test]
fn a_location_special_is_cast_at_the_mean_enemy_position() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for flagged in [None, Some(true)] {
            let (mut sim, db, [first, second], foe) = scene_with_weapon(
                profile, Control::Ai("skirmish".into()), true, crowd_field_cannon(), A2Target::Point,
                located(flagged),
            );
            let foes = crowd(&mut sim, &db, foe, [[0.0, 260.0], [60.0, 230.0]]);
            let n = Fixed::from_int(foes.len() as i32);
            let sum = foes.iter().map(|id| sim.units.get(*id).unwrap().pos)
                .fold(Vec3::ZERO, |a, b| Vec3 { x: a.x + b.x, y: a.y + b.y, z: a.z + b.z });
            let centre = Vec3 { x: sum.x / n, y: sum.y / n, z: sum.z / n };
            let cast = point_casts(&sim.step(&[]));
            let expected = if flagged.is_some() { vec![(first, centre), (second, centre)] } else { vec![] };
            assert_eq!(cast, expected, "{profile:?} AItargetLocation {flagged:?}");
        }
    }
}

/// The location score needs at least three assessed enemies, and the nearest of them within the
/// weapon's range, surface to surface.
#[test]
fn a_location_special_waits_for_a_crowd_within_reach() {
    let (mut sim, db, _, foe) = scene_with_weapon(
        Profile::Sta2Classic, Control::Ai("skirmish".into()), true, crowd_field_cannon(), A2Target::Point, located(Some(true)),
    );
    crowd(&mut sim, &db, foe, [[0.0, 260.0], [0.0, 280.0]]);
    let (mut few, _, _, _) = scene_with_weapon(
        Profile::Sta2Classic, Control::Ai("skirmish".into()), true, crowd_field_cannon(), A2Target::Point, located(Some(true)),
    );
    assert!(point_casts(&few.step(&[])).is_empty(), "one enemy");
    let (mut far, db, _, foe) = scene_with_weapon(
        Profile::Sta2Classic, Control::Ai("skirmish".into()), true, crowd_field_cannon(), A2Target::Point,
        |w| { located(Some(true))(w); w.range = Fixed::from_int(150); },
    );
    crowd(&mut far, &db, foe, [[0.0, 260.0], [0.0, 280.0]]);
    assert!(point_casts(&far.step(&[])).is_empty(), "nearest enemy out of reach");
    assert_eq!(point_casts(&sim.step(&[])).len(), 2);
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
        let mut regenerate = WeaponDef::new("regenerate", class, WeaponKind::Projectile);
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
