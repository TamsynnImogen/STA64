//! Special energy of regular shots (`combat::rules::shots_cost_energy`): a gun whose ordnance names a
//! `specialEnergyCost` needs and takes it from the ship's pool, once per volley. Invented values.

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, Hardpoint, MapDef, Profile, UnitDef, WeaponDef, WeaponKind, def::CannonTargets};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

/// The games whose regular shots cost energy.
const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
const HOOKS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

struct Scene {
    sim: Sim,
    db: Arc<ContentDb>,
    ship: EntityId,
    target: EntityId,
}

/// A ship with a pool of `max`, refilled by `rate` a second, and one gun whose shot costs `cost`, ordered onto the
/// first of two enemies in range.
fn scene(profile: Profile, max: i32, rate: i32, cost: i32, edit: impl FnOnce(&mut WeaponDef)) -> Scene {
    let mut gun = WeaponDef::new("fx_gun", "cannonimp", WeaponKind::Beam);
    (gun.range, gun.damage, gun.refire, gun.duration, gun.shot_energy) = (n(500), n(1), 10, 2, n(cost));
    edit(&mut gun);
    let mut ship = UnitDef::new("fx_ship", "craft");
    ship.race = "fx".into();
    (ship.hull, ship.crew, ship.sensor) = (n(100_000), n(40), n(2000));
    ship.system_hit_points = [n(100); 5];
    let victim = UnitDef { odf: "fx_victim".into(), ..ship.clone() };
    ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("fx_gun"), node: "hp01".into(), arc: None }];
    (ship.special_energy_max, ship.special_energy_rate) = (n(max), n(rate));
    let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features()).weapon(gun).unit(ship).unit(victim).build().unwrap());
    let seat = |p: u8| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3, content: db.clone(), map: Arc::new(MapDef::empty()), options: GameOptions::default(), players: vec![seat(0), seat(1)],
    });
    let mut spawn = |odf: &str, player, x, z| sim.spawn_def(db.key(odf).unwrap(), PlayerId(player),
        Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let ship = spawn("fx_ship", 0, 2000, 2000);
    let target = spawn("fx_victim", 1, 2000, 2150);
    spawn("fx_victim", 1, 2060, 2150);
    sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![ship], target }) }]);
    Scene { sim, db, ship, target }
}

impl Scene {
    /// The ticks of the ship's shots over `ticks` steps, one entry per shot.
    fn shots(&mut self, ticks: u64) -> Vec<u64> {
        (0..ticks).flat_map(|t| {
            let fired = self.sim.step(&[]).events.iter().filter(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == self.ship)).count();
            std::iter::repeat_n(t, fired)
        }).collect()
    }

    fn energy(&self) -> Fixed {
        self.sim.specials.energy_of(self.ship).unwrap()
    }

    fn set_energy(&mut self, to: i32) {
        assert!(self.sim.specials.set_energy(&self.sim.units, &self.db, self.ship, n(to)));
    }
}

/// Without regeneration the gun is silent for good once the pool is empty, and its order stands; energy given later
/// is fired off without a new order.
#[test]
fn a_gun_falls_silent_at_an_empty_pool_and_keeps_its_order() {
    for profile in FAMILY {
        let mut s = scene(profile, 20, 0, 5, |_| ());
        assert_eq!(s.shots(600).len(), 4, "{profile:?}");
        assert_eq!(s.energy(), Fixed::ZERO, "{profile:?}");
        assert!(s.shots(600).is_empty(), "{profile:?}: silent");
        assert_eq!(s.sim.weapons.attack_of(s.ship), Some(s.target), "{profile:?}: the order stands");
        s.set_energy(12);
        assert_eq!(s.shots(300).len(), 2, "{profile:?}: energy given");
        assert_eq!(s.energy(), n(2), "{profile:?}: what does not pay a shot stays");
    }
}

/// With regeneration an empty pool gives one shot per refill.
#[test]
fn an_empty_pool_fires_once_per_refill() {
    for profile in FAMILY {
        let mut s = scene(profile, 20, 5, 20, |_| ());
        let shots = s.shots(900);
        let refill = 4 * TICK_HZ as u64;
        assert!(shots.len() >= 6, "{profile:?}: {shots:?}");
        for pair in shots.windows(2) {
            assert!((refill..=refill + 2).contains(&(pair[1] - pair[0])), "{profile:?}: {shots:?}");
        }
    }
}

/// A free gun and the games that do not charge never touch the pool.
#[test]
fn a_free_gun_and_the_other_games_fire_on() {
    for (profile, cost) in FAMILY.map(|p| (p, 0)).into_iter().chain([(Profile::Sta1Classic, 5), (Profile::Native, 5)]) {
        let mut s = scene(profile, 20, 0, cost, |_| ());
        s.shots(300);
        assert!(s.shots(300).len() > 4, "{profile:?}");
        assert_eq!(s.energy(), n(20), "{profile:?}");
    }
}

/// A ship without a pool cannot pay; one whose shots give energy gains it, up to its maximum.
#[test]
fn no_pool_means_no_shot_and_a_negative_cost_fills_it() {
    for profile in FAMILY {
        assert!(scene(profile, 0, 0, 5, |_| ()).shots(300).is_empty(), "{profile:?}: no pool");
        let mut s = scene(profile, 20, 0, -6, |_| ());
        s.set_energy(0);
        assert!(s.shots(300).len() > 4, "{profile:?}");
        assert_eq!(s.energy(), n(20), "{profile:?}: full and no more");
    }
}

fn spread(relation: u8) -> Option<CannonTargets> {
    Some(CannonTargets { base: 2, extra: 0, primary: false, repeat_targets: false, self_target: false, closest: true, relation, invalid: 0, cloaked: 0 })
}

/// A volley at two targets pays once.
#[test]
fn a_volley_pays_once() {
    for profile in HOOKS {
        let mut s = scene(profile, 20, 0, 5, |w| w.cannon_targets = spread(4));
        let shots = s.shots(600);
        assert_eq!(shots.len(), 8, "{profile:?}: {shots:?}");
        assert!(shots.chunks(2).all(|pair| pair[0] == pair[1]), "{profile:?}: {shots:?}");
    }
}

/// `alwaysDeductValues`: a volley that finds nobody pays and reloads; without the key it does neither.
#[test]
fn an_empty_volley_pays_only_with_the_key() {
    for profile in HOOKS {
        for (always, left) in [(true, 0), (false, 20)] {
            // Allies only, and there is none.
            let mut s = scene(profile, 20, 0, 5, |w| (w.cannon_targets, w.always_deduct_values) = (spread(5), always));
            s.shots(12);
            if always {
                assert!(s.energy() >= n(10), "{profile:?}: one payment per reload, not per tick");
            }
            assert!(s.shots(600).is_empty(), "{profile:?} {always}: nothing is fired");
            assert_eq!(s.energy(), n(left), "{profile:?} {always}");
        }
    }
}

/// A weapon an effect granted for a while pays like a mounted one: it shares the pool with the ship's own gun.
#[test]
fn a_granted_weapon_pays_too() {
    for profile in HOOKS {
        let mut s = scene(profile, 20, 0, 5, |_| ());
        // Past the hold on fire at the start of a match, with a full pool.
        s.set_energy(0);
        s.shots(crate::combat::weapons::START_HOLD_TICKS + 5);
        s.sim.specials.add_fleet_extra_weapon(s.ship, s.db.key("fx_gun").unwrap(), 100_000);
        s.set_energy(20);
        let shots = s.shots(600);
        assert_eq!(shots.len(), 4, "{profile:?}: {shots:?}");
        assert_eq!(shots[0], shots[1], "{profile:?}: the own gun and the granted one");
        assert_eq!(s.energy(), Fixed::ZERO, "{profile:?}");
    }
}

/// A resupply weapon (`resupplyweapon`) takes the cost from the provider: short of it the marker stops, the resupply
/// goes on.
#[test]
fn a_resupply_weapon_pays_from_the_provider() {
    // Without a controller nothing fires in the Armada II family.
    let ai = sta_content::Controller::Starbase.ai_name();
    let files = [
        ("carrier", format!("classLabel = \"shipyard\"\naiName = \"{ai}\"\nmaxHealth = 500\ncanResupplySelf = 0\nmaxSpecialEnergy = 20\nweapon1 = \"marker\"\n")),
        ("fighter", "classLabel = \"craft\"\nmaxHealth = 500\nmaxShuttleCraft = 9\nshuttleCraftRate = 1\nshuttleCraftRechargeMode = 2\n".to_owned()),
        ("marker", "classLabel = \"resupplyweapon\"\nrange = 200\nshotDelay = 0.1\nordName = \"quiet\"\n".to_owned()),
        ("quiet", "classLabel = \"phaser\"\ndamageBase = 0\nspecialEnergyCost = 5\n".to_owned()),
    ];
    let names = files.each_ref().map(|(name, _)| (*name).to_owned());
    for (profile, pays) in FAMILY.map(|p| (p, true)).into_iter().chain([(Profile::Native, false)]) {
        let db = Arc::new(sta_content::odf::load_with(profile, &Default::default(), &names, &mut |name, layer| {
            let name = name.strip_suffix(".odf").unwrap_or(name);
            (layer == 0).then(|| files.iter().find(|(key, _)| *key == name).map(|(_, text)| text.to_string())).flatten()
        }).unwrap().0);
        let seat = |p: u8| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: String::new(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 3, content: db.clone(), map: Arc::new(MapDef::empty()), options: GameOptions::default(), players: vec![seat(0), seat(1)],
        });
        let mut spawn = |odf: &str, z| sim.spawn_def(db.key(odf).unwrap(), PlayerId(0), Vec3 { z: n(z), ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let (carrier, fighter) = (spawn("carrier", 0), spawn("fighter", 40));
        for _ in 0..crate::combat::weapons::START_HOLD_TICKS + 5 {
            sim.step(&[]);
        }
        let def = db.unit(db.key("fighter").unwrap()).unwrap();
        assert!(sim.weapons.ammunition.spend(sim.units.get(fighter).unwrap(), def, [Fixed::ZERO, Fixed::ZERO, n(6)]));
        let markers = (0..5 * TICK_HZ).map(|_| {
            sim.step(&[]).events.iter().filter(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == carrier)).count()
        }).sum::<usize>();
        if pays {
            assert_eq!(markers, 4, "{profile:?}");
        } else {
            assert!(markers > 4, "{profile:?}: {markers}");
        }
        assert_eq!(sim.specials.energy_of(carrier), Some(n(if pays { 0 } else { 20 })), "{profile:?}");
        assert!(sim.view().ammunition.stores_for(fighter).unwrap()[2][0] > n(7), "{profile:?}: resupplied");
    }
}

// Banked shots (`saveFire`) and `forceAudioVisual`, on the same scene: a pool without energy keeps a ready gun
// silent while it holds its target.

const SECOND: u64 = TICK_HZ as u64;

fn bank(w: &mut WeaponDef) {
    w.refire = 2 * SECOND;
    w.shot_bank = Some(sta_content::def::ShotBank { shots: 2, interval: SECOND / 2 });
}

/// A gun starved of energy for a while with its target held, then filled.
fn starved(profile: Profile, edit: impl FnOnce(&mut WeaponDef)) -> Scene {
    let mut s = scene(profile, 100, 0, 5, edit);
    s.set_energy(0);
    assert!(s.shots(crate::combat::weapons::START_HOLD_TICKS + 10 * SECOND).is_empty(), "{profile:?}: silent without energy");
    s.set_energy(100);
    s
}

fn gaps(shots: &[u64]) -> Vec<u64> {
    shots.windows(2).map(|w| w[1] - w[0]).collect()
}

/// A held target fills the bank: `maxShots` shots beyond the ready one follow at `minimumShotInterval`, then the
/// weapon is back at its `shotDelay`. Without the bank it never fires faster than its delay.
#[test]
fn a_held_target_banks_shots() {
    for profile in FAMILY {
        let gaps_of = |banked: bool| gaps(&starved(profile, |w| {
            bank(w);
            if !banked {
                w.shot_bank = None;
            }
        }).shots(8 * SECOND));
        let banked = gaps_of(true);
        assert_eq!(banked[..2], [SECOND / 2, SECOND / 2], "{profile:?}: {banked:?}");
        assert!(banked[2..].iter().all(|&gap| gap > SECOND / 2), "{profile:?}: the bank is spent, {banked:?}");
        assert!(gaps_of(false).iter().all(|&gap| gap >= 2 * SECOND), "{profile:?}");
    }
}

/// `minimumShotInterval` also spaces a gun whose `shotDelay` is shorter, and such a gun banks nothing below a
/// whole second.
#[test]
fn the_interval_holds_back_a_quick_cannon() {
    for profile in FAMILY {
        let shots = scene(profile, 100, 0, 5, |w| w.shot_bank = Some(sta_content::def::ShotBank { shots: 3, interval: 2 * SECOND }))
            .shots(12 * SECOND);
        assert!(shots.len() > 1 && gaps(&shots).iter().all(|&gap| gap == 2 * SECOND), "{profile:?}: {shots:?}");
    }
}

const EVERY: [Profile; 6] = [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native];

/// A scene whose enemies all leave the gun's reach after the first shots, for `away` ticks.
fn left_alone(profile: Profile, away: u64, edit: impl FnOnce(&mut WeaponDef)) -> Scene {
    let mut s = scene(profile, 100, 0, 0, edit);
    assert!(!s.shots(crate::combat::weapons::START_HOLD_TICKS + 4 * SECOND).is_empty(), "{profile:?}: it fires at first");
    s.shift_enemies(5000);
    assert!(s.shots(away).is_empty(), "{profile:?}: out of reach");
    s
}

impl Scene {
    fn shift_enemies(&mut self, by: i32) {
        let ids: Vec<_> = self.sim.units.iter().filter(|u| u.owner == PlayerId(1)).map(|u| u.id).collect();
        for id in ids {
            let unit = self.sim.units.get_mut(id).unwrap();
            unit.pos.x = unit.pos.x + n(by);
        }
    }
}

/// The last target out of reach still fills the bank, in every game.
#[test]
fn a_target_out_of_reach_still_fills_the_bank() {
    for profile in EVERY {
        let mut s = left_alone(profile, 10 * SECOND, bank);
        s.shift_enemies(-5000);
        let burst = gaps(&s.shots(6 * SECOND));
        assert_eq!(burst[..2], [SECOND / 2, SECOND / 2], "{profile:?}: {burst:?}");
        assert!(burst[2] > SECOND / 2, "{profile:?}: {burst:?}");
    }
}

/// Once the target is gone and no other is there, the bank is gone too.
#[test]
fn a_bank_ends_with_its_target() {
    for profile in EVERY {
        let mut s = left_alone(profile, 10 * SECOND, bank);
        let ids: Vec<_> = s.sim.units.iter().filter(|u| u.owner == PlayerId(1)).map(|u| u.id).collect();
        for &id in &ids {
            assert!(s.sim.despawn(id, None));
        }
        assert!(s.shots(SECOND).is_empty(), "{profile:?}: nobody there");
        let key = s.db.key("fx_victim").unwrap();
        s.sim.spawn_def(key, PlayerId(1), Vec3 { x: n(2000), y: Fixed::ZERO, z: n(2150) }, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let shots = s.shots(8 * SECOND);
        // The timer stood at the tick before, and the first shot counts from there.
        assert!(shots.len() > 1 && gaps(&shots).iter().all(|&gap| gap >= 2 * SECOND - 1), "{profile:?}: {shots:?}");
    }
}

/// The Armada II family cuts the delay to whole seconds for the depth of the bank, Armada I does not.
#[test]
fn only_the_armada_2_family_banks_whole_seconds() {
    for profile in EVERY {
        let mut s = left_alone(profile, 10 * SECOND, |w| {
            w.refire = SECOND * 3 / 2;
            w.shot_bank = Some(sta_content::def::ShotBank { shots: 1, interval: SECOND / 10 });
        });
        s.shift_enemies(-5000);
        let gap = gaps(&s.shots(4 * SECOND))[0];
        let expected = if FAMILY.contains(&profile) { SECOND / 2..=SECOND / 2 + 3 } else { SECOND / 10..=SECOND / 10 };
        assert!(expected.contains(&gap), "{profile:?}: {gap}");
    }
}

/// A save in the middle of a burst goes on as the match it was taken from.
#[test]
fn a_saved_burst_goes_on() {
    for profile in FAMILY {
        let mut s = starved(profile, bank);
        assert_eq!(s.shots(5).len(), 1, "{profile:?}");
        let mut loaded = Sim::from_snapshot(&s.sim.snapshot(), Some(s.db.clone())).unwrap();
        assert_eq!(loaded.digest(), s.sim.digest(), "{profile:?}");
        for _ in 0..4 * SECOND {
            loaded.step(&[]);
            s.sim.step(&[]);
            assert_eq!(loaded.digest(), s.sim.digest(), "{profile:?}");
        }
    }
}

/// `forceAudioVisual`: a volley that finds nobody is still heard and seen, and pays nothing by that.
#[test]
fn a_forced_empty_volley_is_heard_and_costs_nothing() {
    for profile in HOOKS {
        for force in [true, false] {
            let mut s = scene(profile, 20, 0, 5, |w| (w.cannon_targets, w.force_audio_visual) = (spread(5), force));
            let mut empty = 0;
            for _ in 0..600 {
                empty += s.sim.step(&[]).events.iter().filter(|e| matches!(e, SimEvent::EmptyFireCycle { shooter, .. } if *shooter == s.ship)).count();
            }
            assert_eq!(empty > 0, force, "{profile:?}: {empty}");
            // Nothing makes it reload, so it goes on with every update.
            for _ in 0..SECOND {
                let heard = s.sim.step(&[]).events.iter().filter(|e| matches!(e, SimEvent::EmptyFireCycle { .. })).count();
                assert_eq!(heard, usize::from(force), "{profile:?}");
            }
            assert_eq!(s.energy(), n(20), "{profile:?} {force}");
        }
    }
}
