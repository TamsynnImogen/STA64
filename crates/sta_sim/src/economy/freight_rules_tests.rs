//! The per-game freighter and economy rules of `freight_rules`. Invented numbers only.

use super::tests::{game_with_content, spawn, v};
use super::*;
use crate::command::{Command, CommandKind, Edit, Order};
use crate::world::NEUTRAL;
use crate::{Sim, WorldSource};
use sta_content::resources::{BIOMATTER, DILITHIUM, LATINUM};
use sta_content::{DestroyedCost, LatinumFreighter, Profile, SelfDestructBlast, UnitDef};

/// The fake content under `profile`, each unit passed through `edit`.
fn db(profile: Profile, edit: impl Fn(&mut UnitDef)) -> ContentDb {
    db_dying(profile, false, edit)
}

/// [`db`] with the `dying_phase` switch as given.
fn db_dying(profile: Profile, dying: bool, edit: impl Fn(&mut UnitDef)) -> ContentDb {
    let base = sta_content::fake::db();
    let mut features = base.features().clone();
    features.dying_phase = dying;
    let mut builder = ContentDb::builder().profile(profile).features(features);
    for weapon in base.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    for unit in base.units() {
        let mut unit = unit.clone();
        edit(&mut unit);
        builder = builder.unit(unit);
    }
    builder.build().unwrap()
}

fn latinum(speed_fraction: f64, explosion_units: f64) -> LatinumFreighter {
    LatinumFreighter {
        explosion_units: Fixed::from_f64(explosion_units),
        speed_fraction: Fixed::from_f64(speed_fraction),
        stop_resumes_mining: false,
    }
}

fn load(sim: &mut Sim, id: EntityId, res: usize, cargo: i32) {
    sim.economy.miners.insert(id, Miner {
        node: EntityId::NONE,
        res: res as u8,
        cargo: Fixed::from_int(cargo),
        unloaded: Fixed::ZERO,
        phase: Phase::Idle,
    });
}

fn caps(sim: &Sim) -> Vec<(EntityId, (Fixed, Fixed))> {
    let mut caps = Vec::new();
    sim.economy.merge_latinum_speed_caps(sim.content().unwrap(), &sim.units, &mut caps);
    caps
}

fn near(a: Fixed, b: Fixed) -> bool {
    (a - b).abs() < Fixed::from_f64(0.001)
}

#[test]
fn a_freighter_carrying_latinum_is_slowed_by_its_load() {
    let mut sim = game_with_content(db(Profile::Sta2Classic, |u| {
        if u.odf == "fx_miner" {
            u.max_latinum = Some(Fixed::from_int(100));
            u.latinum_freighter = Some(latinum(0.6, 3.0));
        }
    }));
    let miner = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
    let max = sim.unit(miner).unwrap().stats.max_speed;
    assert!(caps(&sim).is_empty(), "an empty hold is not slowed");
    // Half a hold at 0.6: 1 + (0.6 - 1) x 0.5 = 0.8 of the speed.
    load(&mut sim, miner, LATINUM, 50);
    let got = caps(&sim);
    assert_eq!(got.len(), 1);
    assert!(near(got[0].1.0, max * Fixed::from_f64(0.8)), "{got:?}");
    // The cap bounds warp too: a laden freighter cannot enter warp, and one in warp drops out.
    assert!(got[0].1.1 <= got[0].1.0);
    assert!(!crate::movement::approach::ceiling_allows_warp(sim.unit(miner).unwrap().stats.max_speed, Some(got[0].1)));
    // Other cargo is not.
    load(&mut sim, miner, DILITHIUM, 50);
    assert!(caps(&sim).is_empty());
    // A lower nebula cap stays.
    load(&mut sim, miner, LATINUM, 100);
    let mut lower = vec![(miner, (max * Fixed::from_f64(0.1), Fixed::ZERO))];
    sim.economy.merge_latinum_speed_caps(sim.content().unwrap(), &sim.units, &mut lower);
    assert_eq!(lower[0].1.0, max * Fixed::from_f64(0.1));
}

#[test]
fn a_neutral_fraction_and_armada_one_leave_the_speed() {
    let mut sim = game_with_content(db(Profile::Sta2Classic, |u| {
        if u.odf == "fx_miner" {
            u.latinum_freighter = Some(latinum(1.0, 0.0));
        }
    }));
    let miner = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
    load(&mut sim, miner, LATINUM, 50);
    assert!(caps(&sim).is_empty());
    // Armada I has no latinum rule: the content leaves `latinum_freighter` unset.
    let mut sim = game_with_content(db(Profile::Sta1Classic, |_| {}));
    let miner = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
    load(&mut sim, miner, LATINUM, 50);
    assert!(caps(&sim).is_empty());
}

fn blast_hits(units: f64, res: usize) -> usize {
    let mut sim = game_with_content(db(Profile::Sta2Classic, |u| {
        if u.odf == "fx_miner" {
            u.latinum_freighter = Some(latinum(1.0, units));
            u.self_destruct_blast = Some(SelfDestructBlast {
                damage: Fixed::from_int(100),
                radius_factor: Fixed::ONE,
                rate: Fixed::from_int(400),
                variance: Fixed::ZERO,
                crew_loss: Default::default(), rows: None,
            });
        }
    }));
    let miner = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
    let victim = spawn(&mut sim, "fx_miner", PlayerId(1), v(40, 0));
    load(&mut sim, miner, res, 50);
    let mut hits = 0;
    let kill = Command { player: PlayerId::BENCH, seq: 9, kind: CommandKind::Edit(Edit::Kill(miner)) };
    for t in 0..60 {
        let out = sim.step(if t == 0 { std::slice::from_ref(&kill) } else { &[] });
        hits += out.events.iter().filter(|e| matches!(e, SimEvent::Hit { target, by, .. } if target == &victim && *by == EntityId::NONE)).count();
    }
    hits
}

#[test]
fn a_freighter_dying_with_latinum_explodes_over_its_load() {
    // 50 latinum x 2 = radius 100 reaches the craft 40 away.
    assert!(blast_hits(2.0, LATINUM) > 0);
    // No latinum, or a zero factor: no blast.
    assert_eq!(blast_hits(2.0, DILITHIUM), 0);
    assert_eq!(blast_hits(0.0, LATINUM), 0);
}

/// A save taken while a latinum freighter's blast is still growing loads: that blast has no
/// weapon, only the freighter's own self-destruct explosion rule.
#[test]
fn a_save_during_a_latinum_blast_loads() {
    let mut sim = game_with_content(db(Profile::Sta2Classic, |u| {
        if u.odf == "fx_miner" {
            u.latinum_freighter = Some(latinum(1.0, 2.0));
            u.self_destruct_blast = Some(SelfDestructBlast {
                damage: Fixed::from_int(100),
                radius_factor: Fixed::ONE,
                rate: Fixed::from_int(400),
                variance: Fixed::ZERO,
                crew_loss: Default::default(), rows: None,
            });
        }
    }));
    let miner = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
    spawn(&mut sim, "fx_miner", PlayerId(1), v(40, 0));
    load(&mut sim, miner, LATINUM, 50);
    let kill = Command { player: PlayerId::BENCH, seq: 9, kind: CommandKind::Edit(Edit::Kill(miner)) };
    sim.step(std::slice::from_ref(&kill));
    assert!(sim.specials.a2.growing_blasts() > 0, "the blast is still growing");
    let mut restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    for _ in 0..30 {
        assert_eq!(sim.step(&[]).view.digest, restored.step(&[]).view.digest);
    }
}

/// A freighter whose self-destruct countdown runs out with latinum aboard makes one blast, the latinum one, in
/// place of the self-destruct's (Armada II family).
#[test]
fn a_self_destruct_with_latinum_aboard_makes_the_latinum_blast_alone() {
    use sta_content::{A2Effect, A2SpecialDef, A2Target, DefRef, Hardpoint, WeaponDef, WeaponKind};
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let base = db_dying(profile, true, |u| if u.odf == "fx_miner" {
            u.latinum_freighter = Some(latinum(1.0, 2.0));
            u.self_destruct_blast = Some(SelfDestructBlast {
                damage: Fixed::from_int(100), radius_factor: Fixed::ONE, rate: Fixed::from_int(100),
                variance: Fixed::ZERO, crew_loss: Default::default(), rows: None,
            });
        });
        let mut destruct = WeaponDef::new("fx_destruct", "selfdestruct", WeaponKind::Beam);
        destruct.base.special = Some(true);
        destruct.initial_shot_delay_modifier = Some(Fixed::ZERO);
        destruct.a2_special = Some(A2SpecialDef {
            effect: A2Effect::SelfDestruct(Fixed::from_int(10)), target: A2Target::Immediate, duration: 5, flight: 0,
            max_targets: 1, hit_condition: 0, projectile: false,
        });
        let mut builder = ContentDb::builder().profile(profile).features(base.features().clone()).weapon(destruct);
        for weapon in base.weapons() {
            builder = builder.weapon(weapon.clone());
        }
        for unit in base.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_miner" {
                unit.hardpoints = vec![Hardpoint { weapon: DefRef::new("fx_destruct"), node: "hp01".into(), arc: None }];
            }
            builder = builder.unit(unit);
        }
        let mut sim = game_with_content(builder.build().unwrap());
        let miner = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
        // Outside the self-destruct's radius of 10, inside the load's of 100.
        let victim = spawn(&mut sim, "fx_miner", PlayerId(1), v(40, 0));
        load(&mut sim, miner, LATINUM, 50);
        let order = Order::Special { units: vec![miner], slot: 0, target: crate::command::Target::None };
        sim.step(&[Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(order) }]);
        for _ in 0..300 {
            if sim.unit(miner).is_none() {
                break;
            }
            sim.step(&[]);
        }
        assert!(sim.unit(miner).is_none(), "{profile:?}: the countdown ends it");
        assert_eq!(sim.specials.a2.growing_blasts(), 1, "{profile:?}");
        let hit = (0..30).any(|_| sim.step(&[]).events.iter()
            .any(|e| matches!(e, SimEvent::Hit { target, by, .. } if *target == victim && *by == EntityId::NONE)));
        assert!(hit, "{profile:?}: the blast is the load's");
    }
}

#[test]
fn a_station_conversion_rate_banks_biomatter() {
    let run = |rate: Option<f64>| {
        let mut sim = game_with_content(db(Profile::Sta2Classic, |u| {
            if u.odf == "fx_station" {
                u.freight_conversion = rate.map(|r| [Fixed::from_f64(r), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]);
            }
        }));
        let owner = PlayerId(0);
        let miner = spawn(&mut sim, "fx_miner", owner, v(0, 0));
        spawn(&mut sim, "fx_station", owner, v(0, 0));
        spawn(&mut sim, "fx_moon", NEUTRAL, v(100, 0));
        sim.economy.set_stock(owner, [Fixed::ZERO; RESOURCES]);
        let order = Order::Mine { units: vec![miner], node: EntityId::NONE };
        let mut delivered = Fixed::ZERO;
        for t in 0..900 {
            let cmds = [Command { player: owner, seq: 1, kind: CommandKind::Order(order.clone()) }];
            let out = sim.step(if t == 0 { &cmds } else { &[] });
            for e in &out.events {
                if let SimEvent::Delivered { amount, .. } = e {
                    delivered = delivered + *amount;
                }
            }
        }
        let stock = sim.economy.stock_of(owner);
        (delivered, stock[DILITHIUM], stock[BIOMATTER])
    };
    let (delivered, dilithium, biomatter) = run(None);
    assert!(delivered > Fixed::ZERO);
    assert_eq!((dilithium, biomatter), (delivered, Fixed::ZERO));
    let (delivered, dilithium, biomatter) = run(Some(0.25));
    assert!(delivered > Fixed::ZERO);
    assert_eq!(dilithium, Fixed::ZERO);
    assert!(near(biomatter, delivered / Fixed::from_int(4)), "{biomatter:?} of {delivered:?}");
}

fn destroyed(profile: Profile, cost: [i32; 4], crew: i32, start: [i32; 4]) -> ([Fixed; RESOURCES], Option<Fixed>) {
    let mut sim = game_with_content(db(profile, |u| {
        if u.odf == "fx_miner" {
            u.destroyed_cost = Some(DestroyedCost { resources: cost.map(Fixed::from_int), crew: Fixed::from_int(crew) });
        }
    }));
    let owner = PlayerId(0);
    let miner = spawn(&mut sim, "fx_miner", owner, v(0, 0));
    sim.economy.set_stock(owner, start.map(Fixed::from_int));
    sim.economy.set_personnel(owner, Some(Fixed::from_int(10)), None);
    sim.step(&[Command { player: PlayerId::BENCH, seq: 9, kind: CommandKind::Edit(Edit::Damage(miner, Fixed::from_int(100_000))) }]);
    assert!(sim.unit(miner).is_none());
    let stock = sim.economy.stock_of(owner);
    ([stock[0], stock[1], stock[2], stock[3]], sim.economy.crew_of(owner))
}

#[test]
fn a_destroyed_unit_charges_its_owner_never_below_zero() {
    let start = [100, 0, 100, 10];
    let (base_stock, base_crew) = destroyed(Profile::Fo3, [0; 4], 0, start);
    // Dilithium refunded, metal and biomatter deducted (biomatter floors at zero), crew deducted.
    let (stock, crew) = destroyed(Profile::Fo3, [-40, 0, 25, 30], 4, start);
    let d = [40, 0, -25, -10].map(Fixed::from_int);
    assert_eq!(stock, std::array::from_fn(|i| base_stock[i] + d[i]));
    assert_eq!(crew, base_crew.map(|c| c - Fixed::from_int(4)));
    // A negative crew cost refunds.
    let (_, crew) = destroyed(Profile::Fo4, [0; 4], -5, [0; 4]);
    assert_eq!(crew, base_crew.map(|c| c + Fixed::from_int(5)));
}

#[test]
fn a_scripted_removal_charges_nothing() {
    let mut sim = game_with_content(db(Profile::FleetOps4, |u| {
        if u.odf == "fx_miner" {
            u.destroyed_cost = Some(DestroyedCost { resources: [Fixed::from_int(50), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO], crew: Fixed::ZERO });
        }
    }));
    let owner = PlayerId(0);
    let miner = spawn(&mut sim, "fx_miner", owner, v(0, 0));
    sim.economy.set_stock(owner, [Fixed::from_int(100), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]);
    sim.step(&[Command { player: PlayerId::BENCH, seq: 9, kind: CommandKind::Edit(Edit::Remove(miner)) }]);
    assert!(sim.unit(miner).is_none());
    assert_eq!(sim.economy.stock_of(owner)[DILITHIUM], Fixed::from_int(100));
}

/// A script's explode call and its hull write to zero destroy the unit without charging its
/// destroyed cost: the original's script explode never reaches the routine that charges it, and
/// the hull write only sets the value (read from the executables, static).
#[test]
fn a_script_explode_or_hull_write_charges_nothing() {
    let edits: [fn(EntityId) -> Edit; 2] = [Edit::Kill, |id| Edit::Hull(id, Fixed::ZERO)];
    for edit in edits {
        let mut sim = game_with_content(db(Profile::FleetOps4, |u| {
            if u.odf == "fx_miner" {
                u.destroyed_cost = Some(DestroyedCost { resources: [Fixed::from_int(50), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO], crew: Fixed::ZERO });
            }
        }));
        let owner = PlayerId(0);
        let miner = spawn(&mut sim, "fx_miner", owner, v(0, 0));
        sim.economy.set_stock(owner, [Fixed::from_int(100), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]);
        let out = sim.step(&[Command { player: PlayerId::SCRIPT, seq: 9, kind: CommandKind::Edit(edit(miner)) }]);
        assert!(sim.unit(miner).is_none(), "{:?}", edit(miner));
        assert!(out.events.iter().any(|e| matches!(e, SimEvent::Destroyed { id, .. } if *id == miner)), "it still explodes");
        assert_eq!(sim.economy.stock_of(owner)[DILITHIUM], Fixed::from_int(100), "{:?}", edit(miner));
    }
}

fn stop_then_mining(profile: Profile, ai_owner: bool) -> bool {
    let mut sim = game_with_content(db(profile, |u| {
        if u.odf == "fx_miner" {
            u.latinum_freighter = Some(LatinumFreighter { stop_resumes_mining: true, ..latinum(1.0, 0.0) });
        }
    }));
    if ai_owner {
        sim.ai_seats = vec![PlayerId(0)];
    }
    let owner = PlayerId(0);
    let miner = spawn(&mut sim, "fx_miner", owner, v(0, 0));
    spawn(&mut sim, "fx_moon", NEUTRAL, v(300, 0));
    sim.step(&[Command { player: owner, seq: 1, kind: CommandKind::Order(Order::Stop { units: vec![miner] }) }]);
    sim.economy.is_mining(miner)
}

#[test]
fn a_roots_marker_freighter_goes_back_to_mining_when_stopped() {
    assert!(stop_then_mining(Profile::Fo4, false));
    // Only the Roots engine has the rule; a computer player's freighter stops.
    assert!(!stop_then_mining(Profile::FleetOps4, false));
    assert!(!stop_then_mining(Profile::Fo3, false));
    assert!(!stop_then_mining(Profile::Fo4, true));
}

/// A marked freighter of `profile` (a computer player's when `ai_owner`) next to a moon, moved a
/// short way and left alone: whether it is mining once the move has ended, and whether it was
/// mining on its own before the move.
fn idle_then_mining(profile: Profile, ai_owner: bool) -> (bool, bool) {
    idle_then_mining_as(profile, if ai_owner { Seat::Ai } else { Seat::Human })
}

/// Who runs the freighter's seat in [`idle_then_mining_as`].
#[derive(Clone, Copy, Debug)]
enum Seat {
    Human,
    /// A skirmish computer player.
    Ai,
    /// A mission's computer seat (STA64's idle seat).
    Mission,
}

fn idle_then_mining_as(profile: Profile, seat: Seat) -> (bool, bool) {
    idle_then_mining_with(profile, seat, &[])
}

/// [`idle_then_mining_as`] with mission script edits applied to the new game first.
fn idle_then_mining_with(profile: Profile, seat: Seat, edits: &[Edit]) -> (bool, bool) {
    let mut sim = game_with_content(db(profile, |u| {
        if u.odf == "fx_miner" {
            u.latinum_freighter = Some(LatinumFreighter { stop_resumes_mining: true, ..latinum(1.0, 0.0) });
        }
    }));
    match seat {
        Seat::Human => {}
        Seat::Ai => sim.ai_seats = vec![PlayerId(0)],
        Seat::Mission => sim.idle_seats = vec![PlayerId(0)],
    }
    for e in edits {
        assert!(sim.apply_edit(PlayerId::SCRIPT, e), "{e:?}");
    }
    let owner = PlayerId(0);
    let miner = spawn(&mut sim, "fx_miner", owner, v(0, 0));
    spawn(&mut sim, "fx_moon", NEUTRAL, v(300, 0));
    sim.step(&[]);
    let at_once = sim.economy.is_mining(miner);
    let stop = Command { player: owner, seq: 1, kind: CommandKind::Order(Order::Stop { units: vec![miner] }) };
    let to = v(0, 40);
    let mv = Command { player: owner, seq: 2, kind: CommandKind::Order(Order::Move { units: vec![miner], to, queue: false, mode: None }) };
    sim.step(&[stop, mv]);
    assert!(!sim.economy.is_mining(miner), "{profile:?}: the move takes it off mining");
    for _ in 0..30 * sta_core::TICK_HZ {
        sim.step(&[]);
        if sim.economy.is_mining(miner) {
            return (at_once, true);
        }
    }
    (at_once, false)
}

/// The Roots craft routine sends a marked freighter of a seat no computer player runs mining on
/// every idle update: once placed, after a move ends (read from the Roots executable, static).
#[test]
fn a_roots_marker_freighter_resumes_mining_whenever_it_is_idle() {
    assert_eq!(idle_then_mining(Profile::Fo4, false), (true, true));
    assert_eq!(idle_then_mining(Profile::FleetOps4, false), (false, false));
    assert_eq!(idle_then_mining(Profile::Fo4, true), (false, false), "a computer player's freighter");
}

/// A mission's computer seats are computer players for the marker rule too: the engine asks the
/// seat's AI team flag, which every computer start location sets (read from the Roots
/// executable, static).
#[test]
fn a_roots_marker_freighter_of_a_mission_computer_seat_stays_idle() {
    assert_eq!(idle_then_mining_as(Profile::Fo4, Seat::Mission), (false, false));
    assert_eq!(idle_then_mining_as(Profile::Fo4, Seat::Human), (true, true));
}

/// A mission script's switch of the seat's AI team flag decides instead (`ai_team`; read from the
/// Roots executable, static): `SetIsAITeam(human seat, true)` stops the rule for the human's
/// freighter, `Player.isAI = false` on a computer seat starts it; `SetIsAITeam(computer seat,
/// false)` alone is forced back and changes nothing.
#[test]
fn a_roots_marker_freighter_follows_the_ai_team_flag_a_mission_script_writes() {
    let set = |ai, lobby| Edit::AiTeam { seat: PlayerId(0), ai, lobby };
    assert_eq!(idle_then_mining_with(Profile::Fo4, Seat::Human, &[set(true, false)]), (false, false));
    assert_eq!(idle_then_mining_with(Profile::Fo4, Seat::Human, &[set(true, false), set(false, false)]), (true, true));
    assert_eq!(idle_then_mining_with(Profile::Fo4, Seat::Mission, &[set(false, false)]), (false, false));
    assert_eq!(idle_then_mining_with(Profile::Fo4, Seat::Mission, &[set(false, true)]), (true, true));
    assert_eq!(idle_then_mining_with(Profile::Fo4, Seat::Ai, &[set(false, true)]), (true, true));
    // A seat made human keeps what `SetIsAITeam` gives it.
    assert_eq!(idle_then_mining_with(Profile::Fo4, Seat::Mission, &[set(false, true), set(true, false)]), (false, false));
}

#[test]
fn a_destroyed_unit_with_a_dying_phase_pays_at_lethal_damage_once() {
    let mut sim = game_with_content(db_dying(Profile::Fo3, true, |u| {
        if u.odf == "fx_miner" {
            u.destroyed_cost = Some(DestroyedCost { resources: [Fixed::from_int(30), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO], crew: Fixed::ZERO });
        }
    }));
    let owner = PlayerId(0);
    let miner = spawn(&mut sim, "fx_miner", owner, v(0, 0));
    sim.economy.set_stock(owner, [Fixed::from_int(100), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]);
    let lethal = Command { player: PlayerId::BENCH, seq: 9, kind: CommandKind::Edit(Edit::Damage(miner, Fixed::from_int(100_000))) };
    sim.step(&[lethal]);
    // Hull 0: the dying phase started and the cost is paid now, with the unit still there.
    assert!(sim.unit(miner).is_some_and(|u| u.flags.contains(crate::view::UnitFlags::DYING)));
    assert_eq!(sim.economy.stock_of(owner)[DILITHIUM], Fixed::from_int(70));
    for _ in 0..600 {
        sim.step(&[]);
    }
    // Its removal at the end of the phase does not charge again.
    assert!(sim.unit(miner).is_none());
    assert_eq!(sim.economy.stock_of(owner)[DILITHIUM], Fixed::from_int(70));
}

#[test]
fn a_roots_marker_freighter_with_no_node_stops_and_keeps_looking() {
    let mut sim = game_with_content(db(Profile::Fo4, |u| {
        if u.odf == "fx_miner" {
            u.latinum_freighter = Some(LatinumFreighter { stop_resumes_mining: true, ..latinum(1.0, 0.0) });
        }
    }));
    let owner = PlayerId(0);
    let miner = spawn(&mut sim, "fx_miner", owner, v(0, 0));
    let to = v(2000, 0);
    sim.step(&[Command { player: owner, seq: 1, kind: CommandKind::Order(Order::Move { units: vec![miner], to, queue: false, mode: None }) }]);
    assert!(sim.unit(miner).unwrap().target.is_some());
    let out = sim.step(&[Command { player: owner, seq: 2, kind: CommandKind::Order(Order::Stop { units: vec![miner] }) }]);
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    assert!(sim.unit(miner).unwrap().target.is_none(), "it stops");
    // Its Mine order without a node stays: it looks for a node every update (`node_choice::keeps_looking`).
    sim.step(&[]);
    assert_eq!(sim.economy.miners.get(miner).map(|m| (m.node, m.phase)), Some((EntityId::NONE, super::Phase::ToNode)));
    assert!(sim.unit(miner).unwrap().target.is_none());
}

/// The destroyed cost is charged at the dying start, at once: a script that removes the unit
/// later in the same tick does not take the charge back (read from the hooks, static).
#[test]
fn a_unit_removed_by_a_script_in_the_tick_its_dying_phase_starts_still_pays() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut sim = game_with_content(db_dying(profile, true, |u| {
            if u.odf == "fx_miner" {
                u.destroyed_cost = Some(DestroyedCost { resources: [Fixed::from_int(30), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO], crew: Fixed::ZERO });
            }
        }));
        let owner = PlayerId(0);
        let miner = spawn(&mut sim, "fx_miner", owner, v(0, 0));
        sim.economy.set_stock(owner, [Fixed::from_int(100), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]);
        sim.step(&[
            Command { player: PlayerId::BENCH, seq: 9, kind: CommandKind::Edit(Edit::Damage(miner, Fixed::from_int(100_000))) },
            Command { player: PlayerId::BENCH, seq: 10, kind: CommandKind::Edit(Edit::Remove(miner)) },
        ]);
        assert!(sim.unit(miner).is_none(), "{profile:?}");
        assert_eq!(sim.economy.stock_of(owner)[DILITHIUM], Fixed::from_int(70), "{profile:?}");
    }
}

/// A team elimination removes the team's units without charging their destroyed cost: it never
/// reaches the hooks' destroy routine (read from the hooks and the executable, static).
#[test]
fn a_team_elimination_charges_no_destroyed_cost() {
    let mut sim = game_with_content(db(Profile::Fo4, |u| {
        if u.odf == "fx_miner" {
            u.destroyed_cost = Some(DestroyedCost { resources: [Fixed::from_int(30), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO], crew: Fixed::ZERO });
        }
    }));
    let owner = PlayerId(0);
    let miner = spawn(&mut sim, "fx_miner", owner, v(0, 0));
    sim.economy.set_stock(owner, [Fixed::from_int(100), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]);
    sim.eliminate_objective_fleet(owner);
    assert!(sim.unit(miner).is_none());
    assert_eq!(sim.economy.stock_of(owner)[DILITHIUM], Fixed::from_int(100));
}
