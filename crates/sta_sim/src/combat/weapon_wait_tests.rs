//! The waits a selected ship's weapon pictures show ([`Sim::weapon_waits`]).

use std::sync::Arc;

use sta_content::def::CannonCycleDef;
use sta_content::{A2Effect, A2SpecialDef, A2Target, ClassLabel, ContentDb, Profile, WeaponDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Tick, Vec3};

use super::weapons::WeaponWait;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

/// A cruiser of `profile` whose first weapon is of `class` with a `shotDelay` of 90 ticks and the numbered delays
/// 60, 120 and 240, repeating from the second; it does not fire.
fn cruiser(profile: Profile, class: &str) -> (Sim, EntityId, usize) {
    cruiser_with(profile, class, &|_| {})
}

/// [`cruiser`] with its first weapon adjusted.
fn cruiser_with(profile: Profile, class: &str, adjust: &dyn Fn(&mut WeaponDef)) -> (Sim, EntityId, usize) {
    let fake = sta_content::fake::db();
    let mut features = profile.features();
    features.crew_weapon_delay = true;
    let mut b = ContentDb::builder().profile(profile).features(features);
    let first = fake.unit(fake.key("fx_cruiser").unwrap()).unwrap().hardpoints[0].weapon.key;
    let first = fake.weapon(first).unwrap().odf.clone();
    for w in fake.weapons() {
        let mut w = w.clone();
        if w.odf == first {
            w.launcher = ClassLabel::new(class);
            w.refire = 90;
            w.cannon_cycle = (class == "cannonimp").then(|| CannonCycleDef { delays: vec![60, 120, 240], repeat_at: 1, ready_idle_reset: 0 });
            adjust(&mut w);
        }
        b = b.weapon(w);
    }
    for u in fake.units() {
        b = b.unit(u.clone());
    }
    let db = Arc::new(b.build().unwrap());
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 7, map: Arc::new(sta_content::MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let mounts = db.unit(db.key("fx_cruiser").unwrap()).unwrap().hardpoints.len();
    (sim, ship, mounts)
}

/// `left` and `whole` of the first weapon when it has `left` ticks to wait.
fn wait(sim: &mut Sim, ship: EntityId, mounts: usize, left: Tick) -> Option<(Tick, Tick)> {
    let ready = sim.clock + left;
    sim.weapons.set_mount_ready(ship, mounts, 0, ready);
    let digest = sim.view().digest;
    let rows = sim.weapon_waits();
    assert_eq!(sim.view().digest, digest);
    rows.iter().find(|row| row.unit == ship && row.mount == 0).map(|&WeaponWait { left, whole, .. }| (left, whole))
}

#[test]
fn a_wait_is_measured_against_the_shot_delay_and_may_exceed_it() {
    let (mut sim, ship, mounts) = cruiser(Profile::Fo4, "cannon");
    assert_eq!(wait(&mut sim, ship, mounts, 30), Some((30, 90)));
    assert_eq!(wait(&mut sim, ship, mounts, 200), Some((200, 90)));
    assert_eq!(wait(&mut sim, ship, mounts, 0), None, "a ready weapon has no row");
}

#[test]
fn the_hooks_cannon_is_measured_against_the_wait_of_its_last_shot() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, ship, mounts) = cruiser(profile, "cannonimp");
        assert_eq!(wait(&mut sim, ship, mounts, 30), Some((30, 60)), "{profile:?}: before the first shot");
        sim.weapons.set_cannon_progress(ship, 0, 2);
        assert_eq!(wait(&mut sim, ship, mounts, 30), Some((30, 120)), "{profile:?}: after the second");
        sim.weapons.set_cannon_progress(ship, 0, 1);
        assert_eq!(wait(&mut sim, ship, mounts, 30), Some((30, 240)), "{profile:?}: the cycle repeats");
        assert_eq!(wait(&mut sim, ship, mounts, 250), Some((250, 250)), "{profile:?}: the drawn jitter is part of the wait");
        // A crew that slows the reload lengthens the whole wait too.
        sim.weapons.set_crew_delay(vec![(ship, Fixed::from_int(3))]);
        assert_eq!(wait(&mut sim, ship, mounts, 30), Some((30, 720)), "{profile:?}: slowed");
    }
}

#[test]
fn a_replacement_weapon_waits_its_shot_delay() {
    let (mut sim, ship, _) = cruiser(Profile::Fo4, "replaceweapon");
    let now = sim.clock;
    sim.replacements.seed_wait(ship, 0, now + 30);
    assert_eq!(sim.weapon_waits(), vec![WeaponWait { unit: ship, mount: 0, left: 30, whole: 90 }]);
}

#[test]
fn a_special_cannon_of_the_hooks_is_measured_against_the_wait_it_set() {
    let special = |w: &mut WeaponDef| {
        w.cannon_cycle = None;
        w.a2_special = Some(A2SpecialDef {
            target: A2Target::Immediate, effect: A2Effect::RestoreShields(Fixed::ONE),
            duration: 0, flight: 0, max_targets: 1, hit_condition: 0, projectile: false,
        });
    };
    for (class, whole) in [("cannonimp", 270), ("cannon", 90)] {
        let (mut sim, ship, _) = cruiser_with(Profile::Fo4, class, &special);
        sim.weapons.set_crew_delay(vec![(ship, Fixed::from_int(3))]);
        let until = sim.clock + 200;
        sim.specials.a2_cooling_rows().push((ship, 0, until));
        assert_eq!(sim.weapon_waits(), vec![WeaponWait { unit: ship, mount: 0, left: 200, whole }], "{class}");
    }
}
