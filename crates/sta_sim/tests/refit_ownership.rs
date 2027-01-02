//! The extension compares the object team number (the owning game seat), including in allied lobbies.
use sta_content::{ContentDb, DefRef, LaunchPoint, MapDef, Profile, UnitDef};
use sta_sim::command::{Command, CommandKind, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Fixed, PlayerId, Sim, SimEvent, TeamId, Vec3, WorldSource};
use std::sync::Arc;

#[test]
fn allied_players_cannot_charge_or_use_each_others_refit_yard() {
    let (owner, ally) = (PlayerId(0), PlayerId(1));
    let seat = |id| PlayerSetup {
        id,
        team: TeamId(0),
        race: "fx".into(),
        control: Control::Human,
    };
    let mut ship = UnitDef::new("test_input", "craft");
    ship.hull = Fixed::from_int(100);
    ship.movement.max_speed = Fixed::ONE;
    ship.refit_items.push(DefRef::new("test_output"));
    let mut yard = UnitDef::new("test_works", "shipyard");
    yard.hull = Fixed::from_int(100);
    yard.refit_yard = true;
    let heading = (Fixed::ZERO, Fixed::ONE);
    yard.launch = Some(LaunchPoint {
        offset: (Fixed::ZERO, Fixed::ZERO),
        height: Fixed::ZERO,
        dir: heading,
        clear: Fixed::ONE,
        node: Some("bay".into()),
    });
    let content = Arc::new(
        ContentDb::builder()
            .profile(Profile::Fo4)
            .features(Profile::Fo4.features())
            .unit(ship)
            .unit(yard)
            .unit(UnitDef::new("test_output", "craft"))
            .build()
            .unwrap(),
    );
    let mut sim = Sim::from_setup(&GameSetup {
        content: content.clone(),
        players: vec![seat(owner), seat(ally)],
        map: Arc::new(MapDef::empty()),
        seed: 8,
        options: GameOptions::default(),
    });
    let source = sim
        .spawn_def(content.key("test_input").unwrap(), owner, Vec3::ZERO, heading)
        .unwrap();
    sim.spawn_def(content.key("test_works").unwrap(), ally, Vec3::ZERO, heading)
        .unwrap();
    let order = |seq| Command {
        player: owner,
        seq,
        kind: CommandKind::Order(Order::Refit {
            source,
            what: content.key("test_output").unwrap(),
        }),
    };
    let denied = sim.step(&[order(0)]);
    assert!(denied.events.iter().any(|event| matches!(event, SimEvent::Rejected { .. })));
    assert!(denied.view.refitting_into(source).is_none());
    sim.spawn_def(
        content.key("test_works").unwrap(),
        owner,
        Vec3::from_f32([700., 0., 0.]),
        heading,
    )
    .unwrap();
    assert_eq!(sim.step(&[order(1)]).view.refitting_into(source), content.key("test_output"));
}
