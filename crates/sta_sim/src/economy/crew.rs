//! Team crew regeneration (SIM-25): the player's crew stock grows by
//! `crewAccumulationRate` per second for each finished starbase it owns,
//! up to its crew capacity.
//!
//! - Rate: the owning race's `crewAccumulationRate` (race ODF, crew per second
//!   per starbase, `sta_content::CrewRules`), looked up by the starbase's own
//!   `race`. A race without the key, or with 0 (Fleet Ops Roots' playable
//!   races), adds nothing. A starbase is a unit of class `starbase`.
//! - Capacity: the larger of `STARTING_CREW_CAPACITY` (`RTS_CFG.h`) and the sum
//!   of the owned finished stations' `maxCrewGain` plus owned Producer planets'
//!   `planet_crew_gain` (capped at 1e9). A stock above the capacity
//!   (capacity shrank) is left as it is, never clamped down.
//! - Fractions use the same exact scheme as [`super::passive`]: no state.
//! - Station `maxCrewGain` is read non-negative (`Reader::fixed`) and floored to whole
//!   crew. Armada I instead has a per-team maximum, `cfgMaxCrew` unless the
//!   map's team table gives one, and cuts a stock above it down while a starbase
//!   adds crew (measured). Capacity as the larger of the two terms (not their sum) fits the one
//!   measurement taken (cap below 3005 with a 3000 starbase and 250 base capacity);
//!   the exact cap is not measured.
//! - Armada I planet bonus (measured on the original): a starbase built while a planet
//!   (a background planet with a `crewModifier`) exists adds its rate times the race's
//!   `planetCrewAccumulationModifier` times the nearest such planet's `crewModifier`, at any
//!   distance; planets added after the base change nothing. The bonus is fixed when the base
//!   is built: here a planet counts when it entered the world before the base (lower entity
//!   id), so no state is kept. INTERIM: whether a base keeps the bonus when that planet later
//!   leaves the world, and which planet a captured base (new id) uses, are not measured.
//!   Dilithium moons are not planets. The Armada II family never reads the modifier.
//! - Not implemented, with the reason: planets' own `crewAccumulationRate` (Classic
//!   Enhanced planets carry the key; not measured); `crewRetreatRatio`,
//!   the yard refill (`CfgRules::yard_crew_per_sec`, `BASE_CREW_PER_SEC`, default 20). Per-unit crew: loss from hits, system deaths, the
//!   life-support drain and the derelict latch is `combat/casualty.rs`
//!   (SIM-39). Station RECREW at `recrewRate` from the team pool is
//!   `crate::recrew`; transporter crew transfer is `combat/boarding.rs`.
//!   Yard recrew at `yard_crew_per_sec` is SIM-40's yard service
//!   (`crate::repair::service`); a ship does not regain crew by itself (measured).

use sta_content::ContentDb;
use sta_core::{Fixed, PlayerId, TICK_HZ};

use super::Economy;
use crate::view::UnitFlags;
use crate::world::{Entities, EntityKind};

fn tick_gain(rate_bits: i128, tick: u64) -> i128 {
    let hz = i128::from(TICK_HZ);
    let at = |t: i128| (rate_bits * t).div_euclid(hz);
    let t = i128::from(tick);
    at(t + 1) - at(t)
}

impl Economy {
    /// One tick of every initialized player's crew stock.
    ///
    /// `colony_income`: crew per second of each owned finished planet with
    /// people (SIM-30, `crate::colony`), by owner. It joins the team's
    /// accumulation rate, so it is spread over the tick like the starbases'
    /// and stops at the same clamped capacity.
    pub(crate) fn step_crew(&mut self, units: &Entities, db: &ContentDb, attrs: &crate::attrs::Attrs, tick: u64, colony_income: &[(PlayerId, Fixed)]) {
        let Some(rules) = db.rules().crew() else { return };
        if self.personnel.is_empty() {
            return;
        }
        for i in 0..self.personnel.len() {
            let (player, Some(crew), limit) = self.personnel[i] else { continue };
            let (mut rate, gain_cap) = team_numbers(units, db, attrs, rules, player);
            rate += colony_income.iter().filter(|(p, _)| *p == player).map(|(_, r)| i128::from(r.to_bits())).sum::<i128>();
            let cap = capacity_of(rules, gain_cap, self.crew_capacity_adjust(player));
            if rate <= 0 || (crew >= cap && !(rules.clamps_stock && crew > cap)) {
                continue;
            }
            let add = Fixed::from_bits(tick_gain(rate, tick).min(i128::from(i64::MAX)) as i64);
            self.personnel[i] = (player, Some(Fixed::from_bits(crew.to_bits().saturating_add(add.to_bits())).min(cap)), limit);
        }
    }
}

/// The crew capacity: the larger of the starting and the station and planet
/// capacity, at most `MAX_CREW` (`AddCrewCapacity` clamps its sum to it), plus
/// what a script wrote with Roots `Player.maxCrew` (a raw write that later
/// capacity changes shift by their delta; SIM-54, read from the executable, static).
fn capacity_of(rules: &sta_content::CrewRules, gain_cap: Fixed, offset: Fixed) -> Fixed {
    const LIMIT: i64 = 1_000_000_000;
    let mut cap = Fixed::from_int(rules.starting_capacity.unwrap_or(0).clamp(0, LIMIT) as i32).max(gain_cap);
    if let Some(max) = rules.max_crew {
        cap = cap.min(Fixed::from_int(max.clamp(0, LIMIT) as i32));
    }
    Fixed::from_bits(cap.to_bits().saturating_add(offset.to_bits()))
}

impl Economy {
    /// The capacity of `player`'s crew pool without a script offset (None when
    /// the content has no crew rules).
    pub(crate) fn derived_crew_capacity(units: &Entities, db: &ContentDb, attrs: &crate::attrs::Attrs, player: PlayerId) -> Option<Fixed> {
        let rules = db.rules().crew()?;
        let (_, gain_cap) = team_numbers(units, db, attrs, rules, player);
        Some(capacity_of(rules, gain_cap, Fixed::ZERO))
    }

    /// The capacity of `player`'s crew pool with a script's offset, as a crew add clamps to it
    /// (`None` when the content has no crew rules). The accumulation rate is not needed, so
    /// neither are the script races.
    pub(crate) fn crew_capacity(&self, units: &Entities, db: &ContentDb, player: PlayerId) -> Option<Fixed> {
        let rules = db.rules().crew()?;
        Some(capacity_of(rules, gain_capacity(units, db, player), self.crew_capacity_adjust(player)))
    }
}

/// The capacity `player`'s finished stations and Producer planets give, the second term of
/// [`team_numbers`].
fn gain_capacity(units: &Entities, db: &ContentDb, player: PlayerId) -> Fixed {
    const LIMIT: i128 = 1_000_000_000;
    let mut capacity = 0i128;
    for u in units.iter() {
        if u.owner != player || u.flags.contains(UnitFlags::DYING) || u.progress.is_some_and(|p| p < Fixed::ONE) {
            continue;
        }
        let Some(def) = db.unit(u.def) else { continue };
        if def.planet_role == Some(sta_content::PlanetRole::Producer) {
            capacity += i128::from(def.planet_crew_gain.max(0));
        } else if u.kind == EntityKind::Station {
            capacity += i128::from(def.crew_gain.to_bits()) >> 32;
        }
    }
    Fixed::from_int(capacity.clamp(0, LIMIT) as i32)
}

/// `(accumulation bits per second, capacity from stations and planets)` of one team.
/// A starbase's rate is that of its own race, which a script may have changed.
fn team_numbers(units: &Entities, db: &ContentDb, attrs: &crate::attrs::Attrs, rules: &sta_content::CrewRules, player: PlayerId) -> (i128, Fixed) {
    let mut rate = 0i128;
    for u in units.iter() {
        if u.owner != player || u.flags.contains(UnitFlags::DYING) || u.progress.is_some_and(|p| p < Fixed::ONE) {
            continue;
        }
        let Some(def) = db.unit(u.def) else { continue };
        if def.planet_role == Some(sta_content::PlanetRole::Producer) || u.kind != EntityKind::Station {
            continue;
        }
        let race = attrs.race(u.id).unwrap_or(def.race.as_str()).trim();
        if def.class.0 == "starbase"
            && let Some((_, r)) = rules.races.iter().find(|(k, _)| k.eq_ignore_ascii_case(race))
        {
            let mut bits = i128::from(r.to_bits());
            if let Some(modifier) = db.rules().planet_crew_modifier(race)
                && let Some(planet) = planet_at_build(units, db, u)
            {
                bits = (((bits * i128::from(modifier.to_bits())) >> 32) * i128::from(planet.to_bits())) >> 32;
            }
            rate += bits;
        }
    }
    (rate, gain_capacity(units, db, player))
}

/// Armada I: the `crewModifier` of the planet nearest to `base` among those that entered the
/// world before it (lower id), lowest id on a tie; `None` when there is none.
fn planet_at_build(units: &Entities, db: &ContentDb, base: &crate::world::Entity) -> Option<Fixed> {
    let d2 = |p: &crate::world::Entity| {
        let dx = i128::from(p.pos.x.to_bits()) - i128::from(base.pos.x.to_bits());
        let dz = i128::from(p.pos.z.to_bits()) - i128::from(base.pos.z.to_bits());
        (dx >> 16).pow(2).saturating_add((dz >> 16).pow(2))
    };
    units.iter()
        .filter(|p| p.id < base.id)
        .filter_map(|p| Some((d2(p), p.id, db.unit(p.def)?.planet_crew_modifier?)))
        .min_by_key(|(d, id, _)| (*d, *id))
        .map(|(_, _, modifier)| modifier)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Command, CommandKind, Edit};
    use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use crate::{Sim, WorldSource};
    use sta_content::{CrewRules, MapDef, Rules, UnitDef};
    use sta_core::{TeamId, Vec3};
    use std::sync::Arc;

    fn db(rate: f64, starting: Option<i64>, gain: &str) -> Arc<ContentDb> {
        let fake = sta_content::fake::db();
        let mut b = sta_content::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for w in fake.weapons().cloned() {
            b = b.weapon(w);
        }
        for u in fake.units().cloned() {
            b = b.unit(u);
        }
        let mut base = UnitDef::new("fx_starbase", "starbase");
        base.race = "fx".into();
        base.hull = Fixed::from_int(500);
        base.crew_gain = Fixed::from_f64(gain.split('=').nth(1).and_then(|v| v.trim().parse().ok()).unwrap_or(0.0));
        let rules = Rules::default().with_crew(CrewRules { starting_capacity: starting, max_crew: None, clamps_stock: false, races: vec![("fx".into(), Fixed::from_f64(rate))] });
        Arc::new(b.unit(base).build().unwrap().with_rules(rules))
    }

    fn game(db: Arc<ContentDb>, crew: i32) -> Sim {
        let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human };
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 1,
            map: Arc::new(MapDef::empty()),
            content: db,
            players: vec![seat(0), seat(1)],
            options: GameOptions::default(),
        });
        sim.economy.set_personnel(PlayerId(0), Some(Fixed::from_int(crew)), None);
        sim.economy.set_personnel(PlayerId(1), Some(Fixed::from_int(crew)), None);
        sim
    }

    fn spawn(sim: &mut Sim, odf: &str, player: u8) {
        let key = sim.content().unwrap().key(odf).unwrap();
        let at = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::ZERO };
        let e = Edit::Spawn { odf: key, player: PlayerId(player), pos: at, heading: (Fixed::ZERO, Fixed::ONE) };
        sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(e) }]);
    }

    fn run(sim: &mut Sim, ticks: u32) {
        for _ in 0..ticks {
            sim.step(&[]);
        }
    }

    fn crew(sim: &Sim, p: u8) -> Fixed {
        sim.economy.crew_of(PlayerId(p)).unwrap()
    }

    fn close(a: Fixed, b: Fixed) {
        assert!((a.to_bits() - b.to_bits()).abs() <= Fixed::from_f64(0.5).to_bits(), "{a:?} vs {b:?}");
    }

    #[test]
    fn each_starbase_adds_the_race_rate_per_second() {
        let mut sim = game(db(4.0, Some(250), "maxCrewGain = 3000\n"), 750);
        spawn(&mut sim, "fx_starbase", 0);
        run(&mut sim, 30 * 10);
        close(crew(&sim, 0), Fixed::from_int(750 + 40));
        assert_eq!(crew(&sim, 1), Fixed::from_int(750), "another seat gains nothing");
        spawn(&mut sim, "fx_starbase", 0);
        let before = crew(&sim, 0);
        run(&mut sim, 30 * 10);
        close(crew(&sim, 0) - before, Fixed::from_int(80));
    }

    #[test]
    fn crew_stops_at_the_capacity_and_is_never_clamped_down() {
        let mut sim = game(db(4.0, Some(50), "maxCrewGain = 100\n"), 90);
        spawn(&mut sim, "fx_starbase", 0);
        run(&mut sim, 30 * 20);
        assert_eq!(crew(&sim, 0), Fixed::from_int(100));
        let mut sim = game(db(4.0, Some(50), "maxCrewGain = 100\n"), 5000);
        spawn(&mut sim, "fx_starbase", 0);
        run(&mut sim, 30 * 5);
        assert_eq!(crew(&sim, 0), Fixed::from_int(5000));
    }

    #[test]
    fn an_armada_i_header_fills_an_empty_stock_to_its_maximum_and_cuts_a_larger_one() {
        let base = db(4.0, Some(50), "");
        let mut rules = Rules::from_header("int cfgMaxCrew = 100;\n").0.crew().unwrap().clone();
        rules.races = base.rules().crew().unwrap().races.clone();
        let a1 = Arc::new((*base).clone().with_rules(Rules::default().with_crew(rules)));
        let mut sim = game(a1.clone(), 0);
        spawn(&mut sim, "fx_starbase", 0);
        run(&mut sim, 30 * 10);
        close(crew(&sim, 0), Fixed::from_int(40));
        run(&mut sim, 30 * 20);
        assert_eq!(crew(&sim, 0), Fixed::from_int(100));
        let mut sim = game(a1, 500);
        run(&mut sim, 30);
        assert_eq!(crew(&sim, 0), Fixed::from_int(500), "nothing is cut without a starbase");
        spawn(&mut sim, "fx_starbase", 0);
        assert_eq!(crew(&sim, 0), Fixed::from_int(100));
    }

    /// Bench batch 5 (Armada I, measured): a base built while a planet exists gains the race rate
    /// times `planetCrewAccumulationModifier` times the planet's `crewModifier`, however far away;
    /// a planet added after the base changes nothing. The other profiles never read the modifier.
    #[test]
    fn an_armada_i_base_built_while_a_planet_exists_gains_the_planet_bonus() {
        let with_planet = |modifiers: Vec<(String, Fixed)>| {
            let base = db(4.0, Some(250), "maxCrewGain = 3000\n");
            let mut b = ContentDb::builder().profile(base.profile()).features(base.features().clone());
            for w in base.weapons().cloned() {
                b = b.weapon(w);
            }
            for u in base.units().cloned() {
                b = b.unit(u);
            }
            let mut world = UnitDef::new("fx_world", "planet");
            world.planet_role = Some(sta_content::PlanetRole::Background);
            world.planet_crew_modifier = Some(Fixed::from_f64(1.1));
            world.hull = Fixed::from_int(1000);
            let rules = base.rules().clone().with_planet_crew_modifiers(modifiers);
            Arc::new(b.unit(world).build().unwrap().with_rules(rules))
        };
        let spawn_at = |sim: &mut Sim, odf: &str, x: i32| {
            let key = sim.content().unwrap().key(odf).unwrap();
            let at = Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO };
            let e = Edit::Spawn { odf: key, player: PlayerId(0), pos: at, heading: (Fixed::ZERO, Fixed::ONE) };
            sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(e) }]);
        };
        let a1 = vec![("fx".to_owned(), Fixed::from_f64(1.4))];
        // Planet first, far away: 4 x 1.4 x 1.1 = 6.16 crew a second (invented values).
        let mut sim = game(with_planet(a1.clone()), 750);
        spawn_at(&mut sim, "fx_world", 5000);
        let before = crew(&sim, 0);
        spawn_at(&mut sim, "fx_starbase", 0);
        run(&mut sim, 30 * 10 - 1);
        close(crew(&sim, 0) - before, Fixed::from_f64(61.6));
        // Base first: the planet added later changes nothing.
        let mut sim = game(with_planet(a1), 750);
        spawn_at(&mut sim, "fx_starbase", 0);
        spawn_at(&mut sim, "fx_world", 500);
        let before = crew(&sim, 0);
        run(&mut sim, 30 * 10);
        close(crew(&sim, 0) - before, Fixed::from_int(40));
        // No modifier (every profile but Armada I): the flat rate.
        let mut sim = game(with_planet(Vec::new()), 750);
        spawn_at(&mut sim, "fx_world", 500);
        let before = crew(&sim, 0);
        spawn_at(&mut sim, "fx_starbase", 0);
        run(&mut sim, 30 * 10 - 1);
        close(crew(&sim, 0) - before, Fixed::from_int(40));
    }

    #[test]
    fn the_starting_capacity_is_the_floor() {
        let mut sim = game(db(4.0, Some(250), ""), 240);
        spawn(&mut sim, "fx_starbase", 0);
        run(&mut sim, 30 * 20);
        assert_eq!(crew(&sim, 0), Fixed::from_int(250));
    }

    #[test]
    fn zero_rate_races_and_missing_keys_add_nothing() {
        let mut sim = game(db(0.0, Some(250), "maxCrewGain = 3000\n"), 750);
        spawn(&mut sim, "fx_starbase", 0);
        run(&mut sim, 30 * 10);
        assert_eq!(crew(&sim, 0), Fixed::from_int(750));
        let mut sim = game(Arc::new(sta_content::fake::db()), 750);
        run(&mut sim, 30 * 10);
        assert_eq!(crew(&sim, 0), Fixed::from_int(750));
    }

    #[test]
    fn station_capacity_is_part_of_the_content_hash_and_a_foreign_base_gives_nothing() {
        assert_ne!(db(4.0, Some(250), "maxCrewGain = 3000\n").hash(), db(4.0, Some(250), "maxCrewGain = 3001\n").hash());
        assert_ne!(db(4.0, Some(250), "").hash(), db(4.0, Some(250), "maxCrewGain = 5\n").hash());
        let mut sim = game(db(4.0, Some(250), "maxCrewGain = 3000\n"), 750);
        spawn(&mut sim, "fx_starbase", 1);
        run(&mut sim, 30 * 10);
        assert_eq!(crew(&sim, 0), Fixed::from_int(750), "an enemy starbase feeds its own owner only");
        assert!(crew(&sim, 1) > Fixed::from_int(750));
    }

    #[test]
    fn crew_rules_reach_the_content_hash() {
        let base = db(4.0, Some(250), "maxCrewGain = 3000\n").hash();
        assert_ne!(base, db(5.0, Some(250), "maxCrewGain = 3000\n").hash(), "race rate");
        assert_ne!(base, db(4.0, Some(251), "maxCrewGain = 3000\n").hash(), "starting capacity");
    }

    #[test]
    fn an_unfinished_starbase_adds_no_crew() {
        let mut sim = game(db(4.0, Some(250), "maxCrewGain = 3000\n"), 750);
        let key = sim.content().unwrap().key("fx_starbase").unwrap();
        let cmd = Edit::Spawn { odf: key, player: PlayerId(0), pos: Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::ZERO }, heading: (Fixed::ZERO, Fixed::ONE) };
        sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(cmd) }]);
        let id = sim.units.iter().next().unwrap().id;
        sim.units.get_mut(id).unwrap().progress = Some(Fixed::from_f64(0.5));
        let before = crew(&sim, 0);
        run(&mut sim, 30 * 5);
        assert_eq!(crew(&sim, 0), before, "unfinished starbase");
    }

    #[test]
    fn snapshot_round_trip_and_replay_digest_are_stable() {
        let db = db(4.0, Some(250), "maxCrewGain = 3000\n");
        let mut live = game(Arc::clone(&db), 750);
        spawn(&mut live, "fx_starbase", 0);
        run(&mut live, 77);
        let mut copy = Sim::from_snapshot(&live.snapshot(), Some(db)).unwrap();
        assert_eq!(copy.digest(), live.digest());
        for _ in 0..120 {
            live.step(&[]);
            copy.step(&[]);
            assert_eq!(copy.digest(), live.digest());
        }
        assert!(crew(&live, 0) > Fixed::from_int(750));
    }
}
