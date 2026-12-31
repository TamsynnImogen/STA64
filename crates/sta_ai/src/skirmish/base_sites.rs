//! The bases an Armada II family computer player founds, and which of them a station is built at (read from the
//! executable, static; the Fleet Operations 3 and 4 hooks keep the routines, Roots' has one more slot and founds at
//! empty resources too, [`BaseRules`]).
//!
//! A seat keeps a table of numbered bases, each with a site, the object it was founded at and its own station grid
//! ([`station_sites`](super::station_sites)). For each station it orders, in this order:
//!
//! 1. **Unsafe bases go.** A place's danger is what the strategic map holds there: a two-thousandth of the
//!    shields lost beyond those destroyed, and a hundredth of the threat. A base is dropped when that is above 50 for base 0 and
//!    above 3 for the others, unless it is at most twice the danger of the safest resource object on the map.
//! 2. **The number asked for** is the build-list row's (`m_base_num`). A mining station asked for at a base that
//!    has one goes to the first free number instead.
//! 3. **A base of that number** becomes the current one. Otherwise, with no base yet, the first is founded at the
//!    side's starbase nearest the builder, else at the builder; then a starbase founds the asked base beside a
//!    planet, or at a resource where there is no planet, and a mining or trading station founds it at a resource.
//!    Any other station founds none and stays with the current base.
//! 4. **The point** is searched on the current base's grid; with none free, on the next base's, and so on round the
//!    table. With none free anywhere nothing is ordered.
//!
//! STA64's own: with every base dropped the original orders nothing until a starbase, mining or trading station founds
//! one again, and may stop building for good. Here the next station order founds base 0 again as at the start, in danger
//! or not (`docs/DIFFERENCES.md`).
//!
//! A planet's base lies its radius and `cfgPLANET_BASE_BUILD_BUFFER` from its centre, in a direction drawn from the
//! planner's own numbers. The planet is the one nearest the first base; the engine stops looking at the first planet,
//! in the order they came into the world, that a base stands at already. A resource base goes to the object that
//! scores highest: near base 0, in a safe place, with much of what the station handles, by the plan's
//! `resource_distance_multiplier`, `resource_health_multiplier` and tendencies, and at least
//! `cfgRESOURCE_LATINUM_SPACING` from what the other bases were founded at.
//!
//! In the games with the Fleet Operations hooks the current site is also where a computer player's `warpIn` results
//! fly to (`sta_sim`'s `base_sites`), so the planner reports it. What the hooks read once every base was dropped is
//! not established; the last site reported then stays.
//!
//! STA64's own too: a station's height is that of the object its base was founded at; the original draws one for most.

use serde::{Deserialize, Serialize};
use sta_content::resources::{DILITHIUM, LATINUM, METAL, SLOTS};
use sta_sim::economy::{WantedResource, base_resource};
use sta_sim::view::UnitFlags;
use sta_sim::world::EntityKind;

use super::rules::BaseRules;
use super::station_sites::StationSites;
use super::{BTreeMap, Command, CommandKind, ContentDb, ContentKey, EntityId, Fixed, Own, SkirmishController, Vec3, WorldView, dist};

/// A mining station within this of a base's site on both axes belongs to it (read from the
/// executable, static).
const BASE_REACH: i32 = 500;
/// The danger base 0 bears, and what the others bear (as [`BASE_REACH`]).
const BEARS: [i32; 2] = [50, 3];
/// How many times the safest resource's danger a base bears in any case (as [`BASE_REACH`]).
const BEARS_OF_SAFEST: i32 = 2;
/// Bases tried for one station at most (as [`BASE_REACH`]).
const TRIES: usize = 10;

/// One founded base.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Base {
    site: Vec3,
    /// The starbase, builder, planet or resource it was founded at.
    founder: EntityId,
    /// The points of its grid that sit out.
    points: StationSites,
}

/// The table of founded bases.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct BaseSites {
    founded: BTreeMap<usize, Base>,
    /// The engine's own count of bases, which a dropped base does not lower: a base numbered at or past it is not
    /// taken as founded.
    count: usize,
    current: usize,
    /// The site last reported to the sim.
    sent: Option<Vec3>,
}

impl BaseSites {
    fn found(&mut self, rules: BaseRules, number: usize, site: Vec3, founder: EntityId) {
        if number >= rules.slots {
            return;
        }
        self.founded.insert(number, Base { site, founder, points: StationSites::default() });
        self.current = number;
        if number >= self.count {
            self.count += 1;
        }
    }

    fn is_founder(&self, id: EntityId) -> bool {
        self.founded.values().any(|base| base.founder == id)
    }

    /// The base after `number` round the table.
    fn next(&self, number: usize) -> usize {
        if number + 1 >= self.count { 0 } else { number + 1 }
    }

    /// The current base's site.
    fn site(&self) -> Option<Vec3> {
        self.founded.get(&self.current).map(|base| base.site)
    }

    /// Every founded base's grid takes note of a site out of reach ([`StationSites::shut_in`]).
    pub(super) fn shut_in(&mut self, site: Vec3, from: Vec3) {
        for base in self.founded.values_mut() {
            base.points.shut_in(base.site, site, from);
        }
    }

    /// Whether the point `n` of base `number`'s grid sits out.
    #[cfg(test)]
    pub(super) fn rests(&self, number: usize, n: usize) -> bool {
        self.founded.get(&number).is_some_and(|base| base.points.rests(n))
    }
}

fn class_is(db: &ContentDb, key: ContentKey, class: &str) -> bool {
    db.unit(key).is_some_and(|def| def.class.0 == class)
}

/// The resource objects, with their class and what each has left, ascending id.
fn resources<'a>(db: &'a ContentDb, view: &'a WorldView) -> impl Iterator<Item = (EntityId, Vec3, &'a sta_content::UnitDef, [Fixed; SLOTS])> {
    view.mission_cargo.nodes.iter().filter_map(move |&(id, left)| {
        let unit = view.unit(id)?;
        Some((id, unit.pos, db.unit(unit.def)?, left))
    })
}

impl SkirmishController {
    /// Works the table for the station `what` that `builder` is about to be ordered to build for base `number`.
    pub(super) fn choose_base(&mut self, rules: BaseRules, view: &WorldView, own: &[Own], builder: &Own, what: ContentKey, number: usize) {
        let db = std::sync::Arc::clone(&self.cfg.content);
        let without_a_base = self.base_sites.count > 0 && self.base_sites.founded.is_empty();
        self.drop_unsafe_bases(&db, view);
        if without_a_base {
            self.found_first_base(rules, &db, own, builder);
        }
        let mining = class_is(&db, what, "mining");
        let mut number = number;
        if mining && let Some(site) = self.base_sites.founded.get(&number).map(|base| base.site) {
            let reach = Fixed::from_int(BASE_REACH);
            let near = |p: Vec3| (p.x - site.x).abs() <= reach && (p.z - site.z).abs() <= reach;
            let taken = own.iter().any(|o| class_is(&db, o.def, "mining") && near(o.pos))
                || self.rig_jobs.values().any(|&(def, _, place)| class_is(&db, def, "mining") && near(place));
            if taken && let Some(free) = (0..rules.slots).find(|n| !self.base_sites.founded.contains_key(n)) {
                number = free;
            }
        }
        if number < self.base_sites.count && self.base_sites.founded.contains_key(&number) {
            self.base_sites.current = number;
            return;
        }
        if self.base_sites.count == 0 {
            self.found_first_base(rules, &db, own, builder);
        }
        // A trading station founds as a mining station does, but does not count as one of a base's.
        let site = if class_is(&db, what, "starbase") {
            self.planet_base(&db, view).or_else(|| self.resource_base(rules, &db, view, what))
        } else if mining || class_is(&db, what, "trading_station") {
            self.resource_base(rules, &db, view, what)
        } else {
            None
        };
        if let Some((founder, at)) = site {
            self.base_sites.found(rules, number, at, founder);
        }
    }

    /// Base 0, at the side's starbase nearest the builder, else at the builder.
    fn found_first_base(&mut self, rules: BaseRules, db: &ContentDb, own: &[Own], builder: &Own) {
        let start = own.iter().filter(|o| class_is(db, o.def, "starbase"))
            .min_by_key(|o| -> (Fixed, EntityId) { (dist(o.pos, builder.pos), o.id) })
            .unwrap_or(builder);
        self.base_sites.found(rules, 0, start.pos, start.id);
    }

    /// The first free point for the station `what`: on the current base's grid, else on the next base's that has one.
    pub(super) fn take_base_site(&mut self, view: &WorldView, builder: EntityId, what: ContentKey) -> Option<Vec3> {
        let start = self.base_sites.current;
        let mut found = None;
        for _ in 0..TRIES {
            let number = self.base_sites.current;
            found = self.base_sites.founded.get(&number)
                .and_then(|base| self.construction_site(view, builder, what, base.site, &base.points));
            if let Some((n, _)) = found {
                if let Some(base) = self.base_sites.founded.get_mut(&number) {
                    base.points.take(n);
                }
                break;
            }
            self.base_sites.current = self.base_sites.next(number);
            if self.base_sites.current == start {
                break;
            }
        }
        self.end_site_search();
        found.map(|(_, at)| at)
    }

    /// One more station was looked at: every base's resting points come nearer to their return.
    pub(super) fn end_site_search(&mut self) {
        self.base_sites.founded.values_mut().for_each(|base| base.points.searched());
    }

    /// Reports the current base's site to the sim when it changed, in the games whose `warpIn` flies there.
    pub(super) fn report_base(&mut self, out: &mut Vec<Command>) {
        let site = self.base_sites.site().map(|p| Vec3 { y: Fixed::ZERO, ..p });
        if self.cfg.content.profile().has_fo_hook() && let Some(at) = site && site != self.base_sites.sent {
            self.base_sites.sent = site;
            let seq = self.seq;
            self.seq += 1;
            out.push(Command { player: self.cfg.player, seq, kind: CommandKind::BaseSite(at) });
        }
    }

    /// How bad the place is, zero or below (0: no danger, or no strategic map).
    fn place_danger(&self, at: Vec3) -> Fixed {
        self.strategic.as_ref().map_or(Fixed::ZERO, |map| {
            map.death_differential_at(at).min(Fixed::ZERO) / Fixed::from_int(2000) - map.threat_at(at) / Fixed::from_int(100)
        })
    }

    fn drop_unsafe_bases(&mut self, db: &ContentDb, view: &WorldView) {
        let safest = resources(db, view).map(|(_, at, ..)| self.place_danger(at)).max();
        let unsafe_bases: Vec<usize> = self.base_sites.founded.iter().filter(|&(&number, base)| {
            let danger = self.place_danger(base.site).abs();
            danger > Fixed::from_int(BEARS[number.min(1)])
                // Without any resource object the engine compares with an enormous danger.
                && safest.is_some_and(|safest| {
                    let safest = if safest == Fixed::ZERO { Fixed::ONE } else { safest.abs() };
                    danger > safest * Fixed::from_int(BEARS_OF_SAFEST)
                })
        }).map(|(&number, _)| number).collect();
        for number in unsafe_bases {
            self.base_sites.founded.remove(&number);
        }
    }

    /// The planet nearest the first base, and the place beside it.
    fn planet_base(&mut self, db: &ContentDb, view: &WorldView) -> Option<(EntityId, Vec3)> {
        // With every base dropped the engine measures from the middle of the map's coordinates.
        let from = self.base_sites.founded.values().next().map_or(Vec3::ZERO, |base| base.site);
        let planet = view.units.iter()
            .filter(|unit| !unit.flags.contains(UnitFlags::DYING) && is_planet(db, unit.def))
            .take_while(|unit| !self.base_sites.is_founder(unit.id))
            .min_by_key(|unit| (dist(unit.pos, from), unit.id))?;
        Some((planet.id, self.founding_place(db, planet.def, planet.pos)))
    }

    /// The resource object that scores highest for the station `what`, and the place there.
    fn resource_base(&mut self, rules: BaseRules, db: &ContentDb, view: &WorldView, what: ContentKey) -> Option<(EntityId, Vec3)> {
        let def = db.unit(what)?;
        let handles = def.station_mining.and_then(|mining| mining.can_handle).unwrap_or([false; SLOTS]);
        let race = view.attrs.seats.iter().find(|seat| seat.player == self.cfg.player).and_then(|seat| seat.race.as_deref())
            .unwrap_or(&self.cfg.race);
        let stock = view.player(self.cfg.player).map_or(&[][..], |me| &me.resources[..]);
        let wanted = base_resource(race, handles, &self.plan_sent.unwrap_or_default(), stock)?;
        let standing = |id: EntityId| view.unit(id).filter(|unit| !unit.flags.contains(UnitFlags::DYING)).map(|unit| unit.pos);
        let home = self.base_sites.founded.get(&0).and_then(|base| standing(base.founder));
        let spacing = db.rules().cfg.resource_base_spacing();
        let taken: Vec<Vec3> = self.base_sites.founded.values().filter_map(|base| standing(base.founder)).collect();
        let plan = self.cfg.params.plan.values();
        let mut best: Option<(Fixed, EntityId, Vec3)> = None;
        for (id, at, node, left) in resources(db, view) {
            let has = |res: usize| left[res] != Fixed::ZERO;
            let suits = match wanted {
                WantedResource::Any => true,
                WantedResource::One(res) => handles[res] && (rules.at_empty_resources || has(res)),
            };
            if !suits || self.base_sites.is_founder(id) || taken.iter().any(|&p| dist(p, at) < spacing) {
                continue;
            }
            let away = home.map_or(Fixed::ZERO, |home| dist(home, at));
            let mut score = self.place_danger(at);
            if away > Fixed::ZERO {
                score = score + plan.resource_distance_multiplier / away.max(Fixed::ONE);
            }
            for res in (0..SLOTS).filter(|&res| handles[res]) {
                let mut amount = left[res] * plan.resource_health_multiplier;
                if node.node_income.and_then(|node| node.infinite) == Some(true) {
                    amount = amount * Fixed::from_f64(1.25);
                }
                score = score + amount;
                if has(res) {
                    score = match res {
                        DILITHIUM => score * plan.resource_dilithium_tendency,
                        LATINUM => score * plan.resource_latinum_tendency,
                        METAL => score * plan.resource_metal_tendency,
                        _ => score,
                    };
                }
            }
            if score > best.map_or(Fixed::ZERO, |(best, ..)| best) {
                best = Some((score, id, at));
            }
        }
        let (_, id, at) = best?;
        let def = view.unit(id)?.def;
        Some((id, self.founding_place(db, def, at)))
    }

    /// The site of a base founded at the object of class `def` at `at`: a planet's lies beside it, in a drawn direction.
    fn founding_place(&mut self, db: &ContentDb, def: ContentKey, at: Vec3) -> Vec3 {
        let Some(planet) = db.unit(def).filter(|_| is_planet(db, def)) else { return at };
        // The engine draws a whole number of steps from half a turn left to half a turn right.
        const STEPS: u64 = 100_000;
        let step = self.next_u64() % (STEPS + 1);
        let angle = Fixed::from_f64(std::f64::consts::PI) * (Fixed::from_int(step as i32) / Fixed::from_int(STEPS as i32 / 2) - Fixed::ONE);
        let (x, z) = sta_sim::kinematics::rotate_by((Fixed::ZERO, Fixed::ONE), -angle);
        let away = planet.class_radius() + db.rules().cfg.planet_base_distance();
        Vec3 { x: at.x + x * away, y: at.y, z: at.z + z * away }
    }
}

/// Whether the class is a planet.
fn is_planet(db: &ContentDb, def: ContentKey) -> bool {
    db.unit(def).is_some_and(|def| EntityKind::of_def(def) == EntityKind::Resource && matches!(def.class.0.as_str(), "planet" | "planet_obj"))
}

#[cfg(test)]
#[path = "base_sites_tests.rs"]
mod tests;
