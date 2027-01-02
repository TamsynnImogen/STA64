//! Which race the results of a chain of replacements have ([`Sim::hand_on_race`]).

use std::sync::Arc;

use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::world::NEUTRAL;
use crate::{Sim, WorldSource};

const OWNER: PlayerId = PlayerId(1);
/// The caller's specials: replacement weapons come after the others.
const LURE: u8 = 0;
const CALL: u8 = 1;

/// A caller of race `alpha` whose first special leaves a hidden helper of race `beta`, which turns into a ship of race
/// `gamma`; its second is a cannon whose ordnance builds a helper that is no field.
const FILES: [(&str, &str); 7] = [
    ("caller", "classLabel = \"wingman\"\nrace = \"alpha\"\nmaxHealth = 100\nmaxSpecialEnergy = 100\nweapon1 = \"call\"\nweaponHardpoints1 = \"root\"\nweapon2 = \"lure\"\nweaponHardpoints2 = \"root\"\n"),
    ("call", "classLabel = \"replaceweapon\"\nwpnName = \"W\"\nspecial = 1\nneedTarget = 0\ntargetLocation = 1\nrange = 1000\nreplacementKeepOwner = 1\nreplacement0Class0 = \"helper\"\nshotDelay = 0.1\n"),
    ("helper", "classLabel = \"pod\"\nrace = \"beta\"\nvisible = 0\nweapon1 = \"arrive\"\nweaponHardpoints1 = \"root\"\n"),
    ("arrive", "classLabel = \"replaceweapon\"\nwpnName = \"W\"\nspecial = 1\nneedTarget = 0\nreplacementKeepOwner = 0\nreplacementInstantPlayer = 1\nreplacementInstantAI = 1\nreplacementInstantDerelict = 1\nreplacement0Class0 = \"ship\"\nshotDelay = 0.1\n"),
    ("ship", "classLabel = \"wingman\"\nrace = \"gamma\"\nmaxHealth = 100\n"),
    ("lure", "classLabel = \"cannon\"\nwpnName = \"W\"\nspecial = 1\nneedTarget = 1\ntargetLocation = 1\nrange = 1000\nordName = \"lure_shot\"\nshotDelay = 0.1\n"),
    ("lure_shot", "classLabel = \"ionstorm_tp\"\nobjectName = \"helper\"\nshotSpeed = 1000\nlifeSpan = 10\n"),
];

fn world(profile: Profile) -> (Sim, Arc<ContentDb>, EntityId) {
    let (db, _) = sta_content::odf::load_with(profile, &sta_content::Overrides::default(), &["caller", "call", "helper", "arrive", "ship", "lure"].map(String::from), &mut |file, layer| {
        let name = file.trim_end_matches(".odf");
        FILES.iter().find(|(stem, _)| layer == 0 && stem.eq_ignore_ascii_case(name)).map(|(stem, text)| {
            // The general controller, so the caller carries its special orders out.
            let ai = if *stem == "caller" { format!("aiName = \"{}\"\n", sta_content::Controller::Craft.ai_name()) } else { String::new() };
            format!("{text}{ai}")
        })
    })
    .unwrap();
    let db = Arc::new(db);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![PlayerSetup { id: OWNER, team: TeamId(1), race: "alpha".into(), control: Control::Human }],
        options: GameOptions::default(),
    });
    let caller = sim.spawn_def(db.key("caller").unwrap(), OWNER, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    (sim, db, caller)
}

/// The ship that `slot` of `caller`, used at a point, has brought within three seconds.
fn arrival(sim: &mut Sim, db: &ContentDb, caller: EntityId, slot: u8) -> Option<EntityId> {
    let target = Target::Point(Vec3 { x: Fixed::from_int(300), y: Fixed::ZERO, z: Fixed::ZERO });
    // Past the weapons' first waits.
    for _ in 0..sta_core::TICK_HZ {
        sim.step(&[]);
    }
    sim.step(&[Command { player: OWNER, seq: 0, kind: CommandKind::Order(Order::Special { units: vec![caller], slot, target }) }]);
    for _ in 0..3 * sta_core::TICK_HZ {
        sim.step(&[]);
    }
    let ship = db.key("ship").unwrap();
    sim.units.iter().find(|u| u.def == ship).map(|u| u.id)
}

/// Under every Fleet Operations hook the ship at the end of the chain has the race of the caller it began with, not the
/// helper's and not its own class's; a race a capture or a script gave the caller is handed on the same way.
#[test]
fn a_called_ship_has_the_race_of_its_caller() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for given in [None, Some("delta")] {
            let (mut sim, db, caller) = world(profile);
            if let Some(race) = given {
                sim.attrs.set_race(caller, race);
            }
            let ship = arrival(&mut sim, &db, caller, CALL).unwrap_or_else(|| panic!("{profile:?}: no ship"));
            assert_eq!(sim.unit_race(ship), Some(given.unwrap_or("alpha")), "{profile:?}");
            assert_eq!(sim.units.get(ship).unwrap().owner, OWNER, "{profile:?}");
            // The client and a save see the same.
            let race = given.unwrap_or("alpha");
            assert!(sim.view().attrs.races.iter().any(|(id, r)| *id == ship && r == race), "{profile:?}");
            let back = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
            assert_eq!(back.unit_race(ship), Some(race), "{profile:?}");
        }
    }
}

/// A caller without a race leaves the ship the one before it in the chain that has one.
#[test]
fn a_caller_without_a_race_hands_none_on() {
    let (mut sim, db, caller) = world(Profile::Fo4);
    sim.attrs.set_race(caller, "");
    let ship = arrival(&mut sim, &db, caller, CALL).expect("a ship");
    assert_eq!(sim.unit_race(ship), Some("beta"));
}

/// The ion storm's torpedo builds whatever object its ordnance names: nobody's, with its own race. A helper that turns
/// into a ship there brings a ship of nobody.
#[test]
fn a_cannon_that_builds_a_helper_brings_nobodys_ship() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, db, caller) = world(profile);
        let ship = arrival(&mut sim, &db, caller, LURE).unwrap_or_else(|| panic!("{profile:?}: no ship"));
        assert_eq!((sim.units.get(ship).unwrap().owner, sim.unit_race(ship)), (NEUTRAL, Some("beta")), "{profile:?}");
        let helper = db.key("helper").unwrap();
        assert!(sim.units.iter().all(|u| u.def != helper), "{profile:?}: the helper is gone");
    }
}
