use std::sync::Arc;

use sta_content::{A2SpecialDef, DefRef, Hardpoint, MapDef, WeaponKind};
use sta_core::TeamId;

use super::*;
use crate::command::{AutonomyKind, AutonomyLevel, Command, CommandKind, Edit, Order};
use crate::setup::{GameOptions, PlayerSetup};
use crate::{SimEvent, TickOutput, WorldSource};

fn scene(profile: Profile, control: Control, bypass: bool) -> (Sim, Arc<ContentDb>, [EntityId; 2], EntityId) {
    let mut weapon = WeaponDef::new("automatic", "launcher", WeaponKind::Projectile);
    weapon.range = Fixed::from_int(360);
    weapon.refire = Tick::from(TICK_HZ) * 20;
    weapon.a2_special = Some(A2SpecialDef {
        target: A2Target::Entity,
        effect: A2Effect::Polaron,
        duration: 1,
        flight: 1,
        max_targets: 1,
        hit_condition: 2,
        projectile: false,
    });
    let mut user = UnitDef::new("caster", "craft");
    user.hull = Fixed::from_int(1000);
    user.sensor = Fixed::from_int(1000);
    user.special_energy_max = Fixed::from_int(100);
    user.stats.always_use_special_weapons = Some(bypass);
    user.hardpoints.push(Hardpoint { weapon: DefRef::new("automatic"), node: "hp01".into(), arc: None });
    let mut enemy = UnitDef::new("target", "craft");
    enemy.hull = user.hull;
    enemy.sensor = user.sensor;
    let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
        .weapon(weapon).unit(user).unit(enemy).build().unwrap());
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
