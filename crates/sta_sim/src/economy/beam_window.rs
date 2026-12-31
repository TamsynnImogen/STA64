//! When a miner with a mining beam earns: the beam's shots, and the single-player campaign's
//! difficulty factor on the human player's mining.
//!
//! Armada I (read from the executable, static): each shot moves one fixed amount
//! ([`MiningYield::LumpPerBeamShot`]), however long the beam is drawn. Its freighters fire by the same clock, which
//! then holds no live shots. The rest of this text is the Armada II family's.
//!
//! Beam window (read from the executable, static; the Fleet Operations hooks and Roots leave it
//! alone, derived): a freighter credits a node only while one of its mining-beam shots lives. The
//! freighter that works the node fires its mining weapon whenever the weapon's shot delay has run
//! out, without waiting for the previous beam; each shot lives the mining ordnance's `lifeSpan`,
//! and every live shot mines the node's rate, so shots add up when `lifeSpan` is longer than the
//! shot delay. A shot whose ordnance sets no `lifeSpan` lives on while the freighter works the
//! node. Taking another resource from the node ends the live shots. No new shot is fired once the
//! hold is full. A station on a planet's ring counts its live shots the same way, from its own
//! mining weapon (`orbital`).
//!
//! INTERIM, STA64's own: a shot mines from the tick it is fired for `lifeSpan` worth of ticks (at
//! least one); the delay before the original's beam first hits and the frame its life runs out on
//! are not measured. A shot still alive when the freighter stops working the node (a stop, a move,
//! a full hold, the trip to the dock, a pause) keeps mining from the freighter's node for the rest of its
//! `lifeSpan` (read from the Armada II and Roots executables,
//! static; FO3/FO4 derived), ending early only if the freighter or node is gone or the freighter
//! switches to another resource. The shot delay is the weapon's own, without the crew and effect
//! factors of combat weapons (the shipped mining weapons turn the crew factor off). Shots without
//! a `lifeSpan` count up to [`MAX_LIVE`].
//!
//! Difficulty (read from the executable, static; hooks and Roots derived): in a single-player
//! campaign mission the human player's freighter and orbital yields are multiplied by
//! `EASY_MINING_MODIFIER` on easy and `HARD_MINING_MODIFIER` on hard and hardcore
//! (`sta_content::CfgRules::mining_difficulty_factor`); computer players, skirmish and network
//! games never. Resolved once at the start ([`mining_difficulty`]) and saved with the match.

use std::collections::BTreeMap;

use sta_content::ContentDb;
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, Tick};

use super::Economy;
use super::rules::MiningYield;
use crate::world::{Entities, Fnv};

/// The most live shots one miner counts: a shot without a `lifeSpan` never ends while the work goes
/// on, so the count is cut here to keep the yield in range (STA64's own bound).
pub(super) const MAX_LIVE: u64 = 1_000;

/// One freighter's mining weapon: when it fires next and when its live shots end.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct BeamClock {
    /// The resource its live shots mine.
    res: u8,
    /// The first tick the weapon may fire again.
    next_shot: Tick,
    /// The tick each live shot ends on (exclusive), oldest first; `Tick::MAX` for a shot without a
    /// `lifeSpan`.
    ends: Vec<Tick>,
}

/// A saved [`BeamClock`]: `(freighter, resource, next shot, shot ends)`.
pub(crate) type BeamRow = (EntityId, u8, Tick, Vec<Tick>);

/// The mining weapon a freighter of `def` mines `res` with, in a game where the beam's shots decide what it
/// brings in: a hardpoint whose weapon's ordnance is a mining beam.
fn mining_weapon(db: &ContentDb, def: ContentKey, res: u8) -> Option<&sta_content::WeaponDef> {
    if MiningYield::of(db.profile()) == MiningYield::FreighterRateEveryTick {
        return None;
    }
    let unit = db.unit(def)?;
    let i = sta_content::weapon::mining_hardpoint(db, unit, usize::from(res))?;
    db.weapon(unit.hardpoints[i].weapon.key)
}

/// Shots a station's mining weapon `w` has alive on `tick`, its shots fired every shot delay from
/// tick 0 and each living `lifeSpan` worth of ticks (at least one); a shot without a `lifeSpan`
/// never ends, up to [`MAX_LIVE`]. INTERIM, STA64's own: those endless shots are counted from tick
/// 0, not from when the station was finished (no shipped station lacks a `lifeSpan`).
pub(super) fn station_live_shots(w: &sta_content::WeaponDef, tick: Tick) -> u64 {
    let delay = w.refire.max(1);
    let newest = tick / delay;
    if w.endless_mining_beam {
        return (newest + 1).min(MAX_LIVE);
    }
    let life = w.duration.max(1);
    // The oldest shot still alive: the first fired after `tick - life`.
    let oldest = (tick + 1).saturating_sub(life).div_ceil(delay);
    (newest + 1).saturating_sub(oldest).min(MAX_LIVE)
}

impl Economy {
    /// What the mining beam of the freighter `id` (of `def`), working its node for `res`, brings in on this tick,
    /// before the limits: fires a shot when the weapon is ready. Armada II family: `rate` for each live shot;
    /// Armada I: the shot's fixed amount. `None`: no beam decides (Native, or no mining-beam weapon), so it mines
    /// `rate` every tick.
    pub(super) fn beam_yield(&mut self, db: &ContentDb, def: ContentKey, id: EntityId, res: u8, rate: Fixed, tick: Tick) -> Option<Fixed> {
        let w = mining_weapon(db, def, res)?;
        let clock = self.beams.entry(id).or_insert_with(|| BeamClock { res, ..BeamClock::default() });
        if clock.res != res {
            clock.res = res;
            clock.ends.clear();
        }
        clock.ends.retain(|&end| end > tick);
        let fires = tick >= clock.next_shot;
        if fires {
            clock.next_shot = tick.saturating_add(w.refire.max(1));
        }
        if MiningYield::of(db.profile()) == MiningYield::LumpPerBeamShot {
            let lump = w.mining_lump.unwrap_or(w.damage).max(Fixed::ZERO);
            return Some(if fires { lump } else { Fixed::ZERO });
        }
        if fires {
            clock.ends.push(if w.endless_mining_beam { Tick::MAX } else { tick.saturating_add(w.duration.max(1)) });
        }
        Some(rate * Fixed::from_int((clock.ends.len() as u64).min(MAX_LIVE) as i32))
    }

    /// Number of still-live mining-beam shots for `id` on `res` at `tick`, without firing a new
    /// shot. Used when a freighter has stopped working its node so shots already in flight finish
    /// their `lifeSpan` (read from the Armada II and Roots executables, static; FO3/FO4 derived).
    pub(super) fn live_beam_shots(&self, id: EntityId, res: u8, tick: Tick) -> u64 {
        let Some(clock) = self.beams.get(&id).filter(|c| c.res == res) else {
            return 0;
        };
        (clock.ends.iter().filter(|&&end| end > tick).count() as u64).min(MAX_LIVE)
    }

    /// The tick each freighter's mining weapon may fire again, which a pause puts off like every weapon's
    /// ([`crate::Sim::hold_weapon_waits`]).
    pub(crate) fn beam_waits(&mut self) -> impl Iterator<Item = (EntityId, &mut Tick)> {
        self.beams.iter_mut().map(|(&id, clock)| (id, &mut clock.next_shot))
    }

    /// Whether `id` currently has any live mining-beam shot.
    pub(super) fn has_live_beam(&self, id: EntityId) -> bool {
        self.beams.get(&id).is_some_and(|c| !c.ends.is_empty())
    }

    /// Drops what no longer matters before a step: shots that ended, shots whose freighter or
    /// target node is gone or whose freighter switched to another resource, freighters that are
    /// gone, and clocks with no live shot and a weapon that is ready (the same as no clock).
    pub(super) fn tidy_beams(&mut self, units: &Entities, tick: Tick) {
        let miners = &self.miners;
        self.beams.retain(|&id, clock| {
            let live_target = miners.get(id).is_some_and(|m| {
                m.res == clock.res
                    && m.node != EntityId::NONE
                    && units.get(m.node).is_some()
            });
            clock.ends.retain(|&end| live_target && end > tick);
            units.get(id).is_some() && (!clock.ends.is_empty() || clock.next_shot > tick)
        });
    }

    pub(crate) fn beam_rows(&self) -> Vec<BeamRow> {
        self.beams.iter().map(|(&id, BeamClock { res, next_shot, ends })| (id, *res, *next_shot, ends.clone())).collect()
    }

    /// Restore [`Self::beam_rows`]; `None` for rows out of order, with an unknown resource or a
    /// resource the freighter has no mining beam for, for anything but a live mining freighter, in Native, or
    /// with shot ends out of order, more than [`MAX_LIVE`] of them or any in Armada I. A row whose shots have
    /// all ended is kept; the next step drops it once the weapon is ready.
    pub(crate) fn restore_beams(&mut self, rows: Vec<BeamRow>, units: &Entities, db: Option<&ContentDb>) -> Option<()> {
        if rows.windows(2).any(|w| w[0].0 >= w[1].0) {
            return None;
        }
        let mut beams = BTreeMap::new();
        for (id, res, next_shot, ends) in rows {
            let db = db?;
            let most = if MiningYield::of(db.profile()) == MiningYield::NodeRatePerBeamShot { MAX_LIVE } else { 0 };
            let def = units.get(id).filter(|u| super::cfg_of(db, u.def).is_some()).map(|u| u.def)?;
            if usize::from(res) >= super::RESOURCES || mining_weapon(db, def, res).is_none()
                || ends.windows(2).any(|w| w[0] > w[1]) || ends.len() as u64 > most
            {
                return None;
            }
            beams.insert(id, BeamClock { res, next_shot, ends });
        }
        self.beams = beams;
        Some(())
    }

    pub(super) fn hash_beams(&self, h: &mut Fnv) {
        if self.beams.is_empty() {
            return;
        }
        h.u64(0x6d69_6e65_7368_6f74);
        h.u64(self.beams.len() as u64);
        for (&id, c) in &self.beams {
            h.u64(u64::from(id.0));
            h.u64(u64::from(c.res));
            h.u64(c.next_shot);
            h.u64(c.ends.len() as u64);
            for &end in &c.ends {
                h.u64(end);
            }
        }
    }

    /// The difficulty factor on `player`'s mining, if any ([`mining_difficulty`]).
    pub(super) fn difficulty_factor(&self, player: PlayerId) -> Option<Fixed> {
        self.mining_difficulty.iter().find(|(p, _)| *p == player).map(|&(_, f)| f)
    }

    pub(crate) fn set_mining_difficulty(&mut self, rows: Vec<(PlayerId, Fixed)>) {
        self.mining_difficulty = rows;
    }

    pub(crate) fn mining_difficulty_rows(&self) -> Vec<(PlayerId, i64)> {
        self.mining_difficulty.iter().map(|&(p, f)| (p, f.to_bits())).collect()
    }

    /// Restore [`Self::mining_difficulty_rows`]; `None` for rows out of order, outside the Armada
    /// II family, or with a factor below zero.
    pub(crate) fn restore_mining_difficulty(&mut self, rows: Vec<(PlayerId, i64)>, db: Option<&ContentDb>) -> Option<()> {
        if rows.windows(2).any(|w| w[0].0 >= w[1].0) || rows.iter().any(|&(_, f)| f < 0) {
            return None;
        }
        if !rows.is_empty() && !db.is_some_and(|db| MiningYield::of(db.profile()) == MiningYield::NodeRatePerBeamShot) {
            return None;
        }
        self.mining_difficulty = rows.into_iter().map(|(p, f)| (p, Fixed::from_bits(f))).collect();
        Some(())
    }

    pub(super) fn hash_mining_difficulty(&self, h: &mut Fnv) {
        if self.mining_difficulty.is_empty() {
            return;
        }
        h.u64(0x6d69_6e65_6469_6666);
        h.u64(self.mining_difficulty.len() as u64);
        for &(p, f) in &self.mining_difficulty {
            h.u64(u64::from(p.0));
            h.fixed(f);
        }
    }
}

/// The difficulty factor on each human seat's mining for a match set up as `s`: in a single-player
/// campaign mission (`GameOptions::campaign_difficulty`) of the Armada II family, every seat this
/// machine's player controls takes the level's factor; nobody else does, and there is none on
/// normal. Ascending seat.
pub(crate) fn mining_difficulty(s: &crate::setup::GameSetup) -> Vec<(PlayerId, Fixed)> {
    use crate::setup::Control;
    let networked = s.players.iter().any(|p| matches!(p.control, Control::Remote | Control::RemoteAi(_)));
    let humans = s.players.iter().filter(|p| p.control == Control::Human).map(|p| p.id);
    mining_difficulty_of(&s.content, &s.options, networked, humans)
}

/// [`mining_difficulty`] from its parts: the content, the options, whether any seat is played on
/// another machine (then the game is not single-player and nobody takes a factor, as the engine's
/// single-player test says; read from the executable, static) and the human seats.
pub(crate) fn mining_difficulty_of(
    db: &ContentDb,
    options: &crate::setup::GameOptions,
    networked: bool,
    humans: impl Iterator<Item = PlayerId>,
) -> Vec<(PlayerId, Fixed)> {
    let Some(level) = options.campaign_difficulty.filter(|_| !networked) else { return Vec::new() };
    if MiningYield::of(db.profile()) != MiningYield::NodeRatePerBeamShot {
        return Vec::new();
    }
    let Some(factor) = db.rules().cfg.mining_difficulty_factor(level) else { return Vec::new() };
    let mut rows: Vec<_> = humans.map(|p| (p, factor)).collect();
    rows.sort_by_key(|&(p, _)| p);
    rows.dedup_by_key(|&mut (p, _)| p);
    rows
}
