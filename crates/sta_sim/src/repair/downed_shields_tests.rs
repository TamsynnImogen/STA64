//! What the computer player's retreat test reads while the shield generator is disabled, one scene per cause.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, PathingRules, Profile, RaceBoarding};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use super::downed_shields::{DownedShieldRow, DownedShields};
use crate::command::{Command, CommandKind, Edit, Order, Subsystem};
use crate::nebula::tests::{neb, nebula, run, v};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const OWNER: PlayerId = PlayerId(1);
const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);
const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
/// Inside the scenes' nebula.
const IN: (i32, i32) = (6000, 6000);

/// What takes the shield generator down.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Cause {
    TimedEffect,
    Script,
    Nebula,
    /// A crew transfer, watched on the craft that sends.
    Sending,
    /// The same, watched on the craft that takes the crew in.
    Receiving,
    StockCloak,
    FleetCloak,
}
use Cause::*;

/// The causes that record the shield points, by game.
fn recording(profile: Profile) -> Vec<Cause> {
    let mut causes = vec![Nebula, Sending, Receiving, StockCloak];
    if profile != Profile::Sta2Classic {
        causes.push(FleetCloak);
    }
    causes
}

/// The shields wait `delay` seconds for their return. A craft goes home below half of its measure.
fn content(profile: Profile, delay: i32) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let boarding = RaceBoarding { retreat_strength: Fixed::from_f64(0.5), crew_retreat_ratio: Fixed::ZERO, ..RaceBoarding::default() };
    let pathing = PathingRules { enabled: false, ..Default::default() };
    let rules = fake.rules().clone().with_race_boarding(vec![("fx".into(), boarding)]).with_pathing(pathing);
    let (units, weapons) = crate::specials::fixture::stock_defs();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for mut w in fake.weapons().cloned().chain(weapons) {
        if let Some(cloak) = &mut w.fleet_cloak {
            (cloak.disable_shields, cloak.shield_delay) = (true, sta_core::seconds_to_ticks(f64::from(delay)));
        }
        b = b.weapon(w);
    }
    for mut u in fake.units().cloned().chain(units) {
        if u.odf == "fx_yard" {
            u.repair.repair_facility = Some(true);
        }
        u.transport.shield_delay = Some(Fixed::from_int(delay));
        u.shields.recharge = Fixed::ZERO;
        b = b.unit(u);
    }
    b = b.unit(nebula("fx_still", "craft_speed_coefficient = 1\ndisableShields = 1\n"));
    Arc::new(b.build().unwrap().with_rules(rules))
}

struct Scene {
    sim: Sim,
    craft: EntityId,
    /// The other end of a transfer.
    other: EntityId,
}

/// A lightly damaged craft with `points` of shields, and `cause` just begun. Its seat is a computer's only from
/// [`Scene::goes_home`] on: its low shields would send it off before the cause.
fn scene(profile: Profile, delay: i32, cause: Cause, points: i32) -> Scene {
    let db = content(profile, delay);
    let mut map = MapDef::empty();
    map.bounds = (Vec3 { y: Fixed::from_int(-500), ..v(0, 0) }, Vec3 { y: Fixed::from_int(500), ..v(8000, 8000) });
    map.regions = vec![neb("fx_still", v(IN.0, IN.1), 400)];
    let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let players = vec![seat(1, Control::Ai(String::new())), seat(2, Control::Idle)];
    let mut sim = Sim::from_setup(&GameSetup { seed: 5, map: Arc::new(map), content: Arc::clone(&db), players, options: GameOptions::default() });
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::AiTeam { seat: OWNER, ai: false, lobby: true }));
    sim.spawn_def(db.key("fx_yard").unwrap(), OWNER, v(1000, 1000), AHEAD).unwrap();
    let class = db.key(if cause == FleetCloak { "fx_cloaker_cool" } else { "fx_cloaker_plain" }).unwrap();
    let [craft, other] = [3000, 3150].map(|x| sim.spawn_def(class, OWNER, v(x, 3000), AHEAD).unwrap());
    let u = sim.unit_mut(craft).unwrap();
    u.shields.now[0] = Fixed::from_int(points);
    u.hull[0] = u.hull[1] - Fixed::from_int(20);
    let order = |kind| [Command { player: OWNER, seq: 1, kind: CommandKind::Order(kind) }];
    let transfer = |sim: &mut Sim, from, to| {
        let crew = sim.unit_mut(to).unwrap().crew.as_mut().unwrap();
        crew[0] = crew[1] - Fixed::from_int(30);
        sim.step(&order(Order::Transport { units: vec![from], target: to, attack: false }));
        assert!(sim.transports().target_of(from).is_some(), "{profile:?}");
    };
    match cause {
        TimedEffect => sim.specials.hold_a2_for_test(craft, Subsystem::Shields, sim.clock + 100),
        Script => assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Subsystem(craft, Subsystem::Shields, false))),
        Nebula => {
            sim.unit_mut(craft).unwrap().pos = v(IN.0, IN.1);
            sim.step(&[]);
        }
        Sending => transfer(&mut sim, craft, other),
        Receiving => transfer(&mut sim, other, craft),
        StockCloak | FleetCloak => {
            // Once more, for the update after the engage began.
            sim.step(&order(Order::Cloak { units: vec![craft], on: true }));
            assert!(sim.specials.cloak_state(craft).is_some(), "{profile:?}");
            sim.step(&[]);
        }
    }
    if ![TimedEffect, Script].contains(&cause) {
        assert_eq!(sim.unit(craft).unwrap().shields.now[0], Fixed::ZERO, "{profile:?} {cause:?}: shields down");
    }
    Scene { sim, craft, other }
}

impl Scene {
    fn measure(&self) -> Option<Fixed> {
        self.sim.downed_shield_measure(self.craft)
    }

    /// Whether the idle craft, now a computer's, is on its way to the yard after a few steps.
    fn goes_home(&mut self) -> bool {
        assert!(self.sim.apply_edit(PlayerId::SCRIPT, &Edit::AiTeam { seat: OWNER, ai: true, lobby: true }));
        run(&mut self.sim, 3);
        self.sim.repairs().yard_of(self.craft).is_some()
    }

    /// The cause is over from the next step on.
    fn end(&mut self, cause: Cause) {
        match cause {
            Nebula => self.sim.unit_mut(self.craft).unwrap().pos = v(3000, 3000),
            Sending | Receiving => {
                self.sim.transports.end(self.craft);
                self.sim.transports.end(self.other);
            }
            StockCloak | FleetCloak => {
                let lift = Order::Cloak { units: vec![self.craft], on: false };
                run(&mut self.sim, TICK_HZ);
                self.sim.step(&[Command { player: OWNER, seq: 2, kind: CommandKind::Order(lift) }]);
                // The stock device holds the shields until the decloak has ended.
                while cause == StockCloak && self.sim.specials.cloak_state(self.craft).is_some() {
                    self.sim.step(&[]);
                }
            }
            TimedEffect | Script => unreachable!("not used"),
        }
    }
}

#[test]
fn a_cause_that_records_the_points_keeps_the_craft_out_and_one_that_does_not_sends_it_home() {
    let one = Fixed::ONE;
    for profile in FAMILY {
        for cause in recording(profile) {
            let mut s = scene(profile, 2, cause, 1);
            assert_eq!(s.measure(), Some(one), "{profile:?} {cause:?}");
            assert!(!s.goes_home(), "{profile:?} {cause:?}: one point left, compared in points");
            assert!(scene(profile, 2, cause, 0).goes_home(), "{profile:?} {cause:?}: no shields left");
        }
        for cause in [TimedEffect, Script] {
            let mut s = scene(profile, 2, cause, 150);
            assert_eq!(s.measure(), Some(-one), "{profile:?} {cause:?}");
            assert!(s.goes_home(), "{profile:?} {cause:?}: nothing recorded, whatever the shields were");
        }
    }
}

/// The disable timer runs a second beyond the cause. Shields that return at once leave nothing on record for the rest.
#[test]
fn the_record_is_read_for_a_second_after_the_cause_and_only_while_the_shields_wait() {
    let (points, second) = (Some(Fixed::from_int(40)), TICK_HZ as usize);
    for profile in FAMILY {
        for cause in recording(profile) {
            for (delay, read) in [(2, second), (0, 1)] {
                let mut s = scene(profile, delay, cause, 40);
                s.end(cause);
                let mut seen = Vec::new();
                while let Some(measure) = s.measure() {
                    seen.push(Some(measure));
                    s.sim.step(&[]);
                    assert!(seen.len() < 5 * second, "{profile:?} {cause:?}: the timer never ends");
                }
                let kept = seen.iter().take_while(|&&m| m == points).count();
                // The last tick of the cause may lie on either side of the scene's end of it.
                assert!(kept.abs_diff(read) <= 1, "{profile:?} {cause:?} {delay}: read for {kept} ticks");
                assert!(seen.len().abs_diff(second) <= 1, "{profile:?} {cause:?} {delay}: off for {} ticks", seen.len());
                assert!(seen[kept..].iter().all(|&m| m == Some(-Fixed::ONE)), "{profile:?} {cause:?} {delay}: {seen:?}");
                run(&mut s.sim, 4 * TICK_HZ);
                assert!(s.sim.downed_shields.is_empty(), "{profile:?} {cause:?} {delay}: no record left behind");
            }
        }
    }
}

/// The second pulse and a nebula entered meanwhile find the shields down: the points from before the first stay.
#[test]
fn a_later_cause_keeps_the_first_record() {
    for profile in FAMILY {
        let mut s = scene(profile, 2, Sending, 40);
        run(&mut s.sim, 3 * TICK_HZ);
        assert_eq!(s.measure(), Some(Fixed::from_int(40)), "{profile:?}: later pulses");
        s.sim.unit_mut(s.craft).unwrap().pos = v(IN.0, IN.1);
        run(&mut s.sim, 5 * TICK_HZ);
        assert_eq!(s.measure(), Some(Fixed::from_int(40)), "{profile:?}: a nebula");
        let mut s = scene(profile, 2, Nebula, 40);
        s.sim.specials.hold_a2_for_test(s.craft, Subsystem::Shields, s.sim.clock + 100);
        assert_eq!(s.measure(), Some(Fixed::from_int(40)), "{profile:?}: a timed effect in a nebula");
    }
}

#[test]
fn each_end_of_a_transfer_loses_its_shields_by_its_own_class() {
    for [sender, receiver] in [[true, false], [false, true]] {
        let mut b = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features());
        let base = content(Profile::Sta2Classic, 2);
        for w in base.weapons() {
            b = b.weapon(w.clone());
        }
        for mut u in base.units().cloned() {
            u.transport.disable_shields_on_transport = if u.odf == "fx_cloaker_plain" { sender } else { receiver };
            b = b.unit(u);
        }
        let db = Arc::new(b.build().unwrap().with_rules(base.rules().clone()));
        let seat = PlayerSetup { id: OWNER, team: TeamId(1), race: "fx".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup { seed: 5, map: Arc::new(MapDef::empty()), content: Arc::clone(&db), players: vec![seat], options: GameOptions::default() });
        let [from, to] = [("fx_cloaker_plain", 0), ("fx_cloaker_phase", 150)].map(|(odf, x)| sim.spawn_def(db.key(odf).unwrap(), OWNER, v(x, 0), AHEAD).unwrap());
        sim.unit_mut(to).unwrap().crew.as_mut().unwrap()[0] = Fixed::from_int(30);
        sim.step(&[Command { player: OWNER, seq: 1, kind: CommandKind::Order(Order::Transport { units: vec![from], target: to, attack: false }) }]);
        let down = [from, to].map(|id| sim.unit(id).unwrap().shields.now[0] == Fixed::ZERO);
        assert_eq!(down, [sender, receiver]);
    }
}

#[test]
fn a_record_survives_a_snapshot() {
    for profile in FAMILY {
        for cause in recording(profile) {
            for delay in [0, 2] {
                let mut s = scene(profile, delay, cause, 40);
                s.end(cause);
                run(&mut s.sim, 5);
                let mut loaded = Sim::from_snapshot(&s.sim.snapshot(), s.sim.content.clone()).unwrap();
                assert_eq!(loaded.downed_shields.rows(), s.sim.downed_shields.rows(), "{profile:?} {cause:?}");
                assert_eq!(loaded.downed_shield_measure(s.craft), s.measure(), "{profile:?} {cause:?}");
                assert!(s.measure().is_some(), "{profile:?} {cause:?}: the timer still runs");
                run(&mut loaded, 40);
                run(&mut s.sim, 40);
                assert_eq!(loaded.digest(), s.sim.digest(), "{profile:?} {cause:?}");
            }
        }
    }
}

#[test]
fn the_digest_tells_records_apart() {
    let s = scene(Profile::Fo4, 2, Sending, 40);
    let digest = |edit: &dyn Fn(&mut DownedShieldRow)| {
        let mut sim = Sim::from_snapshot(&s.sim.snapshot(), s.sim.content.clone()).unwrap();
        let mut rows = sim.downed_shields.rows();
        rows.iter_mut().for_each(edit);
        sim.downed_shields = DownedShields::from_rows(rows, &sim.units, sim.clock).unwrap();
        sim.digest()
    };
    let same = digest(&|_| {});
    assert_eq!(same, s.sim.digest());
    let changed = [digest(&|r| r.1 = Fixed::ONE), digest(&|r| r.2 = 7), digest(&|r| r.3 -= 1)];
    assert!(changed.iter().all(|&d| d != same));
}
