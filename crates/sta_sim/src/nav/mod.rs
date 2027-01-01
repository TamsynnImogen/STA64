//! Pathfinding round obstacles and hazards (SIM-23).
//!
//! # What blocks, what costs
//!
//! The planner is the games' own cost grid, read from their data. The search is STA64's own
//! (ADR 0011 G11). The originals search a quadtree with A\*, one craft at a time, without the
//! mover's size (read from the executable, static). Not copied: that graph, its tie order, queued
//! nodes that are never improved, and a path walk without a length limit.
//!
//! - **Solids** are [`avoid`](crate::avoid)'s (SIM-21): planets, stations,
//!   `avoidMe` props and Armada II family asteroid fields, which include Fleet Operations'
//!   hidden `trigger_blocking` map barriers. Armada I stamps stationary fields into the planner
//!   with an impassable square surrounded by a higher-cost shoulder. An asteroid belt marks its
//!   path once at the configured width and cost. Station ownership does not affect
//!   routing. A freighter can route into its assigned berth. A cell is blocked when its centre is
//!   within the craft's clearance of the solid: its body radius (rounded up to whole units, so
//!   craft of one size share a grid) plus SIM-21's contact margin
//!   ([`clearance_margin`](crate::avoid::clearance_margin)), the room at which steering
//!   detours, so a way the planner admits is one steering flies.
//!   A station blocks its footprint (model box and side buffers) and the shape collision pushes
//!   craft off (its shield outline in the Armada II family, its circle in Armada I and Native),
//!   both from the one list collision reads, so routes never lead where collision stops a craft.
//!   The originals plan round the footprint alone, without the mover's size: STA64's own
//!   improvement, every profile.
//!   A unit whose ODF says `addToPlanner = 0` adds no footprint, as the original never adds it
//!   to its planners (read from the executable, static); the planner still blocks its
//!   collision shape, so a route never leads through what collision stops (STA64's own rule,
//!   every profile). A black hole with it is left out of planning.
//! - **Nebulae** ([`RegionKind::Nebula`], from `nebula_obj` map objects) are costed by time
//!   and lasting damage (ADR 0011 G15, every profile), on the scale where open space is
//!   `DEFAULT_TERRAIN_VALUE` (100):
//!   - one that leaves lasting damage (`damageValue` other than zero, `disableCrew`) costs far
//!     more than any way round ([`DANGER`]) over its radius times
//!     `NEBULAE_PATHING_SAFETY_COEFFICIENT` (1.8), so it is entered only when the goal lies in it
//!     or no way round exists;
//!   - any other costs open space times the time a cell takes inside against outside, at the
//!     speed the craft flies there (its profile's nebula slowdown, at warp where it cruises at
//!     warp, [`Sim::costing`]), over its own radius: one that does not slow costs open space
//!     and is not planned round; for a craft that has something running which the nebula
//!     ends for good, or is in a group with such a member ([`Sim::route_keeps`]), it is a danger
//!     as above instead, cheaper in the margin than where it acts (STA64's own rule): one that switches cloaks off (`disableCloak`) for a
//!     craft cloaked or engaging its cloak (ADR 0011, "Cloaked craft keep out of nebulae that
//!     decloak them"; every profile), one that switches weapons off (`disableWeapons`) for a
//!     craft towing with a tractor beam (Armada II family);
//!   - its ODF's `pathing_cost` ([`NebulaPathing`](sta_content::NebulaPathing), hashed with the
//!     content) applies as declared only where it is `IMPASSABLE_TERRAIN` (-1, blocks), where
//!     the class sets `pathingCostAuthoritative = 1`, or for a class whose effects the content
//!     does not know; then as before: a class without the key costs open space in the Armada II
//!     family, whose engines never read `NEBULAE_PATHING_COST`, and `NEBULAE_PATHING_COST` (198
//!     in Armada) in the other profiles, over its radius times the safety coefficient.
//!
//!   `addToPathPlanner = 0` (the generated nebula of Armada II's nebula-generation special) leaves
//!   it out. Nebulae are planned where their
//!   effects act (`regions::state`): a removed one (by a mission or its `lifeTimer`) is
//!   no longer planned round; one moved and then removed stays planned round at both
//!   places it still acts. The original's planner cost is set once and not withdrawn
//!   on removal (Armada I, read from the executable, static; not measured); STA64
//!   follows the effect instead.
//! - **Map borders**: a unit that SIM-22 confines treats every cell outside
//!   its volume as blocked; any other unit pays `OFF_MAP_PATHING_COST`
//!   (90000) outside the map's bounds.
//!
//! - **Warp-suppression fields** (`warp_routing`, #1148): only for a craft that wants warp (a
//!   warp move, an attack approach from beyond the warp distance, a craft at warp). Each
//!   planet's field (the radius the warp gate uses, [`GravityWells`]), grown by
//!   `cfg_WARP_INHIBITION_BUFFER`, costs `cfg_WARP_INHIBITION_COST` per cell
//!   ([`WarpRoutingRules`](sta_content::WarpRoutingRules)): dearer than open space, not
//!   blocked, so the craft goes round where that is cheaper and stays at warp. A field the
//!   goal lies in does not count; the craft leaves warp at its edge by the gate. Read from the
//!   executable, static; measured (a warp leg aimed through a field goes round it at warp).
//!   STA64's own, INTERIM: the footprint is grown by the larger of the buffer and the craft's
//!   own class radius. The measured craft kept the buffer's distance (its hull is smaller);
//!   the gate counts the hull, so a craft wider than the buffer would otherwise be stopped
//!   while going round. A cost at or below open space makes no layer at all (nothing to go
//!   round, and the planner must not be drawn into a field); a cost below zero is the
//!   planner's "impassable": such a field is never crossed, except the one the goal lies in
//!   (INTERIM: what the original does with such a cost is not established). The planner is
//!   flat, like the whole grid, while the gate measures in space: a craft far above or below
//!   a planet is routed round it although the gate would not stop it (INTERIM divergence).
//!   Black holes, nebulae and asteroid fields have no layer of their own in the warp planner
//!   here (INTERIM). In a movement group the footprint is grown by the class radius of the
//!   group's largest member for every member ([`Sim::warp_hull`]), and a follower on a warp
//!   move keeps out of the fields as its leader does (`crate::group::formation_move`,
//!   `crate::group::group_move`; STA64's own, the originals' followers hold their places).
//!
//! Every rule constant above is a [`PathingRules`](sta_content::PathingRules)
//! field read from `RTS_CFG.h` (the stock values when absent);
//! `USE_PATH_PLANNING = 0` turns the planner off. No ODF of Armada, Armada II
//! or Fleet Operations has a per-ship key that ignores nebula costs, so no
//! ship is exempt. The grid's cell is `HIGHEST_QUADTREE_GRID_RESOLUTION`
//! (50), doubled only while a side would exceed [`MAX_SIDE`] cells.
//!
//! # How a unit follows a path
//!
//! Nothing is stored. Each tick, before SIM-21's steering, every moving craft
//! whose straight leg to its goal passes a solid within its contact distance
//! (other than one the target lies inside and the craft rests against, whose edge SIM-21 flies to), or
//! touches a nebula dearer than open space that the goal does not lie in
//! (whatever the goal's own nebula costs: a goal in one nebula does not open
//! the others, #1502), is given an aim point: the farthest
//! cell along its path it can fly to in a straight line costing no more
//! than the path to it with the time that path's bends lose ([`Costing`]: a
//! bend is kept only where it saves time), whose leg also keeps the clearance from every solid
//! exactly (the cells alone would let a leg cut a cell's corner inside a
//! solid's reach). The leg test is exact geometry on each solid's own shape,
//! so a craft whose way is clear never builds a grid. The path is the descent of a cost-to-go
//! field computed from the goal cell (A* from the goal over 8-connected cells,
//! integer costs, ties to the lower index), so it is a pure function of the
//! unit's position, the target and the world, and a snapshot restored
//! mid-route continues on the same route. The real target is put back after
//! kinematics, like SIM-21's detours, so orders, queues and arrival never
//! see the aim point; SIM-21 still steers round whatever lies on the leg to
//! it. A station built across the route changes the grid, and the next tick
//! plans round it.
//!
//! When the goal cannot be reached (walled in, or across a blocked map
//! border), the unit heads for the reachable cell nearest the goal and its
//! order ends once within its deploy reach of that cell's centre. A craft in
//! a pocket of fewer than [`POCKET`] cells (wedged between solids, its grid
//! cell blocked) is left to SIM-21 rather than stopped. Before either, the
//! planner looks for a narrow way its cell centres miss
//! ([`Grid::opened`]), so a goal behind an entrance the craft fits through
//! is reached wherever the entrance lies against the cells. A craft whose
//! goal stays out of reach gets no other such look for a while
//! (`watchdog::LOOK_AGAIN`).
//!
//! Grids, fields, paths and nearest-cell answers are cached by the full set of
//! inputs that build them ([`grid::Spec`] equality and exact keys), never by
//! a hash (or, for a grid, equal cell costs), so the cache cannot change a result (a grid whose cells equal a
//! cached one's is that one: a solid that moves less than a cell, as an orbiting
//! station does, keeps its fields); it is outside the digest and
//! snapshots.
//!
//! The tuning constants below ([`MAX_SIDE`], [`LOOK`], [`POCKET`], the
//! two-cell tolerance for a goal at a solid's edge, the cache sizes) are
//! STA64's implementation limits; no game file carries them.

mod asteroids;
mod debug;
mod grid;
mod nebulae;
pub(crate) use nebulae::Keeps;

use std::sync::Arc;

use sta_content::{PathingRules, RegionKind, RegionShape};
use sta_core::{EntityId, Fixed, Vec3};

use crate::Sim;
use crate::movement::gravity::GravityWells;
use crate::spatial::{Shape, Solid};
use crate::watchdog::{Looked, Watchdog};
use crate::world::EntityKind;
pub(crate) use grid::floor_units;
use grid::{Area, BLOCKED, Field, Grid, Hazard, Hazards, Spec, ceil_units};

/// The most cells a side of the grid has; the cell doubles from the
/// rules' resolution until the map fits.
const MAX_SIDE: i64 = 512;
/// Room round everything the grid must hold, units, and the alignment its
/// corners snap to (so a moving unit rarely changes its grid).
const PAD: i64 = 512;
const SNAP: i64 = 1024;
/// World coordinates the grid may span (keeps `cell << 32` in an `i64`).
const LIMIT: i64 = 1 << 30;
/// How many craft get a look for a narrow way per tick ([`Grid::opened`]; a grid each,
/// one more with a keep-out to judge);
/// craft with the same spec look along. The others wait their turn, longest first, and fly on
/// where their last look sent them. Counted by looks and not by grids built, so that a sim just
/// loaded, whose cache is empty, does what the others do.
const LOOKS: usize = 2;
/// How many looks in a row must fail before a craft that stands at the nearest point it can reach
/// gives up its order: a solid drifting by may shut an entrance for a moment.
const GIVE_UP_LOOKS: u8 = 2;
/// At or below this speed, units per second, a builder stands at the nearest point it can reach (STA64's own).
const AT_REST: i32 = 5;
/// How many cells ahead along the path a unit looks for its aim point.
const LOOK: usize = 48;
/// A passable region smaller than this many cells is a pocket.
const POCKET: u32 = 16;
/// Passes that move a point out of overlapping bodies ([`walled_in`]).
const PUSHES: usize = 4;
/// Passes after which a craft that is still inside a body is held between them ([`wedged`]).
const WEDGE_PUSHES: usize = 16;
/// Cache sizes: grid cells in all (about 64 MB, and up to 32 MB for the open costs where no grids
/// share them: 32 grids of [`MAX_SIDE`] a side, far more on a usual map; the opened grids have the
/// same number of cells to themselves, up to about 96 MB), field cells in all (about 64 MB),
/// nearest answers. A match needs one grid per body radius and per stuck-order keep-out at the
/// same time; with room for fewer, each one asked for pushes out the next, and all of them are
/// built again every tick.
const GRID_CELLS: usize = 8 << 20;
const FIELD_CELLS: usize = 8 << 20;
const NEAREST: usize = 256;
/// Paths kept (a [`Way`], up to 3 KB each): more than the craft that plan in one tick, and few
/// enough to look through.
const WAYS: usize = 1024;
/// The most cells one of them holds: several looks ahead, so it serves the craft along it.
const WAY: usize = 4 * LOOK;
/// The highest cell cost (a modded `pathing_cost` of 1e9 stays ordered).
const MAX_COST: i64 = 1 << 30;

/// `(grid id, component, target x, target z)`.
type NearestKey = (u64, u32, i64, i64);

/// The path from one cell towards a goal: all a plan reads of a field. It is far smaller than the
/// field, so craft with more goals between them than the fields kept (a large group move, each
/// follower with its own point) do not search every field again each tick (#2669).
struct Way {
    grid: u64,
    goal: u32,
    /// Each cell of the descent with its cost to go, the start first, up to [`WAY`] cells. The
    /// descent from a cell does not depend on how it was reached, so the rest of the way from
    /// any of them is that cell's own.
    cells: Vec<(u32, u64)>,
}

/// How many of the grids with `cells`, newest first, fit in [`GRID_CELLS`] (the newest always stays).
fn fitting(cells: impl Iterator<Item = usize>) -> usize {
    let mut all = 0;
    cells.take_while(|c| { all += c; all <= GRID_CELLS }).count().max(1)
}

/// Grids and fields from earlier ticks; a memo, outside the digest.
#[derive(Clone, Default)]
pub(crate) struct Cache {
    /// `(grid id, grid)`, most recent first.
    grids: Vec<(u64, Arc<Grid>)>,
    /// What [`Grid::opened`] gave for a spec, most recent first; the ids are those of `grids`' own
    /// count. Kept by the exact spec: where a cell opens depends on where the solids are.
    opened: Vec<(Spec, Option<Numbered>)>,
    /// The craft being planned may look for a narrow way ([`Turn`]).
    turn: Turn,
    /// How the last look asked for went (its aim is not known here).
    looked: Option<Looked>,
    /// The craft whose turn it is this tick, ascending ([`Watchdog::look_turns`]).
    turns: Vec<sta_core::EntityId>,
    /// Builders the planner stopped short of their site this tick. Emptied in the same step
    /// (`Sim::end_orders_out_of_reach`), so not in the snapshot.
    pub(crate) short_of_site: Vec<sta_core::EntityId>,
    /// Turns nobody needed when the tick began, for craft that come to need one during it.
    spare_turns: usize,
    /// The specs looked at this tick: another craft with the same one looks along.
    looked_at: Vec<Spec>,
    /// Looks taken, for the tests.
    #[cfg(test)]
    looks: u64,
    /// `(grid id, field)`, most recent first.
    fields: Vec<(u64, Arc<Field>)>,
    /// `(grid id, component, target x, target z)` -> the cells of the nearest band.
    nearest: Vec<(NearestKey, Arc<[u32]>)>,
    /// Paths read from the fields, most recent first.
    ways: Vec<Arc<Way>>,
    next: u64,
    /// Grids built (not found), for the tests.
    builds: u64,
    /// Fields searched from the start (not found), for the tests.
    searches: u64,
    /// The planner's view of the map's nebulae.
    nebula_plan: Option<Arc<nebulae::NebulaPlan>>,
    /// ADR 0011 G5, the solids rule: the formation followers filing behind their leader this
    /// tick. Written by the followers' steering, read by the pace caps and emptied after
    /// kinematics in the same step, so it never outlives a tick; not in the digest or the
    /// snapshot.
    pub(crate) formation_trail: Vec<crate::group::solids::Trail>,
    /// The goals of the last tick without room for their craft (`avoid::clear_goal`), ascending by craft.
    pub(crate) clear_goals: Vec<crate::avoid::clear_goal::ClearGoal>,
    /// The same rule in a group move: the craft held in file this tick and their speeds
    /// (`Sim::file_pace`), as short-lived.
    pub(crate) file_pace: Vec<(sta_core::EntityId, Fixed)>,
    /// The last tick's [`Cache::formation_trail`], for the tests.
    #[cfg(test)]
    pub(crate) last_formation_trail: Vec<crate::group::solids::Trail>,
    /// The sensor pass's memo (#1017). It lives here because this is the sim's one store of
    /// memos that is outside the digest and the snapshot and is built empty on load; it has
    /// nothing to do with path planning.
    pub(crate) sight: crate::sensors::Memo,
    /// The nebula pass's index of the map's nebulae (as the sight memo, not path planning).
    pub(crate) nebula_fields: Option<Arc<crate::nebula::FieldMemo>>,
    /// The craft whose Armada II family nebula entry latch is set, ascending: set by a type 1 or
    /// 2 nebula, kept while any nebula covers the craft (`Sim::nebula_voices`). Only a voice
    /// depends on it, so it is not in the digest; it is saved (`snapshot::NextTickRec`).
    pub(crate) nebula_latch: Vec<sta_core::EntityId>,
}

impl Cache {
    /// Empty this tick's filing followers once the pace caps have read them (ADR 0011 G5).
    pub(crate) fn end_formation_trail(&mut self) {
        self.file_pace.clear();
        let trail = std::mem::take(&mut self.formation_trail);
        #[cfg(test)]
        {
            self.last_formation_trail = trail;
        }
        #[cfg(not(test))]
        drop(trail);
    }
}

impl std::fmt::Debug for Cache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "nav::Cache({} grids, {} fields)",
            self.grids.len(),
            self.fields.len()
        )
    }
}

impl Cache {
    #[cfg(test)]
    fn grid(&mut self, spec: Spec) -> (u64, Arc<Grid>) {
        self.grid_for(&spec)
    }

    /// The grid `spec` builds, from the cache when an equal or equivalent one is there.
    fn grid_for(&mut self, spec: &Spec) -> (u64, Arc<Grid>) {
        if let Some(i) = self.grids.iter().position(|(_, g)| g.spec == *spec) {
            let e = self.grids.remove(i);
            self.grids.insert(0, e.clone());
            return e;
        }
        // A solid that creeps (an orbiting station) changes the spec every tick but the cells
        // only now and then: when the cached grid has the same cells, it is the grid.
        if let Some(i) = self.grids.iter().position(|(_, o)| o.matches_moved_solids(spec)) {
            let e = self.grids.remove(i);
            self.grids.insert(0, e.clone());
            return e;
        }
        self.builds += 1;
        let g = Grid::build_beside(spec.clone(), self.grids.iter().map(|(_, g)| &**g));
        // Shapes that moved and came to the same costs (as one cell centre leaves and another
        // enters) are the cached grid too.
        if let Some(i) = self.grids.iter().position(|(_, o)| o.same_cells(&g)) {
            // The cells are the cached ones, so its fields stay valid under its id; the entry takes
            // the new spec, so the next tick's footprint compare starts from where the solids are now.
            let (old, _) = self.grids.remove(i);
            let e = (old, Arc::new(g));
            self.grids.insert(0, e.clone());
            return e;
        }
        let id = self.next;
        self.next += 1;
        let g = Arc::new(g);
        self.grids.insert(0, (id, g.clone()));
        let keep = fitting(self.grids.iter().map(|(_, g)| g.len()));
        if keep < self.grids.len() {
            let gone: Vec<u64> = self.grids.drain(keep..).map(|(id, _)| id).collect();
            self.forget(&gone);
        }
        (id, g)
    }

    /// Drop what was read from the grids `gone`.
    fn forget(&mut self, gone: &[u64]) {
        self.fields.retain(|(id, _)| !gone.contains(id));
        self.nearest.retain(|(k, _)| !gone.contains(&k.0));
        self.ways.retain(|w| !gone.contains(&w.grid));
    }

    /// `grid` (the one [`Cache::grid_for`] gives for `spec`) with its narrow ways opened, if it
    /// has any.
    fn opened_for(&mut self, spec: &Spec, grid: &Grid) -> Option<Numbered> {
        if let Some(i) = self.opened.iter().position(|(s, _)| s == spec) {
            self.opened[..=i].rotate_right(1);
            return self.opened[0].1.clone();
        }
        // Near solids that are where they were for the last answer, the search is not repeated.
        let last = self.opened.iter().find(|(s, _)| s.same_but_solids(spec)).map(|(s, o)| (s, o.as_ref().map(|(_, g)| &**g)));
        let made = grid.opened(spec, last).map(|g| {
            // A solid that creeps leaves most openings as they were: the same cells keep their fields.
            let same = self.opened.iter().filter_map(|(_, o)| o.as_ref()).find(|(_, o)| o.same_opened(&g)).map(|(id, _)| *id);
            let id = same.unwrap_or_else(|| {
                self.next += 1;
                self.next - 1
            });
            (id, Arc::new(g))
        });
        self.opened.insert(0, (spec.clone(), made.clone()));
        // One without a narrow way holds only its spec; a drifting solid makes a new one every tick.
        let keep = fitting(self.opened.iter().map(|(_, o)| o.as_ref().map_or(0, |(_, g)| g.len()).max(GRID_CELLS / 256)));
        if keep < self.opened.len() {
            let kept = |cache: &Cache, id: u64| cache.opened.iter().any(|(_, o)| o.as_ref().is_some_and(|(k, _)| *k == id));
            let gone: Vec<u64> = self.opened.drain(keep..).filter_map(|(_, o)| o.map(|(id, _)| id)).collect();
            let gone: Vec<u64> = gone.into_iter().filter(|&id| !kept(self, id)).collect();
            self.forget(&gone);
        }
        made
    }

    /// Where a craft at `p` stands on `grid` and the cell it can fly to for `t`. `None` where it
    /// has no cell to plan from or sits in a pocket ([`POCKET`]). `spec` is the spec asked for ([`Grid::entry`]).
    fn ends(&mut self, id: u64, grid: &Grid, spec: &Spec, p: Vec3, t: Vec3) -> Option<Ends> {
        let start = grid.entry(spec, p)?;
        let component = grid.component(start)?;
        // Wedged in a pocket between solids: SIM-21 gets it out, not an order end.
        if grid.size(component) < POCKET {
            return None;
        }
        let g = grid.cell_of(t);
        if grid.component(g) == Some(component) {
            return Some(Ends { start, goal: g, exact: true });
        }
        let goal = self.nearest(id, grid, component, t, start)?;
        // A goal just inside a solid's edge is reached by SIM-21's final
        // approach; only a goal two cells beyond is out of reach.
        let cell = Fixed::from_int(grid.spec.cell as i32);
        Some(Ends { start, goal, exact: within(grid.centre(goal, t.y), t, cell + cell) })
    }

    /// The grid a craft at `p` plans its way to `t` on: the plain one, or, where that one cannot
    /// reach `t` or leaves the craft in a pocket, the one with the narrow ways opened, if that can.
    fn grid_to(&mut self, spec: &Spec, p: Vec3, t: Vec3) -> (u64, Arc<Grid>, Option<Ends>) {
        let (id, grid) = self.grid_for(spec);
        let ends = self.ends(id, &grid, spec, p, t);
        if ends.is_some_and(|e| e.exact) {
            self.looked = Some(Looked::NotNeeded);
            return (id, grid, ends);
        }
        let seen = self.looked_at.contains(spec);
        match self.turn {
            Turn::Never => {
                self.looked = Some(Looked::NotNeeded);
                return (id, grid, ends);
            }
            Turn::TooSoon => {
                self.looked = Some(Looked::TooSoon);
                return (id, grid, ends);
            }
            Turn::Later if !seen && self.spare_turns == 0 => {
                self.looked = Some(Looked::Waits);
                return (id, grid, ends);
            }
            Turn::Later if !seen => {
                self.spare_turns -= 1;
                self.turn = Turn::Now;
            }
            Turn::Later | Turn::Now | Turn::Free => {}
        }
        if !seen {
            self.looked_at.push(spec.clone());
        }
        #[cfg(test)]
        {
            self.looks += 1;
        }
        let better = self.opened_for(spec, &grid).and_then(|(id, open)| Some((id, self.ends(id, &open, spec, p, t)?, open)));
        let reached = better.as_ref().is_some_and(|b| b.1.exact);
        self.looked = Some(if reached { Looked::Reached(None) } else { Looked::Failed });
        match better {
            Some((id, better, open)) if better.exact || ends.is_none() => (id, open, Some(better)),
            _ => (id, grid, ends),
        }
    }

    /// Start of the tick: whose turn it is to look for a narrow way ([`LOOKS`]).
    pub(crate) fn start_looks(&mut self, watch: &mut Watchdog, tick: u64) {
        self.turns = watch.look_turns(LOOKS, tick);
        self.spare_turns = LOOKS - self.turns.len();
        self.looked_at.clear();
        self.turn = Turn::Free;
    }

    /// The field of `goal` on grid `id`, searched until `start`'s cost is final.
    fn field(&mut self, id: u64, grid: &Grid, goal: u32, start: u32) -> Arc<Field> {
        if let Some(i) = self
            .fields
            .iter()
            .position(|(g, f)| *g == id && f.goal == goal)
        {
            let mut e = self.fields.remove(i);
            if !e.1.settled(grid, start) {
                Arc::make_mut(&mut e.1).settle(grid, start);
            }
            self.fields.insert(0, e.clone());
            return e.1;
        }
        self.searches += 1;
        let mut f = grid.field(goal);
        f.settle(grid, start);
        let f = Arc::new(f);
        self.fields.insert(0, (id, f.clone()));
        // Keep the newest within the cell budget (the newest always stays).
        let mut cells = 0;
        let keep = self
            .fields
            .iter()
            .position(|(_, f)| {
                cells += f.len();
                cells > FIELD_CELLS
            })
            .unwrap_or(self.fields.len())
            .max(1);
        self.fields.truncate(keep);
        f
    }

    /// The path from `start` towards `goal` on grid `id`, [`LOOK`] cells at least or as far as
    /// it goes: the [`Way`] and where in it `start` is.
    /// `None` when the goal cannot be reached.
    fn way(&mut self, id: u64, grid: &Grid, goal: u32, start: u32) -> Option<(Arc<Way>, usize)> {
        let found = self.ways.iter().enumerate().find_map(|(i, w)| {
            let same = w.grid == id && w.goal == goal;
            let at = same.then(|| w.cells.iter().position(|c| c.0 == start)).flatten()?;
            // Enough of it left for a plan: a look ahead, or all there is.
            (w.cells.len() - at > LOOK || w.cells.len() < WAY).then_some((i, at))
        });
        if let Some((i, at)) = found {
            self.ways[..=i].rotate_right(1);
            return Some((self.ways[0].clone(), at));
        }
        let field = self.field(id, grid, goal, start);
        if !field.reaches(start) {
            return None;
        }
        let mut cells = vec![(start, field.dist(start))];
        let mut k = start;
        while cells.len() < WAY && let Some(n) = grid.descend(&field, k) {
            cells.push((n, field.dist(n)));
            k = n;
        }
        self.ways.insert(0, Arc::new(Way { grid: id, goal, cells }));
        self.ways.truncate(WAYS);
        Some((self.ways[0].clone(), 0))
    }

    fn nearest(&mut self, id: u64, grid: &Grid, component: u32, t: Vec3, from: u32) -> Option<u32> {
        let key = (id, component, t.x.to_bits(), t.z.to_bits());
        if let Some((_, band)) = self.nearest.iter().find(|(k, _)| *k == key) {
            return grid.nearest_of(band, from);
        }
        let band: Arc<[u32]> = grid.nearest_band(component, t).into();
        let k = grid.nearest_of(&band, from);
        self.nearest.insert(0, (key, band));
        self.nearest.truncate(NEAREST);
        k
    }
}

/// Whether the craft being planned may look for a narrow way.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Turn {
    /// Planned outside the craft's own pass (a group's route, once per order): always.
    #[default]
    Free,
    /// Its turn is this tick.
    Now,
    /// It takes a spare turn, or looks along with a craft of the same spec, or waits.
    Later,
    /// Its last look failed a short while ago.
    TooSoon,
    /// Only solids its goal lies in are in its way: the nearest place on the plain grid will do.
    Never,
}

/// The two ends of a craft's way on a grid.
#[derive(Debug, Clone, Copy)]
struct Ends {
    start: u32,
    /// The target's cell, or the nearest the craft can reach.
    goal: u32,
    /// The target is reached there, or by the final approach from there.
    exact: bool,
}

/// A grid and its id in the cache.
type Numbered = (u64, Arc<Grid>);

/// What a unit does this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Plan {
    /// Leave the target alone.
    Keep,
    /// Fly to this point instead, this tick.
    Aim(Vec3),
    /// The goal cannot be reached and the unit is as close as it gets: the
    /// order ends.
    Stop,
}

/// A body radius rounded up to whole units, so craft of one size share a
/// grid (never smaller than the body).
fn whole(body: Fixed) -> Fixed {
    Fixed::from_int(ceil_units(body).clamp(0, i32::MAX as i64) as i32)
}

fn sq(v: i128) -> i128 {
    v * v
}

/// Whether `a` and `b` are within `r` of each other (XZ), exactly.
fn within(a: Vec3, b: Vec3, r: Fixed) -> bool {
    let dx = a.x.to_bits() as i128 - b.x.to_bits() as i128;
    let dz = a.z.to_bits() as i128 - b.z.to_bits() as i128;
    sq(dx) + sq(dz) <= sq(r.to_bits() as i128)
}

/// Whether the segment `a`-`b` comes within `r` of `c` (XZ), in whole
/// units with `r` rounded up (conservative), exact in `i128`.
pub(crate) fn segment_near(a: Vec3, b: Vec3, c: Vec3, r: Fixed) -> bool {
    let u = |v: Fixed| floor_units(v) as i128;
    let (ax, az, bx, bz, cx, cz) = (u(a.x), u(a.z), u(b.x), u(b.z), u(c.x), u(c.z));
    let r = ceil_units(r) as i128 + 1;
    let (dx, dz, px, pz) = (bx - ax, bz - az, cx - ax, cz - az);
    let len2 = sq(dx) + sq(dz);
    let dot = px * dx + pz * dz;
    if len2 == 0 || dot <= 0 {
        sq(px) + sq(pz) <= sq(r)
    } else if dot >= len2 {
        sq(cx - bx) + sq(cz - bz) <= sq(r)
    } else {
        let cross = px * dz - pz * dx;
        sq(cross) <= sq(r) * len2
    }
}

/// Whether the leg `a` to `b` comes within `clearance` of `shape`, exactly (touching does
/// not count): the planner's blocked-leg test, on the shape itself.
fn leg_touches(a: Vec3, b: Vec3, shape: &Shape, clearance: Fixed) -> bool {
    use crate::boundary::contact::{keeps_clear, leg_keeps_clear};
    !keeps_clear(a, shape, clearance) || !leg_keeps_clear(a, b, shape, clearance)
}

/// A shape as a circle: a sphere's own, a box's bounding one.
fn circle(shape: &Solid) -> (Vec3, Fixed) {
    match *shape {
        Solid::Sphere { centre, radius } => (centre, radius),
        Solid::Box { min, max } => {
            let two = Fixed::from_int(2);
            let c = Vec3 {
                x: (min.x + max.x) / two,
                y: Fixed::ZERO,
                z: (min.z + max.z) / two,
            };
            let (hx, hz) = (
                ceil_units((max.x - min.x) / two) as i128,
                ceil_units((max.z - min.z) / two) as i128,
            );
            let r = ((sq(hx) + sq(hz)) as u128).isqrt() as i64 + 1;
            (c, Fixed::from_int(r.clamp(0, i32::MAX as i64) as i32))
        }
    }
}

/// Whether `p` lies in `solid` (XZ).
fn inside(p: Vec3, shape: &Solid) -> bool {
    match *shape {
        Solid::Sphere { centre, radius } => within(p, centre, radius),
        Solid::Box { min, max } => p.x >= min.x && p.x <= max.x && p.z >= min.z && p.z <= max.z,
    }
}

/// Whether `p` lies in `shape` (XZ).
fn inside_shape(p: Vec3, shape: &Shape) -> bool {
    match shape {
        Shape::Solid(solid) => inside(p, solid),
        Shape::Ellipse(e) => e.unit(p).is_some_and(|(x, z)| {
            let square = |v: i64| u128::from(v.unsigned_abs()) * u128::from(v.unsigned_abs());
            square(x) + square(z) <= 1u128 << 64
        }),
    }
}

/// A cost from the data as a cell cost: impassable blocks, the rest at
/// least 1 (Metaphasic's 2 is cheaper than open space, never free).
fn cell_cost(cost: i64, rules: &PathingRules) -> u32 {
    if cost <= rules.impassable || cost < 0 {
        BLOCKED
    } else {
        cost.clamp(1, MAX_COST) as u32
    }
}

/// Whether `u` plans its warp legs round the fields that stop warp: the feature switch
/// `warp_routing` (the unit's, as `ContentDb::unit_features` resolves it).
pub(crate) fn warp_routing(db: Option<&sta_content::ContentDb>, u: &crate::world::Entity) -> bool {
    db.is_some_and(|db| db.unit(u.def).map_or(db.features(), |d| db.unit_features(d)).warp_routing)
}

/// The planets' fields as the planner prices them for one craft on a warp course (`warp_routing`): each field's
/// centre, the radius the craft is kept out of (in a group by its largest hull) and the radius by its own hull,
/// and the cost of a cell inside. Empty for a craft that does not plan round them.
#[derive(Default)]
pub(crate) struct WarpFields {
    cost: u32,
    circles: Vec<(Vec3, Fixed, Fixed)>,
}

impl WarpFields {
    pub(crate) fn is_empty(&self) -> bool {
        self.circles.is_empty()
    }

    /// Whether `p`, a follower's point on the way, lies in a field that the leader's matching point `anchor` is
    /// clear of (as [`KeepOut::keeps_out`] for hazard nebulae).
    pub(crate) fn keeps_out(&self, p: Vec3, anchor: Vec3) -> bool {
        self.circles.iter().any(|&(centre, radius, _)| within(p, centre, radius) && !within(anchor, centre, radius))
    }

    /// The fields a craft bound for `goal` is taken round: those `goal` does not lie in. A goal that only the
    /// group's largest hull would reach into a field from counts by the craft's own hull, as for a craft alone.
    fn round(&self, goal: Vec3) -> impl Iterator<Item = (Vec3, Fixed)> + '_ {
        self.circles.iter().filter_map(move |&(centre, group, own)| [group, own].into_iter().find(|&radius| !within(goal, centre, radius)).map(|radius| (centre, radius)))
    }

    /// Whether the straight leg from `a` to `b` passes a field that `b` does not lie in: the planner would
    /// take the craft round it.
    pub(crate) fn crosses(&self, a: Vec3, b: Vec3) -> bool {
        self.round(b).any(|(centre, radius)| segment_near(a, b, centre, radius))
    }
}

/// The formation hazards from [`Sim::formation_keep_out`].
pub(crate) struct KeepOut {
    plan: Arc<nebulae::NebulaPlan>,
    floor: u32,
    black_holes: Vec<Solid>,
}

impl KeepOut {
    /// ADR 0011 G5 (#1543): whether a group member's point on the way `p` (a shifted route
    /// point, a slot point) lies in the area planned round a hazard nebula (its extent times
    /// the safety coefficient) that the leader's matching point `anchor` is not in. `keeps`:
    /// what the group keeps ([`Sim::route_keeps`]); the nebulae that end it count as hazards too.
    pub(crate) fn keeps_out(&self, p: Vec3, anchor: Vec3, keeps: Keeps) -> bool {
        self.plan.keeps_out(p, anchor, self.floor, keeps)
    }

    /// Whether `p`, a point on the way of a craft that `keeps` something and is bound for `place`, lies in the
    /// area planned round a nebula that would end it and does not hold `place`.
    pub(crate) fn ends_at(&self, p: Vec3, place: Vec3, keeps: Keeps) -> bool {
        self.plan.ends_at(p, place, keeps)
    }

    /// Keep a shifted lane point outside a powered craft's collision shell.
    /// The other offsets still apply when the leader is also inside the shell.
    pub(crate) fn clear_black_holes(&self, mut p: Vec3, anchor: Vec3, hull: Fixed) -> Vec3 {
        let clearance = hull + Fixed::ONE;
        for hole in &self.black_holes {
            let (center, radius) = circle(hole);
            if !within(anchor, center, radius + clearance) {
                let (dx, dz) = crate::spatial::push_from_solid(p, clearance, hole);
                p.x = p.x + dx;
                p.z = p.z + dz;
            }
        }
        p
    }
}

/// The solids and hazards of [`Sim::goal_is_clear`], made once for a search.
pub(crate) struct GoalGround {
    solids: Vec<Shape>,
    keep_out: Option<KeepOut>,
}

pub(crate) struct ScoutTerrain(Vec<Shape>);

impl ScoutTerrain {
    pub(crate) fn allows(&self, pos: Vec3) -> bool {
        !self.0.iter().any(|shape| inside_shape(pos, shape))
    }
}

/// A nebula: as planned round, and its own extent (where "inside" begins).
struct Nebula {
    /// As every craft's grid has it, but for a [`NebulaRule::Time`] nebula whose slowdown
    /// depends on the craft's own speeds ([`NebulaRule::speed_dependent`]): that one is costed
    /// for the craft (`NebulaPlan::hazards_for`).
    hazard: Hazard,
    core: Solid,
    rule: NebulaRule,
}

/// How the planner costs a nebula (ADR 0011, "Routes are costed by time").
#[derive(Debug, Clone, Copy, PartialEq)]
enum NebulaRule {
    /// The class's `pathing_cost` as declared: one that blocks, one the class makes
    /// authoritative (`pathingCostAuthoritative`), or a class whose effects are not known.
    Declared,
    /// Lasting damage (hull or crew): kept out of unless the order cannot be done otherwise.
    Danger,
    /// Everything comes back on leaving: it costs only the time it adds, by these effects.
    Time(sta_content::NebulaEffects),
}

impl NebulaRule {
    /// Whether the slowdown depends on more than the speed fractions: an absolute speed limit
    /// (Armada I `craft_speed_limit`), or the Armada II family's cap at a fraction of impulse,
    /// which a craft at warp flies too.
    fn speed_dependent(&self) -> bool {
        matches!(self, NebulaRule::Time(e) if e.speed_limit.is_some() || e.max_speed_fraction.is_some())
    }
}

/// The rule for a nebula of these effects: lasting damage is a danger, anything else costs time.
///
/// - Hull damage (`damageValue`, any non-zero value hurts) and crew loss (`disableCrew`, life
///   support off) do not come back on leaving: danger.
/// - `disableShields` is harmless in every profile: the shields come back at the strength they had
///   on entering, in Armada I on the first tick outside and in the Armada II family after the
///   generator's short wait, without a recharge from zero (`nebula::shields`; read from the
///   executables, static, and measured on Armada I and stock Armada II).
/// - Weapons, sensors and cloak off, hiding, and a slowdown are back on leaving: harmless.
///   Regeneration and repair are no reason to go in.
fn nebula_rule(effects: Option<&sta_content::NebulaEffects>, pathing: Option<sta_content::NebulaPathing>, declared: u32) -> NebulaRule {
    match effects {
        _ if declared == BLOCKED || pathing.is_some_and(|p| p.cost_authoritative) => NebulaRule::Declared,
        None => NebulaRule::Declared,
        Some(e) if e.damage != Fixed::ZERO || e.disable_crew => NebulaRule::Danger,
        Some(e) => NebulaRule::Time(*e),
    }
}

/// How dear a dangerous nebula's cell is against open space: dearer than any way round on the
/// largest grid (`MAX_SIDE` cells a side), so a way round is always taken where one exists.
const DANGER: i64 = 4 * MAX_SIDE * MAX_SIDE;

/// The speeds a craft is costed at: its impulse and warp speeds and whether it cruises at warp
/// on this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Speeds {
    pub impulse: Fixed,
    pub warp: Fixed,
    pub at_warp: bool,
}

impl Speeds {
    /// The speed the craft cruises at outside every nebula.
    fn cruise(&self) -> Fixed {
        if self.at_warp { self.warp.max(self.impulse) } else { self.impulse }
    }
}

/// A cell cost for the rule and the craft: the declared cost, the danger cost, or open space
/// times the time a cell takes inside against outside (`speeds`; `None` costs by the speed
/// fractions alone, as for a craft with no absolute caps).
fn rule_cost(rule: &NebulaRule, declared: u32, default: u32, profile: sta_content::Profile, speeds: Option<Speeds>) -> u32 {
    match rule {
        NebulaRule::Declared => declared,
        NebulaRule::Danger => (i64::from(default.max(1)) * DANGER).clamp(1, MAX_COST) as u32,
        NebulaRule::Time(e) => {
            let one = Fixed::from_int(1);
            let (outside, inside) = match speeds {
                Some(s) => {
                    let (impulse, warp) = crate::nebula::capped_speeds(profile, s.impulse, s.warp, std::iter::once(e));
                    let inside = if s.at_warp { warp.max(impulse) } else { impulse };
                    (s.cruise(), inside)
                }
                // A craft at unit speed with neither cap reaching it: the fractions alone.
                None => {
                    let fraction = match e.max_speed_fraction {
                        Some(f) => f,
                        None if profile == sta_content::Profile::Sta1Classic => e.speed_coefficient,
                        None => one,
                    };
                    (one, fraction.min(one))
                }
            };
            slowed(default, outside, inside)
        }
    }
}

/// Open space's cost `default` times `outside / inside` (rounded up), at least `default`; a craft
/// that cannot move inside pays the most.
fn slowed(default: u32, outside: Fixed, inside: Fixed) -> u32 {
    let (out, ins) = (i128::from(outside.to_bits().max(0)), i128::from(inside.to_bits().max(0)));
    if ins == 0 {
        return MAX_COST as u32;
    }
    let cost = (i128::from(default.max(1)) * out + ins - 1) / ins;
    cost.clamp(i128::from(default.max(1)), MAX_COST as i128) as u32
}

/// What a craft's route is timed by: its speeds, and the seconds a 45-degree bend of its path
/// loses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Costing {
    pub speeds: Speeds,
    /// Seconds lost per 45 degrees of turn: the turn at the craft's cruise turn rate, times the
    /// share of its speed it gives up while turning.
    pub bend: Fixed,
}

impl Costing {
    /// A craft that is timed by nothing but the cells: unit speeds, no bend cost.
    #[cfg(test)]
    pub(crate) fn none() -> Costing {
        Costing { speeds: Speeds { impulse: Fixed::ONE, warp: Fixed::ZERO, at_warp: false }, bend: Fixed::ZERO }
    }

    /// A bend's cost on `grid` in its field's units (`ORTHOGONAL` times a cell's cost per cell
    /// width): the cost of open space for the seconds it loses, at the cruise speed.
    fn bend_cost(&self, spec: &Spec) -> u64 {
        let cruise = i128::from(self.speeds.cruise().to_bits().max(0));
        let bend = i128::from(self.bend.to_bits().max(0));
        let cell = i128::from(spec.cell.max(1)) << 64;
        let cost = i128::from(grid::ORTHOGONAL) * i128::from(spec.default_cost.max(1)) * cruise * bend / cell;
        cost.clamp(0, i128::from(u32::MAX)) as u64
    }
}

/// How many 45-degree steps lie between two grid moves (0 to 4).
fn eighths(a: (i64, i64), b: (i64, i64)) -> u64 {
    let at = |(i, j): (i64, i64)| -> i64 {
        match (i.signum(), j.signum()) {
            (1, 0) => 0,
            (1, 1) => 1,
            (0, 1) => 2,
            (-1, 1) => 3,
            (-1, 0) => 4,
            (-1, -1) => 5,
            (0, -1) => 6,
            _ => 7,
        }
    };
    let d = (at(a) - at(b)).rem_euclid(8);
    d.min(8 - d) as u64
}

/// The bends along a grid path: the cost of the turn from the move into `k` to the move out of
/// it, accumulated by [`Bends::step`].
struct Bends {
    per_eighth: u64,
    last: Option<(i64, i64)>,
    total: u64,
}

impl Bends {
    fn new(per_eighth: u64) -> Bends {
        Bends { per_eighth, last: None, total: 0 }
    }

    /// The path moves from `from` to `to`.
    fn step(&mut self, grid: &Grid, from: u32, to: u32) {
        let ((a, b), (c, d)) = (grid.coords(from), grid.coords(to));
        let dir = (c - a, d - b);
        if let Some(last) = self.last {
            self.total = self.total.saturating_add(eighths(last, dir).saturating_mul(self.per_eighth));
        }
        self.last = Some(dir);
    }
}

impl Sim {
    fn pathing_rules(&self) -> PathingRules {
        self.content
            .as_ref()
            .map(|c| c.rules().pathing())
            .unwrap_or_default()
    }

    /// An Armada I scout considers goals that are traversable at the default terrain cost.
    pub(crate) fn a1_scout_terrain(&mut self) -> ScoutTerrain {
        let rules = self.pathing_rules();
        let default = cell_cost(rules.default_cost, &rules).max(1);
        let plan = self.nebula_plan(&rules);
        let (solids, black_holes) = self.planner_obstacles(&rules, true);
        ScoutTerrain(solids.iter().map(crate::avoid::Obstacle::shape).chain(
            plan.hazards.iter().chain(&black_holes)
                .filter(|hazard| hazard.cost == BLOCKED || hazard.cost > default)
                .map(|hazard| Shape::Solid(hazard.shape)),
        ).collect())
    }

    /// The Armada II family's valid pathing target for a roaming scout's random point: outside
    /// every obstacle and hazard the planner blocks outright (`orders::a2_scout`).
    pub(crate) fn pathing_target_terrain(&mut self) -> ScoutTerrain {
        let rules = self.pathing_rules();
        let plan = self.nebula_plan(&rules);
        let (solids, black_holes) = self.planner_obstacles(&rules, true);
        ScoutTerrain(solids.iter().map(crate::avoid::Obstacle::shape).chain(
            plan.hazards.iter().chain(&black_holes)
                .filter(|hazard| hazard.cost == BLOCKED)
                .map(|hazard| Shape::Solid(hazard.shape)),
        ).collect())
    }

    /// The map's nebulae that cost anything other than open space, planned where their effects
    /// act: from the same cover as the effects ([`RegionStates::cover`](crate::regions::state::RegionStates::cover)).
    /// A removed nebula leaves the plan; one a mission moved and then removed stays planned round
    /// at its map position and at its last drawn position, where its effect still acts unseen
    /// (the original's defect, which STA64 reproduces). A nebula only moved is planned at its map
    /// position, where its effect stays. A removed nebula whose class has no effects (one the
    /// content does not know) leaves nothing behind, as it leaves no effect.
    ///
    /// `enders`: instead, the nebulae costed by time that end a cloak or a tow, with what they end,
    /// as a craft that has it ([`Sim::route_keeps`]) pays them: danger, and in the margin the safety
    /// coefficient adds [`MARGIN`](nebulae::MARGIN) of it. A declared or dangerous one is in the plain list already.
    fn nebulae(&self, rules: &PathingRules, enders: bool) -> Vec<(Keeps, Nebula)> {
        let default = cell_cost(rules.default_cost, rules);
        let db = self.content.as_deref();
        let profile = db.map_or(sta_content::Profile::Native, |db| db.profile());
        let mut out = Vec::new();
        for (i, r) in self.regions.iter().enumerate().filter(|(_, r)| r.kind == RegionKind::Nebula) {
            let def = db.and_then(|db| db.key(&r.odf).and_then(|k| db.unit(k)));
            let data = def.and_then(|d| d.nebula_pathing);
            if data.is_some_and(|n| !n.planned) {
                continue;
            }
            // No Armada II engine reads `NEBULAE_PATHING_COST`: a nebula class without
            // `pathing_cost` costs open space there (read from the executable, static).
            let absent = if db.is_some_and(|db| db.profile().is_armada2()) {
                rules.default_cost
            } else {
                rules.nebula_cost
            };
            let declared = cell_cost(data.and_then(|n| n.cost).unwrap_or(absent), rules);
            let effects = def.and_then(|d| d.nebula_effects.as_ref());
            let (ends, rule) = match nebula_rule(effects, data, declared) {
                NebulaRule::Time(e) if enders => {
                    let tow = db.is_some_and(|db| crate::nebula::rules::starts_disable_timer(db, &e, crate::command::Subsystem::Weapons));
                    (Keeps { cloak: e.disable_cloak, tow }, NebulaRule::Danger)
                }
                rule => (Keeps::default(), rule),
            };
            if enders && !ends.any() {
                continue;
            }
            let cost = rule_cost(&rule, declared, default, profile, None);
            if cost == default && !rule.speed_dependent() {
                continue;
            }
            // The margin; where the nebula acts it costs the whole (`NebulaPlan::dangers`).
            let cost = if enders { cost / nebulae::MARGIN } else { cost };
            match r.shape {
                RegionShape::Sphere { centre, radius } => {
                    let index = u32::try_from(i).unwrap_or(u32::MAX);
                    if effects.is_none() && self.region_states.is_removed(index) {
                        continue;
                    }
                    // A harmless nebula costs time only where it acts, its own extent; one planned
                    // round keeps the safety coefficient's margin.
                    let planned = if matches!(rule, NebulaRule::Time(_)) { radius } else { radius * rules.nebula_safety };
                    for (centre, _) in self.region_states.cover(index, centre) {
                        // One too high or too low to reach the plane the craft fly in ends nothing there (`nebula::covers`).
                        if enders && centre.y.abs() > radius {
                            continue;
                        }
                        out.push((ends, Nebula {
                            hazard: Hazard { shape: Solid::Sphere { centre, radius: planned }, cost },
                            core: Solid::Sphere { centre, radius },
                            rule,
                        }));
                    }
                }
                // A mission neither moves nor removes a box (`regions::state`).
                RegionShape::Box { min, max } => out.push((ends, Nebula {
                    hazard: Hazard { shape: Solid::Box { min, max }, cost },
                    core: Solid::Box { min, max },
                    rule,
                })),
                _ => continue,
            }
        }
        out
    }

    /// [`Sim::nebulae`] with its buckets, from the memo while the content, the regions and the
    /// nebulae a mission moved or removed (or a `lifeTimer` took away) stay.
    fn nebula_plan(&mut self, rules: &PathingRules) -> Arc<nebulae::NebulaPlan> {
        let plan = match self.nav.nebula_plan.take() {
            Some(m) if m.holds(self.content.as_ref(), self.planner_regions(), &self.region_states) => m,
            _ => Arc::new(nebulae::NebulaPlan::new(self.content.clone(), self.planner_regions(), &self.region_states, self.nebulae(rules, false).into_iter().map(|(_, n)| n).collect(), self.nebulae(rules, true), self.asteroid_hazards(rules))),
        };
        self.nav.nebula_plan = Some(Arc::clone(&plan));
        plan
    }

    /// The solids craft plan round, with or without the stations' building `footprints`, and the black holes that only cost.
    fn planner_obstacles(&self, rules: &PathingRules, footprints: bool) -> (Vec<crate::avoid::Obstacle>, Vec<Hazard>) {
        let db = self.content.as_deref();
        let native_asteroids = self.a1_asteroid_routing();
        let planned = |o: &crate::avoid::Obstacle| {
            !native_asteroids || o.source.is_some() || matches!(o.solid, Solid::Box { .. })
        };
        // `addToPlanner = 0` leaves out a unit's footprint (`obstacles_with_planner_bounds`), not
        // its collision shape; a black hole with it is left out entirely.
        let added = |o: &crate::avoid::Obstacle| {
            o.source.and_then(|id| self.units.get(id))
                .and_then(|e| db.and_then(|db| db.unit(e.def)))
                .is_none_or(|d| d.stats.add_to_planner != Some(false))
        };
        let mut solids: Vec<_> = self.obstacles_with_planner_bounds(footprints).into_iter().filter(planned).collect();
        let holes = self.black_hole_navigation().filter(|o| planned(o) && added(o));
        let cost = db.filter(|db| db.profile() == sta_content::Profile::Sta1Classic)
            .and_then(|db| db.rules().a1_black_hole_pathing().cost)
            .map_or(BLOCKED, |cost| cell_cost(cost, rules));
        if cost == BLOCKED {
            solids.extend(holes);
            (solids, Vec::new())
        } else {
            let hazards = holes.map(|hole| Hazard { shape: hole.solid, cost }).collect();
            (solids, hazards)
        }
    }

    /// Whether a planning pass over `movers` has nothing to plan round: no hazard, solid, black
    /// hole, planet field or stuck-order keep-out, and no nebula that ends what a mover
    /// keeps ([`Sim::route_keeps`]).
    fn flat_planning(&self, nebulae: &nebulae::NebulaPlan, obstacles: &[crate::avoid::Obstacle], black_holes: &[Hazard], wells: &GravityWells, movers: &[EntityId]) -> bool {
        nebulae.hazards.is_empty()
            && obstacles.is_empty()
            && black_holes.is_empty()
            && wells.planet_fields().is_empty()
            && !self.watchdog.any_keep_out()
            && (!nebulae.has_enders() || !movers.iter().any(|&id| nebulae.ending(self.route_keeps(id)).next().is_some()))
    }

    /// [`Sim::flat_planning`] for every craft with an order now.
    #[cfg(test)]
    pub(crate) fn plans_flat(&mut self) -> bool {
        let rules = self.pathing_rules();
        let nebulae = self.nebula_plan(&rules);
        let (obstacles, black_holes) = self.planner_obstacles(&rules, true);
        let wells = self.gravity_wells();
        let movers: Vec<EntityId> = self.units.iter().filter(|u| u.target.is_some()).map(|u| u.id).collect();
        self.flat_planning(&nebulae, &obstacles, &black_holes, &wells, &movers)
    }

    /// What `id`'s route keeps: the nebulae that would end it for good are danger to it (STA64's
    /// own rule). Its cloak, full or engaging (ADR 0011, "Cloaked craft keep out of nebulae that
    /// decloak them"), and its tow; in a movement group those of every member, so the group keeps
    /// one way (group cohesion before each member's own best route). Asked at every planning pass,
    /// so a cloak or a tow that starts or ends mid-route replans the next tick.
    pub(crate) fn route_keeps(&self, id: EntityId) -> Keeps {
        match self.groups.of_entity(id) {
            Some(g) => self.keeps_among(g.members.iter().map(|m| m.entity)),
            None => self.keeps_among(std::iter::once(id)),
        }
    }

    /// What any of `ids` keeps ([`Sim::route_keeps`]).
    pub(crate) fn keeps_among(&self, ids: impl Iterator<Item = EntityId>) -> Keeps {
        use crate::specials::CloakState;
        if self.specials.cloak_is_empty() && !self.specials.a2_beams() {
            return Keeps::default();
        }
        ids.map(|id| Keeps {
            cloak: matches!(self.specials.cloak_state(id), Some(CloakState::Engaging(_) | CloakState::Cloaked)),
            tow: self.loses_tow_without_weapons(id),
        })
        .fold(Keeps::default(), Keeps::or)
    }

    /// Whether `id` tows something with a tractor beam and its class is one whose weapons
    /// `disableWeapons` switches off.
    fn loses_tow_without_weapons(&self, id: EntityId) -> bool {
        self.content.as_deref().is_some_and(|db| {
            self.tows(db, id)
                && self.units.get(id).and_then(|u| db.unit(u.def)).is_some_and(|def| !crate::nebula::rules::weapons_stay_on(db.profile(), def))
        })
    }

    /// How `u`'s route to `t` is timed ([`Costing`]). `wants_warp`: its order asks for warp (the
    /// Armada II family's warp moves and approaches); `a1_no_warp`: an Armada I approach that asks
    /// for impulse.
    ///
    /// An Armada I craft cruises at warp where its order allows it and the end of its course is
    /// at least `tooCloseForWarp` away, as the flight model and the moving-field judge have it.
    /// While turning further than `headingCloseEnoughForWarp` it asks for impulse, so a bend
    /// loses the share of its speed above impulse (measured, `kinematics::a1`). The other models
    /// are taken to lose half their speed in a bend (STA64's own estimate, INTERIM).
    pub(crate) fn costing(&self, u: &crate::world::Entity, t: Vec3, wants_warp: bool, a1_no_warp: bool) -> Costing {
        use crate::combat::ordnance_motion::{difference, length};
        use crate::kinematics::Model;
        let db = self.content.as_deref();
        let model = db.map_or(Model::Native, Model::for_content);
        let (impulse, warp) = (u.stats.max_speed, u.stats.warp_speed);
        let at_warp = if model == Model::A1 {
            warp > Fixed::ZERO && !a1_no_warp && {
                let end = self.movement.course(u.id).and_then(|c| c.waypoints.last().copied()).unwrap_or(t);
                length(difference(end, u.pos)) >= u.stats.too_close_for_warp
            }
        } else {
            wants_warp && warp > impulse
        };
        let speeds = Speeds { impulse, warp, at_warp };
        let cruise = speeds.cruise();
        let omega = crate::kinematics::cruise_turn_rate(db, u, model);
        let bend = if omega <= Fixed::ZERO || cruise <= Fixed::ZERO {
            Fixed::ZERO
        } else {
            let eighth = crate::kinematics::pi() / Fixed::from_int(4);
            let kept = if model == Model::A1 {
                let band = u.stats.heading_close_for_warp * crate::kinematics::pi() / Fixed::from_int(180);
                if at_warp && band < eighth { impulse.min(cruise) / cruise } else { Fixed::ONE }
            } else {
                Fixed::ONE / Fixed::from_int(2)
            };
            ((Fixed::ONE - kept) * eighth / omega).max(Fixed::ZERO)
        };
        Costing { speeds, bend }
    }

    /// The fields the craft `u` plans round while its order asks for warp ([`WarpFields`]), by this tick's
    /// `wells`. None unless the content has the switch on for it, it is faster at warp, and a field's cell
    /// is dearer than open space or impassable. Each field is grown by the buffer or by `hull`, whichever is
    /// larger ([`Sim::warp_hull`]).
    fn warp_fields_priced(&self, u: &crate::world::Entity, hull: Fixed, wells: &GravityWells, routing: &sta_content::WarpRoutingRules, rules: &PathingRules, default_cost: u32) -> WarpFields {
        let cost = cell_cost(routing.cost, rules);
        let planned = !wells.planet_fields().is_empty()
            && (cost == BLOCKED || cost > default_cost)
            && u.kind == EntityKind::Craft
            && u.stats.warp_speed > u.stats.max_speed
            && warp_routing(self.content.as_deref(), u);
        if !planned {
            return WarpFields::default();
        }
        let own = whole(self.class_radius(u.def));
        let hull = whole(hull).max(own);
        let circles = wells.planet_fields().iter().map(|&(centre, radius)| (centre, radius + routing.buffer.max(hull), radius + routing.buffer.max(own))).collect();
        WarpFields { cost, circles }
    }

    /// The hull by which the planner keeps the craft `u` out of a planet's field: its class radius, which the
    /// warp gate counts; in a movement group that of the largest member, so that every member keeps the
    /// distance its leader plans with (STA64's own).
    pub(crate) fn warp_hull(&self, u: &crate::world::Entity) -> Fixed {
        let own = self.class_radius(u.def);
        match self.groups.of_entity(u.id) {
            Some(g) => g.members.iter().filter_map(|m| self.units.get(m.entity)).map(|m| self.class_radius(m.def)).fold(own, Fixed::max),
            None => own,
        }
    }

    /// [`WarpFields`] of the craft `u` with `hull` under the content's rules, for the followers of a group on a
    /// warp move.
    pub(crate) fn warp_fields(&self, u: &crate::world::Entity, hull: Fixed, wells: &GravityWells) -> WarpFields {
        if wells.planet_fields().is_empty() {
            return WarpFields::default();
        }
        let rules = self.pathing_rules();
        let routing = self.content.as_deref().map(|db| db.rules().warp_routing()).unwrap_or_default();
        self.warp_fields_priced(u, hull, wells, &routing, &rules, cell_cost(rules.default_cost, &rules).max(1))
    }

    /// Shared setup for `route_orders` and `capture_leader_route`: returns the
    /// framed `Spec` and pushed `goal` when the straight leg from `u.pos` to
    /// `t` is blocked by a solid, nebula, or (when `wants_warp`) warp field. `settled`: `t`
    /// is where it was a tick ago ([`Watchdog::settled`]) and no attack's aim. `over_stations`: with no
    /// station in the way ([`crate::avoid::over_stations`]). `warp_hull`: [`Sim::warp_hull`].
    #[allow(clippy::too_many_arguments)]
    fn unit_nav_spec(
        &self,
        u: &crate::world::Entity,
        t: Vec3,
        settled: bool,
        body: Fixed,
        over_stations: bool,
        wants_warp: bool,
        warp_hull: Fixed,
        speeds: Speeds,
        keeps: Keeps,
        rules: &PathingRules,
        nebulae: &nebulae::NebulaPlan,
        obstacles: &[crate::avoid::Obstacle],
        black_holes: &[Hazard],
        wells: &GravityWells,
        routing: &sta_content::WarpRoutingRules,
        default_cost: u32,
        off_map: u32,
        resolution: i64,
    ) -> Option<(Spec, Vec3)> {
        let p = u.pos;
        let dock = self.economy.collision_dock_of(u.id);
        let solids: Vec<Shape> = obstacles
            .iter()
            .filter(|o| o.bars_goals_of(u.id, dock) && !(over_stations && o.station))
            .map(crate::avoid::Obstacle::shape)
            .collect();
        // The body and SIM-21's contact margin, as the grid blocks cells (`Spec::clearance`).
        let clearance = body + crate::avoid::clearance_margin();
        let mut goal = t;
        // Out of every solid by the clearance, as the grid blocks it, so the goal's cell is free.
        for s in obstacles.iter().filter(|o| o.bars_goals_of(u.id, dock)).map(crate::avoid::Obstacle::shape) {
            let (dx, dz) = crate::spatial::push_from_shape(goal, clearance, &s);
            goal.x = goal.x + dx;
            goal.z = goal.z + dz;
        }
        let mut fields = black_holes.to_vec();
        if wants_warp {
            let priced = self.warp_fields_priced(u, warp_hull, wells, routing, rules, default_cost);
            fields.extend(priced.round(goal).map(|(centre, radius)| Hazard { shape: Solid::Sphere { centre, radius }, cost: priced.cost }));
        }
        let blocked = solids.iter().any(|s| {
            // A solid the target lies in (as SIM-21 sees it) is left to SIM-21, which flies to its edge,
            // while the craft rests against it. A box never is. A craft clear of it plans its way to the
            // edge point the target is pushed to: SIM-21 goes round one solid at a time, so where others
            // lean against this one it would fly to and fro before them. Only for a goal
            // that stays put (`settled`), in a round one: a follower's slot point or an attacker's aim moves
            // every tick, and each new place costs a pass over the whole grid.
            use crate::boundary::contact::keeps_clear;
            leg_touches(p, goal, s, clearance)
                && match s {
                    Shape::Solid(Solid::Box { .. }) => true,
                    Shape::Ellipse(_) => keeps_clear(t, s, clearance) || keeps_clear(p, s, clearance),
                    Shape::Solid(Solid::Sphere { .. }) => keeps_clear(t, s, clearance) || settled && keeps_clear(p, s, clearance),
                }
        }) || nebulae.blocks(p, goal, body, default_cost, keeps) || fields.iter().any(|f| {
            let (c, r) = circle(&f.shape);
            (f.cost == BLOCKED || f.cost > default_cost) && segment_near(p, goal, c, r)
        });
        if !blocked {
            return None;
        }
        let area = if let Some(volume) = self.confinement.active_volume(u) {
            let (lo, hi) = volume.comparison_limits();
            Some(Area { min: (lo.x, lo.z), max: (hi.x, hi.z), outside: BLOCKED })
        } else {
            self.bounds.map(|(lo, hi)| Area { min: (lo.x, lo.z), max: (hi.x, hi.z), outside: off_map })
        };
        let mut spec = Spec {
            origin: (0, 0),
            cell: resolution,
            width: 1,
            height: 1,
            default_cost,
            body,
            solids,
            hazards: Hazards { shared: nebulae.hazards_for(speeds, default_cost, keeps), own: fields },
            area,
        };
        frame_with(&mut spec, p, goal, nebulae.extent_for(keeps));
        Some((spec, goal))
    }

    /// Capture the leader's route as a list of world points ending at
    /// `leader_dest` (SIM-79, ADR 0011 G5). Uses the same planner spec and
    /// `warp_routing` layer as `route_orders`. `max_hull`: the largest class radius of the group's members
    /// ([`Sim::warp_hull`], before the group is recorded). `keeps`: what the group's members keep, so its
    /// one route keeps out of the nebulae that end it ([`Sim::route_keeps`]).
    pub(crate) fn capture_leader_route(
        &mut self,
        leader_id: EntityId,
        leader_dest: Vec3,
        max_body: Fixed,
        max_hull: Fixed,
        wants_warp: bool,
        keeps: Keeps,
    ) -> Vec<Vec3> {
        let rules = self.pathing_rules();
        if !self.mission_switches.path_planning.unwrap_or(rules.enabled) {
            return vec![leader_dest];
        }
        let nebulae = self.nebula_plan(&rules);
        let Some(u) = self.units.get(leader_id) else {
            return vec![leader_dest];
        };
        let wells = self.gravity_wells();
        let db = self.content.as_deref();
        let (obstacles, black_holes) = self.planner_obstacles(&rules, true);
        if nebulae.hazards.is_empty() && nebulae.ending(keeps).next().is_none() && obstacles.is_empty() && black_holes.is_empty() && wells.planet_fields().is_empty() {
            return vec![leader_dest];
        }
        let routing = db.map(|db| db.rules().warp_routing()).unwrap_or_default();
        let default_cost = cell_cost(rules.default_cost, &rules).max(1);
        let off_map = cell_cost(rules.off_map_cost, &rules);
        let resolution = ceil_units(rules.resolution).max(1);
        let p = u.pos;
        let body = whole(max_body);
        let costing = self.costing(u, leader_dest, wants_warp, false);
        let Some((spec, goal)) = self.unit_nav_spec(
            u,
            leader_dest,
            true,
            body,
            self.over_stations.contains(leader_id),
            wants_warp,
            max_hull.max(self.class_radius(u.def)),
            costing.speeds,
            keeps,
            &rules,
            &nebulae,
            &obstacles,
            &black_holes,
            &wells,
            &routing,
            default_cost,
            off_map,
            resolution,
        ) else {
            return vec![leader_dest];
        };
        plan_points(&mut self.nav, spec, p, goal, leader_dest, costing)
    }

    /// Give every craft whose way is blocked an aim point along its path, or
    /// end an order whose goal cannot be reached. Returns the real targets
    /// to put back after kinematics.
    ///
    /// `wells`: this tick's warp-suppression fields; `plans`: the attack approaches of this
    /// tick (ascending id), which say whose approach asks for warp.
    pub(crate) fn route_orders(&mut self, wells: &GravityWells, plans: &[(EntityId, crate::kinematics::Plan)]) -> Vec<(EntityId, Vec3)> {
        self.route(wells, plans, None)
    }

    /// ADR 0011 G5: of the formation-move followers steering at their slot points this tick
    /// (`followers`), those whose leg to it passes a hazard nebula plan that leg as any craft
    /// does (#1543), and so do those filing behind their leader past a solid (the solids rule).
    /// Armada I followers also route around solid obstacles. Returns the slot
    /// points to put back after kinematics.
    pub(crate) fn route_formation_followers(&mut self, wells: &GravityWells, followers: &[EntityId]) -> Vec<(EntityId, Vec3)> {
        if followers.is_empty() {
            return Vec::new();
        }
        self.route(wells, &[], Some(followers))
    }

    /// The planner's resolution in world units; `None` while it is switched off.
    pub(crate) fn planner_cell(&self) -> Option<Fixed> {
        let rules = self.pathing_rules();
        let cell = ceil_units(rules.resolution).clamp(1, i64::from(i32::MAX)) as i32;
        self.mission_switches.path_planning.unwrap_or(rules.enabled).then(|| Fixed::from_int(cell))
    }

    /// Hazards that can cut across a shifted formation lane.
    pub(crate) fn formation_keep_out(&mut self) -> Option<KeepOut> {
        let rules = self.pathing_rules();
        if !self.mission_switches.path_planning.unwrap_or(rules.enabled) {
            return None;
        }
        let plan = self.nebula_plan(&rules);
        let black_holes = if crate::group::a1::is_a1_profile(self.content.as_deref()) {
            self.black_hole_navigation().map(|hole| hole.solid).collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        (!plan.is_empty() || !black_holes.is_empty()).then(|| KeepOut { plan, floor: cell_cost(rules.default_cost, &rules).max(1), black_holes })
    }

    /// What a goal the sim chooses itself must keep clear of ([`Sim::goal_is_clear`]).
    pub(crate) fn goal_ground(&mut self) -> GoalGround {
        let (solids, _) = self.planner_obstacles(&self.pathing_rules(), true);
        GoalGround { solids: solids.iter().map(crate::avoid::Obstacle::shape).collect(), keep_out: self.formation_keep_out() }
    }

    /// Whether a craft of `body` may be sent to `at` instead of close by `to`, the point of its order: on
    /// the map, clear of what the planner blocks (solids, black holes), in no hazard nebula or belt track
    /// that `to` is not in too, and on no wormhole gate. Not whether a way leads there.
    pub(crate) fn goal_is_clear(&self, ground: &GoalGround, at: Vec3, to: Vec3, body: Fixed, keeps: Keeps) -> bool {
        crate::boundary::keep_on_map(at, self.bounds, body) == at
            && ground.solids.iter().all(|s| crate::boundary::contact::keeps_clear(at, s, body))
            && ground.keep_out.as_ref().is_none_or(|k| !k.keeps_out(at, to, keeps))
            && !self.is_gate_destination(at)
    }

    /// [`Sim::route_orders`] (`followers`: `None`), or [`Sim::route_formation_followers`].
    fn route(&mut self, wells: &GravityWells, plans: &[(EntityId, crate::kinematics::Plan)], followers: Option<&[EntityId]>) -> Vec<(EntityId, Vec3)> {
        let rules = self.pathing_rules();
        // LUA-41: `PathPlanning(b)` overrides the cfg key `USE_PATH_PLANNING`.
        // The stuck-order watch's measure of the way left (`watchdog`): every planning pass
        // but the formation followers' notes it for the craft it sees.
        let watch = followers.is_none();
        let resolution = ceil_units(rules.resolution).max(1);
        let cell = Fixed::from_int(resolution.min(i32::MAX as i64) as i32);
        let planning = self.mission_switches.path_planning.unwrap_or(rules.enabled);
        if watch && !self.over_stations.is_empty() {
            let bodies = self.planner_obstacles(&rules, false).0;
            self.settle_over_stations(&bodies, planning);
        }
        if !planning {
            if watch {
                self.watch_flat(None);
            }
            return Vec::new();
        }
        let nebulae = self.nebula_plan(&rules);
        let (obstacles, black_holes) = self.planner_obstacles(&rules, true);
        let movers: Vec<EntityId> = match followers {
            Some(ids) => ids.to_vec(),
            None => self
                .units
                .iter()
                .filter(|u| (u.kind == EntityKind::Craft || u.mobile_station) && u.mobile() && u.target.is_some())
                .map(|u| u.id)
                .collect(),
        };
        // Only a craft with a cloak or a tow sees the nebulae that end it: while none has one, the
        // planner is as on a map without them.
        let enders = nebulae.has_enders();
        if self.flat_planning(&nebulae, &obstacles, &black_holes, wells, &movers) {
            if watch {
                self.watch_flat(Some(cell));
            }
            return Vec::new();
        }
        let routing = self.content.as_deref().map(|db| db.rules().warp_routing()).unwrap_or_default();
        let default_cost = cell_cost(rules.default_cost, &rules).max(1);
        let off_map = cell_cost(rules.off_map_cost, &rules);
        let model = self.content.as_deref().map_or(crate::kinematics::Model::Native, crate::kinematics::Model::for_content);
        let flows = model.flows_through_waypoints();
        let armada_one = crate::group::a1::is_a1_profile(self.content.as_deref());
        let mut held = Vec::new();
        // What stops craft, without the planner's building footprints; asked for a craft the grid shuts in only.
        let mut bodies: Option<Vec<crate::avoid::Obstacle>> = None;
        for id in movers {
            // ADR 0011 G5: in a formation move only the leader plans (unless a
            // follower is in G6 solo-plan mode), on the grid of the largest
            // body radius in the group.
            if followers.is_none() && self.is_formation_follower_following(id) {
                continue;
            }
            let Some(u) = self.units.get(id).filter(|u| u.mobile()) else {
                continue;
            };
            let Some(t) = u.target else { continue };
            let p = u.pos;
            let body = whole(
                self.group_max_body_radius(id)
                    .unwrap_or_else(|| self.body_radius(u.def)),
            );
            // ADR 0011 G5, the solids rule: a follower filing behind its leader plans its way onto
            // the leader's track when a solid stands between (`unit_nav_spec` finds the leg clear
            // otherwise).
            let filing = followers.is_some() && self.nav.formation_trail.binary_search_by_key(&id, |t| t.follower).is_ok();
            let keeps = if enders { self.route_keeps(id) } else { Keeps::default() };
            let approach = plans.binary_search_by_key(&id, |p| p.0).ok().map(|i| plans[i].1);
            let wants_warp = self.scripted.is_warp(id)
                || self.approach_warp.contains(id)
                || approach.is_some_and(|a| a.wants_warp);
            let warp_hull = if wants_warp { self.warp_hull(u) } else { Fixed::ZERO };
            // A follower at warp plans its leg round a planet's field too, as its leader does (`crate::group`).
            if followers.is_some()
                && !armada_one
                && !filing
                && !nebulae.blocks(p, t, body, default_cost, keeps)
                && !(wants_warp && self.warp_fields_priced(u, warp_hull, wells, &routing, &rules, default_cost).crosses(p, t))
            {
                continue;
            }
            let costing = self.costing(u, t, wants_warp, approach.is_some_and(|a| a.a1_no_warp));
            self.nav.turn = if !self.watchdog.may_look(id, t, self.clock) {
                Turn::TooSoon
            } else if self.nav.turns.binary_search(&id).is_ok() {
                Turn::Now
            } else {
                Turn::Later
            };
            // A stuck-order replan's keep-out is planned round like a blocking field.
            let keep_out = if watch { self.watchdog.keep_out(id) } else { None };
            let own_fields: Vec<Hazard> = match keep_out {
                Some((centre, radius)) => black_holes.iter().cloned().chain(std::iter::once(Hazard { shape: Solid::Sphere { centre, radius }, cost: BLOCKED })).collect(),
                None => Vec::new(),
            };
            let fields = if keep_out.is_some() { &own_fields } else { &black_holes };
            let settled = approach.is_none() && self.watchdog.settled(id, t, self.clock);
            // A goal without room for the craft: the way goes to the place steering takes it to.
            let end = crate::avoid::clear_goal::clear_goal_of(&self.nav.clear_goals, id, t).unwrap_or(t);
            let spec_of = |sim: &Sim, obstacles: &[crate::avoid::Obstacle], fields: &[Hazard], over: bool, settled: bool| sim.unit_nav_spec(
                u,
                end,
                settled,
                body,
                over,
                wants_warp,
                warp_hull,
                costing.speeds,
                keeps,
                &rules,
                &nebulae,
                obstacles,
                fields,
                wells,
                &routing,
                default_cost,
                off_map,
                resolution,
            );
            let spec_among = |sim: &Sim, obstacles: &[crate::avoid::Obstacle], fields: &[Hazard], over: bool| spec_of(sim, obstacles, fields, over, settled);
            // A craft that stations alone wall in flies over them (`avoid::over_stations`), until it
            // is clear of them and no longer walled in. Where only the footprints close the way, it
            // plans without them. Judged without a keep-out, which is no wall, and after the look for a
            // narrow way between the bodies: until that has come, the craft stays as it is.
            let mut round = spec_among(self, &obstacles, &black_holes, false);
            // In the way are only solids the goal lies in: it is not worth a search for a narrow way.
            if settled && round.is_some() && spec_of(self, &obstacles, &black_holes, false, false).is_none() {
                self.nav.turn = Turn::Never;
            }
            let was_over = self.over_stations.contains(id);
            // Its order has got it no nearer for a while. One that only touches a solid for a moment gets clear by itself before.
            let stands = was_over || self.watchdog.idle(id, t, self.clock) >= crate::watchdog::LEAVE_FILE;
            let on_grid = round.as_ref().map_or(Some(false), |(spec, goal)| shut_in(&mut self.nav, spec, p, *goal, stands));
            let mut among = &obstacles;
            let mut over = false;
            // How that look went, for a craft that then plans on another grid.
            let mut judged = None;
            let own = whole(self.body_radius(u.def));
            // The grid takes a craft on a blocked cell to a free one near it, which a craft hung in a gap cannot get to.
            let off_cell = round.as_ref().is_some_and(|(spec, _)| !stands_free(&mut self.nav, spec, p));
            if was_over || on_grid != Some(false) || off_cell {
                let bodies: &Vec<_> = bodies.get_or_insert_with(|| self.planner_obstacles(&rules, false).0);
                over = was_over && !self.clear_of_stations(id, bodies);
                let hung = on_grid == Some(false) && !over && spec_among(self, bodies, &black_holes, false).is_some_and(|(spec, _)| wedged(&mut self.nav, &spec, p, own));
                if (on_grid != Some(false) || hung) && !over {
                    self.nav.looked = None;
                    let alone = spec_among(self, bodies, &black_holes, false);
                    let walled = alone.as_ref().map_or(Some(false), |(spec, goal)| walled_in(&mut self.nav, spec, p, *goal, own, stands));
                    over = match walled {
                        Some(false) => false,
                        None => was_over,
                        Some(true) => spec_among(self, bodies, &black_holes, true).is_none_or(|(spec, goal)| !wedged(&mut self.nav, &spec, p, own) && reaches_from(&mut self.nav, &spec, p, goal)),
                    };
                    if over {
                        judged = self.nav.looked;
                    } else {
                        (among, round) = (bodies, alone);
                    }
                }
            }
            let spec_with = |sim: &Sim, fields: &[Hazard], over: bool| spec_among(sim, among, fields, over);
            let mut planned = if over || keep_out.is_some() { spec_with(self, fields, over) } else { round };
            // A keep-out that cuts the goal off where the plain grid does not would close the
            // only way: it is dropped, and the craft plans as before.
            if keep_out.is_some() {
                let plain = spec_with(self, &black_holes, over);
                let open = |cache: &mut Cache, nav: &Option<(Spec, Vec3)>| nav.as_ref().is_none_or(|(s, g)| reachable(cache, s, p, *g));
                // While the craft waits for its look, nobody knows: the keep-out stays.
                if !open(&mut self.nav, &planned) && self.nav.looked != Some(Looked::Waits) && open(&mut self.nav, &plain) {
                    self.watchdog.drop_keep_out(id);
                    planned = plain;
                }
            }
            if over && !was_over {
                self.over_stations.insert(id);
            } else if was_over && !over {
                self.over_stations.remove(id);
            }
            let Some((spec, goal)) = planned else {
                self.nav.turn = Turn::Free;
                self.watchdog.note_look(id, t, self.clock, judged.unwrap_or(Looked::NotNeeded));
                if watch {
                    let way = crate::watchdog::flat_way(p, t);
                    self.watch_progress(id, t, way, t, body, Some(cell));
                }
                continue;
            };
            let reach = crate::production::deploy_reach(&u.stats, model);
            let queued = flows
                && self
                    .movement
                    .course(id)
                    .is_some_and(|c| !c.waypoints.is_empty());
            // An aim point within the smooth model's arrival radius
            // (`tooCloseToTurn`) of a craft at rest would count as reached:
            // the craft halts, the real target is put back, and it halts
            // again every tick. Aim points are kept beyond it.
            let arrive = if flows {
                u.stats.too_close_to_turn.max(crate::kinematics::arrive_distance())
            } else {
                Fixed::ZERO
            };
            let lead = if queued {
                model.waypoint_radius(&u.stats, self.content.as_deref().and_then(|db| db.unit(u.def)).map_or(Fixed::ZERO, |d| d.radius)).max(arrive)
            } else {
                arrive
            };
            let mut left = None;
            let mut plan = plan(&mut self.nav, spec, p, goal, reach, lead, costing, &mut left);
            self.nav.turn = Turn::Free;
            let mut looked = judged.or(self.nav.looked.take()).unwrap_or(Looked::NotNeeded);
            if let (Looked::Reached(aim), Plan::Aim(a)) = (&mut looked, plan) {
                *aim = Some(a);
            }
            self.watchdog.note_look(id, t, self.clock, looked);
            let look = self.watchdog.look(id, t);
            let waits = looked == Looked::Waits;
            if waits && let Some(aim) = look.aim {
                plan = if aim == t { Plan::Keep } else { Plan::Aim(aim) };
            } else if plan == Plan::Stop && looked != Looked::NotNeeded && look.failed < GIVE_UP_LOOKS {
                // At the nearest point it can reach, and not yet sure that it is.
                plan = Plan::Aim(p);
            }
            // The way left is not known while the craft waits.
            if watch && !waits {
                let aim = match plan {
                    Plan::Aim(a) => a,
                    Plan::Keep | Plan::Stop => t,
                };
                let way = left.unwrap_or_else(|| crate::watchdog::flat_way(p, t));
                self.watch_progress(id, t, way, aim, body, Some(cell));
            }
            let Some(u) = self.units.get_mut(id) else {
                continue;
            };
            match plan {
                Plan::Keep => {}
                Plan::Aim(a) => {
                    // At the goal's height a near aim point would undo what separation lifted the craft
                    // over a parked one, as in `Sim::steer_around` (Armada II family).
                    let y = if model == crate::kinematics::Model::Smooth { crate::kinematics::height_on_the_way(u.pos, t, a) } else { a.y };
                    u.target = Some(Vec3 { y, ..a });
                    held.push((id, t));
                }
                // As near as it gets: ships and moving fields are not in the grid. A craft still moving may coast into
                // reach of its site; the watch has it look again.
                Plan::Stop => {
                    u.target = None;
                    if waits {
                        continue;
                    }
                    if self.production.is_deploying(id) {
                        if u.speed <= Fixed::from_int(AT_REST) {
                            self.nav.short_of_site.push(id);
                        }
                    } else if self.move_fell_short(id, t) {
                        self.events.push(crate::SimEvent::OrderFellShort { id });
                    }
                }
            }
        }
        held
    }
}

/// Place the grid: everything it holds (the unit, its target, the area and
/// every obstacle), padded and snapped, in cells of the rules' resolution
/// doubled until no side has more than [`MAX_SIDE`].
#[cfg(test)]
fn frame(spec: &mut Spec, p: Vec3, t: Vec3) {
    let extent = spec.hazards.shared.iter().map(nebulae::hazard_extent).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)));
    frame_with(spec, p, t, extent);
}

/// [`frame`], with the extent of the shared hazards given (as [`nebulae::hazard_extent`]
/// takes it; none when there are none).
fn frame_with(spec: &mut Spec, p: Vec3, t: Vec3, extent: Option<nebulae::Extent>) {
    let mut lo = (floor_units(p.x.min(t.x)), floor_units(p.z.min(t.z)));
    let mut hi = (ceil_units(p.x.max(t.x)), ceil_units(p.z.max(t.z)));
    if let Some((x0, z0, x1, z1)) = extent {
        lo = (lo.0.min(x0), lo.1.min(z0));
        hi = (hi.0.max(x1), hi.1.max(z1));
    }
    let mut add = |x0: Fixed, z0: Fixed, x1: Fixed, z1: Fixed| {
        lo = (lo.0.min(floor_units(x0)), lo.1.min(floor_units(z0)));
        hi = (hi.0.max(ceil_units(x1)), hi.1.max(ceil_units(z1)));
    };
    if let Some(a) = spec.area {
        add(a.min.0, a.min.1, a.max.0, a.max.1);
    }
    for s in &spec.solids {
        let r = spec.reach(s);
        match *s {
            Shape::Solid(Solid::Sphere { centre, .. }) => {
                add(centre.x - r, centre.z - r, centre.x + r, centre.z + r)
            }
            Shape::Solid(Solid::Box { min, max }) => add(min.x - r, min.z - r, max.x + r, max.z + r),
            Shape::Ellipse(e) => {
                let r = e.bounding_radius() + r;
                add(e.centre.x - r, e.centre.z - r, e.centre.x + r, e.centre.z + r)
            }
        }
    }
    for h in &spec.hazards.own {
        match h.shape {
            Solid::Sphere { centre, radius } => add(
                centre.x - radius,
                centre.z - radius,
                centre.x + radius,
                centre.z + radius,
            ),
            Solid::Box { min, max } => add(min.x, min.z, max.x, max.z),
        }
    }
    let snap_lo = |v: i64| ((v - PAD).div_euclid(SNAP) * SNAP).clamp(-LIMIT, LIMIT);
    let snap_hi = |v: i64| ((v + PAD).div_euclid(SNAP) * SNAP + SNAP).clamp(-LIMIT, LIMIT);
    let (x0, z0, x1, z1) = (snap_lo(lo.0), snap_lo(lo.1), snap_hi(hi.0), snap_hi(hi.1));
    let mut cell = spec.cell;
    while (x1 - x0) / cell > MAX_SIDE || (z1 - z0) / cell > MAX_SIDE {
        cell *= 2;
    }
    spec.origin = (x0, z0);
    spec.cell = cell;
    spec.width = ((x1 - x0 + cell - 1) / cell).max(1) as u32;
    spec.height = ((z1 - z0 + cell - 1) / cell).max(1) as u32;
}

/// The plan for a unit at `p` with goal `t`, on the grid `spec` builds.
/// `lead`: how far ahead an aim point must be (the smooth model hands a
/// course over to its next waypoint within `pathLeadDistance` of a target).
///
/// `left` is set to the way left along the path, in units of open space, when the path
/// is searched (the stuck-order watch's measure).
#[allow(clippy::too_many_arguments)]
fn plan(cache: &mut Cache, spec: Spec, p: Vec3, t: Vec3, reach: Fixed, lead: Fixed, costing: Costing, left: &mut Option<i64>) -> Plan {
    // The exact leg test reads this tick's solids (`spec`): a cached grid may hold where they were.
    let (id, grid, ends) = cache.grid_to(&spec, p, t);
    let Some(Ends { start, goal, exact }) = ends else {
        return Plan::Keep;
    };
    let cell = Fixed::from_int(grid.spec.cell as i32);
    if start == goal {
        if exact {
            return Plan::Keep;
        }
        let c = grid.centre(goal, t.y);
        return if within(p, c, reach) && grid.passable(grid.cell_of(p)) {
            Plan::Stop
        } else {
            Plan::Aim(c)
        };
    }
    // A goal already within the arrival radius is flown to directly: an aim
    // point there would be "reached" by a craft at rest (and the order put
    // back) every tick.
    if exact && lead > Fixed::ZERO && within(p, t, lead) {
        return Plan::Keep;
    }
    let Some((way, at)) = cache.way(id, &grid, goal, start) else {
        return Plan::Keep;
    };
    let way = &way.cells[at..];
    // String pulling: the farthest cell along the path the unit can fly to
    // in a straight line costing no more than the path does to get there,
    // with the time that path's bends lose (ADR 0011 G15), plus a cell of the
    // unit's own cell's cost, open space at least, for its offset in that cell. A path that must cross a nebula may cut
    // across it; one that goes round never cuts through it. Cells nearer
    // than half a cell (or the lead) are passed over, so kinematics never
    // arrives on an aim point.
    let near = (cell / Fixed::from_int(2)).max(lead);
    let base = way[0].1;
    *left = Some(way_left(base, grid.spec.cell, grid.spec.default_cost));
    let slack = grid::ORTHOGONAL * u64::from(grid.cost(start).max(grid.spec.default_cost));
    let mut k = start;
    let mut first = None;
    let mut beyond = None;
    // The bends the path makes on the way, which a straight leg does not.
    let mut bends = Bends::new(costing.bend_cost(&grid.spec));
    // The cells the straight leg reaches at no more than the path's cost, nearest first.
    let (mut straight, mut count) = ([Vec3::ZERO; LOOK], 0);
    for &(n, rest) in way.iter().skip(1).take(LOOK) {
        bends.step(&grid, k, n);
        k = n;
        let c = grid.centre(k, t.y);
        first.get_or_insert(c);
        if !within(p, c, near) {
            beyond.get_or_insert(c);
        }
        let path = base.saturating_sub(rest).saturating_add(bends.total);
        if grid
            .line_cost(p, c)
            .is_some_and(|line| line <= path.saturating_add(slack))
        {
            if !within(p, c, near) || k == goal {
                straight[count] = c;
                count += 1;
            }
        } else if count > 0 {
            break;
        }
    }
    let straight = &straight[..count];
    // The farthest of them whose leg also keeps the clearance from every solid exactly
    // (the cells alone let a leg cut a corner); the nearest when none does. Usually the
    // farthest passes, so this costs one exact test per routed craft.
    let aim = straight.iter().rev().find(|&&c| spec.leg_keeps_clear(p, c)).or(straight.first()).copied();
    // No cell is both clear in a straight line and beyond the arrival
    // radius: fly to the first path cell that is beyond it (SIM-21 steers
    // round what grazes the leg), never to one a craft at rest would count
    // as reached.
    match aim.or(beyond).or(first) {
        Some(a) => Plan::Aim(a),
        None => Plan::Keep,
    }
}

/// Whether the goal `t` can be reached from `p`'s cell on the grid `spec` builds, as [`plan`]
/// takes it: the goal's own cell, or one within two cells of it. A goal at the edge of the map
/// lies in a cell whose centre is off it, so its own cell may be blocked (true
/// when `p` has no cell to plan from, or sits in a pocket the planner leaves to SIM-21).
fn reachable(cache: &mut Cache, spec: &Spec, p: Vec3, t: Vec3) -> bool {
    let (_, _, ends) = cache.grid_to(spec, p, t);
    ends.is_none_or(|e| e.exact)
}

/// Whether a craft at `p` is shut in on the grid `spec` builds: `t` is out of reach of its region,
/// which is not the largest ([`crate::avoid::over_stations`]). `None` when `p` has no cell or sits in a pocket, as a
/// ship in the footprint of the yard that built it does: the grid does not tell whether it can leave. Nor does it for a
/// craft that `stands` where it gets to no cell: the one it plans from lies behind a solid, as beyond a row of stations.
fn shut_in(cache: &mut Cache, spec: &Spec, p: Vec3, t: Vec3, stands: bool) -> Option<bool> {
    let (id, grid) = cache.grid_for(spec);
    if stands && grid.open_entry(spec, p).is_none() {
        return None;
    }
    let start = grid.entry(spec, p)?;
    let region = grid.component(start)?;
    (grid.size(region) >= POCKET).then(|| !grid.is_largest(region) && !reaches(cache, id, &grid, start, region, t))
}

/// Where the solids of `spec` push a craft at `p`, one after the other, until each leaves it `room` or for `passes`.
fn pushed_out(spec: &Spec, mut p: Vec3, room: Fixed, passes: usize) -> Vec3 {
    for _ in 0..passes {
        let from = p;
        for s in &spec.solids {
            let (dx, dz) = crate::spatial::push_from_shape(p, room, s);
            p = Vec3 { x: p.x + dx, z: p.z + dz, ..p };
        }
        if p == from {
            break;
        }
    }
    p
}

/// Whether `p` lies on a free cell of the grid `spec` builds.
fn stands_free(cache: &mut Cache, spec: &Spec, p: Vec3) -> bool {
    let grid = cache.grid_for(spec).1;
    grid.passable(grid.cell_of(p))
}

/// Whether a craft at `p` with the body `own` hangs in a gap narrower than itself: the solids of `spec` push it back and
/// forth between them, and it gets to no free cell without pressing into one of them ([`Grid::open_entry`]). So does one
/// in a hole between them that it fits into, where not even the narrow ways lead out. One inside a single body, or that
/// touches some, is pushed clear. `spec` holds the largest body of the craft's group; a smaller one
/// that leads it is judged by its own.
fn wedged(cache: &mut Cache, spec: &Spec, p: Vec3, own: Fixed) -> bool {
    let inside = |p: Vec3, room: Fixed| spec.solids.iter().any(|s| crate::spatial::push_from_shape(p, room, s) != (Fixed::ZERO, Fixed::ZERO));
    // A unit of tolerance: in a corner of two outlines the pushes only come nearer and nearer to the clear point.
    let pressed = inside(p, own - Fixed::ONE);
    if pressed && !inside(pushed_out(spec, p, own, WEDGE_PUSHES), own - Fixed::ONE) {
        return false;
    }
    let spec = Spec { body: own, ..spec.clone() };
    let grid = cache.grid_for(&spec).1;
    grid.open_entry(&spec, p).is_none() && (pressed || cache.opened_for(&spec, &grid).is_none_or(|(_, open)| open.open_entry(&spec, p).is_none()))
}

/// [`shut_in`] on a grid of the bodies alone, narrow ways included ([`Cache::grid_to`]), where a craft without a free cell,
/// or in a pocket, is shut in. One inside a body, as a ship its yard just built, is judged from where steering pushes it.
/// `None` while the look for a narrow way is still to come. That look alone decides whether there is a way on the ground:
/// one it does not find, as a long curve with hardly more room than the craft needs, counts as none, and the craft
/// flies over. Better that than a craft that never gets out.
/// A craft in a gap narrower than itself ([`wedged`]) is shut in, whatever free cells lie beside the gap. So is one that `stands`
/// where it gets to no cell, even beside a narrow way: its plan would start beyond the solid all the same.
fn walled_in(cache: &mut Cache, spec: &Spec, p: Vec3, t: Vec3, own: Fixed, stands: bool) -> Option<bool> {
    if wedged(cache, spec, p, own) || stands && cache.grid_for(spec).1.open_entry(spec, p).is_none() {
        return Some(true);
    }
    let p = pushed_out(spec, p, spec.body + crate::avoid::clearance_margin(), PUSHES);
    let at_large = |grid: &Grid| grid.entry(spec, p).and_then(|start| grid.component(start)).is_some_and(|region| grid.is_largest(region));
    let plain = cache.grid_for(spec).1;
    if at_large(&plain) || cache.grid_to(spec, p, t).2.is_some_and(|e| e.exact) {
        return Some(false);
    }
    // `TooSoon` does not tell which grid the last look was on. A narrow way into the open that does not reach `t` is
    // a way out all the same: then `t` is shut in, not the craft.
    (cache.looked == Some(Looked::Failed)).then(|| !cache.opened_for(spec, &plain).is_some_and(|(_, open)| at_large(&open)))
}

/// Whether the region of a craft at `p` on the grid `spec` builds reaches `t`.
fn reaches_from(cache: &mut Cache, spec: &Spec, p: Vec3, t: Vec3) -> bool {
    let (id, grid) = cache.grid_for(spec);
    grid.entry(spec, p)
        .and_then(|start| Some((start, grid.component(start)?)))
        .is_some_and(|(start, region)| reaches(cache, id, &grid, start, region, t))
}

/// Whether `t`'s cell, or one within two cells of it, is in `region`.
fn reaches(cache: &mut Cache, id: u64, grid: &Arc<Grid>, start: u32, region: u32, t: Vec3) -> bool {
    if grid.component(grid.cell_of(t)) == Some(region) {
        return true;
    }
    let cell = Fixed::from_int(grid.spec.cell as i32);
    cache.nearest(id, grid, region, t, start).is_some_and(|n| within(grid.centre(n, t.y), t, cell + cell))
}

/// A cost to go as whole units of open space: `cost` over a step's cost per unit. Through a harmful
/// nebula that is billions of units.
fn way_left(cost: u64, cell: i64, default_cost: u32) -> i64 {
    let per_cell = grid::ORTHOGONAL as u128 * default_cost.max(1) as u128;
    let units = u128::from(cost) * cell.max(1) as u128 / per_cell;
    units.min(i64::MAX as u128 / 2) as i64
}

/// Walk the cost-to-go field from `p` to `goal` and return the string-pulled
/// sequence of turn waypoints ending at `final_dest` (SIM-79, ADR 0011 G5).
fn plan_points(cache: &mut Cache, spec: Spec, p: Vec3, goal: Vec3, final_dest: Vec3, costing: Costing) -> Vec<Vec3> {
    // The exact leg test reads this tick's solids (`spec`): a cached grid may hold where they were.
    let (id, grid, ends) = cache.grid_to(&spec, p, goal);
    let Some(Ends { start, goal: goal_cell, .. }) = ends else {
        return vec![final_dest];
    };
    if start == goal_cell {
        return vec![final_dest];
    }
    let field = cache.field(id, &grid, goal_cell, start);
    if !field.reaches(start) {
        return vec![final_dest];
    }
    let slack = grid::ORTHOGONAL * grid.spec.default_cost as u64;
    let per_bend = costing.bend_cost(&grid.spec);
    // The bends of the path since the last turn point, which a straight leg does not make.
    let mut bends = Bends::new(per_bend);
    let mut points = Vec::new();
    let mut cur_pos = p;
    let mut cur_cell = start;
    let mut k = start;
    let mut last_clear: Option<(u32, Vec3)> = None;
    let limit = (grid.spec.width as usize).saturating_mul(grid.spec.height as usize);
    let mut steps = 0usize;
    while k != goal_cell && steps < limit {
        steps += 1;
        let Some(next) = grid.descend(&field, k) else {
            break;
        };
        let c = grid.centre(next, final_dest.y);
        let mut ahead = Bends { per_eighth: per_bend, last: bends.last, total: bends.total };
        ahead.step(&grid, k, next);
        let path = field.dist(cur_cell).saturating_sub(field.dist(next)).saturating_add(ahead.total);
        if grid
            .line_cost(cur_pos, c)
            .is_some_and(|line| line <= path.saturating_add(slack))
            && spec.leg_keeps_clear(cur_pos, c)
        {
            last_clear = Some((next, c));
            bends = ahead;
            k = next;
        } else if let Some((ck, cc)) = last_clear.take() {
            points.push(cc);
            cur_pos = cc;
            cur_cell = ck;
            bends = Bends::new(per_bend);
        } else {
            points.push(c);
            cur_pos = c;
            cur_cell = next;
            k = next;
            bends = Bends::new(per_bend);
        }
    }
    // The last leg, to the destination itself, keeps the clearance too: else the route goes by
    // the last cell it reached in a straight line.
    if let Some((_, cc)) = last_clear
        && !spec.leg_keeps_clear(cur_pos, final_dest)
    {
        points.push(cc);
    }
    points.push(final_dest);
    points
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod over_stations_tests;
#[cfg(test)]
mod warp_routing_tests;
#[cfg(test)]
mod time_tests;
#[cfg(test)]
mod cloak_tests;
#[cfg(test)]
mod tow_tests;

impl Sim {
    /// Cumulative grid constructions and fresh search fields for performance diagnostics.
    pub fn navigation_build_counts(&self) -> (u64, u64) {
        (self.nav.builds, self.nav.searches)
    }
}
