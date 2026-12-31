//! Colonization and planet population (SIM-30). Armada II family only: the
//! rules are active when the content has the `RTS_CFG.h` population keys
//! (`sta_content::PopulationRules`) and a Producer planet with a `maxPopulation`
//! level; Armada I and the Fleet Ops line have none. Rules read from the
//! Armada II 1.1 executable (static) with the numbers from stock data; nothing
//! here was run on the bench. Implements D5 (data keys, no unit names).
//!
//! **Order.** `Order::Colonize` is accepted for a pod colony ship (class
//! `colony` whose first weapon's ordnance is a `ColonizerPod`) of the issuer,
//! or of anyone for a script (which needs the ship's special-forces flag) or
//! the bench; the target is a live Producer planet with `isColonizable`, with
//! no colonizer yet, unowned or owned by the ship's owner. A derelict takes no
//! such order, and one that becomes a derelict stops colonizing. The ship colonizes
//! `cfgPOP_SPARSE` colonists per order (not the ODF `colonists`). There is no
//! maximum order distance: out of range the ship travels until its centre
//! distance is at most `orbitRange + 2 x planet radius + ship radius - 15`
//! (the planet radius counts twice, as in the original), then it becomes the
//! planet's colonizer; a planet that already has another colonizer, or is
//! owned by someone else, stops the order.
//!
//! **Orbit.** While it launches pods the ship steers each tick at the point
//! `ANCHOR_PURSUIT_POINT_ANGLE` ahead of it on the circle of radius `orbitRange +
//! planet radius` round the planet's centre, clockwise seen from above, at the planet's
//! height (read from the executable, static; the path the movement model flies, the
//! speed and the on-screen direction are not measured).
//!
//! **Pods.** The first pod leaves at once, then one per `shotDelay` of the
//! launcher; its payload is `min(colonists left, partySize)`, taken from the
//! ship at launch. Stock Armada II's pods fly toward the planet's surface,
//! slowing inside the ordnance's orbit range. On contact with an eligible planet,
//! population becomes
//! `clamp(population + payload, 0, cap)` with `cap` the `cfgPOP_` of the
//! planet's level. Done when population reaches the cap or fewer than one
//! colonist is left: the planet changes owner to the ship's owner if it
//! differs (the shared guarded transfer, so crew capacity follows) and the ship
//! descends before it leaves the world. Its crew joins the planet's garrison
//! when the descent begins. See `beam` for stock Armada II's cleansing and
//! colonizing beams. A pod without `ignoreShield` that reaches a planet whose
//! shields are up ends on them: its colonists are lost (read from the executable,
//! static). A landing ship takes no order at all.
//!
//! **Interrupts.** Stop while colonizing: population becomes
//! `max(population at order start, population - colonists launched)` and the
//! colonizer is cleared; any other replacing order clears the colonizer and
//! leaves the landed colonists; a dying ship clears the colonizer, no rollback.
//!
//! **Growth.** A planet owned by a player with at least `cfgPOP_SPARSE` people
//! grows by `(4 P / cap + 1) x crewAccumulationRate(owner's race) x
//! civilianPopulationModifier x cfgPLANET_CIVILIAN_RATE_MODIFIER x 0.2` per
//! second, clamped to `[0, cap]`; a value above the cap is cut each tick. An
//! owned planet with population 0 or less becomes neutral on the next tick
//! (population kept), and attacks ordered on it end (`hand_planet`). Weapon damage that reaches the hull of a planet with a
//! population row costs `0.1 x damage` people and leaves the hull alone.
//! Crew: each owned finished planet adds `P / cfgPOP_HEAVY x race rate x 4` crew
//! per second to its owner (`economy::crew`). A planet with no row has
//! population 0 and is not neutralised (the map-load path is not measured).
//!
//! State is in snapshots (format 27) and in the digest once any row exists.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, PlanetRole, PopulationRules};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use crate::command::Order;
use crate::view::UnitFlags;
use crate::world::{Entity, Fnv, NEUTRAL};
use crate::Sim;

mod beam;
mod pod;
pub use beam::{beam_ship_ready, can_cleanse};
pub(crate) use beam::BeamTransfersRec;
pub(crate) use pod::Flights;

/// The 0.2 of the growth rule and the 0.1 of the damage rule, as exact 32.32 values
/// (the bits `from_f64` gives; a test pins that, so no digest moves).
const GROWTH_FACTOR: Fixed = Fixed::from_bits(858_993_459);
const HIT_PEOPLE_FRACTION: Fixed = Fixed::from_bits(429_496_730);

/// Largest population a script may store (the original does not clamp).
const SCRIPT_LIMIT: i32 = 1_000_000_000;

/// One planet's colony state: a row exists once it was colonized or a script
/// set its population.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanetRow {
    /// People (`civilianPopulation`); the only population store.
    pub population: Fixed,
    /// The colony ship colonizing it now.
    pub colonizer: Option<EntityId>,
}

/// One colony ship's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShipProc {
    pub planet: EntityId,
    /// In range and the planet's colonizer: pods are launching.
    pub active: bool,
    /// Colonists still aboard.
    pub colonists_left: Fixed,
    pub colonists_at_start: Fixed,
    /// The planet's population when the order was given.
    pub population_at_start: Fixed,
    /// The tick the next pod leaves.
    pub next_launch: Tick,
    /// This order created the planet's population row (the planet had none when
    /// the ship started), so an order that ends with nobody landed removes it again.
    pub made_row: bool,
}

/// What a pod colony ship launches, from its definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pod {
    pub party: Fixed,
    pub orbit_range: Fixed,
    /// Ticks between pods.
    pub delay: Tick,
    pub speed: Fixed,
}

/// A pod ship's numbers: class `colony` whose first weapon's ordnance is a
/// `ColonizerPod` (read from data). Borg beam ships return `None`.
pub(crate) fn pod_of(db: &ContentDb, def: &sta_content::UnitDef) -> Option<Pod> {
    if def.class.0 != "colony" {
        return None;
    }
    let w = db.weapon(def.hardpoints.first()?.weapon.key)?;
    let c = w.colonize?;
    // The Armada II family's pods fly at the weapon's shot speed; the Fleet Operations engines run the
    // stock colonize routines unchanged (read from the executables, static).
    let speed = if db.profile().is_armada2() { w.shot_speed } else { Fixed::ZERO };
    Some(Pod { party: c.party_size, orbit_range: c.orbit_range, delay: w.refire.max(1), speed })
}

/// Whether a script's crew write reaches a planet that has no crew yet (`SetCrew`).
pub(crate) fn scripts_crew_planets(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        // The call asks only whether the object is a craft, and planets are (read from the executable,
        // static; the Fleet Operations hooks and Roots keep it).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Not established.
        Profile::Sta1Classic => false,
        // Ours, not chosen.
        Profile::Native => false,
    }
}

/// Whether a script's race write reaches a producer planet (`SetRace`).
pub(crate) fn scripts_set_planet_race(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        // Read from the executable, static.
        Profile::Sta2Classic => true,
        // Not established.
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Sta1Classic => false,
        // Ours, not chosen.
        Profile::Native => false,
    }
}

/// Whether a unit definition is a pod colony ship.
pub fn is_pod_ship(db: &ContentDb, def: &sta_content::UnitDef) -> bool {
    pod_of(db, def).is_some()
}

/// Whether a unit supports `Order::Colonize` in its profile.
pub fn is_colony_ship(db: &ContentDb, def: &sta_content::UnitDef) -> bool {
    is_pod_ship(db, def) || beam::gear(db, def).is_some()
}

/// Whether the ship colonizing a planet now keeps another ship of `owner` from it. Pods: any colonizer does. A
/// colony beam: only another player's; ships of one player beam down side by side (read from the executable, static).
pub fn colonizer_bars(beams: bool, owner: PlayerId, colonizer_owner: PlayerId) -> bool {
    !beams || colonizer_owner != owner
}

/// Whether a planet definition can be colonized at all: a Producer planet with
/// `isColonizable` and a population cap above zero. Ownership and a colonizer
/// already at work are checked per planet (the view's owner and
/// `WorldView.colonies`). Unchanged gate, shared with the HUD.
pub fn is_colonizable_planet(db: &ContentDb, def: &sta_content::UnitDef) -> bool {
    def.planet_role == Some(PlanetRole::Producer)
        && def.planet_colonizable
        && db.rules().population().is_some_and(|r| r.cap(def.planet_max_population) > Fixed::ZERO)
}

/// All colony state, ascending id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Colonies {
    planets: BTreeMap<EntityId, PlanetRow>,
    ships: BTreeMap<EntityId, ShipProc>,
    beams: BTreeMap<EntityId, beam::Transfer>,
    flights: pod::Flights,
}

enum PodStep {
    Waiting,
    Launched(Fixed),
    Complete,
}

/// What the view shows of one planet row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColonyView {
    pub id: EntityId,
    /// People now.
    pub population: Fixed,
    /// The planet class's cap (`cfgPOP_` of its `maxPopulation` level); zero
    /// without the rules.
    pub max_population: Fixed,
    pub colonizer: Option<EntityId>,
}

/// One ship order as a snapshot row (see [`ColoniesRec::ships`]).
pub type ShipRow = (EntityId, EntityId, bool, i64, i64, i64, Tick, bool);

/// The snapshot form of [`Colonies`] (format 27).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColoniesRec {
    pub version: u8,
    /// `(planet, population bits, colonizer)`, ascending planet.
    pub planets: Vec<(EntityId, i64, Option<EntityId>)>,
    /// `(ship, planet, active, left bits, at start bits, population at start bits, next launch, made row)`, ascending ship.
    pub ships: Vec<ShipRow>,
}

// ---- small rules, each tested ----

/// Distance in 128-bit arithmetic so map-sized separations cannot wrap a 32.32 square.
fn distance(a: Vec3, b: Vec3) -> Fixed {
    let square = |a: Fixed, b: Fixed| (i128::from(a.to_bits()) - i128::from(b.to_bits())).unsigned_abs().pow(2);
    let d = square(a.x, b.x).saturating_add(square(a.y, b.y)).saturating_add(square(a.z, b.z)).isqrt();
    Fixed::from_bits(i64::try_from(d).unwrap_or(i64::MAX))
}

fn flat(a: Vec3, b: Vec3) -> Fixed {
    distance(a, Vec3 { y: a.y, ..b })
}

/// The ship is close enough to start: centre distance at most
/// `orbitRange + 2 x planet radius + ship radius - 15`, both class radii
/// ([`sta_content::UnitDef::class_radius`]; read from the executable, static).
pub(crate) fn in_colonize_range(dist: Fixed, orbit_range: Fixed, planet_radius: Fixed, ship_radius: Fixed) -> bool {
    dist <= orbit_range + planet_radius + planet_radius + ship_radius - Fixed::from_int(15)
}

/// Where a ship out of range flies: on the line from the planet toward the
/// ship, at centre distance `2 x planet radius + ship radius + orbitRange - 100`.
pub(crate) fn approach_point(planet: Vec3, ship: Vec3, heading: (Fixed, Fixed), planet_radius: Fixed, ship_radius: Fixed, orbit_range: Fixed) -> Vec3 {
    let want = (planet_radius + planet_radius + ship_radius + orbit_range - Fixed::from_int(100)).max(Fixed::ZERO);
    let (dx, dz) = (ship.x - planet.x, ship.z - planet.z);
    let d = flat(ship, planet);
    let (ux, uz) = if d > Fixed::ZERO { (dx / d, dz / d) } else { (-heading.0, -heading.1) };
    Vec3 { x: planet.x + ux * want, y: ship.y, z: planet.z + uz * want }
}

/// RTS_CFG `ANCHOR_PURSUIT_POINT_ANGLE` (pi/6): cos and sin, as the miner orbit uses.
const PURSUIT_COS: Fixed = Fixed::from_bits(3_719_550_787);
const PURSUIT_SIN: Fixed = Fixed::from_bits(2_147_483_648);
/// Margin beyond the ship's `tooCloseToTurn` (STA64 adaptation, as for the miner orbit).
const PURSUIT_MARGIN: i32 = 10;

/// Where a colonizing pod ship heads: the point `ANCHOR_PURSUIT_POINT_ANGLE` ahead of it on the circle of
/// `radius` round the planet's centre (clockwise seen from above), at the planet's height. Read from the
/// executable, static; speed, on-screen direction and the path are not measured. The push-out when the
/// point is nearer than `tooCloseToTurn + margin` is STA64's adaptation to its movement model, not measured.
pub(crate) fn orbit_point(planet: Vec3, ship: Vec3, radius: Fixed, too_close_to_turn: Fixed) -> Option<Vec3> {
    let (dx, dz) = (ship.x - planet.x, ship.z - planet.z);
    let len = flat(ship, planet);
    if len < Fixed::ONE {
        return None;
    }
    let (rx, rz) = (dx * PURSUIT_COS + dz * PURSUIT_SIN, dz * PURSUIT_COS - dx * PURSUIT_SIN);
    let k = radius / len;
    let mut p = (planet.x + rx * k, planet.z + rz * k);
    let need = too_close_to_turn + Fixed::from_int(PURSUIT_MARGIN);
    let (px, pz) = (p.0 - ship.x, p.1 - ship.z);
    let away = (px * px + pz * pz).sqrt();
    if away > Fixed::ZERO && away < need {
        let f = need / away;
        p = (ship.x + px * f, ship.z + pz * f);
    }
    Some(Vec3 { x: p.0, y: planet.y, z: p.1 })
}

/// The colonists one pod carries.
pub(crate) fn pod_payload(left: Fixed, party: Fixed) -> Fixed {
    left.min(party).max(Fixed::ZERO)
}

/// Population per second of an owned planet at or above the sparse level.
pub(crate) fn growth_per_second(pop: Fixed, cap: Fixed, race_rate: Fixed, civilian_modifier: Fixed, cfg_modifier: Fixed) -> Fixed {
    if cap <= Fixed::ZERO {
        return Fixed::ZERO;
    }
    // The population is clamped to the cap first and divided before multiplying, so
    // a script-set value cannot wrap the 32.32 product.
    let pop = pop.max(Fixed::ZERO).min(cap);
    (Fixed::from_int(4) * (pop / cap) + Fixed::ONE) * race_rate * civilian_modifier * cfg_modifier * GROWTH_FACTOR
}

/// Crew per second a planet of `pop` people gives its owner.
pub(crate) fn crew_per_second(pop: Fixed, heavy: Fixed, race_rate: Fixed) -> Fixed {
    if heavy <= Fixed::ZERO {
        return Fixed::ZERO;
    }
    pop.max(Fixed::ZERO) / heavy * race_rate * Fixed::from_int(4)
}

/// Population after a cancelled colonization: never below `at_start`, what the planet held when this ship was
/// ordered. A beam ship ordered after another's people landed therefore keeps those, also when the other one stops
/// too: each ship counts for itself (read from the executable, static).
pub(crate) fn cancelled_population(at_start: Fixed, now: Fixed, launched: Fixed) -> Fixed {
    at_start.max(now - launched)
}

impl Colonies {
    /// Whether `ship` is carrying out a colonize order.
    pub(crate) fn is_colonizing(&self, ship: EntityId) -> bool {
        self.ships.contains_key(&ship)
    }

    /// Whether `ship` is descending to the planet it settled.
    pub(crate) fn is_landing(&self, ship: EntityId) -> bool {
        self.flights.is_landing(ship)
    }

    pub(crate) fn any_landing(&self) -> bool {
        self.flights.any_landing()
    }

    /// The colonizer pods in flight, for their model (`AppearanceView::colony_pods`).
    pub(crate) fn pod_rows(&self, db: &ContentDb, units: &crate::world::Entities) -> Vec<crate::appearance::ColonyPodRow> {
        self.flights.pod_rows(db, units)
    }

    /// Each landing colony ship's drawn scale, in entity order (`AppearanceView::landing_scales`).
    pub(crate) fn landing_scales(&self) -> Vec<(EntityId, Fixed)> {
        self.flights.landing_scales()
    }

    pub fn is_empty(&self) -> bool {
        self.planets.is_empty() && self.ships.is_empty() && self.flights.is_empty()
    }

    /// Every ship's order counters, ascending id (mission scripts).
    pub(crate) fn ship_views(&self) -> Vec<crate::view::ColonyShipRow> {
        self.ships.iter().map(|(&id, p)| crate::view::ColonyShipRow {
            id,
            planet: p.planet,
            colonists: p.colonists_left,
            initial_colonists: p.colonists_at_start,
            initial_population: p.population_at_start,
        }).collect()
    }

    /// `Edit::ColonyShip` (the Roots loader writes the colony ship's raw fields): the counter of
    /// the ship's order becomes `value`. The colonist counts are kept within 0..1e9, the
    /// population within +-1e9 (STA64's bounds). The pods take what is left aboard; a stop rolls
    /// the planet back to the population at the start. False for a ship with no order.
    pub(crate) fn edit_ship(&mut self, id: EntityId, counter: crate::command::ColonyCounter, value: Fixed) -> bool {
        use crate::command::ColonyCounter;
        let Some(p) = self.ships.get_mut(&id) else { return false };
        let limit = Fixed::from_int(SCRIPT_LIMIT);
        match counter {
            ColonyCounter::Colonists => p.colonists_left = value.max(Fixed::ZERO).min(limit),
            ColonyCounter::InitialColonists => p.colonists_at_start = value.max(Fixed::ZERO).min(limit),
            ColonyCounter::InitialPopulation => p.population_at_start = value.max(-limit).min(limit),
        }
        true
    }

    pub fn row(&self, planet: EntityId) -> Option<&PlanetRow> {
        self.planets.get(&planet)
    }

    /// A colony row of `people` on `planet` (tests).
    #[cfg(test)]
    pub(crate) fn set_row_for_test(&mut self, planet: EntityId, people: Fixed) {
        self.planets.insert(planet, PlanetRow { population: people, colonizer: Some(EntityId(9_999)) });
    }

    pub fn process(&self, ship: EntityId) -> Option<&ShipProc> {
        self.ships.get(&ship)
    }

    /// A ship's order ends. `cancel`: Stop, which takes back the colonists
    /// launched so far; other endings leave them landed.
    pub(crate) fn end_process(&mut self, ship: EntityId, cancel: bool) {
        self.end_process_keeping(ship, cancel, false);
    }

    /// `keep_row`: the order completed, so the row it made stays whatever it holds.
    fn end_process_keeping(&mut self, ship: EntityId, cancel: bool, keep_row: bool) {
        self.beams.remove(&ship);
        let Some(p) = self.ships.remove(&ship) else { return };
        let pending = if keep_row { Fixed::ZERO } else { self.flights.remove_pods(ship) };
        if !p.active {
            return;
        }
        let Some(row) = self.planets.get_mut(&p.planet) else { return };
        // Beam ships of one player share a planet: the row names one of them.
        if row.colonizer == Some(ship) {
            row.colonizer = None;
        }
        let landed = p.colonists_at_start - p.colonists_left - pending;
        if cancel {
            row.population = cancelled_population(p.population_at_start, row.population, landed);
        }
        // An order that made the row and ends with nobody landed (no pod left the ship,
        // or Stop took them all back) leaves no row behind: a row would keep the
        // planet's hull from ever being damaged (the damage path keys on the row) and
        // would neutralise an owned planet that had none. Pods that landed and were
        // later killed by damage are not "nobody landed": the row stays, and a
        // completed order never removes it.
        let nobody_landed = cancel || landed <= Fixed::ZERO;
        if p.made_row && !keep_row {
            // Another ship still at work there answers for the row from now on.
            if let Some(other) = self.ships.values_mut().find(|o| o.active && o.planet == p.planet) {
                other.made_row = true;
            } else if nobody_landed && self.planets.get(&p.planet).is_some_and(|r| r.population <= Fixed::ZERO) {
                self.planets.remove(&p.planet);
            }
        }
    }

    /// An entity left the world.
    pub(crate) fn remove_entity(&mut self, id: EntityId) {
        self.end_process(id, false);
        self.planets.remove(&id);
        // Ships on their way to a planet without a row end too, so no order names a dead id.
        self.ships.retain(|_, p| p.planet != id);
        self.beams.retain(|ship, _| self.ships.contains_key(ship));
        self.flights.remove_entity(id);
    }

    /// Take the payload from the launcher when a pod leaves.
    fn fire(&mut self, ship: EntityId, tick: Tick, pod: Pod, cap: Fixed, admit: impl FnOnce() -> bool) -> PodStep {
        let Some(p) = self.ships.get_mut(&ship) else { return PodStep::Waiting };
        let Some(row) = self.planets.get_mut(&p.planet) else { return PodStep::Waiting };
        let done = |row: &PlanetRow, p: &ShipProc| row.population >= cap || p.colonists_left < Fixed::ONE;
        if done(row, p) {
            return PodStep::Complete;
        }
        if tick < p.next_launch {
            return PodStep::Waiting;
        }
        let payload = pod_payload(p.colonists_left, pod.party);
        if payload <= Fixed::ZERO {
            return PodStep::Complete;
        }
        if !admit() { return PodStep::Waiting; }
        p.colonists_left = p.colonists_left - payload;
        p.next_launch = tick + pod.delay;
        if pod.speed > Fixed::ZERO {
            return PodStep::Launched(payload);
        }
        row.population = (row.population + payload).max(Fixed::ZERO).min(cap);
        if done(row, p) { PodStep::Complete } else { PodStep::Waiting }
    }

    /// Whether the planet has a population row (its hull damage costs people).
    pub(crate) fn has_row(&self, planet: EntityId) -> bool {
        self.planets.contains_key(&planet)
    }

    /// A hit's hull damage reached the planet: `0.1 x damage` people are lost
    /// (read from the executable, static), never below zero. Returns the people lost.
    pub(crate) fn lose_population(&mut self, planet: EntityId, damage: Fixed) -> Fixed {
        let Some(row) = self.planets.get_mut(&planet) else { return Fixed::ZERO };
        let before = row.population;
        row.population = (before - HIT_PEOPLE_FRACTION * damage).max(Fixed::ZERO);
        (before - row.population).max(Fixed::ZERO)
    }

    pub(crate) fn to_rec(&self) -> ColoniesRec {
        let Colonies { planets, ships, beams: _ /* `beam_rec` */, flights: _ /* `flight_record` */ } = self;
        ColoniesRec {
            version: 1,
            planets: planets.iter().map(|(&id, &PlanetRow { population, colonizer })| (id, population.to_bits(), colonizer)).collect(),
            ships: ships
                .iter()
                .map(|(&id, &ShipProc { planet, active, colonists_left, colonists_at_start, population_at_start, next_launch, made_row })| {
                    (id, planet, active, colonists_left.to_bits(), colonists_at_start.to_bits(), population_at_start.to_bits(), next_launch, made_row)
                })
                .collect(),
        }
    }

    /// Rebuild from a snapshot record: ascending ids, entities that exist, planets
    /// that are Producer planets (the only ones the sim gives a row), and a colonizer link that agrees with its ship's order.
    /// An active ship's planet has a row, which may name another ship of its owner (beam ships work side by side).
    pub(crate) fn from_rec(rec: ColoniesRec, exists: impl Fn(EntityId) -> bool, producer: impl Fn(EntityId) -> bool) -> Option<Colonies> {
        if rec.version != 1
            || !rec.planets.windows(2).all(|w| w[0].0 < w[1].0)
            || !rec.ships.windows(2).all(|w| w[0].0 < w[1].0)
        {
            return None;
        }
        const LIMIT: i64 = 1_000_000_000i64 << 32;
        let in_range = |bits: i64| (-LIMIT..=LIMIT).contains(&bits);
        if !rec.planets.iter().all(|r| in_range(r.1))
            || !rec.ships.iter().all(|r| (0..=LIMIT).contains(&r.3) && (0..=LIMIT).contains(&r.4) && r.3 <= r.4 && in_range(r.5))
        {
            return None;
        }
        let planets: BTreeMap<_, _> = rec
            .planets
            .into_iter()
            .map(|(id, pop, colonizer)| (id, PlanetRow { population: Fixed::from_bits(pop), colonizer }))
            .collect();
        let ships: BTreeMap<_, _> = rec
            .ships
            .into_iter()
            .map(|(id, planet, active, left, start, pop0, next_launch, made_row)| {
                (id, ShipProc {
                    planet,
                    active,
                    colonists_left: Fixed::from_bits(left),
                    colonists_at_start: Fixed::from_bits(start),
                    population_at_start: Fixed::from_bits(pop0),
                    next_launch,
                    made_row,
                })
            })
            .collect();
        // `made_row` only goes with an active order (the row is made when pods start).
        if ships.values().any(|p| p.made_row && !p.active) {
            return None;
        }
        let linked = |ship: EntityId, planet: EntityId| ships.get(&ship).is_some_and(|p| p.active && p.planet == planet);
        let ok = planets.keys().all(|&id| exists(id) && producer(id))
            && planets.iter().all(|(&id, r)| r.colonizer.is_none_or(|s| linked(s, id)))
            && ships.iter().all(|(&id, p)| {
                exists(id) && exists(p.planet) && producer(p.planet) && (!p.active || planets.contains_key(&p.planet))
            });
        ok.then_some(Colonies { planets, ships, ..Colonies::default() })
    }

    /// A sample with a planet row and an active colonizing ship (digest pin).
    #[cfg(test)]
    pub(crate) fn sample_for_test() -> Colonies {
        let (ship, planet) = (EntityId(2), EntityId(1));
        let mut c = Colonies::default();
        c.planets.insert(planet, PlanetRow { population: Fixed::from_int(300), colonizer: Some(ship) });
        c.ships.insert(
            ship,
            ShipProc { planet, active: true, colonists_left: Fixed::from_int(700), colonists_at_start: Fixed::from_int(1000), population_at_start: Fixed::ZERO, next_launch: 450, made_row: true },
        );
        c
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("colonies-v1");
        h.u64(self.planets.len() as u64);
        for (id, r) in &self.planets {
            h.u64(u64::from(id.0));
            h.fixed(r.population);
            h.u64(r.colonizer.map_or(0, |c| u64::from(c.0)));
        }
        h.u64(self.ships.len() as u64);
        for (id, p) in &self.ships {
            h.u64(u64::from(id.0));
            h.u64(u64::from(p.planet.0));
            h.u64(u64::from(p.active));
            h.fixed(p.colonists_left);
            h.fixed(p.colonists_at_start);
            h.fixed(p.population_at_start);
            h.u64(p.next_launch);
            h.u64(u64::from(p.made_row));
        }
        self.hash_beams(h);
        self.flights.hash_into(h);
    }
}

fn alive(e: &Entity) -> bool {
    e.hull[0] > Fixed::ZERO && !e.flags.contains(UnitFlags::DYING)
}

impl Sim {
    pub(crate) fn add_planet_garrison(&mut self, planet: EntityId, crew: Fixed, rules: &PopulationRules) {
        if let Some(planet) = self.units.get_mut(planet) {
            let max = pod::garrison_limit(self.colonies.row(planet.id).map_or(Fixed::ZERO, |row| row.population), rules);
            let now = planet.crew.map_or(Fixed::ZERO, |[now, _]| now);
            let value = Fixed::from_bits(now.to_bits().saturating_add(crew.to_bits()));
            planet.crew = Some([value.max(Fixed::ZERO).min(max), max]);
        }
    }

    /// A planet's maximum crew follows its population's band: every write of the population sets it again and cuts
    /// the crew to it (Armada II family, read from the executable, static). A planet without crew stays without.
    fn fit_planet_garrison(&mut self, planet: EntityId, rules: &PopulationRules) {
        let Some(people) = self.colonies.row(planet).map(|row| row.population) else { return };
        if let Some(planet) = self.units.get_mut(planet) && let Some([now, _]) = planet.crew {
            let max = pod::garrison_limit(people, rules);
            planet.crew = Some([now.min(max), max]);
        }
    }

    /// Whether a unit is a derelict: it takes no Colonize order and does not go on colonizing.
    fn is_derelict(&self, id: EntityId) -> bool {
        self.subsystems.get(id).is_some_and(|row| row.derelict)
    }

    pub(crate) fn beam_colony_orders<'a>(&'a self, db: &'a ContentDb) -> impl Iterator<Item = EntityId> + 'a {
        self.colonies.ships.keys().copied().filter(move |&id| {
            self.units.get(id).and_then(|unit| db.unit(unit.def)).is_some_and(|def| can_cleanse(db, def))
        })
    }
    /// People on a planet, when it has a population row.
    pub fn planet_population(&self, planet: EntityId) -> Option<Fixed> {
        self.colonies.row(planet).map(|r| r.population)
    }

    pub fn colonies(&self) -> &Colonies {
        &self.colonies
    }

    /// `crewAccumulationRate` of the seat's race; zero when unknown.
    fn seat_crew_rate(&self, db: &ContentDb, p: PlayerId) -> Fixed {
        let Some(race) = self.seat_race(p).map(|r| r.trim().to_owned()) else { return Fixed::ZERO };
        db.rules()
            .crew()
            .and_then(|c| c.races.iter().find(|(k, _)| k.eq_ignore_ascii_case(&race)))
            .map_or(Fixed::ZERO, |(_, r)| *r)
    }

    /// `Order::Colonize`: see the module docs. False when no ship could take it.
    pub(crate) fn apply_colonize(&mut self, player: PlayerId, ships: &[EntityId], planet: EntityId) -> bool {
        let Some(db) = self.content.clone() else { return false };
        let Some(rules) = db.rules().population().copied() else { return false };
        let Some(pl) = self.units.get(planet).filter(|p| alive(p)) else { return false };
        if !db.unit(pl.def).is_some_and(|d| is_colonizable_planet(&db, d)) {
            return false;
        }
        let colonizer = self.colonies.row(planet).and_then(|r| r.colonizer).and_then(|c| self.units.get(c)).map(|c| c.owner);
        let (planet_owner, pop0) = (pl.owner, self.colonies.row(planet).map_or(Fixed::ZERO, |r| r.population));
        let mut ids: Vec<EntityId> = ships
            .iter()
            .copied()
            .filter(|&id| {
                !self.production.is_welding(id) && !self.colonies.flights.is_landing(id) && !self.is_derelict(id)
                    && self.units.get(id).filter(|u| alive(u)).is_some_and(|u| {
                        u.orderable()
                            && (!player.is_player() || u.owner == player)
                            // A mission's Colonize needs the special-forces flag (read from the executable, static).
                            && (player != PlayerId::SCRIPT || self.switches.get(id).special_forces)
                            && db.unit(u.def).is_some_and(|d| {
                                let beams = can_cleanse(&db, d);
                                is_colony_ship(&db, d)
                                    && (planet_owner == NEUTRAL || planet_owner == u.owner || beams)
                                    && colonizer.is_none_or(|other| !colonizer_bars(beams, u.owner, other))
                                    && (!beams || self.beam_colony_ready(&db, u, d))
                            })
                    })
            })
            .collect();
        ids.sort();
        ids.dedup();
        if ids.is_empty() {
            return false;
        }
        // Like every order that replaces what a craft is doing.
        self.weapons.stop_attack(&self.units, player, &ids);
        self.economy.cancel(self.content.as_deref(), &self.units, player, &ids);
        self.production.cancel(&db, &self.units, &mut self.economy, player, &ids);
        self.clear_scripted(player, &ids);
        for &id in &ids {
            self.watchdog.remove(id);
            self.movement.clear_waypoints(id);
            self.set_target(id, None);
            self.colonies.end_process(id, false);
            // The colonists of an order: `cfgPOP_SPARSE`, not the ODF's `colonists`.
            let colonists = rules.cap(1);
            let our_planet = self.units.get(id).is_some_and(|ship| planet_owner == NEUTRAL || ship.owner == planet_owner);
            self.colonies.ships.insert(
                id,
                ShipProc { planet, active: false, colonists_left: colonists, colonists_at_start: colonists, population_at_start: if our_planet { pop0 } else { Fixed::ZERO }, next_launch: 0, made_row: false },
            );
        }
        true
    }

    /// What other orders do to a colonizing ship, after the order was taken.
    /// Stop cancels; a replacing order just ends the colonization.
    pub(crate) fn colonies_after_order(&mut self, player: PlayerId, order: &Order) {
        if self.colonies.ships.is_empty() {
            return;
        }
        let (units, cancel): (&[EntityId], bool) = match order {
            Order::Stop { units } | Order::StandDown { units } | Order::StopKeepingQueue { units } => (units, true),
            Order::Move { units, queue: false, .. }
            | Order::MoveWarp { units, .. }
            | Order::Attack { units, .. }
            | Order::TacticalAttack { units, .. }
            | Order::Mine { units, .. }
            | Order::Patrol { units, .. }
            | Order::SearchAndDestroy { units }
            | Order::Scout { units }
            | Order::AttackAny { units }
            | Order::AttackPoint { units, .. }
            | Order::TacticalAttackPoint { units, .. }
            | Order::Guard { units, .. } => (units, false),
            Order::Build { builder, .. } | Order::BuildFacing { builder, .. } => (std::slice::from_ref(builder), false),
            _ => return,
        };
        for &id in units {
            if self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player) {
                self.colonies.end_process(id, cancel);
            }
        }
    }

    /// `Edit::PlanetPopulation` (mission `SetPlanetCivPop`): the population is
    /// set as given within +-1e9; growth cuts it to the cap on the next tick.
    /// STA64 policy: only a live Producer planet (the original has no type check).
    pub(crate) fn edit_planet_population(&mut self, id: EntityId, people: Fixed) -> bool {
        let Some(db) = self.content.clone() else { return false };
        let ok = self.units.get(id).filter(|u| alive(u)).is_some_and(|u| db.unit(u.def).is_some_and(|d| d.planet_role == Some(PlanetRole::Producer)));
        if !ok {
            return false;
        }
        let limit = Fixed::from_int(SCRIPT_LIMIT);
        let people = people.max(-limit).min(limit);
        self.colonies.planets.entry(id).or_insert(PlanetRow { population: Fixed::ZERO, colonizer: None }).population = people;
        if let Some(rules) = db.rules().population() {
            self.fit_planet_garrison(id, rules);
        }
        true
    }

    pub(crate) fn neutralize_scripted_planet(&mut self, id: EntityId) {
        if self.units.get(id).is_some_and(|planet| planet.owner.is_player()) && self.hand_planet(id, NEUTRAL) {
            self.edit_planet_population(id, Fixed::ZERO);
        }
    }

    /// A craft changed owner: its colonization ends.
    pub(crate) fn colonies_craft_transferred(&mut self, id: EntityId) {
        self.colonies.end_process(id, false);
        self.colonies.flights.discard_ship(id);
    }

    /// One tick of every colony ship, then every planet.
    pub(crate) fn step_colonies(&mut self) {
        if self.colonies.is_empty() {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        let Some(rules) = db.rules().population().copied() else { return };
        self.step_colony_flights(&db, &rules);
        self.step_colony_ships(&db, &rules);
        self.step_colony_planets(&db, &rules);
    }

    fn step_colony_ships(&mut self, db: &ContentDb, rules: &PopulationRules) {
        let ids: Vec<EntityId> = self.colonies.ships.keys().copied().collect();
        for id in ids {
            let Some(proc) = self.colonies.ships.get(&id).copied() else { continue };
            if self.is_derelict(id) {
                self.colonies.end_process(id, false);
                self.set_target(id, None);
                continue;
            }
            if let Some(gear) = self.units.get(id).and_then(|ship| db.unit(ship.def)).and_then(|def| beam::gear(db, def)) {
                self.step_colony_beam(id, proc, db, rules, gear);
                continue;
            }
            let seen = (|| {
                let (ship, planet) = (self.units.get(id).filter(|u| alive(u))?, self.units.get(proc.planet).filter(|u| alive(u))?);
                let (sdef, pdef) = (db.unit(ship.def)?, db.unit(planet.def)?);
                Some((ship.pos, ship.heading, ship.owner, ship.target.is_some(), planet.pos, planet.owner, sdef.class_radius(), pdef.class_radius(), pdef.planet_max_population, pod_of(db, sdef)?, sdef.movement.too_close_to_turn))
            })();
            let Some((spos, heading, owner, has_target, ppos, powner, sr, pr, level, pod, turn)) = seen else {
                self.colonies.end_process(id, false);
                continue;
            };
            let range = if pod.speed > Fixed::ZERO { distance(spos, ppos) } else { flat(spos, ppos) };
            if !in_colonize_range(range, pod.orbit_range, pr, sr) {
                if !has_target {
                    let mut to = approach_point(ppos, spos, heading, pr, sr, pod.orbit_range);
                    if pod.speed > Fixed::ZERO { to.y = ppos.y; }
                    self.set_target(id, Some(to));
                    self.movement.clear_waypoints(id);
                }
                continue;
            }
            if powner != NEUTRAL && powner != owner {
                self.colonies.end_process(id, false);
                self.set_target(id, None);
                continue;
            }
            match (proc.active, self.colonies.row(proc.planet).and_then(|r| r.colonizer)) {
                (_, Some(other)) if other != id => {
                    self.colonies.end_process(id, false);
                    self.set_target(id, None);
                    continue;
                }
                (false, _) => {
                    let made_row = !self.colonies.planets.contains_key(&proc.planet);
                    self.colonies.planets.entry(proc.planet).or_insert(PlanetRow { population: Fixed::ZERO, colonizer: None }).colonizer = Some(id);
                    if let Some(p) = self.colonies.ships.get_mut(&id) {
                        p.made_row = made_row;
                        p.active = true;
                        p.next_launch = self.clock;
                    }
                    self.movement.clear_waypoints(id);
                }
                _ => {}
            }
            // While it launches pods the ship circles the planet (read from the executable, static).
            let to = orbit_point(ppos, spos, pod.orbit_range + pr, turn);
            self.set_target(id, to);
            let step = self.colonies.fire(id, self.clock, pod, rules.cap(level), || {
                let Some(ship) = self.units.get(id) else { return false; };
                let Some(def) = db.unit(ship.def) else { return false; };
                let Some(weapon) = def.hardpoints.first().and_then(|hp| db.weapon(hp.weapon.key)) else { return false; };
                (!db.rules().custom_fire_arcs() || weapon.custom_arc.is_none_or(|arc| arc.allows(ship.heading, ship.pos, ppos)))
                    && self.weapons.ammunition.spend(ship, def, weapon.ammunition_cost)
            });
            match step {
                PodStep::Launched(payload) => self.colonies.flights.launch(id, proc.planet, owner, spos, payload),
                PodStep::Complete if pod.speed > Fixed::ZERO => {
                    self.begin_colony_landing(id, proc.planet, owner, powner, distance(spos, ppos) - pr, rules);
                }
                PodStep::Complete => self.finish_colonization(id, proc.planet, owner, powner),
                PodStep::Waiting => {}
            }
        }
    }

    /// The pods are done: the planet is the ship owner's and the ship is consumed.
    fn finish_colonization(&mut self, ship: EntityId, planet: EntityId, owner: PlayerId, planet_owner: PlayerId) {
        self.colonies.end_process_keeping(ship, false, true);
        // A refused transfer (eliminated seat, unrepresentable owner) keeps the ship.
        if planet_owner != owner && !self.hand_planet(planet, owner) {
            return;
        }
        self.retire(ship);
    }

    /// A planet that is colonized or neutralized changes sides outright: others see
    /// its new owner, not the former one as after a plain transfer, and an attack
    /// order given under another relation (enemy, ally, neutral) ends (read from
    /// the executable, static; measured on stock Armada II for the neutralized
    /// planet: ordered and automatic fire stop).
    pub(crate) fn hand_planet(&mut self, planet: EntityId, to: PlayerId) -> bool {
        let before = self.views_of_target(planet);
        if !self.transfer_owner(PlayerId::SCRIPT, planet, to) {
            return false;
        }
        self.perception.remove(planet);
        self.end_attacks_under_a_new_view(planet, &before);
        true
    }

    fn step_colony_planets(&mut self, db: &ContentDb, rules: &PopulationRules) {
        let ids: Vec<EntityId> = self.colonies.planets.keys().copied().collect();
        for id in ids {
            let Some(pl) = self.units.get(id).filter(|u| u.hull[0] > Fixed::ZERO) else {
                continue;
            };
            let Some(pdef) = db.unit(pl.def) else { continue };
            let (cap, civ, owner) = (rules.cap(pdef.planet_max_population), pdef.planet_civilian_population_modifier, pl.owner);
            let Some(pop) = self.colonies.row(id).map(|r| r.population) else { continue };
            let was_owned = owner.is_player();
            // Max crew 0 neutralizes an owned planet on the next tick; population is kept.
            let owner = if owner.is_player() && pop <= Fixed::ZERO && self.hand_planet(id, NEUTRAL) { NEUTRAL } else { owner };
            let step = if owner.is_player() && pop >= rules.cap(1) {
                growth_per_second(pop, cap, self.seat_crew_rate(db, owner), civ, rules.civilian_rate_modifier) / Fixed::from_int(TICK_HZ as i32)
            } else {
                Fixed::ZERO
            };
            if let Some(r) = self.colonies.planets.get_mut(&id) {
                r.population = (pop + step).max(Fixed::ZERO).min(cap);
                // A planet nobody owns or settles has no population write in the original.
                if was_owned || r.colonizer.is_some() {
                    self.fit_planet_garrison(id, rules);
                }
            }
        }
    }

    /// Crew per second each owned finished planet with people gives its owner.
    pub(crate) fn colony_crew_income(&self, db: &ContentDb) -> Vec<(PlayerId, Fixed)> {
        let Some(rules) = db.rules().population() else { return Vec::new() };
        let heavy = rules.cap(4);
        self.colonies
            .planets
            .iter()
            .filter_map(|(&id, row)| {
                let u = self.units.get(id).filter(|u| alive(u) && u.owner.is_player() && u.progress.is_none_or(|p| p >= Fixed::ONE))?;
                Some((u.owner, crew_per_second(row.population, heavy, self.seat_crew_rate(db, u.owner))))
            })
            .filter(|(_, r)| *r > Fixed::ZERO)
            .collect()
    }

    /// The planets with a population row, for the view.
    pub(crate) fn colony_views(&self) -> Vec<ColonyView> {
        let rules = self.content.as_deref().and_then(|db| db.rules().population());
        self.colonies
            .planets
            .iter()
            .map(|(&id, r)| {
                let level = self.content.as_deref().and_then(|db| db.unit(self.units.get(id)?.def)).map_or(0, |d| d.planet_max_population);
                ColonyView { id, population: r.population, max_population: rules.map_or(Fixed::ZERO, |p| p.cap(level)), colonizer: r.colonizer }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
