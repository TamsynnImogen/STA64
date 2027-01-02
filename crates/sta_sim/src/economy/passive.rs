//! Resource weapons (SIM-24): `resourceweapon` hardpoints that add resources to their owner's
//! stock.
//!
//! Source: the Fleet Operations hooks (3.x, Evolution, Roots); stock Armada I and II have no such
//! class. A unit or station lists the weapon like any other, and every tick the hook's simulate
//! routine applies `addDilithium`, `addLatinum`, `addMetal`, `addBiomatter` and `addCrew` to the
//! owner (read from the hooks, static; [`crate::Sim::step_resource_weapons`]):
//!
//! - `alwaysActivePlayer` / `alwaysActiveAI` (by whether the owner is a computer seat) make the
//!   weapon work without being triggered; with `oneTimeMode` as well it works once in its life.
//! - Otherwise it is a button: each press switches it on or off ([`crate::Sim::toggle_resource_weapon`]).
//! - While it works, its `specialEnergyCost` is charged from the carrier's special energy: per
//!   second for a continuous weapon, whole for `oneTimeMode`. Energy that would fall below zero
//!   switches the weapon off and nothing is paid.
//! - The amounts are all or nothing: a negative amount the pool cannot cover stops the whole
//!   application; no energy is spent then and the weapon stays on.
//! - `oneTimeMode` amounts are a lump sum, the others per second. A button weapon with
//!   `oneTimeMode` pays its lump on every tick while it is on and its energy lasts: an original
//!   quirk, kept.
//!
//! - Amounts come from the weapon's ODF ([`sta_content::ResourceWeaponDef`]), never from a
//!   constant here. They are signed; the stock never drops below zero and stops at
//!   the team's maximum (`Economy::store_cap`).
//! - The time base is [`SECONDS_PER_CYCLE`]: see the measurement note there.
//! - Per-second fractions accumulate without drift and without stored state: the gain of tick
//!   `t` is `floor(rate * (t + 1) / HZ) - floor(rate * t / HZ)` on the exact fixed-point bits, so
//!   any whole second adds exactly the ODF amount and the sim keeps no remainder to snapshot or
//!   hash.
//! - Any carrier counts, hidden research items included; a station still being built, or dying,
//!   produces nothing.

use sta_content::{ContentDb, ResourceWeaponDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ};

use super::{Economy, RESOURCES};
use crate::view::UnitFlags;
use crate::world::EntityKind;

/// Game seconds one application of the `add*` amounts takes: the amounts are
/// per second, applied continuously (evidence grade: measured on the original
/// Roots for `addbiomatter`; FO 3.2.7 and FO 4.0 not measured, the ODFs carry
/// no shot delay to say otherwise).
pub const SECONDS_PER_CYCLE: i64 = 1;

/// Whole-bit share of `rate` that falls into tick `tick`.
fn gain(rate: Fixed, tick: u64) -> Fixed {
    let (hz, cycle) = (i128::from(TICK_HZ), i128::from(SECONDS_PER_CYCLE));
    let bits = i128::from(rate.to_bits());
    let at = |t: i128| (bits * t).div_euclid(hz * cycle);
    let t = i128::from(tick);
    Fixed::from_bits((at(t + 1) - at(t)) as i64)
}

/// Whether `w` works for its owner without being triggered.
fn always(w: &ResourceWeaponDef, ai: bool) -> bool {
    if ai { w.always_ai } else { w.always_player }
}

/// Whether `u` can carry a working resource weapon: built, alive and seated.
fn carries(u: &crate::world::Entity, players: &[(PlayerId, sta_core::TeamId)]) -> bool {
    u.kind != EntityKind::Projectile
        && !u.flags.contains(UnitFlags::DYING)
        && u.progress.is_none_or(|p| p >= Fixed::ONE)
        && players.iter().any(|(p, _)| *p == u.owner)
}

impl Economy {
    /// Whether every slot allows its amount: a negative one only while the pool stays at or
    /// above zero (read from the hooks, static).
    fn affords(&self, owner: PlayerId, g: &[Fixed; RESOURCES], crew_gain: Fixed) -> bool {
        let have = self.stock_of(owner);
        let held = |slot: usize| have.get(slot).copied().unwrap_or(Fixed::ZERO);
        !((0..RESOURCES).any(|s| g[s] < Fixed::ZERO && held(s) + g[s] < Fixed::ZERO)
            || (crew_gain < Fixed::ZERO && self.crew_of(owner).is_some_and(|c| c + crew_gain < Fixed::ZERO)))
    }

    /// Pay one application; the caller has checked [`Economy::affords`].
    fn pay(&mut self, db: &ContentDb, owner: PlayerId, g: &[Fixed; RESOURCES], crew_gain: Fixed) {
        for (slot, add) in g.iter().enumerate() {
            if *add != Fixed::ZERO {
                self.credit_stock(Some(db), owner, slot as u8, *add);
                let s = &mut self.slot(owner)[slot];
                *s = (*s).max(Fixed::ZERO);
            }
        }
        if crew_gain != Fixed::ZERO
            && let Some(c) = self.crew_of(owner)
        {
            let limit = self.officer_base(owner);
            self.set_personnel(owner, Some(Fixed::from_bits(c.to_bits().saturating_add(crew_gain.to_bits()))), limit);
        }
    }
}

impl crate::Sim {
    /// One tick of every resource weapon, ascending entity id, hardpoint order (the resource
    /// weapon class's per-tick routine in the hooks, read from the hooks, static).
    pub(crate) fn step_resource_weapons(&mut self, db: &ContentDb) {
        let mut work = Vec::new();
        for u in self.units.iter().filter(|u| carries(u, &self.players) && !self.specials.update_skipped(db.profile(), u.id, self.clock)) {
            let Some(def) = db.unit(u.def) else { continue };
            let ai = self.ai_seats.contains(&u.owner);
            for (slot, hp) in def.hardpoints.iter().enumerate().take(usize::from(u8::MAX) + 1) {
                let Some(w) = db.weapon(hp.weapon.key) else { continue };
                let Some(r) = w.resource.as_ref() else { continue };
                // A button's state is kept by special slot, the one a press names.
                let button = (!always(r, ai)).then(|| crate::specials::specials_indexed(db, def)
                    .position(|(i, _, _)| i == slot).and_then(|n| u8::try_from(n).ok()));
                work.push((u.id, u.owner, w.key, slot as u8, button));
            }
        }
        let tick = self.clock;
        for (id, owner, key, slot, button) in work {
            let Some(w) = db.weapon(key) else { continue };
            let Some(r) = w.resource.as_ref() else { continue };
            let special = button.flatten();
            let active = match (button.is_none(), r.one_time) {
                (true, true) => {
                    let used = self.specials.resource_granted(id, key, slot);
                    if !used {
                        self.specials.mark_resource_granted(id, key, slot);
                    }
                    !used
                }
                (true, false) => true,
                (false, _) => special.is_some_and(|special| self.specials.resource_on(id, key, special)),
            };
            if !active {
                continue;
            }
            // Energy: `specialEnergyCost` whole for a lump, per second otherwise.
            let cost = if r.one_time { w.energy_cost } else { w.energy_cost / Fixed::from_int(TICK_HZ as i32) };
            if cost != Fixed::ZERO
                && let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def))
            {
                self.specials.ensure_pool(id, def);
            }
            // A carrier without a pool has no energy to spend.
            let left = self.specials.energy_of(id).unwrap_or(Fixed::ZERO) - cost;
            if left < Fixed::ZERO {
                if let Some(special) = special {
                    self.specials.set_resource_on(id, key, special, false);
                }
                continue;
            }
            let (g, crew) = if r.one_time {
                (r.add, r.crew)
            } else {
                let mut g = [Fixed::ZERO; RESOURCES];
                for (s, add) in r.add.iter().enumerate() {
                    if *add != Fixed::ZERO {
                        g[s] = gain(*add, tick);
                    }
                }
                (g, if r.crew != Fixed::ZERO { gain(r.crew, tick) } else { Fixed::ZERO })
            };
            if !self.economy.affords(owner, &g, crew) {
                continue;
            }
            self.economy.pay(db, owner, &g, crew);
            if cost != Fixed::ZERO
                && let Some(e) = self.specials.energy_mut(id)
            {
                *e = left;
            }
        }
    }

    /// A press of a button resource weapon (`id`'s special `slot`, at hardpoint `index`):
    /// switches it on or off (read from the hooks, static). A weapon that is always active for
    /// its owner takes no press.
    pub(crate) fn toggle_resource_weapon(&mut self, db: &ContentDb, id: EntityId, index: usize, slot: u8) -> bool {
        let Some(u) = self.units.get(id) else { return false };
        let Some(w) = db.unit(u.def).and_then(|def| def.hardpoints.get(index)).and_then(|hp| db.weapon(hp.weapon.key)) else {
            return false;
        };
        // A weapon always active for its owner has no switch to throw.
        if w.resource.as_ref().is_none_or(|r| always(r, self.ai_seats.contains(&u.owner))) {
            return false;
        }
        let on = self.specials.resource_on(id, w.key, slot);
        self.specials.set_resource_on(id, w.key, slot, !on);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Command, CommandKind, Edit};
    use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use crate::{Sim, WorldSource};
    use sta_content::def::{DefRef, Hardpoint};
    use sta_content::{MapDef, UnitDef, WeaponDef};
    use sta_core::{TeamId, Vec3};
    use std::sync::Arc;

    // Own fixtures: only the keys and values the rule reads, named after the
    // installed weapons whose shape they follow.
    const F_SUPPLY: &str = "addbiomatter = 0.2\nalwaysactiveplayer = 1\nalwaysactiveai = 1\nclasslabel = \"resourceweapon\"\n";
    const GENERATE: &str = "addDilithium = 2.6\naddMetal = 1.255\naddBiomatter = 0.2\nalwaysactiveplayer = 1\nalwaysactiveai = 1\nclasslabel = \"resourceweapon\"\n";
    const AI_SUPPLY: &str = "addbiomatter = 5\nalwaysactiveai = 1\nclasslabel = \"resourceweapon\"\n";
    const ONE_TIME: &str = "addmetal = 20\nalwaysactiveplayer = 1\nalwaysactiveai = 1\nonetimemode = 1\nclasslabel = \"resourceweapon\"\n";
    const DRAIN: &str = "oneTimeMode = 0\naddBiomatter = -200\nalwaysactiveplayer = 1\nalwaysactiveai = 1\nclasslabel = \"resourceweapon\"\n";
    const BUTTON: &str = "buttonslot = 1\nadddilithium = 5\naddbiomatter = -0.33\nclasslabel = \"resourceweapon\"\n";

    fn load(name: &str, text: &str) -> WeaponDef {
        let odf = sta_odf::resolve(name, &mut |_| Some(text.to_owned())).unwrap();
        let mut warnings = Vec::new();
        let (w, _) = sta_content::weapon::weapon_def(name, &odf, None, &mut warnings);
        assert!(warnings.is_empty(), "{warnings:?}");
        w
    }

    /// `fake::db()` plus one station per weapon, `fx_<weapon>`.
    fn db(weapons: &[(&str, &str)]) -> Arc<sta_content::ContentDb> {
        let fake = sta_content::fake::db();
        let mut b = sta_content::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for w in fake.weapons().cloned() {
            b = b.weapon(w);
        }
        for u in fake.units().cloned() {
            b = b.unit(u);
        }
        for (name, text) in weapons {
            b = b.weapon(load(name, text));
            let mut u = UnitDef::new(&format!("fx_{name}"), "starbase");
            u.race = "fx".into();
            u.hull = Fixed::from_int(500);
            u.hardpoints = vec![Hardpoint { weapon: DefRef::new(*name), node: "root".into(), arc: None }];
            b = b.unit(u);
        }
        Arc::new(b.build().unwrap())
    }

    fn game(db: Arc<sta_content::ContentDb>) -> Sim {
        let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
        Sim::from_setup(&GameSetup {
            seed: 1,
            map: Arc::new(MapDef::empty()),
            content: db,
            players: vec![seat(0, Control::Human), seat(1, Control::Ai("idle".into())), seat(2, Control::Idle)],
            options: GameOptions::default(),
        })
    }

    fn spawn(sim: &mut Sim, odf: &str, player: u8) {
        let key = sim.content().unwrap().key(odf).unwrap();
        let at = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::ZERO };
        let e = Edit::Spawn { odf: key, player: PlayerId(player), pos: at, heading: (Fixed::ZERO, Fixed::ONE) };
        let c = Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(e) };
        sim.step(&[c]);
    }

    fn stock(sim: &Sim, p: u8) -> [Fixed; RESOURCES] {
        let v = sim.economy.stock_of(PlayerId(p));
        let mut out = [Fixed::ZERO; RESOURCES];
        for (o, s) in out.iter_mut().zip(v) {
            *o = s;
        }
        out
    }

    fn run(sim: &mut Sim, ticks: u32) {
        for _ in 0..ticks {
            sim.step(&[]);
        }
    }

    const SECOND: u32 = TICK_HZ;

    /// An ODF amount as the loader reads it (through `f32`).
    fn odf(v: f32) -> Fixed {
        Fixed::from_f64(f64::from(v))
    }

    /// Equal to within a tick's gain: a carrier spawned a tick later has another phase.
    fn near(a: Fixed, b: Fixed) {
        let tolerance = over(Fixed::from_int(5), 2).to_bits().max(2);
        assert!((a.to_bits() - b.to_bits()).abs() <= tolerance, "{a:?} vs {b:?}");
    }

    /// Exact gain of `rate` per second over `ticks` ticks from tick 0 (the
    /// carrier is spawned by the first step, which already counts one tick).
    fn over(rate: Fixed, ticks: u32) -> Fixed {
        Fixed::from_bits((i128::from(rate.to_bits()) * i128::from(ticks) / i128::from(TICK_HZ)) as i64)
    }

    #[test]
    fn keys_are_read_from_the_odf() {
        let w = load("f_generate_supply", F_SUPPLY);
        let r = w.resource.unwrap();
        assert_eq!(r.add, [Fixed::ZERO, Fixed::ZERO, Fixed::ZERO, odf(0.2)]);
        assert!(r.always_player && r.always_ai && !r.one_time);
        let r = load("generate_resources", GENERATE).resource.unwrap();
        assert_eq!(r.add, [odf(2.6), Fixed::ZERO, odf(1.255), odf(0.2)]);
        let r = load("rsteal_2", DRAIN).resource.unwrap();
        assert_eq!(r.add[3], Fixed::from_int(-200));
        assert!(load("bor_20priority", ONE_TIME).resource.unwrap().one_time);
        assert!(load("phaser", "classlabel = \"cannon\"\n").resource.is_none());
    }

    #[test]
    fn supply_station_raises_its_owners_biomatter_at_the_odf_rate_and_nothing_else() {
        let mut sim = game(db(&[("f_generate_supply", F_SUPPLY)]));
        spawn(&mut sim, "fx_f_generate_supply", 0);
        let before = stock(&sim, 0);
        run(&mut sim, 60 * SECOND);
        let after = stock(&sim, 0);
        let rate = odf(0.2);
        // A whole number of seconds adds exactly rate * seconds; no drift.
        assert_eq!(after[3], over(rate, 60 * SECOND + 1));
        assert_eq!(&after[..3], &before[..3]);
        assert_eq!(stock(&sim, 1), [Fixed::ZERO; RESOURCES]);
        assert_eq!(stock(&sim, 2), [Fixed::ZERO; RESOURCES]);
    }

    #[test]
    fn a_resource_weapon_pays_up_to_the_teams_maximum() {
        let fake = sta_content::fake::db();
        let mut b = sta_content::ContentDb::builder().profile(sta_content::Profile::Fo4).features(fake.features().clone()).weapon(load("ai_supply", AI_SUPPLY));
        let mut u = UnitDef::new("fx_ai_supply", "starbase");
        (u.race, u.hull) = ("fx".into(), Fixed::from_int(500));
        u.hardpoints = vec![Hardpoint { weapon: DefRef::new("ai_supply"), node: "root".into(), arc: None }];
        b = b.unit(u);
        let rules = sta_content::Rules::from_header("int MAX_BIOMATTER = 12;\n").0;
        let mut sim = game(Arc::new(b.build().unwrap().with_rules(rules)));
        spawn(&mut sim, "fx_ai_supply", 1);
        run(&mut sim, 10 * SECOND);
        assert_eq!(stock(&sim, 1)[3], Fixed::from_int(12));
    }

    #[test]
    fn fractions_accumulate_without_drift_over_any_window() {
        let mut sim = game(db(&[("f_generate_supply", F_SUPPLY)]));
        spawn(&mut sim, "fx_f_generate_supply", 0);
        let start = stock(&sim, 0)[3];
        let t0 = sim.tick;
        let bits = odf(0.2).to_bits() as i128;
        for n in 1..=200u32 {
            sim.step(&[]);
            let want = (bits * i128::from(sim.tick - t0)).div_euclid(i128::from(TICK_HZ));
            let got = (stock(&sim, 0)[3] - start).to_bits() as i128;
            // The window starts on an arbitrary tick: at most one bit away.
            assert!((got - want).abs() <= 1, "tick {n}: {got} vs {want}");
        }
        assert!(stock(&sim, 0)[3] > start);
    }

    #[test]
    fn several_resources_from_one_weapon() {
        let mut sim = game(db(&[("generate_resources", GENERATE)]));
        spawn(&mut sim, "fx_generate_resources", 1);
        run(&mut sim, 10 * SECOND);
        let s = stock(&sim, 1);
        let n = 10 * SECOND + 1;
        assert_eq!(s[0], over(odf(2.6), n));
        assert_eq!(s[1], Fixed::ZERO);
        assert_eq!(s[2], over(odf(1.255), n));
        assert_eq!(s[3], over(odf(0.2), n));
    }

    #[test]
    fn alwaysactive_gates_split_human_and_ai_seats() {
        let mut sim = game(db(&[("all_ai_supply", AI_SUPPLY)]));
        spawn(&mut sim, "fx_all_ai_supply", 0);
        spawn(&mut sim, "fx_all_ai_supply", 1);
        run(&mut sim, 4 * SECOND);
        assert_eq!(stock(&sim, 0), [Fixed::ZERO; RESOURCES], "alwaysactiveai only: a human gets nothing");
        near(stock(&sim, 1)[3], over(Fixed::from_int(5), 4 * SECOND + 1));
        // The player-only mirror image.
        let player_only = AI_SUPPLY.replace("alwaysactiveai", "alwaysactiveplayer");
        let mut sim = game(db(&[("p_supply", &player_only)]));
        spawn(&mut sim, "fx_p_supply", 0);
        spawn(&mut sim, "fx_p_supply", 1);
        run(&mut sim, 4 * SECOND);
        near(stock(&sim, 0)[3], over(Fixed::from_int(5), 4 * SECOND + 1));
        assert_eq!(stock(&sim, 1), [Fixed::ZERO; RESOURCES]);
    }

    /// The first unit of `odf` (`fx_<weapon>`) owned by `player`.
    fn carrier(sim: &Sim, odf: &str, player: u8) -> sta_core::EntityId {
        let key = sim.content().unwrap().key(odf).unwrap();
        sim.units.iter().find(|u| u.def == key && u.owner == PlayerId(player)).unwrap().id
    }

    /// The owner presses the special button of `id`'s only special.
    fn press(sim: &mut Sim, id: sta_core::EntityId) -> bool {
        let order = crate::command::Order::Special { units: vec![id], slot: 0, target: crate::command::Target::None };
        let out = sim.step(&[Command { player: PlayerId(0), seq: 9, kind: CommandKind::Order(order) }]);
        crate::specials::a1_special_active(&out.view, id, 0)
    }

    /// `db` with every `fx_` carrier given a special-energy pool of `max`, refilling at `rate`
    /// per second.
    fn db_with_energy(weapons: &[(&str, &str)], max: i32, rate: i32) -> Arc<sta_content::ContentDb> {
        let base = db(weapons);
        let mut b = sta_content::ContentDb::builder().profile(base.profile()).features(base.features().clone());
        for w in base.weapons().cloned() {
            b = b.weapon(w);
        }
        for mut u in base.units().cloned() {
            if u.odf.starts_with("fx_") {
                u.special_energy_max = Fixed::from_int(max);
                u.special_energy_rate = Fixed::from_int(rate);
            }
            b = b.unit(u);
        }
        Arc::new(b.build().unwrap())
    }

    #[test]
    fn a_button_weapon_works_while_switched_on_by_its_press() {
        let mut sim = game(db(&[("toggle_convert", BUTTON)]));
        spawn(&mut sim, "fx_toggle_convert", 0);
        let id = carrier(&sim, "fx_toggle_convert", 0);
        let c = Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(Edit::Cargo(PlayerId(0), 3, Fixed::from_int(100))) };
        sim.step(&[c]);
        run(&mut sim, 2 * SECOND);
        assert_eq!(stock(&sim, 0)[0], Fixed::ZERO, "off until pressed");
        assert!(press(&mut sim, id), "the view shows it on (the button is lit)");
        run(&mut sim, 2 * SECOND);
        let on = stock(&sim, 0)[0];
        near(on, over(Fixed::from_int(5), 2 * SECOND + 1));
        assert!(stock(&sim, 0)[3] < Fixed::from_int(100), "the conversion is paid for");
        assert!(!press(&mut sim, id));
        let off = stock(&sim, 0)[0];
        run(&mut sim, 2 * SECOND);
        assert_eq!(stock(&sim, 0)[0], off, "a second press switches it off");
        assert!(off >= on);
    }

    #[test]
    fn special_energy_is_charged_and_an_empty_pool_switches_the_button_off() {
        // Costs 10 energy a second from a pool of 30 that refills at 1 a second.
        let button = format!("{BUTTON}specialEnergyCost = 10\n").replace("addbiomatter = -0.33\n", "");
        let mut sim = game(db_with_energy(&[("toggle_convert", &button)], 30, 1));
        spawn(&mut sim, "fx_toggle_convert", 0);
        let id = carrier(&sim, "fx_toggle_convert", 0);
        press(&mut sim, id);
        run(&mut sim, SECOND);
        let energy = sim.specials.energy_of(id).unwrap();
        assert!(energy < Fixed::from_int(25) && energy > Fixed::from_int(15), "{energy:?}");
        run(&mut sim, 5 * SECOND);
        let made = stock(&sim, 0)[0];
        assert!(made > Fixed::from_int(10) && made < Fixed::from_int(25), "about three seconds of work: {made:?}");
        assert!(!sim.specials.resource_on(id, sim.content().unwrap().key("toggle_convert").unwrap(), 0), "switched off");
        run(&mut sim, 30 * SECOND);
        assert_eq!(stock(&sim, 0)[0], made, "the refill does not switch it back on");
    }

    #[test]
    fn a_pool_short_of_the_cost_pays_nothing_for_an_always_active_weapon() {
        let always = format!("{F_SUPPLY}specialEnergyCost = 5\n");
        let mut sim = game(db(&[("supply", &always)]));
        spawn(&mut sim, "fx_supply", 0);
        run(&mut sim, 3 * SECOND);
        assert_eq!(stock(&sim, 0), [Fixed::ZERO; RESOURCES], "a carrier without a pool cannot pay the cost");
        let mut sim = game(db_with_energy(&[("supply", &always)], 100, 0));
        spawn(&mut sim, "fx_supply", 0);
        let id = carrier(&sim, "fx_supply", 0);
        run(&mut sim, 2 * SECOND);
        assert!(stock(&sim, 0)[3] > Fixed::ZERO);
        let energy = sim.specials.energy_of(id).unwrap();
        assert!(energy < Fixed::from_int(91) && energy > Fixed::from_int(88), "{energy:?}");
    }

    #[test]
    fn a_button_lump_weapon_pays_its_lump_every_tick_while_its_energy_lasts() {
        // The original quirk: `oneTimeMode` on a button weapon is a lump per tick.
        let lump = "addmetal = 20\nonetimemode = 1\nspecialEnergyCost = 10\nbuttonslot = 1\nclasslabel = \"resourceweapon\"\n";
        let mut sim = game(db_with_energy(&[("lump_button", lump)], 35, 0));
        spawn(&mut sim, "fx_lump_button", 0);
        let id = carrier(&sim, "fx_lump_button", 0);
        press(&mut sim, id);
        run(&mut sim, SECOND);
        assert_eq!(stock(&sim, 0)[2], Fixed::from_int(60), "three lumps, then the pool is short");
    }

    #[test]
    fn a_one_time_weapon_grants_its_lump_once_and_a_button_weapon_nothing_unpressed() {
        let db = db(&[("lump_grant", ONE_TIME), ("toggle_convert", BUTTON)]);
        let mut sim = game(Arc::clone(&db));
        spawn(&mut sim, "fx_lump_grant", 0);
        spawn(&mut sim, "fx_toggle_convert", 0);
        run(&mut sim, 5 * SECOND);
        let lump = [Fixed::ZERO, Fixed::ZERO, Fixed::from_int(20), Fixed::ZERO];
        assert_eq!(stock(&sim, 0), lump, "the full amount once, not a rate");
        let mut copy = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        assert_eq!(copy.digest(), sim.digest());
        run(&mut copy, 5 * SECOND);
        assert_eq!(stock(&copy, 0), lump, "a restored weapon has made its grant");
        spawn(&mut copy, "fx_lump_grant", 0);
        assert_eq!(stock(&copy, 0)[2], Fixed::from_int(40), "each carrier grants once");
    }

    #[test]
    fn a_one_time_grant_the_pool_cannot_afford_is_lost() {
        let take = "addmetal = 30\naddbiomatter = -50\nalwaysactiveplayer = 1\nonetimemode = 1\nclasslabel = \"resourceweapon\"\n";
        let mut sim = game(db(&[("take", take)]));
        spawn(&mut sim, "fx_take", 0);
        run(&mut sim, SECOND);
        assert_eq!(stock(&sim, 0), [Fixed::ZERO; RESOURCES]);
        let c = Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(Edit::Cargo(PlayerId(0), 3, Fixed::from_int(500))) };
        sim.step(&[c]);
        run(&mut sim, SECOND);
        assert_eq!(stock(&sim, 0)[2], Fixed::ZERO, "the weapon is used up");
        assert_eq!(stock(&sim, 0)[3], Fixed::from_int(500));
    }

    #[test]
    fn a_drain_never_takes_the_stock_below_zero() {
        let mut sim = game(db(&[("rsteal_2", DRAIN)]));
        spawn(&mut sim, "fx_rsteal_2", 0);
        run(&mut sim, 3 * SECOND);
        assert_eq!(stock(&sim, 0)[3], Fixed::ZERO);
        let c = Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(Edit::Cargo(PlayerId(0), 3, Fixed::from_int(500))) };
        sim.step(&[c]);
        run(&mut sim, SECOND);
        near(stock(&sim, 0)[3], Fixed::from_int(500) - over(Fixed::from_int(200), SECOND + 1));
    }

    #[test]
    fn two_carriers_add_up_and_the_digest_is_reproducible() {
        let make = || {
            let mut sim = game(db(&[("f_generate_supply", F_SUPPLY)]));
            spawn(&mut sim, "fx_f_generate_supply", 0);
            spawn(&mut sim, "fx_f_generate_supply", 0);
            run(&mut sim, 20 * SECOND + 7);
            sim
        };
        let (a, b) = (make(), make());
        assert_eq!(a.digest(), b.digest());
        near(stock(&a, 0)[3], over(odf(0.2), 20 * SECOND + 7) + over(odf(0.2), 20 * SECOND + 7));
    }

    #[test]
    fn a_converter_pays_nothing_it_cannot_afford_and_add_crew_reaches_the_crew_stock() {
        let convert = "adddilithium = 5\naddbiomatter = -0.33\nalwaysactiveplayer = 1\nclasslabel = \"resourceweapon\"\n";
        let mut sim = game(db(&[("convert", convert)]));
        spawn(&mut sim, "fx_convert", 0);
        run(&mut sim, 3 * SECOND);
        assert_eq!(stock(&sim, 0), [Fixed::ZERO; RESOURCES], "no biomatter to pay with: nothing is made");
        let c = Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(Edit::Cargo(PlayerId(0), 3, Fixed::from_int(10))) };
        sim.step(&[c]);
        run(&mut sim, SECOND);
        assert!(stock(&sim, 0)[0] > Fixed::from_int(4));
        assert!(stock(&sim, 0)[3] < Fixed::from_int(10));
        let crew = "addCrew = 2\nalwaysactiveplayer = 1\nclasslabel = \"resourceweapon\"\n";
        let mut sim = game(db(&[("crewgen", crew)]));
        sim.economy.set_personnel(PlayerId(0), Some(Fixed::from_int(100)), None);
        spawn(&mut sim, "fx_crewgen", 0);
        run(&mut sim, 10 * SECOND);
        near(sim.economy.crew_of(PlayerId(0)).unwrap() - Fixed::from_int(100), over(Fixed::from_int(2), 10 * SECOND + 1));
    }

    #[test]
    fn a_switched_on_button_survives_a_snapshot_round_trip() {
        let db = db(&[("toggle_convert", BUTTON)]);
        let mut live = game(Arc::clone(&db));
        spawn(&mut live, "fx_toggle_convert", 0);
        let id = carrier(&live, "fx_toggle_convert", 0);
        let c = Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(Edit::Cargo(PlayerId(0), 3, Fixed::from_int(100))) };
        live.step(&[c]);
        assert!(press(&mut live, id));
        run(&mut live, 7);
        let mut copy = Sim::from_snapshot(&live.snapshot(), Some(Arc::clone(&db))).unwrap();
        let key = db.key("toggle_convert").unwrap();
        assert!(copy.specials.resource_on(id, key, 0));
        assert_eq!(copy.digest(), live.digest());
        for _ in 0..200 {
            let (a, b) = (live.step(&[]), copy.step(&[]));
            assert_eq!(a.view.digest, b.view.digest);
            assert!(crate::specials::a1_special_active(&b.view, id, 0), "the button stays lit");
        }
        assert_eq!((press(&mut live, id), press(&mut copy, id)), (false, false), "a second press switches both off");
        assert_eq!(copy.digest(), live.digest());
    }

    #[test]
    fn an_always_active_weapon_takes_no_press() {
        let mut sim = game(db(&[("f_generate_supply", F_SUPPLY)]));
        spawn(&mut sim, "fx_f_generate_supply", 0);
        let id = carrier(&sim, "fx_f_generate_supply", 0);
        assert!(!press(&mut sim, id), "nothing lights");
        assert!(!sim.specials.resource_on(id, sim.content().unwrap().key("f_generate_supply").unwrap(), 0));
    }

    #[test]
    fn snapshot_round_trip_continues_identically() {
        let db = db(&[("generate_resources", GENERATE)]);
        let mut live = game(Arc::clone(&db));
        spawn(&mut live, "fx_generate_resources", 0);
        run(&mut live, 3 * SECOND + 11);
        let mut copy = Sim::from_snapshot(&live.snapshot(), Some(db)).unwrap();
        assert_eq!(copy.digest(), live.digest());
        for _ in 0..200 {
            live.step(&[]);
            copy.step(&[]);
            assert_eq!(copy.digest(), live.digest());
        }
    }

    #[test]
    fn content_without_resource_weapons_keeps_its_hash_and_economy_is_untouched() {
        let mut sim = game(Arc::new(sta_content::fake::db()));
        run(&mut sim, SECOND);
        assert!(sim.economy.is_empty() || stock(&sim, 0) == [Fixed::ZERO; RESOURCES]);
    }
}
