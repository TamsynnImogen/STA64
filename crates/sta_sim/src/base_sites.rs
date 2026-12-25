//! Fleet Operations: the base site each computer player last worked at, for `warpIn`.
//!
//! The hooks send a computer owner's warp-in results, when the weapon has no target and no point,
//! to the current site of the side's base-building record at height zero, and to the source when
//! the side has none (read from the 3.x, 4.0 and Roots hooks, static). The site is the computer
//! player's decision, taken when it orders a station, not when one is finished, and nothing clears
//! it when the stations there are lost. Which site is current is `sta_ai`'s to say: the seat's
//! planner reports it with [`CommandKind::BaseSite`](crate::command::CommandKind::BaseSite)
//! whenever it changes, so every peer and every replay holds the same one.
//!
//! Saved in a record appended in the development format, and in the digest once any exists.

use sta_core::{Fixed, PlayerId, Vec3};

use crate::Sim;
use crate::world::Fnv;

/// The sites, ascending by seat; heights zero.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BaseSites(Vec<(PlayerId, Vec3)>);

impl BaseSites {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn get(&self, seat: PlayerId) -> Option<Vec3> {
        self.0.binary_search_by_key(&seat, |row| row.0).ok().map(|i| self.0[i].1)
    }

    pub(crate) fn set(&mut self, seat: PlayerId, at: Vec3) {
        let at = Vec3 { y: Fixed::ZERO, ..at };
        match self.0.binary_search_by_key(&seat, |row| row.0) {
            Ok(i) => self.0[i].1 = at,
            Err(i) => self.0.insert(i, (seat, at)),
        }
    }

    /// The snapshot record.
    pub(crate) fn rows(&self) -> &[(PlayerId, Vec3)] {
        let BaseSites(rows) = self;
        rows
    }

    /// `None` unless ascending, at height zero and each of a seat `valid` accepts.
    pub(crate) fn from_rows(rows: Vec<(PlayerId, Vec3)>, valid: impl Fn(PlayerId) -> bool) -> Option<Self> {
        let good = rows.windows(2).all(|w| w[0].0 < w[1].0) && rows.iter().all(|&(seat, at)| at.y == Fixed::ZERO && valid(seat));
        good.then_some(Self(rows))
    }

    /// Hash the sites, once any exists.
    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if !self.0.is_empty() {
            h.str("computer-base-sites");
            h.u64(self.0.len() as u64);
            for (seat, at) in &self.0 {
                h.u64(u64::from(seat.0));
                h.u64(at.x.to_bits() as u64);
                h.u64(at.z.to_bits() as u64);
            }
        }
    }
}

impl Sim {
    /// Take a computer player's report of its current base site. Refused from a human seat and
    /// in a game whose hooks do not read it.
    pub(crate) fn set_base_site(&mut self, seat: PlayerId, at: Vec3) -> bool {
        if !self.setup_computer_seat(seat) || !self.content.as_deref().is_some_and(|db| db.profile().has_fo_hook()) {
            return false;
        }
        self.base_sites.set(seat, at);
        true
    }

    /// The base site `seat`'s warp-in results fly to: `None` for a side that is not computer
    /// controlled now (a mission script can switch that, `ai_team`) or has founded no base.
    pub(crate) fn computer_base_site(&self, seat: PlayerId) -> Option<Vec3> {
        let computer = self.script_ai_team(seat).unwrap_or_else(|| self.setup_computer_seat(seat));
        if computer { self.base_sites.get(seat) } else { None }
    }
}
