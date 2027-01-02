use std::sync::Arc;

use sta_content::{A2Effect, A2SpecialDef, A2Target, DefRef, Hardpoint, MapDef, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Tick, Vec3};

use super::*;
use crate::WorldSource;
use crate::command::{AutonomyLevel, Command, CommandKind, Order};
use crate::replay::Recorder;
use crate::setup::{Control, GameSetup, PlayerSetup};
use crate::world::NEUTRAL;

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn db(profile: Profile) -> Arc<ContentDb> {
    let mut beam = WeaponDef::new("fixture_tractor", "tractor_bm", WeaponKind::Beam);
    beam.range = Fixed::from_int(200);
    beam.a2_special = Some(A2SpecialDef {
        effect: A2Effect::TractorBeam(Fixed::from_int(25)),
        target: A2Target::Entity,
        flight: TICK_HZ as Tick,
        duration: 0,
        max_targets: 1,
        hit_condition: 0,
        projectile: false,
    });
    let craft = |name, class, role| {
        let mut ship = UnitDef::new(name, class);
        ship.ferengi_role = role;
        ship.hull = Fixed::from_int(100);
        ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("fixture_tractor"), node: "hp".into(), arc: None }];
        ship
    };
    Arc::new(ContentDb::builder().profile(profile).features(profile.features()).weapon(beam)
        .unit(craft("caster", "craft", None))
        .unit(craft("zfercarg", "cargo_ship", Some(FerengiRole::Trader)))
        .unit(craft("zferscav", "scavenger", Some(FerengiRole::Scavenger)))
        .build().unwrap())
}

fn setup(db: &Arc<ContentDb>, options: GameOptions) -> GameSetup {
    let mut map = MapDef::empty();
    (map.bounds.0.x, map.bounds.1.x) = (Fixed::from_int(-800), Fixed::from_int(800));
    (map.bounds.0.z, map.bounds.1.z) = (Fixed::from_int(-800), Fixed::from_int(800));
    let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: String::new(), control };
    GameSetup {
        seed: 3, map: Arc::new(map), content: Arc::clone(db),
        players: vec![seat(1, Control::Human), seat(2, Control::Ai("skirmish_medium".into()))], options,
    }
}

fn off() -> GameOptions {
    GameOptions { ferengi: false, auto_special_weapons: false, ..GameOptions::default() }
}

fn spawn(sim: &mut Sim, odf: &str, owner: PlayerId, x: i32) -> EntityId {
    let key = sim.content.as_ref().unwrap().key(odf).unwrap();
    sim.spawn_def(key, owner, Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

#[test]
fn both_options_are_on_by_default_and_count_only_in_the_armada_ii_family() {
    let default = GameOptions::default();
    assert!(default.ferengi && default.auto_special_weapons);
    for profile in Profile::ALL {
        let counts = FAMILY.contains(&profile);
        let sim = Sim::from_setup(&setup(&db(profile), off()));
        assert_eq!(sim.match_switches(), MatchSwitches { ferengi_off: counts, auto_specials_off: counts, all_nodes_seen: false }, "{profile:?}");
        assert_eq!(Sim::from_setup(&setup(&db(profile), default.clone())).match_switches(), MatchSwitches::default());
    }
    // Options written before the fields existed read as on.
    let old: GameOptions = json5::from_str(r#"{ starting_resources: "Normal", officer_limit: 0 }"#).unwrap();
    assert!(old.ferengi && old.auto_special_weapons);
}

#[test]
fn without_ferengi_salvage_craft_go_as_they_come_into_play_and_traders_stay() {
    for profile in FAMILY {
        for allowed in [true, false] {
            let options = GameOptions { ferengi: allowed, ..GameOptions::default() };
            let mut sim = Sim::from_setup(&setup(&db(profile), options));
            // This map has no trade station, and arrivals would send a trader without one away.
            sim.ferengi.enable_spawning(&db(profile), false);
            let marauder = spawn(&mut sim, "zferscav", NEUTRAL, 0);
            let owned = spawn(&mut sim, "zferscav", PlayerId(1), 200);
            let trader = spawn(&mut sim, "zfercarg", NEUTRAL, -200);
            sim.step(&[]);
            assert_eq!((sim.unit(marauder).is_some(), sim.unit(owned).is_some()), (allowed, allowed), "{profile:?}");
            assert!(sim.unit(trader).is_some(), "{profile:?}");
        }
    }
}

/// With automatic special weapons off neither an order nor the computer player's step sets the
/// special-weapon autonomy; the movement autonomy is not touched by the option.
#[test]
fn without_automatic_specials_the_special_autonomy_stays_at_the_class_default() {
    for profile in FAMILY {
        for on in [true, false] {
            let options = GameOptions { auto_special_weapons: on, ..GameOptions::default() };
            let mut sim = Sim::from_setup(&setup(&db(profile), options));
            let mine = spawn(&mut sim, "caster", PlayerId(1), 0);
            let computers = spawn(&mut sim, "caster", PlayerId(2), 300);
            let default = sim.autonomy.levels(mine);
            assert_eq!(sim.autonomy.levels(computers), if on { [2, 2] } else { [2, default[1]] }, "{profile:?}");
            for player in [PlayerId(1), PlayerId::SCRIPT] {
                for (kind, slot) in [(AutonomyKind::SpecialWeapon, 1), (AutonomyKind::Movement, 0)] {
                    for (level, value) in [(AutonomyLevel::High, 2), (AutonomyLevel::Low, 0)] {
                        let before = sim.autonomy.levels(mine)[slot];
                        let order = Order::Autonomy { units: vec![mine], kind, level };
                        sim.step(&[Command { player, seq: 0, kind: CommandKind::Order(order) }]);
                        let want = if on || slot == 0 { value } else { before };
                        assert_eq!(sim.autonomy.levels(mine)[slot], want, "{profile:?} {player:?} {level:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn the_choices_are_in_the_digest_the_snapshot_and_the_replay() {
    let content = db(Profile::Fo4);
    let setup_off = setup(&content, off());
    let mut sim = Sim::from_setup(&setup_off);
    let mut on = Sim::from_setup(&setup(&content, GameOptions::default()));
    sim.step(&[]);
    on.step(&[]);
    assert_ne!(sim.digest(), on.digest());
    let bytes = sim.snapshot();
    let restored = Sim::from_snapshot(&bytes, Some(Arc::clone(&content))).unwrap();
    assert_eq!((restored.match_switches(), restored.digest()), (sim.match_switches(), sim.digest()));
    // Armada I has no such option: a record that says otherwise is refused.
    assert!(!sim.match_switches().valid(Some(&db(Profile::Sta1Classic))) && MatchSwitches::default().valid(None));
    let replay = Recorder::new(&setup_off).finish();
    let back = crate::replay::Replay::decode(&replay.encode()).unwrap();
    assert_eq!(back.options, setup_off.options);
}
