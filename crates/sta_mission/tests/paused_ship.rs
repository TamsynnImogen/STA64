//! A mission script that waits for a ship while a temporal weapon holds that ship: the wait lasts longer and ends.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_mission::api::MissionConfig;
use sta_mission::runtime::MissionRuntime;
use sta_sim::command::{Command, CommandKind, Order, Target};
use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};

fn content(profile: Profile) -> Arc<ContentDb> {
    let ship = format!(
        "classLabel = \"wingman\"\nunitName = \"Ship\"\nmaxHealth = 100\nmaxSpecialEnergy = 100\nspecialEnergyRate = 0\n\
         physicsFile = \"ship_phys\"\naiName = \"{}\"\n",
        sta_content::Controller::Craft.ai_name(),
    );
    let files = [
        ("ship", ship.clone()),
        ("halter", format!("{ship}weapon1 = \"halt\"\n")),
        ("ship_phys", "classLabel = \"physics\"\nimpulseSpeed = 100\ncombatSpeed = 100\n".to_owned()),
        ("halt", "classLabel = \"cannonimp\"\nordName = \"halt_o\"\nspecial = 1\nneedTarget = 0\nrange = 5000\nshotDelay = 1\ninitialShotDelayModifier = 0\n".to_owned()),
        ("halt_o", "classLabel = \"temporal\"\nRadius = 200\nlifeSpan = 20\n".to_owned()),
    ];
    let stems: Vec<String> = ["ship", "halter", "halt"].map(String::from).to_vec();
    let (db, _) = sta_content::odf::load_with(profile, &sta_content::Overrides::default(), &stems, &mut |file, layer| {
        let name = file.trim_end_matches(".odf");
        files.iter().find(|(stem, _)| layer == 0 && stem.eq_ignore_ascii_case(name)).map(|(_, text)| text.clone())
    })
    .unwrap();
    Arc::new(db)
}

fn at(x: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO }
}

/// The ticks until the script has seen its ship arrive, with or without a pause on the way.
fn arrival(profile: Profile, pause: bool) -> u64 {
    let db = content(profile);
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "st".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 7,
        map: Arc::new(MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![seat(1), seat(2)],
        options: GameOptions::default(),
    });
    let mut spawn = |class: &str, player, x| -> EntityId {
        sim.spawn_def(db.key(class).unwrap(), PlayerId(player), at(x), (Fixed::ONE, Fixed::ZERO)).unwrap()
    };
    let (ship, goal, halter) = (spawn("ship", 1, 0), spawn("ship", 1, 400), spawn("halter", 2, -1000));
    let (ship_handle, goal_handle) = (ship.0, goal.0);
    let script = format!(
        "ship, goal, arrived = {ship_handle}, {goal_handle}, false\n\
         A2.SetSpecialForcesFlag(ship, true)\n\
         A2.Goto(ship, goal, false, 1)\n\
         m = Monitor('arrival', false, nil, function() return A2.GetDistance(ship, goal) < 200 end, nil)\n\
         m:hook('arrived', MonitorHook.Type.OnTrue, nil, function() arrived = true end, nil)\n"
    );
    let mut runtime = MissionRuntime::from_source_with("paused-ship.lua", &script, 7, MissionConfig {
        content: Some(db),
        view: Some((*sim.view()).clone()),
        ..MissionConfig::default()
    });
    assert!(runtime.errors().is_empty(), "{:?}", runtime.errors());
    let mut commands = Vec::new();
    let mut held = 0;
    for tick in 0..3000 {
        if pause && tick == 120 {
            let to = sim.unit(ship).unwrap().pos;
            commands.push(Command { player: PlayerId(2), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![halter], slot: 0, target: Target::Point(to) }) });
        }
        let before = sim.unit(ship).unwrap().pos;
        let frame = sim.step(&commands);
        commands.clear();
        held += u32::from(tick > 60 && frame.view.a1_specials.stasis.contains(&ship) && sim.unit(ship).unwrap().pos == before);
        runtime.think(&frame.view, &frame.events, &mut commands);
        assert!(runtime.errors().is_empty(), "{:?}", runtime.errors());
        if runtime.eval::<bool>("return arrived").unwrap() {
            assert_eq!(held > 500, pause, "{profile:?}: held for {held} ticks");
            return tick;
        }
    }
    panic!("{profile:?}, pause {pause}: the script still waits");
}

#[test]
fn a_script_waiting_for_a_paused_ship_goes_on_afterwards() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (free, paused) = (arrival(profile, false), arrival(profile, true));
        // 20 seconds of pause, and the ship goes on at the speed it had.
        assert!((595..=605).contains(&(paused - free)), "{profile:?}: {free} without, {paused} with the pause");
    }
}
