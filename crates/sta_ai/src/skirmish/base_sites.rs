//! The base sites a Fleet Operations computer player founds, for the sim's `warpIn`
//! (`sta_sim`'s `base_sites`): its warp-in results fly to the current one.
//!
//! The engine's base building keeps a table of numbered bases and works on it once for each
//! station it orders, before the station's own place is searched (read from the executable,
//! static; Roots keeps the routines):
//!
//! - The order asks for a base by the build-list row's base number (`m_base_num`). A founded base
//!   of that number becomes the current one.
//! - Otherwise, with no base at all yet, the first is founded at the side's starbase nearest the
//!   builder, else at the builder; then a starbase, a mining station or a trading station founds
//!   the asked base. Any other station founds none and stays with the current base.
//! - A mining station asked for at a base that has one already founds the first free number.
//! - So the current base is the one the last station was ordered at, usually the one founded last.
//!   Losing its stations clears nothing.
//!
//! What STA64's planner decides differently, and what the table therefore holds: the engine founds
//! a starbase's base beside a planet and a mining station's at a resource, and tries the station
//! there first. STA64's planner stands every station around its start, so a base founded by a
//! station is at that station's own ordered place, and results fly to where the side really
//! builds. The planner never gives a place up as unsafe either, where the engine drops such a base
//! at its next station order.

use serde::{Deserialize, Serialize};

use super::{BTreeMap, Command, CommandKind, ContentDb, ContentKey, EntityId, Fixed, Own, SkirmishController, Vec3, dist};

/// The bases the engine founds are numbered below this (read from the executable, static).
const NUMBERS: usize = 10;
/// A mining station within this of a base's site on both axes belongs to it (read from the
/// executable, static).
const BASE_REACH: i32 = 500;

/// The table of founded bases.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct BaseSites {
    founded: BTreeMap<usize, Vec3>,
    /// The engine's own count of bases: a base numbered at or past it is not taken as founded.
    count: usize,
    current: Option<usize>,
    /// The site last reported to the sim.
    sent: Option<Vec3>,
}

impl BaseSites {
    fn found(&mut self, number: usize, at: Vec3) {
        if number >= NUMBERS {
            return;
        }
        self.founded.insert(number, at);
        self.current = Some(number);
        if number >= self.count {
            self.count += 1;
        }
    }

    /// One station order asking for base `number`: `start` is where a first base is founded,
    /// `founding` where this station founds one when its base is not there.
    fn order(&mut self, number: usize, start: Vec3, founding: Option<Vec3>) {
        if number < self.count && self.founded.contains_key(&number) {
            self.current = Some(number);
            return;
        }
        if self.count == 0 {
            self.found(0, start);
        }
        if let Some(at) = founding {
            self.found(number, at);
        }
    }

    fn site(&self) -> Option<Vec3> {
        self.founded.get(&self.current?).copied()
    }
}

fn class_is(db: &ContentDb, key: ContentKey, class: &str) -> bool {
    db.unit(key).is_some_and(|def| def.class.0 == class)
}

impl SkirmishController {
    /// Works the table for the station `what` that `builder` is about to be ordered to build at
    /// `at` for base `number`, and reports the current site when it changed.
    pub(super) fn note_station_order(&mut self, own: &[Own], builder: &Own, what: ContentKey, number: usize, at: Vec3, out: &mut Vec<Command>) {
        let db = std::sync::Arc::clone(&self.cfg.content);
        if !db.profile().has_fo_hook() {
            return;
        }
        let mining = class_is(&db, what, "mining");
        let mut number = number;
        if mining && let Some(&site) = self.base_sites.founded.get(&number) {
            let reach = Fixed::from_int(BASE_REACH);
            let near = |p: Vec3| (p.x - site.x).abs() <= reach && (p.z - site.z).abs() <= reach;
            let taken = own.iter().any(|o| class_is(&db, o.def, "mining") && near(o.pos))
                || self.rig_jobs.values().any(|&(def, _, place)| class_is(&db, def, "mining") && near(place));
            if taken && let Some(free) = (0..NUMBERS).find(|n| !self.base_sites.founded.contains_key(n)) {
                number = free;
            }
        }
        let start = own.iter().filter(|o| class_is(&db, o.def, "starbase"))
            .min_by_key(|o| -> (Fixed, EntityId) { (dist(o.pos, builder.pos), o.id) })
            .map_or(builder.pos, |o| o.pos);
        // A trading station founds as a mining station does, but does not count as one of a base's.
        let founding = (mining || ["starbase", "trading_station"].iter().any(|class| class_is(&db, what, class))).then_some(at);
        self.base_sites.order(number, start, founding);
        let site = self.base_sites.site().map(|p| Vec3 { y: Fixed::ZERO, ..p });
        if let Some(at) = site.filter(|_| site != self.base_sites.sent) {
            self.base_sites.sent = site;
            let seq = self.seq;
            self.seq += 1;
            out.push(Command { player: self.cfg.player, seq, kind: CommandKind::BaseSite(at) });
        }
    }
}

#[cfg(test)]
#[path = "base_sites_tests.rs"]
mod tests;
