//! What the computer player's retreat test and everything that asks for the shield generator's state read while the
//! generator is disabled, one scene per cause.

use std::sync::Arc;

use sta_content::def::{DefRef, FleetSpecial, FleetSpecialKind, Hardpoint, Lookup, UniOrdnanceDef};
use sta_content::stock_special::{Beam, StockSpecial};
use sta_content::{A1SpecialDef, A1SpecialKind, A2Effect, A2SpecialDef, A2Target, ContentDb, MapDef, PathingRules, Profile, RaceBoarding, TransporterRules, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use crate::command::{Command, CommandKind, Edit, Order, Subsystem, Target};
use crate::event::SimEvent;
use crate::nebula::NebulaShields;
use crate::nebula::shields::ShieldReturnRow;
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
    /// A weapon effect that takes the shields down for a time: a stock beam, a stock pulse, a hooks' ordnance row and
    /// the hooks' ram that fails.
    DisruptorBeam,
    DisruptorPulse,
    UniOrdnance,
    FailedRam,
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

/// The timed weapon effects, by game.
fn timed(profile: Profile) -> Vec<Cause> {
    let mut causes = vec![DisruptorBeam, DisruptorPulse];
    if profile != Profile::Sta2Classic {
        causes.extend([UniOrdnance, FailedRam]);
    }
    causes
}

/// The weapon of a timed effect, carried by the class `fx_by_<cause>`.
fn weapon(cause: Cause) -> WeaponDef {
    let mut w = WeaponDef::new(&format!("fx_{cause:?}"), "fx_ray", if cause == FailedRam { WeaponKind::Projectile } else { WeaponKind::Beam });
    w.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    w.base.special = Some(true);
    w.range = Fixed::from_int(400);
    w.shot_speed = Fixed::from_int(1000);
    let special = |effect| A2SpecialDef { effect, target: A2Target::Entity, duration: 10_000, flight: 10_000, max_targets: 1, hit_condition: 0, projectile: false };
    match cause {
        DisruptorBeam => w.a2_special = Some(special(A2Effect::Stock(StockSpecial::Beam { effect: Beam::ShieldDisruptor, drain: Fixed::ZERO, reach: Fixed::ZERO }))),
        DisruptorPulse => w.a1_special = Some(A1SpecialDef {
            duration_ticks: 100, flight_ticks: 90, radius: Fixed::from_int(400), limit: 2, hit_condition: 2, ..A1SpecialDef::new(A1SpecialKind::ShieldDisruptor)
        }),
        UniOrdnance => {
            let one = |value| Lookup { base: Fixed::from_int(value), ..Lookup::default() };
            let shields = |row| if row == 2 { (one(1), one(4)) } else { Default::default() };
            w.uni_ordnance = Some(Box::new(UniOrdnanceDef {
                damage_mode: 0, rolls: 1, effects: std::array::from_fn(shields), drain_rates: [Fixed::ZERO; 4],
                extra_weapon: None, extra_timer_reset: true, boarding_rate: Fixed::ZERO, boarding_subtract: false,
            }));
        }
        FailedRam => {
            let kind = FleetSpecialKind::Ram { probability: Fixed::ZERO };
            w.a2_special = Some(special(A2Effect::FleetOps(FleetSpecial { kind, cost: [Fixed::ZERO; 4], crew_cost: Fixed::ZERO })));
        }
        _ => unreachable!("no weapon"),
    }
    w
}

/// The causes that record the shield points, by game.
fn recording(profile: Profile) -> Vec<Cause> {
    let mut causes = vec![Nebula, Sending, Receiving, StockCloak];
    if profile != Profile::Sta2Classic {
        causes.push(FleetCloak);
    }
    causes
}

/// The shields wait `delay` seconds for their return, whatever took them down. A craft goes home below half of its
/// measure.
fn content(profile: Profile, delay: i32) -> Arc<ContentDb> {
    // Too little to matter, but the countdown to the return runs only for a class that regenerates.
    content_with(profile, delay, delay, Fixed::from_bits(1))
}

/// The two waits, `shieldDelay` and `decloakShieldDelay`, and the points regenerated in a tick.
fn content_with(profile: Profile, delay: i32, cloak_delay: i32, recharge: Fixed) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let boarding = RaceBoarding { retreat_strength: Fixed::from_f64(0.5), crew_retreat_ratio: Fixed::ZERO, ..RaceBoarding::default() };
    let pathing = PathingRules { enabled: false, ..Default::default() };
    let rules = fake.rules().clone().with_race_boarding(vec![("fx".into(), boarding)]).with_pathing(pathing);
    let (units, weapons) = crate::specials::fixture::stock_defs();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for mut w in fake.weapons().cloned().chain(weapons) {
        if let Some(cloak) = &mut w.fleet_cloak {
            (cloak.disable_shields, cloak.shield_delay) = (true, sta_core::seconds_to_ticks(f64::from(cloak_delay)));
        }
        b = b.weapon(w);
    }
    for mut u in fake.units().cloned().chain(units) {
        if u.odf == "fx_yard" {
            u.repair.repair_facility = Some(true);
        }
        u.transport.shield_delay = Some(Fixed::from_int(delay));
        u.system_hit_points = [Fixed::from_int(100); 5];
        u.shields.recharge = recharge;
        b = b.unit(u);
    }
    for cause in [DisruptorBeam, DisruptorPulse, UniOrdnance, FailedRam] {
        let w = weapon(cause);
        let mut u = UnitDef::new(&format!("fx_by_{cause:?}"), "craft");
        u.hull = Fixed::from_int(200);
        u.crew = Fixed::from_int(40);
        u.special_energy_max = Fixed::from_int(200);
        u.hardpoints = vec![Hardpoint { weapon: DefRef::new(&w.odf), node: String::new(), arc: None }];
        b = b.weapon(w).unit(u);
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
    scene_in(content(profile, delay), cause, points)
}

fn scene_in(db: Arc<ContentDb>, cause: Cause, points: i32) -> Scene {
    let profile = db.profile();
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
        DisruptorBeam | DisruptorPulse | UniOrdnance | FailedRam => {
            let by = sim.spawn_def(db.key(&format!("fx_by_{cause:?}")).unwrap(), PlayerId(2), v(3000, 3100), AHEAD).unwrap();
            if cause == UniOrdnance {
                let from = sim.events.len();
                let weapon = db.key(&weapon(cause).odf).unwrap();
                sim.events.push(SimEvent::Hit { target: craft, by, weapon, at: v(3000, 3000), facing: 0, shield: Fixed::ZERO, hull: Fixed::ZERO });
                sim.apply_uni_ordnance(&db, from);
            } else {
                let target = if cause == DisruptorPulse { Target::None } else { Target::Entity(craft) };
                let cast = Order::Special { units: vec![by], slot: 0, target };
                sim.step(&[Command { player: PlayerId(2), seq: 1, kind: CommandKind::Order(cast) }]);
            }
            for _ in 0..300 {
                if sim.specials.shields_held(craft, sim.clock) {
                    break;
                }
                sim.step(&[]);
            }
            assert!(sim.specials.shields_held(craft, sim.clock), "{profile:?} {cause:?}: hit");
        }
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
    if cause != Script && !timed(profile).contains(&cause) {
        assert_eq!(sim.unit(craft).unwrap().shields.now[0], Fixed::ZERO, "{profile:?} {cause:?}: shields down");
    }
    Scene { sim, craft, other }
}

/// Without the hair the scenes' classes regenerate.
fn whole(points: Fixed) -> Fixed {
    Fixed::from_bits(points.to_bits() >> 32 << 32)
}

impl Scene {
    fn measure(&self) -> Option<Fixed> {
        self.sim.downed_shield_measure(self.craft).map(whole)
    }

    /// The craft's live shield points.
    fn live(&self) -> Fixed {
        whole(self.sim.unit(self.craft).unwrap().shields.now[0])
    }

    /// Whether the idle craft, now a computer's, is on its way to the yard after a few steps.
    fn goes_home(&mut self) -> bool {
        // An enemy at hand would keep it busy; what its weapon did runs on.
        let casters: Vec<_> = self.sim.units.iter().filter(|u| u.owner == PlayerId(2)).map(|u| u.id).collect();
        for id in casters {
            assert!(self.sim.apply_edit(PlayerId::SCRIPT, &Edit::Remove(id)));
        }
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
            _ => unreachable!("not used"),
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
        let mut s = scene(profile, 2, Script, 150);
        assert_eq!(s.measure(), Some(-one), "{profile:?}");
        assert!(s.goes_home(), "{profile:?}: a script records nothing, whatever the shields were");
    }
}

/// The hooks record the points again on every tick of a timed effect; stock Armada II does not.
#[test]
fn a_timed_weapon_effect_keeps_the_craft_out_only_under_the_hooks() {
    for profile in FAMILY {
        let stock = profile == Profile::Sta2Classic;
        for cause in timed(profile) {
            let mut s = scene(profile, 2, cause, 40);
            for _ in 0..10 {
                assert_eq!(s.measure(), Some(Fixed::from_int(if stock { -1 } else { 40 })), "{profile:?} {cause:?}");
                s.sim.step(&[]);
            }
            assert_eq!(s.goes_home(), stock, "{profile:?} {cause:?}: 40 points left");
            assert!(scene(profile, 2, cause, 0).goes_home(), "{profile:?} {cause:?}: no shields left");
        }
    }
}

/// With `decloakShieldDelay` 0 or a single tick the hooks' cloak records the points again on every tick.
#[test]
fn a_fleet_operations_cloak_without_a_delay_keeps_the_record() {
    for profile in &FAMILY[1..] {
        let mut s = scene(*profile, 0, FleetCloak, 40);
        for _ in 0..2 * TICK_HZ {
            assert_eq!(s.measure(), Some(Fixed::from_int(40)), "{profile:?}");
            s.sim.step(&[]);
        }
        assert!(!s.goes_home(), "{profile:?}");
    }
}

/// Without a `shieldDelay` the nebula's exit returns the shields at once, and a transfer that starts on that tick
/// records them, not the rest of the nebula's timer.
#[test]
fn a_transfer_on_the_tick_a_nebula_returns_the_shields_records_them() {
    for profile in FAMILY {
        let mut s = scene(profile, 0, Nebula, 40);
        s.end(Nebula);
        s.sim.unit_mut(s.other).unwrap().crew.as_mut().unwrap()[0] = Fixed::from_int(30);
        let transfer = Order::Transport { units: vec![s.craft], target: s.other, attack: false };
        s.sim.step(&[Command { player: OWNER, seq: 9, kind: CommandKind::Order(transfer) }]);
        assert!(s.sim.transports().target_of(s.craft).is_some(), "{profile:?}: the pulse came on the same tick");
        assert_eq!(s.measure(), Some(Fixed::from_int(40)), "{profile:?}");
    }
}

/// Without a `shieldDelay` the craft has its shields back between two pulses of a transfer.
#[test]
fn a_timed_effect_during_a_transfer_without_a_delay_reads_the_returned_points() {
    for profile in &FAMILY[1..] {
        let mut s = scene(*profile, 0, Sending, 40);
        s.sim.step(&[]);
        assert!(s.sim.transports().target_of(s.craft).is_some(), "{profile:?}: still at it");
        assert_eq!(s.live(), Fixed::from_int(40), "{profile:?}");
        s.sim.specials.hold_a2_for_test(s.craft, Subsystem::Shields, s.sim.clock + 100);
        assert_eq!(s.measure(), Some(Fixed::from_int(40)), "{profile:?}");
    }
}

/// The disable timer runs a second beyond the cause, for a Fleet Operations cloak a single step. Shields that return at
/// once leave nothing on record for the rest.
#[test]
fn the_record_is_read_until_the_disable_timer_ends_and_only_while_the_shields_wait() {
    let (points, second) = (Some(Fixed::from_int(40)), TICK_HZ as usize);
    for profile in FAMILY {
        for cause in recording(profile) {
            for delay in [2, 0] {
                let mut s = scene(profile, delay, cause, 40);
                s.end(cause);
                let mut seen = Vec::new();
                while let Some(measure) = s.measure() {
                    seen.push(Some(measure));
                    s.sim.step(&[]);
                    assert!(seen.len() < 5 * second, "{profile:?} {cause:?}: the timer never ends");
                }
                let off = if cause == FleetCloak { 1 } else { second };
                let read = if delay == 0 { 1 } else { off };
                let kept = seen.iter().take_while(|&&m| m == points).count();
                // The last tick of the cause may lie on either side of the scene's end of it.
                assert!(kept.abs_diff(read) <= 1, "{profile:?} {cause:?} {delay}: read for {kept} ticks");
                assert!(seen.len().abs_diff(off) <= 1, "{profile:?} {cause:?} {delay}: off for {} ticks", seen.len());
                assert!(seen[kept..].iter().all(|&m| m == Some(-Fixed::ONE)), "{profile:?} {cause:?} {delay}: {seen:?}");
                run(&mut s.sim, 4 * TICK_HZ);
                assert!(s.sim.nebula_shields.is_empty(), "{profile:?} {cause:?} {delay}: no record left behind");
            }
        }
    }
}

/// A crew transfer gives both ends back the points they had, whatever they were: a second after the last pulse and
/// `shieldDelay` later, a player's ship like a computer's. One tick of the wait runs at every later pulse.
#[test]
fn a_transfer_returns_the_points_both_ends_had() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for computer in [false, true] {
            for cause in [Sending, Receiving] {
                for (pulses, delay) in [(1u32, 2u32), (4, 2), (1, 0)] {
                    let mut s = scene(profile, delay as i32, cause, 40);
                    assert!(s.sim.apply_edit(PlayerId::SCRIPT, &Edit::AiTeam { seat: OWNER, ai: computer, lobby: true }));
                    run(&mut s.sim, (pulses - 1) * TICK_HZ);
                    s.end(cause);
                    let wait = if delay == 0 { 1 } else { (1 + delay) * TICK_HZ - (pulses - 1) };
                    for ticks in 1..=wait {
                        assert_eq!(s.sim.unit(s.craft).unwrap().shields.now[0], Fixed::ZERO, "{profile:?} {cause:?} {pulses} {delay}: {ticks}");
                        s.sim.step(&[]);
                    }
                    assert_eq!(s.live(), Fixed::from_int(40), "{profile:?} {cause:?} {pulses} {delay}");
                }
            }
        }
    }
}

/// What the interval of the pulses does to the countdown follows from the order of the timers: it runs for the time
/// between two pulses beyond the second the generator stays off, and not at all where the next pulse comes sooner.
#[test]
fn the_countdown_runs_only_between_pulses_a_second_or_more_apart() {
    for (interval, counted) in [(20u32, 0u32), (30, 1), (40, 11)] {
        let mut s = scene(Profile::Fo4, 2, Script, 40);
        let base = s.sim.content.clone().unwrap();
        let mut b = ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features());
        for w in base.weapons() {
            b = b.weapon(w.clone());
        }
        for u in base.units() {
            b = b.unit(u.clone());
        }
        let pulses = TransporterRules { delay: Fixed::from_int(interval as i32) / Fixed::from_int(TICK_HZ as i32), ..base.rules().transporter() };
        s.sim.content = Some(Arc::new(b.build().unwrap().with_rules(base.rules().clone().with_transporter(pulses))));
        assert!(s.sim.apply_edit(PlayerId::SCRIPT, &Edit::Subsystem(s.craft, Subsystem::Shields, true)));
        s.sim.unit_mut(s.other).unwrap().crew.as_mut().unwrap()[0] = Fixed::from_int(10);
        let transfer = Order::Transport { units: vec![s.craft], target: s.other, attack: false };
        s.sim.step(&[Command { player: OWNER, seq: 1, kind: CommandKind::Order(transfer) }]);
        run(&mut s.sim, 3 * interval);
        s.end(Sending);
        let wait = (1..200).find(|_| { s.sim.step(&[]); s.live() > Fixed::ZERO });
        assert_eq!(wait, Some(3 * TICK_HZ - 3 * counted), "{interval}");
    }
}

/// A class that does not regenerate shields never gets them back: its countdown stands still.
#[test]
fn a_transfer_without_a_shield_rate_returns_nothing_unless_the_delay_is_zero() {
    for (delay, back) in [(2, false), (0, true)] {
        let mut s = scene(Profile::Sta2Classic, delay, Sending, 40);
        let base = s.sim.content.clone().unwrap();
        let mut b = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features());
        for w in base.weapons() {
            b = b.weapon(w.clone());
        }
        for mut u in base.units().cloned() {
            u.shields.recharge = Fixed::ZERO;
            b = b.unit(u);
        }
        s.sim.content = Some(Arc::new(b.build().unwrap().with_rules(base.rules().clone())));
        s.end(Sending);
        run(&mut s.sim, 10 * TICK_HZ);
        assert_eq!(s.sim.unit(s.craft).unwrap().shields.now[0] > Fixed::ZERO, back, "{delay}");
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
                assert_eq!(loaded.downed_shield_measure(s.craft), s.sim.downed_shield_measure(s.craft), "{profile:?} {cause:?}");
                assert_eq!(s.measure().is_some(), cause != FleetCloak, "{profile:?} {cause:?}: the timer still runs");
                assert_eq!(loaded.nebula_shields, s.sim.nebula_shields, "{profile:?} {cause:?}");
                run(&mut loaded, 40);
                run(&mut s.sim, 40);
                assert_eq!(loaded.digest(), s.sim.digest(), "{profile:?} {cause:?}");
            }
        }
    }
}

#[test]
fn the_digest_tells_records_apart() {
    let copy = |s: &Scene| Sim::from_snapshot(&s.sim.snapshot(), s.sim.content.clone()).unwrap();
    let s = scene(Profile::Fo4, 2, Sending, 40);
    let digest = |edit: &dyn Fn(&mut ShieldReturnRow)| {
        let mut sim = copy(&s);
        let mut rec = sim.nebula_shields.to_rec();
        rec.rows.iter_mut().for_each(edit);
        sim.nebula_shields = NebulaShields::from_rec(rec, sim.clock, |_| true).unwrap();
        sim.digest()
    };
    assert_eq!(digest(&|_| {}), s.sim.digest());
    let changed = [digest(&|r| r.1 = None), digest(&|r| r.1 = Some([1; 4])), digest(&|r| r.2 += 1), digest(&|r| r.3 -= 1), digest(&|r| r.4 = false)];
    assert_eq!(changed.map(|d| d != s.sim.digest()), [true; 5]);
}

/// Runs until the shields are back: the ticks it took, at most `limit`.
fn until_back(s: &mut Scene, limit: u32) -> Option<u32> {
    (1..=limit).find(|_| { s.sim.step(&[]); s.live() > Fixed::ZERO })
}

fn lift(s: &mut Scene) {
    s.sim.step(&[Command { player: OWNER, seq: 2, kind: CommandKind::Order(Order::Cloak { units: vec![s.craft], on: false }) }]);
}

/// A Fleet Operations cloak that lifts gives the points back that the craft had, a player's or a computer's. Its
/// countdown runs under the cloak and starts again each time it ends, so only the rest of it is left.
#[test]
fn a_fleet_operations_cloak_returns_the_points_when_the_countdown_it_runs_ends() {
    let delay = 2 * TICK_HZ;
    for profile in &FAMILY[1..] {
        for computer in [false, true] {
            for under in [TICK_HZ, delay - 5, delay + 3, 3 * delay] {
                // The class's own `shieldDelay` has no part in it.
                let mut s = scene_in(content_with(*profile, 9, 2, Fixed::from_bits(1)), FleetCloak, 40);
                assert!(s.sim.apply_edit(PlayerId::SCRIPT, &Edit::AiTeam { seat: OWNER, ai: computer, lobby: true }));
                for tick in 0..under {
                    s.sim.step(&[]);
                    assert_eq!(s.sim.unit(s.craft).unwrap().shields.now[0], Fixed::ZERO, "{profile:?} {under} {tick}: under the cloak");
                    assert_eq!(s.measure(), Some(Fixed::from_int(40)), "{profile:?} {under} {tick}: on record");
                }
                let left = s.sim.nebula_shields.to_rec().rows[0].2 as u32;
                lift(&mut s);
                assert_eq!(s.live(), Fixed::ZERO, "{profile:?} {under}");
                assert_eq!(until_back(&mut s, 4 * delay), Some(left), "{profile:?} {under}: the rest of the countdown");
                assert_eq!(s.live(), Fixed::from_int(40), "{profile:?} {computer} {under}: the points it had");
                // The countdown takes `delay` ticks and the tick of the return starts the next one.
                let ran = (under + 2) % (delay + 1);
                assert!((delay - left).abs_diff(ran) <= 2, "{profile:?} {under}: {left} left");
            }
        }
    }
}

/// Without a `decloakShieldDelay` the points are back for a moment on every tick and recharge under the cloak; with one
/// they gain a tick's recharge each time the countdown ends.
#[test]
fn the_recorded_points_recharge_under_a_fleet_operations_cloak() {
    for profile in &FAMILY[1..] {
        let mut s = scene_in(content_with(*profile, 9, 0, Fixed::ONE), FleetCloak, 40);
        let before = s.measure().unwrap();
        run(&mut s.sim, 20);
        assert_eq!(s.measure(), Some(before + Fixed::from_int(20)), "{profile:?}");
        assert_eq!(s.live(), Fixed::ZERO, "{profile:?}: the shields are down all the same");
        lift(&mut s);
        assert_eq!(s.live(), before + Fixed::from_int(21), "{profile:?}: back as soon as the cloak lifts");
        let mut s = scene_in(content_with(*profile, 9, 1, Fixed::ONE), FleetCloak, 40);
        let before = s.measure().unwrap();
        run(&mut s.sim, 2 * (TICK_HZ + 1));
        assert_eq!(s.measure(), Some(before + Fixed::from_int(2)), "{profile:?}: two countdowns");
    }
}

/// A hit on the empty shields sets the countdown to the class's `shieldDelay`, not to the cloak's; a generator that is
/// damaged stops it.
#[test]
fn a_hit_under_a_fleet_operations_cloak_starts_the_class_delay() {
    for profile in &FAMILY[1..] {
        let mut s = scene_in(content_with(*profile, 5, 1, Fixed::from_bits(1)), FleetCloak, 40);
        run(&mut s.sim, TICK_HZ);
        crate::nebula::shield_tests::hit(&mut s.sim, s.craft, 1);
        lift(&mut s);
        let wait = until_back(&mut s, 10 * TICK_HZ).expect("back");
        assert!(wait.abs_diff(5 * TICK_HZ) <= 2, "{profile:?}: {wait}");
        assert_eq!(s.live(), Fixed::from_int(40), "{profile:?}");
        let mut s = scene_in(content_with(*profile, 5, 1, Fixed::from_bits(1)), FleetCloak, 40);
        assert!(s.sim.apply_edit(PlayerId::SCRIPT, &Edit::Subsystem(s.craft, Subsystem::Shields, false)));
        run(&mut s.sim, TICK_HZ);
        lift(&mut s);
        assert_eq!(until_back(&mut s, 10 * TICK_HZ), None, "{profile:?}: the generator is off");
    }
}

/// A shield-disabling nebula keeps the generator off, so the cloak's countdown stands still inside it.
#[test]
fn a_nebula_stops_the_countdown_of_a_fleet_operations_cloak() {
    for profile in &FAMILY[1..] {
        let mut s = scene_in(content_with(*profile, 5, 2, Fixed::from_bits(1)), FleetCloak, 40);
        s.sim.unit_mut(s.craft).unwrap().pos = v(IN.0, IN.1);
        run(&mut s.sim, 2);
        let left = |s: &Scene| s.sim.nebula_shields.to_rec().rows[0].2;
        let before = left(&s);
        run(&mut s.sim, 3 * TICK_HZ);
        assert_eq!(left(&s), before, "{profile:?}");
        assert_eq!(s.measure(), Some(Fixed::from_int(40)), "{profile:?}: the first record");
    }
}

impl Scene {
    /// The shield generator as the panel, the model and the scripts see it: online (the first two), and disabled for a
    /// time (the yellow icon, the scripts); and whether it weighs in a hit's location roll at zero hit points.
    fn generator(&self) -> ([bool; 2], bool, bool) {
        let n = crate::combat::damage::system(Subsystem::Shields);
        let view = self.sim.view();
        let shown = view.appearance.systems(self.craft).unwrap()[n].unwrap().enabled;
        let held = view.attrs.held_systems.iter().any(|&(id, bits)| id == self.craft && bits & (1 << n) != 0);
        let db = self.sim.content.as_deref().unwrap();
        let weighs = crate::combat::casualty::zero_weighs(db, Some(self.sim.system_holds()), self.craft) & (1 << n) != 0;
        ([self.sim.subsystem_state(self.craft, Subsystem::Shields).unwrap().0, shown], held, weighs)
    }

    /// Whether the view shows `sub` of the craft under repair.
    fn shown_mending(&self, sub: Subsystem) -> bool {
        self.sim.view().attrs.mending_systems.iter().any(|&(id, bits)| id == self.craft && bits & (1 << crate::combat::damage::system(sub)) != 0)
    }

    fn damage(&self) -> Fixed {
        self.sim.subsystem_state(self.craft, Subsystem::Shields).unwrap().1
    }

    /// What a yard's or repair ship's tick takes off the generator's damage now.
    fn repaired_from_outside(&mut self) -> Fixed {
        let db = self.sim.content.clone().unwrap();
        let before = self.damage();
        self.sim.repair_systems_and_hull(&db, self.craft, Fixed::ONE);
        before - self.damage()
    }
}

const OFF: ([bool; 2], bool, bool) = ([false; 2], true, false);
const ON: ([bool; 2], bool, bool) = ([true; 2], false, true);

/// Whatever took the shields down, everything that asks finds the generator off and disabled until its timer ends, and
/// on after it, though the shields still wait.
#[test]
fn every_place_finds_the_generator_off_while_a_cause_holds_it() {
    for profile in FAMILY {
        for cause in recording(profile) {
            let mut s = scene(profile, 5, cause, 40);
            for _ in 0..10 {
                assert_eq!(s.generator(), OFF, "{profile:?} {cause:?}");
                s.sim.step(&[]);
            }
            s.end(cause);
            run(&mut s.sim, if cause == FleetCloak { 2 } else { TICK_HZ + 1 });
            assert_eq!((s.generator(), s.live()), (ON, Fixed::ZERO), "{profile:?} {cause:?}: over");
        }
    }
}

/// A damaged generator stays off after the timer, until it is whole, but no longer counts as disabled.
#[test]
fn a_damaged_generator_is_off_but_not_disabled_after_the_timer() {
    for profile in FAMILY {
        for cause in recording(profile) {
            let mut s = scene(profile, 2, cause, 40);
            assert!(s.sim.edit_subsystem_damage(s.craft, Subsystem::Shields, Fixed::from_int(3)));
            s.end(cause);
            run(&mut s.sim, if cause == FleetCloak { 2 } else { TICK_HZ + 1 });
            assert_eq!(s.generator(), ([false; 2], false, false), "{profile:?} {cause:?}");
            run(&mut s.sim, 4 * TICK_HZ);
            assert_eq!(s.generator(), ON, "{profile:?} {cause:?}: whole");
        }
    }
}

/// While the timer runs the craft does not mend its generator: not at all in a nebula and under a stock cloak, one step
/// for every pulse of a transfer, and all the time under a Fleet Operations cloak, whose timer is over at that moment.
/// A yard or a repair ship finds every timer running.
#[test]
fn the_generator_mends_only_while_its_timer_does_not_run() {
    let ticks = 3 * TICK_HZ;
    for profile in FAMILY {
        for cause in recording(profile) {
            let mut s = scene(profile, 2, cause, 40);
            assert!(s.sim.edit_subsystem_damage(s.craft, Subsystem::Shields, Fixed::from_int(50)));
            assert!(s.sim.edit_subsystem_damage(s.craft, Subsystem::Sensors, Fixed::from_int(50)));
            let mut shown = 0;
            for _ in 0..ticks {
                s.sim.step(&[]);
                shown += u32::from(s.shown_mending(Subsystem::Shields));
                assert!(s.shown_mending(Subsystem::Sensors), "{profile:?} {cause:?}: the view shows the others mending");
            }
            let sensors = s.sim.subsystem_state(s.craft, Subsystem::Sensors).unwrap().1;
            let step = (Fixed::from_int(50) - sensors) / Fixed::from_int(ticks as i32);
            assert!(step > Fixed::ZERO, "{profile:?} {cause:?}: the other systems mend");
            let mended = ((Fixed::from_int(50) - s.damage()) / step + Fixed::from_f64(0.5)).to_f32() as u32;
            let expected = match cause {
                Nebula | StockCloak => 0,
                Sending | Receiving => 3,
                _ => ticks,
            };
            assert_eq!(mended, expected, "{profile:?} {cause:?}");
            assert_eq!(shown, expected, "{profile:?} {cause:?}: the view shows it on the same steps");
            assert_eq!(s.repaired_from_outside(), Fixed::ZERO, "{profile:?} {cause:?}: no help from outside");
            s.end(cause);
            run(&mut s.sim, if cause == FleetCloak { 2 } else { TICK_HZ + 1 });
            assert!(s.repaired_from_outside() > Fixed::ZERO, "{profile:?} {cause:?}: over");
        }
    }
}

/// A weapon effect that has the generator off for a time holds its repair, whether a hit only damaged or destroyed it:
/// the view shows no crew at work on it (the client drew sparks on a destroyed one).
#[test]
fn the_view_shows_no_repair_of_a_generator_a_weapon_effect_holds_destroyed_or_not() {
    for profile in FAMILY {
        for cause in timed(profile) {
            for destroyed in [false, true] {
                let mut s = scene(profile, 5, cause, 40);
                assert!(s.sim.edit_subsystem_damage(s.craft, Subsystem::Shields, Fixed::from_int(50)));
                assert!(s.sim.edit_subsystem_damage(s.craft, Subsystem::Sensors, Fixed::from_int(50)));
                if destroyed {
                    s.sim.subsystems.set_destroyed_for_test(s.craft, crate::combat::damage::system(Subsystem::Shields));
                }
                s.sim.step(&[]);
                assert!(s.sim.specials.shields_held(s.craft, s.sim.clock), "{profile:?} {cause:?}");
                assert_eq!([Subsystem::Shields, Subsystem::Sensors].map(|sub| s.shown_mending(sub)), [false, true], "{profile:?} {cause:?} {destroyed}");
            }
        }
    }
}
