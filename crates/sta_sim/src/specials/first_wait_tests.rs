//! The first wait of a new craft's special and replacement weapons ([`crate::Sim::seed_first_waits`]), and the
//! special energy a script writes in the Armada II family.

use std::sync::Arc;

use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, TICK_HZ, Vec3};

use crate::specials::a2_special_wait_left;
use crate::command::{Command, CommandKind, Edit, Order, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
/// `shotDelay` of the test weapons.
const SECONDS: u64 = 10;
const DELAY: u64 = SECONDS * TICK_HZ as u64;

fn reads_modifier(profile: Profile) -> bool {
    matches!(profile, Profile::FleetOps4 | Profile::Fo4)
}

/// A craft with a self-destruct (special slot 0) and a replacement weapon (slot 1), both with `shotDelay` and, when
/// given, `initialShotDelayModifier`; and the class the latter builds.
fn sim(profile: Profile, modifier: Option<f64>) -> (Sim, Arc<ContentDb>) {
    let modifier = modifier.map_or(String::new(), |m| format!("initialShotDelayModifier = {m}\n"));
    // The general controller, so the craft carries its special orders out.
    let ai = sta_content::Controller::Craft.ai_name();
    let files = [
        ("carrier", format!("classLabel = \"wingman\"\nunitName = \"Carrier\"\naiName = \"{ai}\"\nmaxHealth = 500\nmaxSpecialEnergy = 100\nspecialEnergyRate = 1\n\
            weapon1 = \"destruct\"\nweapon2 = \"swap\"\n")),
        ("other", "classLabel = \"wingman\"\nunitName = \"Other\"\nmaxHealth = 500\n".to_owned()),
        ("destruct", format!("classLabel = \"selfdestruct\"\nwpnName = \"Destruct\"\nspecial = 1\nspecialEnergyCost = 0\nradius = 300\ntimer = 60\nshotDelay = {SECONDS}\n{modifier}")),
        ("swap", format!("classLabel = \"replaceweapon\"\nwpnName = \"Swap\"\nspecial = 1\nreplacement0Class0 = \"other\"\nshotDelay = {SECONDS}\n{modifier}")),
    ];
    let stems: Vec<String> = ["carrier", "other", "destruct", "swap"].map(String::from).to_vec();
    let (db, _) = sta_content::odf::load_with(profile, &sta_content::Overrides::default(), &stems, &mut |file, layer| {
        let name = file.trim_end_matches(".odf");
        files.iter().find(|(stem, _)| layer == 0 && stem.eq_ignore_ascii_case(name)).map(|(_, text)| text.clone())
    })
    .unwrap();
    let db = Arc::new(db);
    let sim = Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "st".into(), control: Control::Idle }],
        options: GameOptions::default(),
    });
    (sim, db)
}

fn spawn(sim: &mut Sim, db: &ContentDb, x: i32) -> EntityId {
    let place = Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO };
    sim.spawn_def(db.key("carrier").unwrap(), PlayerId(1), place, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn special(id: EntityId, slot: u8) -> Command {
    Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![id], slot, target: Target::None }) }
}

fn counting_down(sim: &Sim, id: EntityId) -> bool {
    sim.specials.a2.effects.iter().any(|e| e.target == id && matches!(e.status, super::Status::Destruct(_)))
}

/// The waits of `count` new craft's self-destructs, in ticks from their creation.
fn waits(profile: Profile, modifier: Option<f64>, count: i32) -> Vec<u64> {
    let (mut sim, db) = sim(profile, modifier);
    let ids: Vec<EntityId> = (0..count).map(|i| spawn(&mut sim, &db, i * 300)).collect();
    sim.step(&[]);
    let view = sim.view();
    // The view is one tick on from the creation.
    ids.iter().map(|&id| a2_special_wait_left(&view, id, 0)).map(|left| if left == 0 { 0 } else { left + 1 }).collect()
}

#[test]
fn a_new_specials_wait_is_a_random_share_or_what_the_modifier_says_where_it_is_read() {
    let random = |waits: &[u64], up_to: u64, what: &str| {
        assert!(waits.iter().all(|w| *w <= up_to), "{what}: {waits:?}");
        assert!(waits.iter().any(|w| *w > up_to / 2) && waits.iter().any(|w| *w < up_to / 2), "{what}: spread, {waits:?}");
    };
    for profile in FAMILY {
        random(&waits(profile, None, 24), DELAY, &format!("{profile:?} without the key"));
        for (modifier, fixed) in [(0.0, 0), (0.5, DELAY / 2), (1.0, DELAY)] {
            let waits = waits(profile, Some(modifier), 24);
            if reads_modifier(profile) {
                assert!(waits.iter().all(|w| *w == fixed), "{profile:?} at {modifier}: {waits:?}");
            } else {
                random(&waits, DELAY, &format!("{profile:?} does not read {modifier}"));
            }
        }
        let up_to = if reads_modifier(profile) { DELAY / 2 } else { DELAY };
        random(&waits(profile, Some(-0.5), 24), up_to, &format!("{profile:?} at -0.5"));
    }
}

#[test]
fn a_new_special_is_refused_until_its_first_wait_is_over() {
    for profile in FAMILY {
        let (mut sim, db) = sim(profile, reads_modifier(profile).then_some(0.5));
        // Ordered on the tick it is made, before its weapons ever ran.
        let ids: Vec<EntityId> = (0..8).map(|i| spawn(&mut sim, &db, i * 300)).collect();
        sim.step(&ids.iter().map(|&id| special(id, 0)).collect::<Vec<_>>());
        let id = *ids.iter().max_by_key(|&&id| a2_special_wait_left(&sim.view(), id, 0)).unwrap();
        let left = a2_special_wait_left(&sim.view(), id, 0);
        assert!(left > 1, "{profile:?}: {left}");
        assert!(!counting_down(&sim, id), "{profile:?}: at once");
        for _ in 1..left {
            sim.step(&[]);
        }
        sim.step(&[special(id, 0)]);
        assert!(!counting_down(&sim, id), "{profile:?}: a tick early");
        sim.step(&[special(id, 0)]);
        assert!(counting_down(&sim, id), "{profile:?}: the wait is over");
    }
}

#[test]
fn a_new_replacement_weapon_waits_too() {
    // Stock Armada II has no replacement weapon.
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, db) = sim(profile, reads_modifier(profile).then_some(1.0));
        let ids: Vec<EntityId> = (0..8).map(|i| spawn(&mut sim, &db, i * 300)).collect();
        sim.step(&ids.iter().map(|&id| special(id, 1)).collect::<Vec<_>>());
        assert!(ids.iter().any(|&id| sim.unit(id).is_some()), "{profile:?}: refused during the wait");
        for _ in 0..DELAY {
            sim.step(&[]);
        }
        sim.step(&ids.iter().map(|&id| special(id, 1)).collect::<Vec<_>>());
        for _ in 0..5 {
            sim.step(&[]);
        }
        assert!(ids.iter().all(|&id| sim.unit(id).is_none()), "{profile:?}: every one is replaced after it");
    }
}

#[test]
fn a_snapshot_taken_during_the_first_wait_restores_it() {
    for profile in FAMILY {
        let (mut live, db) = sim(profile, None);
        let ids: Vec<EntityId> = (0..8).map(|i| spawn(&mut live, &db, i * 300)).collect();
        live.step(&[]);
        let mut loaded = Sim::from_snapshot(&live.snapshot(), Some(Arc::clone(&db))).unwrap();
        for &id in &ids {
            assert_eq!(a2_special_wait_left(&loaded.view(), id, 0), a2_special_wait_left(&live.view(), id, 0), "{profile:?}");
        }
        let mut started = vec![false; ids.len()];
        for tick in 0..DELAY + 10 {
            let orders: Vec<Command> = if tick % 7 == 0 { ids.iter().map(|&id| special(id, 0)).collect() } else { Vec::new() };
            assert_eq!(loaded.step(&orders).events, live.step(&orders).events, "{profile:?}");
            for (started, &id) in started.iter_mut().zip(&ids) {
                *started |= counting_down(&live, id);
            }
        }
        assert_eq!(loaded.digest(), live.digest(), "{profile:?}");
        assert!(started.iter().all(|s| *s), "{profile:?}: each one fires after its wait");
    }
}

#[test]
fn a_scripts_special_energy_is_stored_as_given_until_the_refill() {
    for profile in FAMILY {
        for (written, refilled) in [(500, 100), (-30, 0)] {
            let (mut sim, db) = sim(profile, None);
            let id = spawn(&mut sim, &db, 0);
            sim.step(&[]);
            assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::SetEnergy(id, Fixed::from_int(written))));
            assert_eq!(sim.view().unit(id).unwrap().energy, Some([written, 100].map(Fixed::from_int)), "{profile:?}");
            sim.step(&[]);
            assert_eq!(sim.view().unit(id).unwrap().energy, Some([refilled, 100].map(Fixed::from_int)), "{profile:?}: refilled");
        }
        // Far values neither wrap nor overflow the drains.
        let (mut sim, db) = sim(profile, None);
        let id = spawn(&mut sim, &db, 0);
        assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::SetEnergy(id, Fixed::from_bits(i64::MIN))));
        assert_eq!(sim.view().unit(id).unwrap().energy.unwrap()[0], Fixed::from_int(-1_000_000_000), "{profile:?}");
    }
}
