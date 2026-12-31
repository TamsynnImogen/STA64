//! Move orders that make no progress (the stuck-order watch).
//!
//! Steering, the path planner and the kinematics models each end an order
//! they can serve; this is the safety net under all of them. A craft with a
//! move target keeps a row, and the watch works in game time on how much way
//! is left to the goal:
//!
//! - **The way left** is measured each tick by the planner
//!   ([`Sim::route_orders`]): the cost to go along the planned route, in
//!   units of open space, for a craft whose straight leg is blocked; the flat
//!   distance for one whose leg is clear. A craft following a long detour
//!   gets nearer along its route although it may get no nearer in a straight
//!   line, so a detour of any length is progress.
//! - **Progress** is a new least way left, [`PROGRESS`] units (a quarter of
//!   what the craft flies in [`REPLAN`] at top speed when that is less)
//!   below the last one. Pacing back and forth across a cell border is not
//!   progress: only a new least counts.
//! - **Leaving a file**: a craft filing past a solid in a group move ([`Sim::leave_stalled_files`])
//!   leaves it after [`LEAVE_FILE`] (10 s) at a stand with no progress, before the replan; one that
//!   still moves leaves it with the replan. Being held in the file is not excused, but its progress
//!   is judged by the speed it is held to.
//! - **Replan**: after [`REPLAN`] (20 s) with no progress the craft's route
//!   is planned again round a keep-out just ahead of it, on the way it was
//!   trying to go (STA64's planner holds no route of its own, so another
//!   route needs another obstacle). The planner then takes the other side or
//!   another route. A keep-out that would cut the goal
//!   off where the plain route does not is dropped (it would close the only
//!   way), and the craft keeps its route.
//! - **Second replan**: a craft that made progress after its replan and is then pinned at another
//!   place replans once more, after [`REPLAN`] again, round a keep-out there; it takes the place
//!   of the first one. [`REPLANS`] per order, so two places that send a craft back and forth
//!   cannot keep an order alive.
//! - **Shared keep-outs**: craft held up at the same place plan round one keep-out
//!   ([`Watchdog::shared_keep_out`]), so a crowd at a gap costs a grid or a few, not one each.
//! - **End**: [`GIVE_UP`] (40 s) after the last replan with no progress the order
//!   ends, with its target and queued legs cleared (as a Stop does) and
//!   [`SimEvent::OrderAbandoned`] raised ([`SimEvent::OrderBlocked`] too
//!   unless it already was). A formation flies on its leader's order, so the
//!   end of the leader's order is reported for every member. A craft the planner never measured ends after
//!   both windows together.
//!
//! **Exemptions.** A craft that legitimately waits keeps its order: a tick it
//! is excused ([`Sim::excused_from_watch`], or [`Watchdog::excuse`] for a
//! pass that holds a craft back later in the tick, as the wait for a moving field does, or that
//! finds an attacker's guns in reach of its target) counts as progress. A new
//! target restarts the row, so a craft chasing a moving target and a craft flying queued legs
//! never trip it;
//! so does every move, stop or formation order, even to the same point.
//!
//! **Formation followers** (ADR 0011 G5) are excused while their leader has somewhere to go: the
//! slot moves with it, and G6 sees to a follower far behind. Once the leader has arrived the slot
//! stands still and a follower short of it is watched like any craft
//! ([`Sim::watch_waiting_followers`]). The slot still shifts when something nudges the leader, the
//! follower itself perhaps: the row goes along ([`Watchdog::follow_slot`]) and its clock runs on.
//! With no progress for [`REPLAN`] it leaves the formation and
//! flies on by itself, planning its own way; a stall after that ends its order as any other. (A
//! wide formation may never dissolve, G10, so without this it could stand there for good.)
//!
//! **An attack without a target** (`Job::AttackAny`, Armada II family) that closes in on an enemy
//! must gain on it as a move gains on its goal, though its goal shifts with the enemy
//! ([`Closing`]): after both windows without progress on the way left it ends, be the enemy
//! behind something the craft cannot pass or as fast as the craft. Without this such a craft would
//! press on for as long as it sees the enemy. An attack on an enemy the craft picked itself while
//! idle ([`Watchdog::picked`]) is watched the same way. The craft then leaves that enemy out of its
//! own picks ([`Watchdog::given_up`]), else its idle routine would take it up again at once: until
//! its guns reach the enemy, the enemy has moved farther than they reach or hits the craft, or the
//! craft gets another order. When the way left jumps up, as when the enemy slips
//! behind something, the watch starts over from there, [`JUMPS`] times at most, so that a craft
//! on the longer way is not held to the old one and an enemy that keeps doing so still ends it.
//! An attack on an ordered target goes on. A repair ship on its way to a target at rest is watched like
//! such an attack, ordered or not, and leaves that target out until it is in its beam's range, the target
//! has moved farther than that, or another order.
//!
//! **What the player hears** ([`SimEvent::OrderFellShort`], STA64's own): only that an order is over
//! and the craft well short of its goal ([`Sim::end_is_news`]). A hold that keeps the order says nothing, nor does a
//! system that aims the craft again by itself (an attack, mining), however often its way point times out. A repair ship
//! that gives its target up says so once, unless it had picked that target itself.
//!
//! **A building order** whose site the craft does not get to ends the same way: the station is given
//! up, what was paid for it comes back, and the builder is free (STA64's own; how the originals end
//! one was not read). It ends without that wait once the builder stands as near as it gets and the
//! planner finds no way in ([`Sim::end_orders_out_of_reach`]).
//! Once the craft builds, or turns into its station, it has no way to go.
//!
//! **A repair trip** is watched on the way to the yard like any move, and when it ends the ship leaves
//! the yard's line. A ship at its place in the line, or on the dock motion, waits
//! ([`Sim::waits_at_yard`]). One behind the first gets the help above, but its trip does not end before
//! its turn: it may be the line that holds it up, and the first in line is always watched.
//!
//! Welding builders and held craft are not watched. Systems
//! that re-aim a craft every tick (attack approach, mining) have their target
//! cleared like any other and may raise the event again after another
//! interval.
//!
//! The original Armada II replans when a unit stops gaining ground for a
//! while, and stops it when no plan is found (read from the executable,
//! static). STA64's windows are its own tuning, longer for slow and large
//! craft that turn and gather speed slowly.
//! No original-game measurement of how a stuck craft ends was made (not
//! measured).
//!
//! The rows are bookkeeping that follows from the orders and positions, so
//! they are in snapshots (a restored sim must time out on the same tick) but
//! not in the digest: a divergence shows in positions long before. The enemies
//! given up and the own picks are in it: they outlast what they were made from
//! and decide later orders.
//!
//! Cost per tick: one row update per watched craft (a table lookup and a few
//! compares); the way left of a planned craft is read from the cost field the
//! planner has already searched (one lookup); a keep-out makes that craft
//! plan on its own grid until its order ends.

use serde::{Deserialize, Serialize};
use sta_core::{EntityId, Fixed, PlayerId, Vec3};

use crate::group::formation_move::flat_dist_xz;
use crate::world::{EntityKind, Table};
use crate::{Sim, SimEvent, TICK_HZ};

/// How far short of its goal a move must end to be told to the player (STA64's own interim choice, not measured): a
/// click just inside a field or beside a station, or a place in a formation just missed, is not worth a word.
const SHORT_OF_GOAL: Fixed = Fixed::from_int(300);

/// Ticks with no progress before the route is planned again: 20 s.
pub(crate) const REPLAN: u64 = 20 * TICK_HZ as u64;
/// How often one order's route is planned again: at the first place the craft is pinned, and at a
/// second one after it got past the first (STA64's tuning).
const REPLANS: u8 = 2;
/// Ticks with no progress before a craft leaves its group's file past a solid (ADR 0011 G5): 10 s,
/// so it is on its own way when the replan comes.
pub(crate) const LEAVE_FILE: u64 = 10 * TICK_HZ as u64;
/// Ticks with no progress after the replan before the order ends: 40 s.
pub(crate) const GIVE_UP: u64 = 40 * TICK_HZ as u64;
/// Ticks before a craft whose goal the planner's second look (`nav`, narrow ways) did not reach
/// gets another one: 5 s. A look costs a grid, and near a solid that moves it would otherwise be
/// repeated every tick.
pub(crate) const LOOK_AGAIN: u64 = 5 * TICK_HZ as u64;
/// A target this near the last one, in units, is the same goal for [`LOOK_AGAIN`]: a craft after a
/// moving target gets a new one every tick.
const SAME_GOAL: i32 = 100;
/// Units nearer than the least way left so far that count as progress: the margin the
/// Armada II planner asks of a unit before it replans (read from the executable, static).
const PROGRESS: i32 = 100;
/// The least threshold, for the slowest craft.
const GAIN: i32 = 8;
/// The least radius of a replan's keep-out (the craft's body comes on top): wide enough to
/// close a gap a craft was pinned in, so the planner takes another.
const KEEP_OUT: i32 = 400;
/// Units above the least way left that make a jump of it ([`Closing`]): twice what progress asks at most.
const JUMP: i64 = 2 * PROGRESS as i64;
/// How often the watch on one enemy starts over at a jump.
const JUMPS: u32 = 3;
/// How far the slot of a waiting follower may shift in one tick, in units, and still be the same
/// place to the watch.
const SLOT_SHIFT: i32 = 100;
/// `best` before the way left was first measured.
const UNSET: i64 = i64::MAX;

/// A craft's looks for a narrow way (`nav`, the opened grid). Saved, because they decide when it
/// looks. Not in the digest, like the rest of the row: every value follows from digested state, and
/// what they decide shows there at once, as where the craft flies.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub(crate) struct Look {
    /// No look before this tick, after one that did not reach the goal ([`LOOK_AGAIN`]).
    pub after: u64,
    /// The tick the craft came to need its next look; 0: it needs none. The oldest are served first.
    pub asked: u64,
    /// Looks in a row that did not reach the goal.
    pub failed: u8,
    /// Where the last look that reached the goal sends the craft; it flies on there until its turn.
    pub aim: Option<Vec3>,
    /// A look of this order has reached the goal: the way left is measured along that way.
    pub found: bool,
}

/// How a craft's look for a narrow way went this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Looked {
    /// The plain grid reaches the goal, or as near to it as will do: none was needed.
    NotNeeded,
    /// The last one failed a short while ago ([`LOOK_AGAIN`]).
    TooSoon,
    /// This tick's looks went to others.
    Waits,
    /// It found no way.
    Failed,
    /// It found one; the point to fly to, if the plan has one.
    Reached(Option<Vec3>),
}

/// One craft's watch on its current move order. (The field order is the
/// snapshot record's.)
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct Row {
    /// The order's target; another one starts a new row.
    pub target: Vec3,
    /// The least way left so far, in whole units ([`UNSET`] until measured, and after a replan). A way
    /// through a harmful nebula costs far more units than a [`Fixed`] holds.
    pub best: i64,
    /// The tick of the last progress (or excuse, or replan).
    pub since: u64,
    /// `OrderBlocked` was already raised for this order.
    pub reported: bool,
    /// The centre of the replan's keep-out.
    pub keep_out: Vec3,
    /// The tick of the last replan; 0 before the first (no order replans on tick 0).
    pub replanned: u64,
    /// The keep-out's radius, the craft's body included (zero: none).
    pub keep_out_radius: Fixed,
    /// The tick the order began.
    pub born: u64,
    /// The replans so far, at most [`REPLANS`].
    pub replans: u8,
    /// The centre of the craft's own keep-out, where it plans round another craft's
    /// ([`Watchdog::shared_keep_out`]); the same as `keep_out` otherwise.
    pub own_keep_out: Vec3,
    /// The craft made progress of its own since the last replan (an excuse is none).
    pub headway: bool,
    /// The craft's looks for a narrow way.
    pub look: Look,
}

impl Row {
    /// Whether the craft may plan another way: once, and again after headway of its own, [`REPLANS`] in all.
    fn may_replan(&self) -> bool {
        self.replans == 0 || self.replans < REPLANS && self.headway
    }
}

/// A replan's keep-out: the one planned round and the centre of the craft's own.
#[derive(Debug, Clone, Copy, PartialEq)]
struct KeepOut {
    centre: Vec3,
    radius: Fixed,
    own: Vec3,
}

/// An enemy a craft could not get at, or a repair ship's target.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct GivenUp {
    enemy: EntityId,
    /// Where the enemy was then.
    at: Vec3,
}

/// [`Watchdog::given_up`] as the snapshot stores it.
pub(crate) type GivenUpRec = Vec<(EntityId, Vec<GivenUp>)>;

/// The watch on a craft that closes in on `enemy` in an attack without a target or of its own, or on a repair ship that
/// goes to its target. (The field order is the snapshot record's.)
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct Closing {
    enemy: EntityId,
    /// The least way left so far ([`UNSET`] until measured), or since the last counted jump.
    best: i64,
    /// The tick of the last progress (or excuse, or counted jump).
    pub since: u64,
    /// The jumps of the way left that started the watch over, up to [`JUMPS`].
    jumps: u32,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Watchdog {
    rows: Table<Row>,
    /// The attacks without a target, or on an own pick, and the repair ships that are closing in.
    closing: Table<Closing>,
    /// The enemies each craft's attacks were ended on, and the targets of repair ships (no empty lists).
    /// Saved, and in the digest once any exists ([`Watchdog::hash_picks`]), unlike the rows: a list decides which
    /// enemy an idle craft takes next, long after the orders and positions it was made from.
    given_up: Table<Vec<GivenUp>>,
    /// The enemy an idle craft picked itself and attacks. Saved and in the digest with the lists above: it decides
    /// whether the attack is watched and so ended ([`Sim::attack_is_watched`]), and whether its end is news.
    own_picks: Table<EntityId>,
    /// The craft whose own pick answers an attacker: an attack on that enemy, not on any in reach.
    answers: Table<()>,
    /// Some row holds a keep-out (kept in step with `rows`; not saved, rebuilt on load).
    keep_outs: bool,
}

/// An overflow-free stand-in for the flat distance: the larger offset plus
/// half the smaller (within 12% of it), monotone in the way that matters.
fn distance(a: Vec3, b: Vec3) -> Fixed {
    let (dx, dz) = ((a.x - b.x).abs(), (a.z - b.z).abs());
    dx.max(dz) + dx.min(dz) / Fixed::from_int(2)
}

/// Whether two targets are one goal for [`LOOK_AGAIN`].
fn same_goal(a: Vec3, b: Vec3) -> bool {
    distance(a, b) <= Fixed::from_int(SAME_GOAL)
}

/// The way left for a craft whose straight leg is clear, in whole units.
pub(crate) fn flat_way(pos: Vec3, target: Vec3) -> i64 {
    crate::nav::floor_units(distance(pos, target))
}

/// What counts as progress for a craft of top speed `speed` (units per second).
fn threshold(speed: Fixed) -> i64 {
    let quarter = speed * Fixed::from_int((REPLAN / TICK_HZ as u64 / 4) as i32);
    crate::nav::floor_units(quarter.clamp(Fixed::from_int(GAIN), Fixed::from_int(PROGRESS)))
}

impl Watchdog {
    pub(crate) fn remove(&mut self, id: EntityId) {
        self.rows.remove(id);
        self.closing.remove(id);
        self.ordered(id);
    }

    /// The idle craft `id` attacks `enemy` of its own accord (Armada II family).
    pub(crate) fn picked(&mut self, id: EntityId, enemy: EntityId) {
        self.own_picks.insert(id, enemy);
        self.answers.remove(id);
    }

    /// The own pick of `id`, if it has one, answers an attacker: it is bound to that enemy.
    pub(crate) fn answer(&mut self, id: EntityId) {
        if self.own_picks.get(id).is_some() {
            self.answers.insert(id, ());
        }
    }

    /// The craft that attack an enemy of their own choice, with it, ascending; not those that answer an attacker.
    pub(crate) fn free_picks(&self) -> impl Iterator<Item = (EntityId, EntityId)> + '_ {
        self.own_picks.iter().filter(|(id, _)| self.answers.get(*id).is_none()).map(|(id, enemy)| (id, *enemy))
    }

    /// Whether `id` attacks `enemy` of its own accord, and not by an order.
    pub(crate) fn is_own_pick(&self, id: EntityId, enemy: EntityId) -> bool {
        self.own_picks.get(id) == Some(&enemy)
    }

    /// Drop the given-up enemies `over` says so of.
    fn lift(&mut self, over: impl Fn(EntityId, &GivenUp) -> bool) {
        let mut empty = Vec::new();
        for (id, list) in self.given_up.iter_mut() {
            list.retain(|g| !over(id, g));
            if list.is_empty() {
                empty.push(id);
            }
        }
        for id in empty {
            self.given_up.remove(id);
        }
    }

    /// `enemy` changed its owner: every craft may take it again.
    pub(crate) fn forget_enemy(&mut self, enemy: EntityId) {
        self.lift(|_, g| g.enemy == enemy);
    }

    /// Whether `id` leaves `enemy` out of its own picks: it could not get at it.
    pub(crate) fn given_up(&self, id: EntityId, enemy: EntityId) -> bool {
        self.given_up.get(id).is_some_and(|list| list.iter().any(|g| g.enemy == enemy))
    }

    /// The given-up enemies and the own picks, for the digest; nothing while there are none, so other worlds hash
    /// as before.
    pub(crate) fn hash_picks(&self, h: &mut crate::world::Fnv) {
        if !self.minds_orders() {
            return;
        }
        h.str("watch-picks-v1");
        h.u64(self.given_up.iter().count() as u64);
        for (id, list) in self.given_up.iter() {
            h.u64(u64::from(id.0));
            h.u64(list.len() as u64);
            for g in list {
                h.u64(u64::from(g.enemy.0));
                for part in [g.at.x, g.at.y, g.at.z] {
                    h.fixed(part);
                }
            }
        }
        h.u64(self.own_picks.iter().count() as u64);
        for (id, enemy) in self.own_picks.iter() {
            h.u64(u64::from(id.0));
            h.u64(u64::from(enemy.0));
        }
        // Which of the picks answer an attacker decides whom the craft fires at; nothing while there are none.
        let answers = self.answers_rec();
        if !answers.is_empty() {
            h.str("watch-answers-v1");
            h.u64(answers.len() as u64);
            for id in answers {
                h.u64(u64::from(id.0));
            }
        }
    }

    /// For tests: `id` has given `enemy` up where it stood `at`.
    #[cfg(test)]
    pub(crate) fn give_up_for_test(&mut self, id: EntityId, enemy: EntityId, at: Vec3) {
        self.given_up.insert(id, vec![GivenUp { enemy, at }]);
    }

    /// Whether [`Self::ordered`] has anything to forget.
    pub(crate) fn minds_orders(&self) -> bool {
        !self.given_up.is_empty() || !self.own_picks.is_empty()
    }

    /// `id` got another order: its attack is no longer its own, and it may take any enemy again.
    pub(crate) fn ordered(&mut self, id: EntityId) {
        self.given_up.remove(id);
        self.own_picks.remove(id);
        self.answers.remove(id);
    }

    pub(crate) fn to_rec(&self) -> Vec<(EntityId, Row)> {
        let Watchdog { rows, closing: _ /* `closing_rec` */, given_up: _ /* `given_up_rec` */, own_picks: _ /* `own_picks_rec` */, answers: _ /* `answers_rec` */, keep_outs: _ /* `from_rec` works it out */ } = self;
        rows.iter().map(|(id, r)| (id, *r)).collect()
    }

    pub(crate) fn closing_rec(&self) -> Vec<(EntityId, Closing)> {
        self.closing.iter().map(|(id, r)| (id, *r)).collect()
    }

    pub(crate) fn given_up_rec(&self) -> GivenUpRec {
        self.given_up.iter().map(|(id, list)| (id, list.clone())).collect()
    }

    pub(crate) fn own_picks_rec(&self) -> Vec<(EntityId, EntityId)> {
        self.own_picks.iter().map(|(id, enemy)| (id, *enemy)).collect()
    }

    pub(crate) fn answers_rec(&self) -> Vec<EntityId> {
        self.answers.iter().map(|(id, _)| id).collect()
    }

    pub(crate) fn from_rec(rows: Vec<(EntityId, Row)>, closing: Vec<(EntityId, Closing)>, given_up: GivenUpRec, own_picks: Vec<(EntityId, EntityId)>, answers: Vec<EntityId>) -> Option<Watchdog> {
        let keep_outs = rows.iter().any(|(_, r)| r.keep_out_radius > Fixed::ZERO);
        Some(Watchdog { rows: Table::from_rows(rows)?, closing: Table::from_rows(closing)?, given_up: Table::from_rows(given_up)?, own_picks: Table::from_rows(own_picks)?, answers: Table::from_rows(answers.into_iter().map(|id| (id, ())).collect())?, keep_outs })
    }

    /// `id`, attacking without a target, closes in on `enemy` this tick (`None`: it is in reach, or
    /// attacks otherwise). Another enemy starts a new watch.
    pub(crate) fn note_closing(&mut self, id: EntityId, enemy: Option<EntityId>, tick: u64) {
        match enemy {
            None => { self.closing.remove(id); }
            Some(enemy) if self.closing.get(id).is_some_and(|c| c.enemy == enemy) => {}
            Some(enemy) => { self.closing.insert(id, Closing { enemy, best: UNSET, since: tick, jumps: 0 }); }
        }
    }

    /// Mark the order of `id` as reported; true when it was not before.
    /// (Not keyed on the target: the planner may have swapped in an aim point.)
    pub(crate) fn report(&mut self, id: EntityId) -> bool {
        match self.rows.get_mut(id) {
            Some(r) if !r.reported => {
                r.reported = true;
                true
            }
            _ => false,
        }
    }

    /// `id` waits legitimately this tick (held back by a pass that runs after the planner,
    /// such as waiting for a moving field to pass): the tick counts as progress.
    pub(crate) fn excuse(&mut self, id: EntityId, tick: u64) {
        if let Some(r) = self.rows.get_mut(id) {
            r.since = tick;
        }
        if let Some(c) = self.closing.get_mut(id) {
            c.since = tick;
        }
    }

    /// The watch on `id`'s order, read-only (the path debug overlay shows it).
    pub(crate) fn row(&self, id: EntityId) -> Option<Row> {
        self.rows.get(id).copied()
    }

    /// `id`'s slot shifted to `target` with its idle leader: the row goes on for the new place,
    /// and only headway resets its clock. A larger step is another place.
    fn follow_slot(&mut self, id: EntityId, target: Vec3) {
        if let Some(r) = self.rows.get_mut(id)
            && distance(r.target, target) <= Fixed::from_int(SLOT_SHIFT)
        {
            r.target = target;
        }
    }

    /// `id`'s goal was moved from `from` to `to` off a stopped object (`avoid::goal`) or back onto
    /// the map (`Sim::constrain_targets`): the same order, so its clock and replans go on. The rule
    /// keeps the distance to the goal; the way left may read a little longer after a turn, which a
    /// replan resets before an order can end. A row for another target than `from` belongs to an
    /// earlier order.
    pub(crate) fn goal_displaced(&mut self, id: EntityId, from: Vec3, to: Vec3) {
        if let Some(r) = self.rows.get_mut(id).filter(|r| r.target == from) {
            r.target = to;
        }
    }

    /// Whether `target` has been the goal of `id` since before this `tick`: not a point that moves with
    /// another craft or round an object, as a formation slot, a guard's station or a miner's circle does.
    /// One set after the last tick's flight has a row by now, but a new one.
    pub(crate) fn settled(&self, id: EntityId, target: Vec3, tick: u64) -> bool {
        self.rows.get(id).is_some_and(|r| r.target == target && r.born < tick)
    }

    /// For how many ticks the order of `id` to `target` has made no progress.
    pub(crate) fn idle(&self, id: EntityId, target: Vec3, tick: u64) -> u64 {
        self.rows.get(id).filter(|r| r.target == target).map_or(0, |r| tick.saturating_sub(r.since))
    }

    /// The order of `id` goes on to `target`, a later point of the same move: the way left is
    /// measured anew and a narrow way looked for anew, but the time without progress runs on.
    pub(crate) fn carry_over(&mut self, id: EntityId, target: Vec3) {
        if let Some(r) = self.rows.get_mut(id) {
            r.target = target;
            r.best = UNSET;
            // The looks for a narrow way were for the old point.
            r.look = Look::default();
        }
    }

    /// Whether the planner may look for a narrow way for `id` flying to `target` ([`LOOK_AGAIN`]).
    pub(crate) fn may_look(&self, id: EntityId, target: Vec3, tick: u64) -> bool {
        self.rows.get(id).is_none_or(|r| tick >= r.look.after || !same_goal(r.target, target))
    }

    /// The craft whose turn for a look it is this tick, ascending: of those that need one, the
    /// `turns` that have needed it longest (then the lowest ids). They go to the end of the queue,
    /// so one that is not planned this tick (it joined a formation, say) blocks nobody.
    pub(crate) fn look_turns(&mut self, turns: usize, tick: u64) -> Vec<EntityId> {
        let mut asked: Vec<(u64, EntityId)> = self.rows.iter().filter(|(_, r)| r.look.asked != 0).map(|(id, r)| (r.look.asked, id)).collect();
        asked.sort_unstable();
        asked.truncate(turns);
        let mut ids: Vec<EntityId> = asked.into_iter().map(|(_, id)| id).collect();
        ids.sort_unstable();
        for &id in &ids {
            if let Some(r) = self.rows.get_mut(id) {
                r.look.asked = tick.max(1);
            }
        }
        ids
    }

    /// The looks of `id` flying to `target` so far.
    pub(crate) fn look(&self, id: EntityId, target: Vec3) -> Look {
        self.rows.get(id).filter(|r| same_goal(r.target, target)).map_or(Look::default(), |r| r.look)
    }

    /// Note how the look for `id` flying to `target` went.
    pub(crate) fn note_look(&mut self, id: EntityId, target: Vec3, tick: u64, looked: Looked) {
        let Some(r) = self.rows.get_mut(id).filter(|r| same_goal(r.target, target)) else { return };
        match looked {
            Looked::NotNeeded => r.look = Look { found: r.look.found, ..Look::default() },
            Looked::TooSoon => {}
            Looked::Waits => {
                if r.look.asked == 0 {
                    r.look.asked = tick.max(1);
                }
                // Not looked yet: standing here is waiting. After a failed look it is not, or a
                // craft with an unreachable goal would keep its order as long as others look too.
                if r.look.aim.is_none() && r.look.failed == 0 {
                    r.since = tick;
                }
            }
            Looked::Failed => r.look = Look { after: tick + LOOK_AGAIN, asked: 0, failed: r.look.failed.saturating_add(1), aim: None, found: r.look.found },
            Looked::Reached(aim) => {
                // Until now the way left was measured to the nearest point outside. Once per order:
                // an entrance that opens and shuts must not keep a stuck order alive.
                if !r.look.found {
                    r.best = UNSET;
                }
                r.look = Look { after: 0, asked: tick.max(1), failed: 0, aim: aim.or(Some(target)), found: true };
            }
        }
    }

    /// Whether some craft plans round a replan's keep-out.
    pub(crate) fn any_keep_out(&self) -> bool {
        self.keep_outs
    }

    /// The keep-out `id` plans round, as a centre and a radius (its body included).
    pub(crate) fn keep_out(&self, id: EntityId) -> Option<(Vec3, Fixed)> {
        if !self.keep_outs {
            return None;
        }
        self.rows.get(id).filter(|r| r.keep_out_radius > Fixed::ZERO).map(|r| (r.keep_out, r.keep_out_radius))
    }

    /// Note the way left for `id` flying to `target` at top speed `speed`. True when the
    /// craft has made no progress for [`REPLAN`] and may replan: for the first time, or again
    /// after progress since the last replan.
    fn progress(&mut self, id: EntityId, target: Vec3, way: i64, speed: Fixed, tick: u64) -> bool {
        if let Some(c) = self.closing.get_mut(id) {
            if c.best == UNSET {
                c.best = way;
            } else if way + threshold(speed) <= c.best {
                c.best = way;
                c.since = tick;
            } else if c.jumps < JUMPS && way >= c.best.saturating_add(JUMP) {
                c.best = way;
                c.since = tick;
                c.jumps += 1;
            }
        }
        let Some(r) = self.rows.get_mut(id).filter(|r| r.target == target) else {
            return false;
        };
        if r.best == UNSET {
            r.best = way;
        } else if way + threshold(speed) <= r.best {
            r.best = way;
            r.since = tick;
            r.headway = true;
        }
        r.may_replan() && tick.saturating_sub(r.since) >= REPLAN
    }

    fn replan(&mut self, id: EntityId, tick: u64, keep_out: Option<KeepOut>) {
        // The closing watch keeps its least way: a longer route is a jump of the way left, and
        // counted as one. Forgotten here, it would start over at every replan.
        if let Some(r) = self.rows.get_mut(id) {
            r.replanned = tick.max(1);
            r.replans = r.replans.saturating_add(1);
            r.headway = false;
            r.best = UNSET;
            r.since = tick;
            // Without a new one the last stays: the way round it is the way the craft is on.
            if let Some(k) = keep_out {
                r.keep_out = k.centre;
                r.own_keep_out = k.own;
                r.keep_out_radius = k.radius;
                self.keep_outs = true;
            }
        }
    }

    /// The keep-out for `id` at `pos`, flying to `target`: `own`, or the one another craft already
    /// plans round at the same place (within a quarter of its radius, so it covers nearly the same).
    /// Craft held up together so share one planner grid, of which the cache holds a few only,
    /// instead of one each. Never the one `id` planned round until now: that did not free it.
    fn shared_keep_out(&self, id: EntityId, pos: Vec3, target: Vec3, own: (Vec3, Fixed), cell: Fixed) -> KeepOut {
        let (centre, radius) = own;
        let last = self.rows.get(id).filter(|r| r.replans > 0).map(|r| r.keep_out);
        let shared = self
            .rows
            .iter()
            .filter(|(other, r)| *other != id && r.keep_out_radius == radius && Some(r.keep_out) != last)
            .map(|(_, r)| r.keep_out)
            .find(|&c| flat_dist_xz(c, centre) <= radius / Fixed::from_int(4) && flat_dist_xz(c, pos) > radius + cell && flat_dist_xz(c, target) > radius + cell);
        KeepOut { centre: shared.unwrap_or(centre), radius, own: centre }
    }

    /// Drop the keep-out of `id` (it would close the only way to the goal); the replan stands.
    /// Another craft's gives way to the craft's own first, which the next tick tries.
    pub(crate) fn drop_keep_out(&mut self, id: EntityId) {
        if let Some(r) = self.rows.get_mut(id) {
            if r.keep_out == r.own_keep_out {
                r.keep_out_radius = Fixed::ZERO;
            } else {
                r.keep_out = r.own_keep_out;
            }
        }
        self.refresh_keep_outs();
    }

    fn refresh_keep_outs(&mut self) {
        self.keep_outs = self.rows.iter().any(|(_, r)| r.keep_out_radius > Fixed::ZERO);
    }
}

impl Sim {
    /// Whether `id` waits legitimately this tick, so the watch counts the tick as progress.
    pub(crate) fn excused_from_watch(&self, id: EntityId) -> bool {
        // A formation follower steers at its slot, which follows the leader while that has
        // somewhere to go; the leader is watched (group cohesion first).
        self.is_formation_follower_following(id) && !self.follows_idle_leader(id)
            // A group leader paced by a held member waits with it (its followers are watched
            // on their own, or follow it).
            || self.groups.of_entity(id).is_some_and(|g| g.leader == id && g.min_cruise_speed <= crate::speed_override::HELD_SPEED)
            // A ship waits its turn at a repair yard, or is on the dock motion.
            || self.waits_at_yard(id)
            // Engines held by a special, or in stasis.
            || self.specials.engines_held(id, self.clock)
    }

    /// Whether `id` attacks without a target under the rules that let such an attack go from enemy to enemy.
    pub(crate) fn attacks_without_a_target(&self, id: EntityId) -> bool {
        matches!(self.scripted.job(id), Some(crate::orders::Job::AttackAny))
            && self.content.as_deref().is_some_and(|db| crate::combat::rules::an_attack_outlives_its_target(db.profile()))
    }

    /// Whether `id` flies a move alone: no attack, no scripted job but a warp move, no boarding, building or yard, and
    /// no other system that aims it ([`Sim::is_aimed_by_a_system`]). Those set their goals themselves, and a goal of
    /// theirs in a solid is no news to the player.
    pub(crate) fn flies_a_move(&self, id: EntityId) -> bool {
        matches!(self.scripted.job(id), None | Some(crate::orders::Job::Warp))
            && self.weapons.attack_of(id).is_none()
            && self.transports.target_of(id).is_none()
            && !self.production.is_deploying(id)
            && self.repairs.yard_of(id).is_none()
            && !self.is_aimed_by_a_system(id)
    }

    /// Whether a system sets the goal of `id` again whenever it has none: mining, a trade route, a held special that
    /// closes in, a ram, a repair ship on its way to its patient, a guided dock, recycling, a colony ship, a fighter
    /// with a carrier.
    fn is_aimed_by_a_system(&self, id: EntityId) -> bool {
        self.economy.is_mining(id)
            || self.economy.is_trading(id)
            || self.scripted.a1_special_pending(id)
            || self.specials.is_ramming(id)
            || self.repairs.beam_of(id).is_some()
            || self.repairs.guided(id)
            || self.recycles.job_of(id).is_some()
            || self.colonies.is_colonizing(id)
            || self.colonies.is_landing(id)
            || self.fleet_ops4.has_carrier(id)
    }

    /// Whether `id` follows another craft in a formation: its goal is a place that moves with the leader.
    pub(crate) fn follows_in_formation(&self, id: EntityId) -> bool {
        self.groups.of_entity(id).is_some_and(|g| g.mode == crate::command::MoveMode::Formation && g.leader != id)
    }

    /// Whether the player is to hear that the move of `id` to `goal` ends where it is now
    /// ([`SimEvent::OrderFellShort`]): well short of it, and with no way point left to fly to.
    pub(crate) fn move_fell_short(&self, id: EntityId, goal: Vec3) -> bool {
        self.units.get(id).is_some_and(|u| flat_dist_xz(u.pos, goal) > SHORT_OF_GOAL)
            && self.flies_a_move(id)
            && !self.follows_in_formation(id)
            && self.movement.course(id).is_none_or(|c| c.waypoints.is_empty())
    }

    /// Whether the player is to hear that the watch ends the order of `id` now ([`SimEvent::OrderFellShort`]): a
    /// station that is not built, an attack without a target or an ordered repair that could not get at its target (not
    /// one the craft began itself), a player's trip to a repair yard, or a move or patrol that ends well short of its
    /// goal.
    fn end_is_news(&self, id: EntityId) -> bool {
        if self.production.is_deploying(id) {
            return true;
        }
        if let Some(c) = self.watchdog.closing.get(id) {
            if self.repairs.beam_of(id) == Some(c.enemy) {
                return !self.repairs.beams_by_itself(id);
            }
            return self.watchdog.own_picks.get(id) != Some(&c.enemy);
        }
        // A trip to a yard that did not get there: a player's ship goes there by order only, a computer seat's of its
        // own accord too, and nobody is told of those.
        if self.repairs.yard_of(id).is_some() {
            return self.units.get(id).is_some_and(|u| !self.a2_computer_seat(u.owner));
        }
        let patrols = matches!(self.scripted.job(id), Some(crate::orders::Job::Patrol { .. })) && self.weapons.attack_of(id).is_none();
        let Some(u) = self.units.get(id).filter(|_| patrols || self.flies_a_move(id)) else { return false };
        let goal = u.target.or_else(|| self.watchdog.row(id).map(|r| r.target));
        goal.is_some_and(|goal| distance(u.pos, goal) > SHORT_OF_GOAL)
    }

    /// Whether `id`'s attack ends when it cannot get at its enemy: one without a target, or on its own pick.
    pub(crate) fn attack_is_watched(&self, id: EntityId) -> bool {
        self.attacks_without_a_target(id)
            || self.watchdog.own_picks.get(id).is_some_and(|enemy| self.weapons.attack_of(id) == Some(*enemy))
    }

    /// Whether `id` follows a formation leader that has arrived or lost its order.
    fn follows_idle_leader(&self, id: EntityId) -> bool {
        self.groups.of_entity(id).is_some_and(|g| g.mode == crate::command::MoveMode::Formation && g.leader != id && self.leader_idle(g.leader))
    }

    /// Note the way left for the formation `followers` whose leader has nowhere left to go
    /// (ascending groups; the planner measures every other craft). One that made no progress for
    /// [`REPLAN`] leaves its group: from the next tick on it plans its own way to its slot point,
    /// round the replan's keep-out. `cell`: as [`Sim::watch_progress`] takes it.
    pub(crate) fn watch_waiting_followers(&mut self, followers: &[EntityId], cell: Option<Fixed>) {
        for &id in followers {
            if self.excused_from_watch(id) {
                continue;
            }
            let Some((pos, target, def)) = self.units.get(id).and_then(|u| Some((u.pos, u.target?, u.def))) else { continue };
            let body = self.body_radius(def);
            self.watch_progress(id, target, flat_way(pos, target), target, body, cell);
            if self.watchdog.row(id).is_some_and(|r| r.replanned != 0) {
                self.leave_group(id);
            }
        }
    }

    /// The top speed the watch judges `id` by: its own, or its group's pace or the one it is held
    /// to in file ([`Sim::file_pace`]) when slower. So a slow craft held in file makes progress
    /// while it flies at that pace, and none when it crawls below it.
    fn watch_speed(&self, u: &crate::world::Entity) -> Fixed {
        let pace = self.groups.of_entity(u.id).map_or(u.stats.max_speed, |g| g.min_cruise_speed);
        let file = self.nav.file_pace.binary_search_by_key(&u.id, |c| c.0).map_or(pace, |i| self.nav.file_pace[i].1);
        u.stats.max_speed.min(pace).min(file)
    }

    /// The craft whose top speed a cap holds at [`HELD_SPEED`](crate::speed_override::HELD_SPEED)
    /// or below this tick (`caps`: impulse and warp caps by id, as kinematics takes them; a
    /// nebula that stops engines, a cargo load) wait: the tick counts as progress.
    pub(crate) fn excuse_capped(&mut self, caps: &[(EntityId, (Fixed, Fixed))]) {
        for &(id, (impulse, _)) in caps {
            if impulse <= crate::speed_override::HELD_SPEED {
                self.watchdog.excuse(id, self.clock);
            }
        }
    }

    /// Forget the own picks no longer attacked, and the given-up enemies that are gone, are enemies
    /// no more, are in reach of the craft's guns, have moved farther than those reach or just hit it.
    fn review_picks(&mut self) {
        let dropped: Vec<EntityId> = self.watchdog.own_picks.iter()
            .filter(|&(id, enemy)| self.weapons.attack_of(id) != Some(*enemy)).map(|(id, _)| id).collect();
        for id in dropped {
            self.watchdog.own_picks.remove(id);
        }
        let over: Vec<EntityId> = self.watchdog.answers.iter().map(|(id, _)| id).filter(|&id| self.watchdog.own_picks.get(id).is_none()).collect();
        for id in over {
            self.watchdog.answers.remove(id);
        }
        let Some(db) = self.content.as_deref().filter(|_| !self.watchdog.given_up.is_empty()) else { return };
        let planets = crate::combat::fire_node::Planets::of(db, &self.units);
        let dip = crate::relations::Diplomacy::new(&self.players, &self.relations).with_unlike(&self.enemy_of_all);
        let (units, perception, engagement) = (&self.units, &self.perception, &self.engagement);
        self.watchdog.lift(|id, g| {
            let (Some(u), Some(t)) = (units.get(id), units.get(g.enemy)) else { return true };
            let owner = perception.get(t.id).copied().unwrap_or(t.owner);
            if t.hull[1] <= Fixed::ZERO || t.flags.contains(crate::view::UnitFlags::DYING)
                || engagement.hit_of(id).is_some_and(|(_, by)| by == t.id)
            {
                return true;
            }
            if !dip.units_enemy(crate::relations::Side::of(u, u.owner), crate::relations::Side::of(t, owner)) {
                let beam = db.unit(u.def).and_then(|def| crate::repair::ship::beam_range(db, def));
                return beam.is_none_or(|range| distance(g.at, t.pos) > range || crate::avoid::surface_gap(db, u, t) < range);
            }
            let Some(range) = db.unit(u.def).and_then(|def| crate::movement::approach::attack_range(db, def)) else { return false };
            distance(g.at, t.pos) > range
                || !crate::movement::approach::out_of_reach(db, u, t, range) && !planets.block(u.pos, t.pos, t.id)
        });
    }

    /// Start of every tick: update the rows and end the orders that timed out.
    pub(crate) fn watch_orders(&mut self) {
        self.review_picks();
        let tick = self.clock;
        let mut ended = Vec::new();
        let ids: Vec<EntityId> = self.units.iter().map(|u| u.id).collect();
        for id in ids {
            let Some(u) = self.units.get(id) else { continue };
            let watched = (u.kind == EntityKind::Craft || u.mobile_station) && u.mobile() && u.stats.max_speed > crate::speed_override::HELD_SPEED && !self.production.is_welding(id);
            // Steering takes the target of a craft that is as near as it gets; its building order stands, and with it
            // the watch on the way there.
            let site = || Some(self.watchdog.row(id).map_or(self.production.pending_site(id)?, |r| r.target));
            let order = u.target.or_else(site).filter(|_| watched);
            let stopped = u.target.is_none();
            let excused = self.excused_from_watch(id);
            if self.watchdog.closing.get(id).is_some_and(|c| {
                self.repairs.beam_of(id) != Some(c.enemy) && !(self.attack_is_watched(id) && self.weapons.attack_of(id) == Some(c.enemy))
            }) {
                self.watchdog.closing.remove(id);
            }
            if excused || !watched {
                self.watchdog.excuse(id, tick);
            }
            // Not asked for a target: the flight model drops one it takes for reached, and the approach sets it again.
            if self.watchdog.closing.get(id).is_some_and(|c| tick.saturating_sub(c.since) >= REPLAN + GIVE_UP) {
                ended.push((id, self.watchdog.row(id).is_some_and(|r| r.reported)));
                continue;
            }
            let Some(target) = order else {
                self.watchdog.rows.remove(id);
                continue;
            };
            if self.follows_idle_leader(id) {
                self.watchdog.follow_slot(id, target);
            }
            let behind = self.behind_in_line(id);
            let row = match self.watchdog.rows.get_mut(id) {
                Some(r) if r.target == target => r,
                old => {
                    // A goal that moves a little every tick, as a formation slot does, is the same order still.
                    let (look, reported) = old.filter(|r| same_goal(r.target, target)).map_or((Look::default(), false), |r| (r.look, r.reported));
                    let fresh = Row { target, best: UNSET, since: tick, reported, keep_out: Vec3::ZERO, replanned: 0, keep_out_radius: Fixed::ZERO, born: tick, replans: 0, own_keep_out: Vec3::ZERO, headway: false, look };
                    self.watchdog.rows.insert(id, fresh);
                    continue;
                }
            };
            if behind && (!row.may_replan() || tick.saturating_sub(row.since) > REPLAN) {
                row.since = tick;
            }
            let idle = tick.saturating_sub(row.since);
            if (row.replanned != 0 && idle >= GIVE_UP) || idle >= REPLAN + GIVE_UP {
                ended.push((id, row.reported));
            } else if stopped && idle > 0 && idle.is_multiple_of(LOOK_AGAIN) && let Some(u) = self.units.get_mut(id) {
                // What closed the way may have passed: the craft tries again.
                u.target = Some(target);
            }
        }
        for (id, reported) in ended {
            self.end_order(id, reported);
        }
        self.nav.start_looks(&mut self.watchdog, tick);
        // A row that held a keep-out may have gone (a new target, an ended order).
        self.watchdog.refresh_keep_outs();
    }

    /// After the production step, which begins the station of a builder in reach of its site: end the building orders
    /// the planner stopped short of theirs this tick. What closes such a way stands still, for its grid holds neither
    /// ships nor moving fields; the watch above sees to those. Two things in it may yet open: a nebula declared
    /// impassable that goes away, and an Armada I belt track declared a wall, which the planner never crosses.
    pub(crate) fn end_orders_out_of_reach(&mut self) {
        for id in std::mem::take(&mut self.nav.short_of_site) {
            let (Some(site), Some(u)) = (self.production.pending_site(id), self.units.get(id)) else { continue };
            self.events.push(SimEvent::SiteOutOfReach { builder: id, site, from: u.pos });
            self.end_order(id, self.watchdog.row(id).is_some_and(|r| r.reported));
        }
    }

    /// End the order of `id`; `reported`: whether [`SimEvent::OrderBlocked`] was raised for it.
    fn end_order(&mut self, id: EntityId, reported: bool) {
        let news = self.end_is_news(id);
        // The members of a formation this craft leads fly on its order.
        let led: Vec<EntityId> = self.groups.of_entity(id)
            .filter(|g| g.mode == crate::command::MoveMode::Formation && g.leader == id)
            .map(|g| g.members.iter().map(|m| m.entity).filter(|&m| m != id).collect()).unwrap_or_default();
        // A watched attack that cannot get at its enemy is over.
        let given_up = self.watchdog.closing.get(id).map(|c| c.enemy);
        let mut before = self.watchdog.given_up.remove(id).unwrap_or_default();
        // Only the way point timed out: the attack goes on, and stays the craft's own.
        let own_pick = self.watchdog.own_picks.remove(id).filter(|_| given_up.is_none());
        // And an answer to an attacker stays bound to that attacker.
        let answers = self.watchdog.answers.get(id).is_some();
        if given_up.is_some() {
            if self.repairs.beam_of(id) == given_up {
                self.repairs.end(id);
            }
            self.weapons.stop_attack(&self.units, PlayerId::SCRIPT, &[id]);
            self.scripted.remove(id);
            self.approach_warp.end(id);
        }
        self.watchdog.remove(id);
        if let Some(t) = given_up.and_then(|enemy| self.units.get(enemy)) {
            before.push(GivenUp { enemy: t.id, at: t.pos });
        }
        if !before.is_empty() {
            self.watchdog.given_up.insert(id, before);
        }
        if let Some(enemy) = own_pick {
            self.watchdog.own_picks.insert(id, enemy);
            if answers {
                self.watchdog.answers.insert(id, ());
            }
        }
        // A follower on its own way back to its slot (G6) would be given the same point
        // again next tick.
        if self.follows_idle_leader(id) {
            self.leave_group(id);
        }
        // A builder that cannot get to its site gives the station up; what was paid comes back.
        if let Some(db) = self.content.as_deref() {
            self.production.drop_deploy(db, &self.units, &mut self.economy, id);
        }
        self.end_repair_trip(id);
        self.movement.clear_waypoints(id);
        // A patrol or warp move whose leg cannot be flown ends (the other
        // scripted orders pick a new destination).
        if matches!(self.scripted.job(id), Some(crate::orders::Job::Patrol { .. } | crate::orders::Job::Warp)) {
            self.scripted.remove(id);
            self.approach_warp.remove(id);
        }
        if let Some(u) = self.units.get_mut(id) {
            u.target = None;
        }
        self.events.push(SimEvent::OrderAbandoned { id });
        self.events.extend(led.into_iter().map(|id| SimEvent::OrderAbandoned { id }));
        if !reported {
            self.events.push(SimEvent::OrderBlocked { id });
        }
        if news {
            self.events.push(SimEvent::OrderFellShort { id });
        }
    }

    /// The planner's measure for `id` flying to `target` this tick: `way` left, `aim` the
    /// point it flies to (its aim point, or the target), `body` its planning body radius and
    /// `cell` the planner's resolution (`None`: the planner is off, so a replan has nothing
    /// to plan round). Replans the craft when it has made no progress for [`REPLAN`].
    pub(crate) fn watch_progress(&mut self, id: EntityId, target: Vec3, way: i64, aim: Vec3, body: Fixed, cell: Option<Fixed>) {
        let Some(u) = self.units.get(id) else { return };
        let (pos, speed) = (u.pos, self.watch_speed(u));
        // The slot may have shifted since the tick began.
        if self.follows_idle_leader(id) {
            self.watchdog.follow_slot(id, target);
        }
        if !self.watchdog.progress(id, target, way, speed, self.clock) {
            return;
        }
        let keep_out = cell.and_then(|cell| Some(self.watchdog.shared_keep_out(id, pos, target, keep_out(pos, aim, target, body, cell)?, cell)));
        self.watchdog.replan(id, self.clock, keep_out);
    }
}

impl Sim {
    /// [`Sim::watch_progress`] for every watched craft by its flat distance, when the planner
    /// has nothing to plan round this tick (`cell`: `None` when the planner is off).
    pub(crate) fn watch_flat(&mut self, cell: Option<Fixed>) {
        let ids: Vec<EntityId> = self.watchdog.rows.iter().map(|(id, _)| id).collect();
        for id in ids {
            if self.excused_from_watch(id) {
                continue;
            }
            let Some(u) = self.units.get(id) else { continue };
            let Some(t) = u.target else { continue };
            let body = self.body_radius(u.def);
            self.watch_progress(id, t, flat_way(u.pos, t), t, body, cell);
        }
    }
}

/// The keep-out a craft at `pos` with body `body`, stuck on its way to `aim`, plans round:
/// a disc of twice its body (at least [`KEEP_OUT`]) beyond its body, two cells ahead of it, so
/// its own cell stays open. None when the disc would cover the target (the craft is stuck
/// beside its goal: no other route ends there) or the craft has no heading to go by.
fn keep_out(pos: Vec3, aim: Vec3, target: Vec3, body: Fixed, cell: Fixed) -> Option<(Vec3, Fixed)> {
    let two = Fixed::from_int(2);
    let dir = |to: Vec3| {
        let len = flat_dist_xz(pos, to);
        (len > Fixed::ONE).then(|| ((to.x - pos.x) / len, (to.z - pos.z) / len))
    };
    let (ux, uz) = dir(aim).or_else(|| dir(target))?;
    let radius = (body * two).max(Fixed::from_int(KEEP_OUT)) + body;
    let reach = radius + cell * two;
    let centre = Vec3 { x: pos.x + ux * reach, y: pos.y, z: pos.z + uz * reach };
    (flat_dist_xz(centre, target) > radius + cell).then_some((centre, radius))
}

#[cfg(test)]
#[path = "watchdog_tests.rs"]
mod tests;
