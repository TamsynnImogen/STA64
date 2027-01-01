//! Weapons an effect gives a ship for a while (`extraWeapon`): searching cannons, their reloads and area launchers.
//! Invented data.

use std::sync::Arc;

use sta_content::def::{AreaVolley, CannonCycleDef, CannonTargets, UniOrdnanceDef};
use sta_content::stock_special::{Aura, StockSpecial};
use sta_content::{A2Effect, A2SpecialDef, A2Target, ClassLabel, ContentDb, DefRef, Hardpoint, Lookup, MapDef, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Edit, Order};
use crate::event::{SimEvent, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const HOOKS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

/// Ready at once and without jitter.
fn gun(odf: &str) -> WeaponDef {
    let mut w = WeaponDef::new(odf, "cannonimp", WeaponKind::Beam);
    (w.range, w.damage, w.refire, w.duration) = (n(500), n(1), 10, 2);
    w.initial_shot_delay_modifier = Some(Fixed::ZERO);
    w.ignore_shot_delay_effects = true;
    w
}

struct Scene {
    sim: Sim,
    db: Arc<ContentDb>,
    ship: EntityId,
    /// Two enemies and a craft of the ship's own seat, by distance.
    others: [EntityId; 3],
}

/// A ship with `own` as its built-in gun that is given `fx_gift` past the hold on fire at the start of a match.
fn scene(profile: Profile, own: WeaponDef, gift: WeaponDef, energy: i32) -> Scene {
    let mut s = scene_without_gift(profile, own, gift, energy);
    s.sim.specials.add_fleet_extra_weapon_by(s.ship, s.db.key("fx_giver").unwrap(), s.db.key("fx_gift").unwrap(), 100_000);
    s
}

/// [`scene`] before the ship is given anything; its class has room for one extra weapon.
fn scene_without_gift(profile: Profile, own: WeaponDef, gift: WeaponDef, energy: i32) -> Scene {
    let mut giver = gun("fx_giver");
    let none = || (Lookup::default(), Lookup::default());
    giver.uni_ordnance = Some(Box::new(UniOrdnanceDef {
        damage_mode: 0, rolls: 0, effects: std::array::from_fn(|_| none()), drain_rates: [Fixed::ZERO; 4],
        extra_weapon: Some("fx_gift".into()), extra_timer_reset: true, boarding_rate: Fixed::ZERO, boarding_subtract: false,
    }));
    let mut other = UnitDef::new("fx_other", "craft");
    other.race = "fx".into();
    (other.hull, other.crew, other.sensor) = (n(100_000), n(40), n(2000));
    other.system_hit_points = [n(100); 5];
    let mut ship = UnitDef { odf: "fx_ship".into(), special_energy_max: n(energy), ..other.clone() };
    ship.hardpoints = vec![Hardpoint { weapon: DefRef::new(&own.odf), node: "hp01".into(), arc: None }];
    ship.stats.max_extra_weapons = Some(1);
    let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
        .weapon(own).weapon(gift).weapon(giver).unit(ship).unit(other).build().unwrap());
    let seat = |p: u8| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3, content: db.clone(), map: Arc::new(MapDef::empty()), options: GameOptions::default(), players: vec![seat(0), seat(1)],
    });
    let mut spawn = |odf: &str, player, z| sim.spawn_def(db.key(odf).unwrap(), PlayerId(player),
        Vec3 { x: n(2000), y: Fixed::ZERO, z: n(z) }, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let ship = spawn("fx_ship", 0, 2000);
    let others = [spawn("fx_other", 1, 2100), spawn("fx_other", 1, 2150), spawn("fx_other", 0, 2200)];
    for _ in 0..super::weapons::START_HOLD_TICKS + 5 {
        sim.step(&[]);
    }
    Scene { sim, db, ship, others }
}

impl Scene {
    fn hull(&self, id: EntityId) -> Fixed {
        self.sim.units.get(id).unwrap().hull[0]
    }

    fn attack(&mut self, target: EntityId) {
        let order = Order::Attack { units: vec![self.ship], target };
        self.sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order) }]);
    }

    /// The shots of `weapon` over `ticks` steps, by step. The match is saved and loaded on the way.
    fn shots(&mut self, weapon: &str, ticks: usize) -> Vec<(usize, Vec<Target>)> {
        let key = self.db.key(weapon).unwrap();
        (0..ticks).filter_map(|tick| {
            if tick % 7 == 3 {
                let back = Sim::from_snapshot(&self.sim.snapshot(), Some(self.db.clone())).unwrap_or_else(|e| panic!("tick {tick}: {e}"));
                assert_eq!(back.digest(), self.sim.digest(), "tick {tick}");
                self.sim = back;
            }
            let at: Vec<_> = self.sim.step(&[]).events.iter().filter_map(|e| match e {
                SimEvent::Fired { shooter, weapon, target, .. } if *shooter == self.ship && *weapon == key => Some(*target),
                _ => None,
            }).collect();
            (!at.is_empty()).then_some((tick, at))
        }).collect()
    }
}

fn gaps(shots: &[(usize, Vec<Target>)]) -> Vec<usize> {
    shots.windows(2).map(|pair| pair[1].0 - pair[0].0).collect()
}

/// A built-in weapon that never fires.
fn idle_gun() -> WeaponDef {
    WeaponDef { range: Fixed::ZERO, ..gun("fx_own") }
}

/// A given cannon with keys of its own for its targets searches by them, as a built-in one does. Before: it fired
/// at the ship's target alone.
#[test]
fn a_granted_cannon_finds_its_own_targets() {
    for profile in HOOKS {
        for (relation, whom) in [(4, vec![0, 1]), (5, vec![2])] {
            let mut gift = gun("fx_gift");
            gift.cannon_targets = Some(CannonTargets { base: 2, extra: 0, primary: false, repeat_targets: false, self_target: false,
                closest: true, relation, invalid: 0, cloaked: 0 });
            let mut s = scene(profile, idle_gun(), gift, 0);
            s.attack(s.others[1]);
            let shots = s.shots("fx_gift", 40);
            let expected: Vec<_> = whom.iter().map(|&i| Target::Entity(s.others[i])).collect();
            assert!(shots.len() >= 3, "{profile:?} {relation}: {shots:?}");
            assert!(shots.iter().all(|(_, at)| *at == expected), "{profile:?} {relation}: {shots:?}");
        }
    }
}

/// A given weapon with a restricted arc fires inside it only, as a built-in one does. Before: all round.
#[test]
fn a_granted_weapon_keeps_its_fire_arc() {
    for profile in HOOKS {
        for (ahead, fires) in [(1, true), (-1, false)] {
            let mut gift = gun("fx_gift");
            gift.arc = Some(sta_content::FireArc { dir: (Fixed::ZERO, n(ahead)), min_dot: Fixed::ONE / n(2) });
            gift.legacy_fire_arcs = Some(true);
            let mut s = scene(profile, idle_gun(), gift, 0);
            // The ship has no engines, so it keeps its bow toward the target.
            s.attack(s.others[0]);
            assert_eq!(!s.shots("fx_gift", 40).is_empty(), fires, "{profile:?}, arc ahead: {ahead}");
        }
    }
}

/// Its numbered `shotDelay` cycle runs on from shot to shot, also through a save.
#[test]
fn a_granted_cannon_runs_through_its_delays() {
    for profile in HOOKS {
        let mut gift = gun("fx_gift");
        gift.cannon_cycle = Some(CannonCycleDef { delays: vec![10, 20, 30], repeat_at: 0, ready_idle_reset: 0 });
        let mut s = scene(profile, idle_gun(), gift, 0);
        s.attack(s.others[0]);
        let gaps = gaps(&s.shots("fx_gift", 150));
        // The first shot may fall into the step of the order.
        let shift = if gaps[0] == 10 { 0 } else { 2 };
        assert_eq!(gaps[shift..shift + 4], [10, 20, 30, 10], "{profile:?}: {gaps:?}");
    }
}

/// A thin crew slows a given weapon as it does a built-in one.
#[test]
fn a_thin_crew_slows_a_granted_weapon_too() {
    for profile in HOOKS {
        let mut s = scene(profile, gun("fx_own"), gun("fx_gift"), 0);
        s.sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::UnitCrew(s.ship, n(4))) }]);
        s.attack(s.others[0]);
        let mut again = Scene { sim: s.sim.clone(), db: s.db.clone(), ship: s.ship, others: s.others };
        let (own, given) = (gaps(&s.shots("fx_own", 500)), gaps(&again.shots("fx_gift", 500)));
        // Past the reload that began before the crew was gone.
        let slow = own[1];
        assert!(slow > 10, "{profile:?}: {own:?}");
        assert!(given.len() > 2 && own[1..].iter().chain(&given[1..]).all(|&gap| gap == slow), "{profile:?}: {own:?} {given:?}");
    }
}

fn area_launcher(class: &str, cost: i32) -> WeaponDef {
    let mut w = gun("fx_gift");
    (w.class, w.launcher, w.area_launcher, w.shot_energy) = (ClassLabel::new("phaser"), ClassLabel::new(class), true, n(cost));
    w.area_volley = Some(AreaVolley { max_targets: 20, hit_condition: 0 });
    w
}

/// A given area launcher without `special` goes off by itself around its ship: no order, no enemy asked for. It
/// needs the ship's weapons on and its shot's energy.
#[test]
fn a_granted_area_launcher_goes_off_around_its_ship() {
    for profile in HOOKS {
        for class in ["areacannon", "areamissile"] {
            let launcher = |cost| area_launcher(class, cost);
            let mut s = scene(profile, idle_gun(), launcher(5), 20);
            let shots = s.shots("fx_gift", 60);
            assert_eq!(shots.len(), 4, "{profile:?} {class}: four shots' energy: {shots:?}");
            assert!(gaps(&shots).iter().all(|&gap| gap == 10), "{profile:?} {class}: {shots:?}");
            assert_eq!(shots[0].1, s.others.map(Target::Entity), "{profile:?} {class}: everybody, the nearest first");

            let mut off = scene(profile, idle_gun(), launcher(0), 0);
            off.sim.set_flag(off.ship, crate::view::UnitFlags::WEAPONS_OFF, true);
            assert!(off.shots("fx_gift", 30).is_empty(), "{profile:?} {class}: weapons off");
        }
    }
}

/// One that does nothing but gain energy goes off for that, as on an effect object, and hurts nobody.
#[test]
fn a_granted_area_launcher_goes_off_for_its_energy_alone() {
    for profile in HOOKS {
        for class in ["areacannon", "areamissile"] {
            let mut s = scene(profile, idle_gun(), WeaponDef { damage: Fixed::ZERO, ..area_launcher(class, -5) }, 20);
            assert!(s.sim.specials.set_energy(&s.sim.units, &s.db, s.ship, n(0)));
            let shots = s.shots("fx_gift", 25);
            assert_eq!(shots.len(), 3, "{profile:?} {class}: {shots:?}");
            assert!(shots.iter().all(|(_, at)| *at == s.others.map(Target::Entity)), "{profile:?} {class}: {shots:?}");
            assert_eq!(s.sim.specials.energy_of(s.ship), Some(n(15)), "{profile:?} {class}: once a volley");
            assert!(s.others.iter().all(|&id| s.hull(id) == n(100_000)), "{profile:?} {class}");
        }
    }
}

/// A weapon enhancer that covers the ship changes the damage and the reach of a given area launcher.
#[test]
fn a_weapon_enhancer_covers_a_granted_area_launcher() {
    for profile in HOOKS {
        for class in ["areacannon", "areamissile"] {
            let run = |on: bool| {
                let mut aura = gun("fx_own");
                (aura.base.special, aura.damage) = (Some(true), Fixed::ZERO);
                aura.a2_special = Some(A2SpecialDef {
                    effect: A2Effect::Stock(StockSpecial::Aura { effect: Aura::Weapons { damage: n(2), range: n(2) }, interval: 30 }),
                    target: A2Target::Immediate, duration: 0, flight: 0, max_targets: 1, hit_condition: 0, projectile: false,
                });
                // The others stand at 100, 150 and 200.
                let mut s = scene(profile, aura, WeaponDef { range: n(120), ..area_launcher(class, 0) }, 0);
                let order = Order::Special { units: vec![s.ship], slot: 0, target: Target::None };
                let cast = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order) };
                s.sim.step(if on { std::slice::from_ref(&cast) } else { &[] });
                // Past the volley that may have gone off before the aura was up.
                s.shots("fx_gift", 5);
                let before = s.hull(s.others[0]);
                let shots = s.shots("fx_gift", 40);
                (shots.last().unwrap().1.clone(), shots.len(), before - s.hull(s.others[0]), s.others)
            };
            let ((few, count, plain, others), (all, same, more, _)) = (run(false), run(true));
            assert_eq!(few, [Target::Entity(others[0])], "{profile:?} {class}");
            assert_eq!(all, others.map(Target::Entity), "{profile:?} {class}: the reach");
            assert_eq!(count, same, "{profile:?} {class}");
            assert!(plain > Fixed::ZERO && more == plain * n(2), "{profile:?} {class}: {plain:?} {more:?}");
        }
    }
}

/// A weapon a mission script adds (`Edit::AddWeapon`) fires beside the ship's own, through saves and loads, and
/// other profiles than the hooks' refuse the edit.
#[test]
fn a_weapon_a_script_adds_fires_like_a_granted_one() {
    for profile in HOOKS {
        let mut s = scene_without_gift(profile, gun("fx_own"), gun("fx_gift"), 0);
        let gift = s.db.key("fx_gift").unwrap();
        let add = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::AddWeapon(s.ship, gift)) };
        s.sim.step(&[add]);
        s.attack(s.others[0]);
        assert!(!s.shots("fx_gift", 60).is_empty(), "{profile:?}: the added weapon fires");
    }
    let mut s = scene_without_gift(Profile::Sta2Classic, gun("fx_own"), gun("fx_gift"), 0);
    let gift = s.db.key("fx_gift").unwrap();
    assert!(!s.sim.apply_edit(PlayerId::SCRIPT, &Edit::AddWeapon(s.ship, gift)), "no such call without the hook");
}
