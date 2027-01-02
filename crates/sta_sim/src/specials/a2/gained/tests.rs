//! A weapon given for a time leaves nothing behind that a save would be refused for. Invented content.

use std::sync::Arc;

use sta_content::stock_special::{Aura, StockSpecial};
use sta_content::{A1SpecialDef, A1SpecialKind, DefRef, FederationWeaponDef, Hardpoint, MapDef, MoveStats, WeaponKind, def::UniOrdnanceDef};
use sta_core::TeamId;

use super::*;
use crate::WorldSource;
use crate::command::{Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};

/// The host's own special has slot 0.
const GIVEN: u8 = 1;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn special(name: &str, effect: A2Effect, target: A2Target) -> WeaponDef {
    let mut w = WeaponDef::new(name, name, WeaponKind::Beam);
    w.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    w.base.special = Some(true);
    w.range = n(600);
    w.shot_speed = n(1000);
    w.refire = 200;
    w.a2_special = Some(A2SpecialDef { effect, target, duration: 200, flight: 100, max_targets: 1, hit_condition: 0, projectile: false });
    w
}

/// The specials given in the tests, and how each is ordered.
fn specials() -> Vec<(WeaponDef, A2Target)> {
    let mut gate = special("gate", A2Effect::TranswarpGate, A2Target::Point);
    gate.federation = Some(FederationWeaponDef::Gate { portal: "portal".into(), drain: Fixed::ZERO });
    let mut fuse = special("fuse", A2Effect::Fuse { initial: n(40), final_distance: n(10), gather: 900, saucer: true, metal: Fixed::ZERO }, A2Target::Immediate);
    fuse.base.switch_to_attack = Some(false);
    fuse.federation = Some(FederationWeaponDef::Fuse { combined: "fgalaxy".into(), rows: ["fsaucer", "fbbridge"].map(|class| sta_content::def::MultiShipRow { class: class.into(), min: 1, max: 1 }).into() });
    let mut mirror = WeaponDef::new("mirror", "mirror", WeaponKind::Beam);
    mirror.base.special = Some(true);
    mirror.a1_special = Some(A1SpecialDef::new(A1SpecialKind::Reflector));
    let aura = StockSpecial::Aura { effect: Aura::Weapons { damage: n(2), range: Fixed::ONE }, interval: 30 };
    vec![
        (special("shot", A2Effect::Damage, A2Target::Entity), A2Target::Entity),
        (special("heal", A2Effect::Regeneration(Fixed::ONE), A2Target::Immediate), A2Target::Immediate),
        (special("boost", A2Effect::Stock(StockSpecial::SpeedBoost { multiplier: n(2) }), A2Target::Immediate), A2Target::Immediate),
        (special("aura", A2Effect::Stock(aura), A2Target::Immediate), A2Target::Immediate),
        (special("destruct", A2Effect::SelfDestruct(n(90)), A2Target::Immediate), A2Target::Immediate),
        (special("beam", A2Effect::HoldingBeam { delay: 100, interval: 100, party: n(4) }, A2Target::Entity), A2Target::Entity),
        (mirror, A2Target::Immediate),
        (gate, A2Target::Point),
        (special("holo", A2Effect::HoloGenerator, A2Target::Entity), A2Target::Entity),
        (fuse, A2Target::Immediate),
    ]
}

struct Game {
    sim: Sim,
    db: Arc<ContentDb>,
    host: EntityId,
    /// The other ship of the fusing weapon.
    mate: EntityId,
    foe: EntityId,
}

impl Game {
    /// Seat 0's host with a special of its own and the ship it can join, and a craft of seat 1.
    fn new(profile: Profile) -> Game {
        let craft = |name: &str, mounts: &[&str]| {
            let mut u = UnitDef::new(name, "craft");
            u.hardpoints = mounts.iter().map(|&m| Hardpoint { weapon: DefRef::new(m), node: "hp01".into(), arc: None }).collect();
            u.movement = MoveStats::from_f32(20.0, 1.5, 1.6, 1.6, 0.3);
            (u.hull, u.crew, u.sensor, u.special_energy_max) = (n(10_000), n(4000), n(3000), n(10_000));
            u.stats.max_extra_weapons = Some(4);
            u
        };
        let mut portal = UnitDef::new("portal", "wormhole_obj");
        portal.hull = n(100);
        let mut build = ContentDb::builder().profile(profile).features(profile.features())
            .unit(craft("fsaucer", &["own"])).unit(craft("fbbridge", &[])).unit(craft("fgalaxy", &[])).unit(craft("foe", &[])).unit(portal)
            .weapon(special("own", A2Effect::Damage, A2Target::Entity));
        for (w, _) in specials() {
            let mut ray = WeaponDef::new(&format!("ray_{}", w.odf), "unibeam", WeaponKind::Beam);
            ray.uni_ordnance = Some(Box::new(UniOrdnanceDef {
                damage_mode: 1, rolls: 1, effects: Default::default(), drain_rates: [Fixed::ZERO; 4], extra_weapon: Some(w.odf.clone()),
                extra_timer_reset: true, boarding_rate: Fixed::ZERO, boarding_subtract: false,
            }));
            build = build.weapon(ray).weapon(w);
        }
        let db = Arc::new(build.build().unwrap());
        let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 3, content: Arc::clone(&db), map: Arc::new(MapDef::empty()), options: GameOptions::default(), players: vec![seat(0), seat(1)],
        });
        let mut put = |name: &str, owner, x| {
            sim.spawn_def(db.key(name).unwrap(), PlayerId(owner), Vec3 { x: n(x), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap()
        };
        let (host, mate, foe) = (put("fsaucer", 0, 0), put("fbbridge", 0, 300), put("foe", 1, 80));
        Game { sim, db, host, mate, foe }
    }

    /// The record a hit with the ray that gives `weapon` makes.
    fn give(&mut self, weapon: &str, ticks: Tick) {
        let key = |name: &str| self.db.key(name).unwrap();
        let effect = Effect {
            source: self.foe, target: self.host, weapon: key(&format!("ray_{weapon}")), until: self.sim.clock + ticks,
            status: Status::Fleet(fleet_ops4::Status::ExtraWeapon(key(weapon))),
        };
        self.sim.specials.a2.record_effect(effect);
    }

    fn order(&self, weapon: &str, slot: u8) -> Command {
        let target = match specials().into_iter().find(|(w, _)| w.odf == weapon).unwrap().1 {
            A2Target::Immediate => Target::None,
            A2Target::Entity => Target::Entity(self.foe),
            A2Target::Point => Target::Point(Vec3 { x: n(-400), ..Vec3::ZERO }),
        };
        let units = if weapon == "fuse" { vec![self.host, self.mate] } else { vec![self.host] };
        Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special { units, slot, target }) }
    }

    /// Whether the host's special in `slot` waits or is on.
    fn at_work(&self, slot: u8) -> bool {
        let view = self.sim.view();
        view.a1_specials.cooling.contains(&(self.host, slot)) || view.a1_specials.active.contains(&(self.host, slot))
    }

    /// Steps `ticks` times, each from a match saved and loaded just before, which plays on the same.
    fn play(&mut self, what: &str, ticks: Tick) {
        for _ in 0..ticks {
            let mut loaded = Sim::from_snapshot(&self.sim.snapshot(), Some(Arc::clone(&self.db)))
                .unwrap_or_else(|e| panic!("{what}, tick {}: refused on loading: {e:?}", self.sim.clock));
            assert_eq!(loaded.digest(), self.sim.digest(), "{what}: loaded");
            let (live, again) = (self.sim.step(&[]), loaded.step(&[]));
            assert_eq!(live.view.digest, again.view.digest, "{what}, tick {}", self.sim.clock);
            assert_eq!(live.events, again.events, "{what}");
        }
    }
}

/// Uses the given special `weapon`, saves through the end of the gift and after it.
fn used_shortly_before_the_end(weapon: &str) {
    for profile in [Profile::FleetOps4, Profile::Fo4] {
        let mut game = Game::new(profile);
        game.give(weapon, 6);
        let order = game.order(weapon, GIVEN);
        game.sim.step(&[order]);
        let what = format!("{weapon} in {profile:?}");
        assert!(game.at_work(GIVEN), "{what}: used");
        game.play(&what, 4);
        assert!(game.at_work(GIVEN), "{what}: still given");
        game.play(&what, 6);
        assert!(!game.at_work(GIVEN), "{what}: gone with its weapon");
        assert!(game.sim.unit(game.host).is_some_and(|u| u.hull[0] > Fixed::ZERO), "{what}");
    }
}

#[test]
fn the_wait_of_a_given_special_ends_with_it() {
    used_shortly_before_the_end("shot");
}

#[test]
fn a_running_regeneration_ends_with_its_weapon() {
    used_shortly_before_the_end("heal");
}

#[test]
fn a_running_speed_boost_ends_with_its_weapon() {
    used_shortly_before_the_end("boost");
}

#[test]
fn a_running_aura_ends_with_its_weapon() {
    used_shortly_before_the_end("aura");
}

#[test]
fn a_self_destruct_countdown_ends_with_its_weapon() {
    used_shortly_before_the_end("destruct");
}

#[test]
fn a_held_beam_ends_with_its_weapon() {
    used_shortly_before_the_end("beam");
}

#[test]
fn a_reflector_ends_with_its_weapon() {
    used_shortly_before_the_end("mirror");
}

#[test]
fn an_open_gate_closes_with_its_weapon() {
    used_shortly_before_the_end("gate");
}

#[test]
fn a_projection_ends_with_its_weapon() {
    used_shortly_before_the_end("holo");
}

#[test]
fn a_fusion_ends_with_its_weapon() {
    used_shortly_before_the_end("fuse");
}

/// The weapon given first runs out: the later one takes its slot and runs on.
#[test]
fn a_later_given_special_keeps_its_state_when_an_earlier_one_leaves() {
    for (later, _) in specials().iter().skip(1) {
        let mut game = Game::new(Profile::Fo4);
        game.give("shot", 6);
        game.give(&later.odf, 60);
        let order = game.order(&later.odf, GIVEN + 1);
        game.sim.step(&[order]);
        assert!(game.at_work(GIVEN + 1), "{}: used", later.odf);
        game.play(&later.odf, 10);
        assert!(game.at_work(GIVEN) && !game.at_work(GIVEN + 1), "{}: moved up", later.odf);
    }
}

/// A repair effect takes the given weapons away before their time.
#[test]
fn a_repair_that_takes_a_given_weapon_ends_what_it_runs() {
    for weapon in ["shot", "heal", "destruct"] {
        let mut game = Game::new(Profile::Fo4);
        game.give(weapon, 100);
        let order = game.order(weapon, GIVEN);
        game.sim.step(&[order]);
        assert!(game.at_work(GIVEN), "{weapon}: used");
        game.sim.fleet_repair_effects(game.host);
        assert!(!game.at_work(GIVEN), "{weapon}");
        game.play(weapon, 3);
    }
}

/// The countdown is over before the weapon leaves: the craft dies and blows up all the same.
#[test]
fn a_committed_self_destruct_outlasts_its_weapon() {
    let mut game = Game::new(Profile::Fo4);
    game.give("destruct", 210);
    let order = game.order("destruct", GIVEN);
    game.sim.step(&[order]);
    game.play("destruct", 215);
    assert!(game.sim.unit(game.host).is_none_or(|u| u.flags.contains(UnitFlags::DYING)));
    if game.sim.unit(game.host).is_some() {
        assert!(game.sim.specials.a2.effects.iter().any(Effect::committed_destruct), "it still blows up at the end");
    }
}

/// A craft with a given special that works changes sides.
#[test]
fn a_craft_with_a_given_special_at_work_changes_sides() {
    for (weapon, _) in specials() {
        let mut game = Game::new(Profile::Fo4);
        game.give(&weapon.odf, 8);
        let order = game.order(&weapon.odf, GIVEN);
        game.sim.step(&[order]);
        assert!(game.at_work(GIVEN), "{}: used", weapon.odf);
        let host = game.host;
        crate::snapshot::hand_over::Scene { what: &weapon.odf, units: &[host], state: &|_| true, ticks: [1, 9], after: 10 }.hand_over(game.sim);
    }
}
