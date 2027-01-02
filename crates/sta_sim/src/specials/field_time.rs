//! What mission scripts read and write of the fields special weapons make (the Roots loader's
//! `IonStorm.state`, `IonStorm.timeLeft` and `UtritiumBall.timeLeft`, #2028 batch R3 part 2), and
//! the holding beams on each unit (`PlanetMiningBase.numberOfHoldingBeams`).
//!
//! The engine's storm (read from the executable, static; every Armada II engine alike) keeps a
//! phase and a seconds counter: it grows (Opening), then holds while the counter, which starts at
//! its `lifeTimer`, runs down (Open), then shrinks (Closing) and is removed. A write of the
//! counter while it grows or holds sets the hold that is left; while it shrinks the engine no
//! longer reads it. The ball's counter is its life: at or below zero the ball is removed.
//!
//! STA64 keeps a field's start tick and its end tick ([`super::Effect`]); a storm's hold is what
//! its life leaves after growing and shrinking ([`storm_hold`]), so a write moves the end tick
//! and needs no state of its own. A ball no special weapon made lives by the expiry its class gives it
//! ([`crate::start_effects`]); reads and writes go there. A storm no special weapon made lives by its
//! pending expiry too ([`super::storms`]), and a write moves that and keeps the hold it was given.

use sta_content::stock_special::{FieldKind, StockSpecial, StormGrowth};
use sta_content::{A2Effect, ContentDb};
use sta_core::{EntityId, Fixed, TICK_HZ, Tick};

use super::stock::Status;
use super::{Effect, Specials};
use crate::mission_objects::{FieldKind as RowKind, FieldRow};
use crate::view::UnitFlags;
use crate::world::Entities;
use crate::Sim;

/// The steps a storm holds: its life less the steps it grows and shrinks (the first step counts
/// with the growth).
pub(super) fn storm_hold(storm: &StormGrowth, started: Tick, until: Tick) -> Tick {
    until.saturating_sub(started).saturating_sub(2 * Tick::from(storm.steps) + 1)
}

/// Seconds as whole steps, rounding half up.
fn steps(seconds: Fixed) -> i64 {
    ((i128::from(seconds.to_bits()) * i128::from(TICK_HZ) + (1 << 31)) >> 32) as i64
}

fn seconds(steps: Tick) -> Fixed {
    Fixed::from_int(i32::try_from(steps).unwrap_or(i32::MAX)) / Fixed::from_int(TICK_HZ as i32)
}

/// The kind and start of a storm's or ball's field effect.
pub(super) fn field(db: &ContentDb, e: &Effect) -> Option<(FieldKind, Tick)> {
    let super::Status::Stock(Status::Field { started }) = e.status else { return None };
    match db.weapon(e.weapon)?.a2_special?.effect {
        A2Effect::Stock(StockSpecial::Field { kind: kind @ (FieldKind::IonStorm | FieldKind::Ultritium), .. }) => Some((kind, started)),
        _ => None,
    }
}

impl Specials {
    /// Did a special weapon make the storm or ball `id` at tick `now`?
    pub(crate) fn field_made_at(&self, db: &ContentDb, id: EntityId, now: Tick) -> bool {
        self.a2.effects.iter().any(|e| e.target == id && field(db, e).is_some_and(|(_, started)| started == now))
    }

    /// Every storm and ball a special weapon made, with its phase and the seconds left, ascending id.
    pub(crate) fn field_rows(&self, db: &ContentDb, units: &Entities, now: Tick) -> Vec<FieldRow> {
        let mut rows: Vec<FieldRow> = self
            .a2
            .effects
            .iter()
            .filter_map(|e| {
                let (kind, started) = field(db, e)?;
                let unit = units.get(e.target)?;
                let storm = db.unit(unit.def)?.special_hazard?.storm.filter(|_| kind == FieldKind::IonStorm);
                Some(match storm {
                    Some(storm) => {
                        let (age, grow) = (now.saturating_sub(started), Tick::from(storm.steps));
                        let hold = storm_hold(&storm, started, e.until);
                        let (state, left) = if age <= grow {
                            (3, hold)
                        } else if age <= grow + hold {
                            (2, grow + hold - age)
                        } else {
                            (1, 0)
                        };
                        FieldRow { id: e.target, kind: RowKind::IonStorm, state, time_left: seconds(left), owner: None }
                    }
                    None => FieldRow {
                        id: e.target,
                        kind: RowKind::UtritiumBall,
                        state: 0,
                        time_left: seconds(e.until.saturating_sub(now)),
                        owner: self.ball_owner(db, units, e.source),
                    },
                })
            })
            .collect();
        rows.sort_unstable_by_key(|r| r.id);
        rows.dedup_by_key(|r| r.id);
        rows
    }

    /// The ship behind a ball's `source`: a ball's weapon reports the owner of the ball that fired
    /// it, so the chain is followed back to a ship (read from the executable, static). `None` when
    /// that ship is gone.
    fn ball_owner(&self, db: &ContentDb, units: &Entities, mut source: EntityId) -> Option<EntityId> {
        // Each step goes to an older effect; the bound only guards against a malformed chain.
        for _ in 0..=self.a2.effects.len() {
            let made_by = self.a2.effects.iter().find(|e| e.target == source && matches!(field(db, e), Some((FieldKind::Ultritium, _))));
            match made_by {
                Some(ball) => source = ball.source,
                None => return units.contains(source).then_some(source),
            }
        }
        None
    }

    /// How many holding beams hold each live unit, ascending id.
    pub(crate) fn holding_beam_counts(&self, units: &Entities) -> Vec<(EntityId, u32)> {
        let mut held: Vec<EntityId> = self.a2.channels.iter().filter(|c| c.holding && units.contains(c.target)).map(|c| c.target).collect();
        held.sort_unstable();
        let mut rows: Vec<(EntityId, u32)> = Vec::new();
        for id in held {
            match rows.last_mut() {
                Some((last, n)) if *last == id => *n += 1,
                _ => rows.push((id, 1)),
            }
        }
        rows
    }
}

impl Sim {
    /// Every storm and ball with a life: those special weapons made and the balls their class times, ascending id.
    pub(crate) fn mission_field_rows(&self, db: &ContentDb) -> Vec<FieldRow> {
        let mut rows = self.specials.field_rows(db, &self.units, self.clock);
        rows.extend(self.balls_timed_by_class(db).into_iter().map(|(id, left)| FieldRow {
            id,
            kind: RowKind::UtritiumBall,
            state: 0,
            time_left: seconds(left),
            owner: None,
        }));
        rows.extend(self.placed_storm_counts(db).map(|(id, state, held)| FieldRow { id, kind: RowKind::IonStorm, state, time_left: seconds(held), owner: None }));
        rows.sort_by_key(|r| r.id);
        rows.dedup_by_key(|r| r.id);
        rows
    }

    /// `Edit::FieldTimeLeft`: a ball's life becomes `seconds` from now (at or below zero it goes
    /// at the next step); a storm that grows or holds holds `seconds` more (at least none), from
    /// the end of its growth while it grows. False for a storm that shrinks and for anything but
    /// a live ball or a live storm a special weapon made.
    pub(crate) fn edit_field_time_left(&mut self, id: EntityId, seconds: Fixed) -> bool {
        let Some(db) = self.content.clone() else { return false };
        if !self.units.get(id).is_some_and(|u| !u.flags.contains(UnitFlags::DYING)) {
            return false;
        }
        let now = self.clock;
        let storm = self.units.get(id).and_then(|u| db.unit(u.def)).and_then(|d| d.special_hazard).and_then(|h| h.storm);
        let Some(effect) = self.specials.a2.effects.iter_mut().find(|e| e.target == id && field(&db, e).is_some()) else {
            let count = steps(seconds);
            return self.time_placed_storm(&db, id, Tick::try_from(count.max(0)).unwrap_or(0)) || self.time_ball(&db, id, count);
        };
        let Some((kind, started)) = field(&db, effect) else { return false };
        let left = steps(seconds);
        match storm.filter(|_| kind == FieldKind::IonStorm) {
            Some(storm) => {
                let (age, grow) = (now.saturating_sub(started), Tick::from(storm.steps));
                let hold = storm_hold(&storm, started, effect.until);
                if age > grow + hold {
                    return false;
                }
                let left = Tick::try_from(left.max(0)).unwrap_or(0);
                let hold = if age <= grow { left } else { age - grow + left };
                effect.until = started.saturating_add(hold).saturating_add(2 * grow + 1);
            }
            None => {
                let end = if left > 0 { now.saturating_add(left as Tick) } else { now };
                // A field's end is after its start (a snapshot refuses one that is not).
                effect.until = end.max(started + 1);
            }
        }
        true
    }
}
