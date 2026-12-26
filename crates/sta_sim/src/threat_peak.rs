//! Armada II family: each team's peak threat, which an automatic temporal (stasis) weapon with
//! `AItargetLocation` is aimed at when its first location score does not apply
//! (`specials::automatic`).
//!
//! # The peak (read from the executables, static; the same in stock and Roots)
//!
//! A team's unit pass starts from a peak of zero and adds up the threat per cell, unit after unit in
//! creation order (STA64: ascending id). Whenever the team sees the unit just added and the unit's
//! cell, this unit included, now holds strictly more than the peak so far, that sum becomes the peak
//! and the unit's own x and z its place. So the peak is the place of a unit and not of a cell; a
//! unit out of sight raises its cell's sum but never takes the peak; the first of two equal sums
//! keeps it; and the spread to neighbouring cells, which comes afterwards, does not count.
//!
//! - Which units: every craft and station on the map of an owner the team does not count as an ally,
//!   the neutral owner included (`economy::threatening`). With the Fleet Operations hooks (3.x, 4.0
//!   and Roots) not one in any cloak state or of a class with `IamGameToTheDeathCondition = 0` (read
//!   from the hooks, static).
//! - A unit's value: its maximum hull times its `attackPower`; with the Fleet Operations hooks its
//!   maximum hull and shields together, times `attackPower` (read from the hooks, static).
//! - Sight: the team's own scan, not its allies'.
//!
//! # When
//!
//! Every team, a human one too, takes its pass on its slot of the recompute period ([`map_pass_due`])
//! and keeps the peak until the next one, also when the unit has moved on or died since. A human
//! team's period is the base plan's. A computer player's is its current plan's, which only its host
//! knows, and a station's distress call forces a pass between; so the seat's planner sends
//! [`CommandKind::MapPass`](crate::command::CommandKind::MapPass) whenever its pass falls due, and
//! from its first report on the seat follows these. While a mission script has the seat's computer
//! player switched off nobody reports, and the base plan's slot counts again (STA64's rule).
//! The neutral owner has no pass.
//!
//! Kept only for content with such a weapon ([`ContentDb::reads_threat_peak`]). Saved in a record
//! appended in the development format, and in the digest once any exists.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, Profile};
use sta_core::{Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use crate::Sim;
use crate::economy::{ThreatGrid, sat_add, threat_value, threatening};
use crate::relations::Diplomacy;
use crate::world::Fnv;

/// Game ticks per AI step: the engines run one computer-player pass per tenth of a second (bench
/// measurement of the original).
pub const AI_STEP_TICKS: Tick = TICK_HZ as Tick / 10;

/// Whether team `player`'s map pass falls on `clock`: on the first tick of each AI step whose
/// count, taken modulo the period, is the team's number (one more than the seat's id). The
/// engines take the remainder in C, so a negative period acts as its size; with a zero period
/// they would divide by zero, and STA64 runs no pass (its rule). Where the step count starts
/// against the game clock was not measured (interim: at clock zero).
pub fn map_pass_due(clock: Tick, period: i32, player: PlayerId) -> bool {
    let period = u64::from(period.unsigned_abs());
    period != 0 && clock.is_multiple_of(AI_STEP_TICKS) && (clock / AI_STEP_TICKS) % period == u64::from(player.0) + 1
}

/// The highest cell sum a seen unit reached, and that unit's place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Peak {
    pub threat: Fixed,
    pub x: Fixed,
    pub z: Fixed,
}

/// One team's row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Row {
    /// The seat's computer player reports its passes.
    reported: bool,
    peak: Option<Peak>,
}

/// The rows as saved, ascending by seat.
pub(crate) type Rows = Vec<(PlayerId, Row)>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Peaks(BTreeMap<PlayerId, Row>);

impl Peaks {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn of(&self, seat: PlayerId) -> Option<Peak> {
        self.0.get(&seat)?.peak
    }

    fn edit(&mut self, seat: PlayerId, edit: impl FnOnce(&mut Row)) {
        let mut row = self.0.get(&seat).copied().unwrap_or_default();
        edit(&mut row);
        if row == Row::default() {
            self.0.remove(&seat);
        } else {
            self.0.insert(seat, row);
        }
    }

    pub(crate) fn rows(&self) -> Rows {
        let Peaks(rows) = self;
        rows.iter().map(|(&seat, &row)| (seat, row)).collect()
    }

    /// `None` unless ascending, without empty rows, each peak above zero and each seat's row one that
    /// `valid` (the seat, whether its computer player reports) accepts.
    pub(crate) fn from_rows(rows: Rows, valid: impl Fn(PlayerId, bool) -> bool) -> Option<Self> {
        let good = rows.windows(2).all(|w| w[0].0 < w[1].0)
            && rows.iter().all(|&(seat, row)| row != Row::default() && valid(seat, row.reported)
                && row.peak.is_none_or(|peak| peak.threat > Fixed::ZERO));
        good.then(|| Self(rows.into_iter().collect()))
    }

    /// Hash the rows, once any exists.
    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.0.is_empty() {
            return;
        }
        h.str("threat-peaks");
        h.u64(self.0.len() as u64);
        for (seat, row) in &self.0 {
            h.u64(u64::from(seat.0));
            h.u64(u64::from(row.reported));
            h.u64(u64::from(row.peak.is_some()));
            if let Some(peak) = row.peak {
                h.fixed(peak.threat);
                h.fixed(peak.x);
                h.fixed(peak.z);
            }
        }
    }
}

impl Sim {
    /// A computer player's report that its map pass falls due now. Refused from a human seat;
    /// accepted without effect for content that reads no peak.
    pub(crate) fn report_map_pass(&mut self, seat: PlayerId) -> bool {
        let Some(db) = self.content.clone().filter(|_| self.setup_computer_seat(seat)) else { return false };
        if db.reads_threat_peak() {
            let peak = self.threat_peak(&db, seat);
            self.threat_peaks.edit(seat, |row| *row = Row { reported: true, peak });
        }
        true
    }

    /// The passes of the teams whose slot of the base plan's period this tick is.
    pub(crate) fn step_threat_peaks(&mut self, db: &ContentDb) {
        let period = db.base_plan_period();
        let Some(seat) = self.players.iter().map(|p| p.0).find(|&seat| map_pass_due(self.clock, period, seat)) else { return };
        let reports = self.threat_peaks.0.get(&seat).is_some_and(|row| row.reported) && self.script_ai_team(seat) != Some(false);
        if reports || !db.reads_threat_peak() {
            return;
        }
        let peak = self.threat_peak(db, seat);
        self.threat_peaks.edit(seat, |row| row.peak = peak);
    }

    /// `team`'s unit pass on the current state.
    fn threat_peak(&mut self, db: &ContentDb, team: PlayerId) -> Option<Peak> {
        let grid = ThreatGrid::new(db, self.bounds)?;
        // Shields add to a unit's value, and units in a cloak state or left out of the victory count do not count.
        let hooks = match db.profile() {
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true, // Read from the hooks, static.
            Profile::Sta2Classic => false, // Read from the executable, static.
            // They keep no peak ([`ContentDb::reads_threat_peak`]).
            Profile::Sta1Classic | Profile::Native => false,
        };
        let dip = Diplomacy::new(&self.players, &self.relations);
        let own = crate::sensors::compute_memo(
            &mut self.nav.sight, &self.units, Some(db), dip, &self.specials, &self.subsystems, self.clock, self.bounds,
        ).own;
        let seen = own.iter().find(|(seat, _)| *seat == team).map_or(&[][..], |(_, ids)| ids.as_slice());
        let mut cells = BTreeMap::new();
        let mut best: Option<Peak> = None;
        for e in threatening(&self.units, dip, self.bounds, team) {
            if hooks && (self.specials.cloak_state(e.id).is_some()
                || db.unit(e.def).is_some_and(|def| def.fleet_policy.excluded_from_victory))
            {
                continue;
            }
            let toughness = if hooks { sat_add(e.hull[1], e.shields.max) } else { e.hull[1] };
            let sum = cells.entry(grid.clamped(e.pos)).or_insert(Fixed::ZERO);
            *sum = sat_add(*sum, threat_value(db, e, toughness));
            if *sum > best.map_or(Fixed::ZERO, |peak| peak.threat) && seen.binary_search(&e.id).is_ok() {
                best = Some(Peak { threat: *sum, x: e.pos.x, z: e.pos.z });
            }
        }
        best
    }

    /// The point an automatic weapon aimed at `peak` fires at: the peak's place, halfway between the
    /// map's lowest and highest points (read from the executable, static). Without a map: height zero.
    pub(crate) fn threat_peak_point(&self, peak: Peak) -> Vec3 {
        let y = self.bounds.map_or(Fixed::ZERO, |(low, high)| Fixed::from_bits(low.y.to_bits().midpoint(high.y.to_bits())));
        Vec3 { x: peak.x, y, z: peak.z }
    }
}
