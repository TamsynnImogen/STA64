//! The Armada II family computer player's strategic map (the second part of the strategic
//! planner): per seat, cell grids over the map that say where the threat, the enemy's worth, the
//! stations and the losses are. The goals that read it come in the next part; until then nothing
//! acts on it. Every rule here is read from the executable (stock Armada II), static, unless a
//! line says otherwise; the Fleet Operations hooks (3.x, 4 and Roots) change only the threat
//! weight and which units the pass counts, as noted where they apply.
//!
//! # Geometry
//!
//! Each layer is a grid at one of the strategic map settings' cell widths ([`MapConfig`]), laid
//! over the map's bounds when the controller is made and never moved. Rows run along z from the
//! largest z, columns along x from the smallest x; y is ignored. A position is first cut to whole
//! units, then divided by the cell width and cut toward zero ([`Grid::cell`]).
//!
//! # The map pass
//!
//! On its team's slot of every recompute period (the plan's `recompute_strategy_period`, in AI
//! steps; [`map_pass_due`]), whether the seat's strategy is switched on or not, the pass walks
//! every unit on the map, seen or not: the engines' pass has no visibility test. Per unit:
//!
//! - **threat** (threat cells): a unit of any other seat that is not an ally, the neutral owner
//!   included, adds its maximum hull times its class's `attackPower`; with the Fleet Operations
//!   hooks, its maximum hull plus maximum shields, times `attackPower`;
//! - **intrinsic value** and **enemy craft** (threat cells): a unit of another seat that is not an
//!   ally (the neutral owner excluded) adds its class's `intrinsicValue`, and one to the craft
//!   count unless its class is a starbase;
//! - **own stations** and **enemy stations** (empire cells): starbase-class units of the seat, and
//!   of the seats the intrinsic value counts;
//! - with the Fleet Operations hooks, a unit in any cloak state (engaging, cloaked, disengaging) or
//!   whose class sets `IamGameToTheDeathCondition = 0` adds no threat, intrinsic value, craft or
//!   enemy station (the own station count is not filtered).
//!
//! Then the threat spreads ([`StrategicMap::relax`]), the distances to the own and the enemy
//! stations and to explored ground are worked out, the death differential decays by the plan's
//! `danger_diminishment`, and the main enemy base is found. Resource objects with anything left
//! are counted per threat cell (any owner).
//!
//! # Between passes
//!
//! - **Death differential** (death cells): when a craft or station is lost
//!   ([`sta_sim::SimEvent::Lost`]), its maximum shields are taken from its cell when it was the
//!   seat's own or an ally's, and added when it was an enemy's.
//! - **Explored** (exploration cells): the cell under each own or allied craft, station or pod with a
//!   controller is marked on every tick, and never cleared. The controllers' common step does it, and the
//!   starbase controller adds only an idle routine to it.
//!
//! The engines keep the station counts, their distances, the resources and the distance to
//! explored ground in one copy every team's pass rewrites. Each STA64 seat keeps its own. A goal
//! reading them in its own team's pass, straight after the map pass, reads the same either way;
//! whether a later reader sees another team's copy in the engines is for the goals part to settle.
//!
//! Units STA64 counts are craft and stations (the engines walk their craft list, which holds
//! both). Fractions are [`Fixed`]; the engines' single-precision rounding is not copied.

use serde::{Deserialize, Serialize};
use sta_core::{Fixed, PlayerId, Vec3};
use sta_sim::SimEvent;
use sta_sim::command::{Command, CommandKind};
use sta_sim::controller;
use sta_sim::view::{Relation, WorldView};
use sta_sim::world::EntityKind;

use super::SkirmishController;
use super::plan::MapConfig;
use super::rules::{Planner, has_the_hooks_planner_changes};

/// Only a threat cell above this spreads, and a neighbour whose merged value stays below it is
/// written as zero (an engine constant; read from the executable, static).
pub const SPREAD_FLOOR: Fixed = Fixed::from_int(25);

/// A diagonal neighbour takes the spread divided by this, 1.41 (an engine constant, not the square
/// root of two; read from the executable, static).
pub const DIAGONAL_DIVISOR: Fixed = Fixed::from_bits(6_055_903_887);

pub use sta_sim::threat_peak::{AI_STEP_TICKS, map_pass_due};

/// `attackPower` and `intrinsicValue` of a class whose ODF and parents omit them: the craft root
/// class value, as the rest of STA64 takes it (read from data).
pub const ROOT_CLASS_VALUE: Fixed = Fixed::from_bits(1 << 31);

/// The most cells of one layer, as many as 256 by 256 (STA64's rule: every computer seat holds its layers
/// and every save writes them, so a tiny cell width over a large map would take the host's memory).
const MAX_CELLS: usize = 1 << 16;

/// One layer's cells: how many and how wide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grid {
    pub rows: usize,
    pub cols: usize,
    /// Cell width, world units.
    pub resolution: i32,
    /// The map's largest z and smallest x, where row 0 and column 0 start.
    z_max: Fixed,
    x_min: Fixed,
}

/// A position cut to whole units toward zero, as the engines cut it before the division.
fn whole(v: Fixed) -> i128 {
    i128::from(v.to_bits()) / (1 << 32) * (1 << 32)
}

impl Grid {
    /// The grid at `resolution` over `bounds`: `ceil(span / resolution)` rows and columns. `None`
    /// for a cell width below one (a missing settings entry: the engines would build a grid of
    /// negative size; STA64 builds none). A width that needs more than [`MAX_CELLS`] is doubled until
    /// they are enough, so the seat still has its map.
    pub fn new(bounds: (Vec3, Vec3), resolution: i32) -> Option<Grid> {
        if resolution < 1 {
            return None;
        }
        let (min, max) = bounds;
        let count = |lo: Fixed, hi: Fixed, resolution: i32| {
            let width = i128::from(resolution) << 32;
            let span = (i128::from(hi.to_bits()) - i128::from(lo.to_bits())).max(0);
            // At least one cell, so a map of no extent still has a cell to read (STA64's rule).
            usize::try_from(((span + width - 1) / width).max(1)).unwrap_or(usize::MAX)
        };
        // The widest cell needs three rows and columns at most, whatever the bounds, so one of these fits.
        std::iter::successors(Some(resolution), |width| (*width < i32::MAX).then(|| width.saturating_mul(2)))
            .map(|resolution| (count(min.z, max.z, resolution), count(min.x, max.x, resolution), resolution))
            .find(|&(rows, cols, _)| rows.saturating_mul(cols) <= MAX_CELLS)
            .map(|(rows, cols, resolution)| Grid { rows, cols, resolution, z_max: max.z, x_min: min.x })
    }

    pub fn len(&self) -> usize {
        self.rows * self.cols
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The cell of `pos`, possibly outside the grid: `((z_max - whole(z)) / width, (whole(x) -
    /// x_min) / width)`, each cut toward zero.
    pub fn cell(&self, pos: Vec3) -> (i64, i64) {
        let width = i128::from(self.resolution) << 32;
        let row = (i128::from(self.z_max.to_bits()) - whole(pos.z)) / width;
        let col = (whole(pos.x) - i128::from(self.x_min.to_bits())) / width;
        let fit = |v: i128| v.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
        (fit(row), fit(col))
    }

    fn index(&self, row: usize, col: usize) -> usize {
        row * self.cols + col
    }

    /// The cell of `pos` moved onto the grid's edge when outside (the counting passes do that).
    fn clamped(&self, pos: Vec3) -> usize {
        let (row, col) = self.cell(pos);
        let fit = |v: i64, n: usize| usize::try_from(v.max(0)).unwrap_or(usize::MAX).min(n - 1);
        self.index(fit(row, self.rows), fit(col, self.cols))
    }

    /// The cell of `pos`, `None` outside the grid (the loss log and the explored marks skip it).
    fn checked(&self, pos: Vec3) -> Option<usize> {
        let (row, col) = self.cell(pos);
        let row = usize::try_from(row).ok().filter(|&r| r < self.rows)?;
        let col = usize::try_from(col).ok().filter(|&c| c < self.cols)?;
        Some(self.index(row, col))
    }

    /// The centre of cell `(row, col)`: `x = x_min + (col + 0.5) * width`, `z = z_max - (row + 0.5)
    /// * width`, `y = 0`.
    pub fn centre(&self, row: usize, col: usize) -> Vec3 {
        let half = |i: usize| {
            let bits = (i128::try_from(i).unwrap_or(i128::MAX).saturating_mul(2) + 1) * (i128::from(self.resolution) << 31);
            Fixed::from_bits(bits.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
        };
        Vec3 { x: self.x_min + half(col), y: Fixed::ZERO, z: self.z_max - half(row) }
    }
}

/// What a unit is to the seat whose map it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Own,
    Ally,
    /// Another seat that is not an ally (an enemy, or one the seat is neutral toward).
    Other,
    /// The neutral owner (no seat).
    Neutral,
}

/// One unit as the map pass reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapUnit {
    pub side: Side,
    pub pos: Vec3,
    /// Its class is a starbase (`is_starbase`).
    pub station: bool,
    pub max_hull: Fixed,
    pub max_shields: Fixed,
    pub attack_power: Fixed,
    pub intrinsic_value: Fixed,
    /// In any cloak state, or of a class with `IamGameToTheDeathCondition = 0`: the Fleet
    /// Operations hooks' pass skips it.
    pub hook_skips: bool,
}

/// How a loss moves a cell of the death differential.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loss {
    /// The seat's own or an ally's unit: its maximum shields are taken off.
    Ours,
    /// An enemy's: added.
    Theirs,
}

fn add(a: Fixed, b: Fixed) -> Fixed {
    let sum = i128::from(a.to_bits()) + i128::from(b.to_bits());
    Fixed::from_bits(sum.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
}

fn mul(a: Fixed, b: Fixed) -> Fixed {
    let product = (i128::from(a.to_bits()) * i128::from(b.to_bits())) >> 32;
    Fixed::from_bits(product.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
}

/// Within `bounds` in x and z.
fn inside((min, max): (Vec3, Vec3), pos: Vec3) -> bool {
    (min.x..=max.x).contains(&pos.x) && (min.z..=max.z).contains(&pos.z)
}

/// Chebyshev (eight-neighbour) distance in cells from each cell to the nearest feature cell, at
/// most the larger of the grid's sides (also every cell's value when there is no feature): the
/// engines' two-pass transform with unit steps.
fn distances(grid: &Grid, feature: impl Fn(usize) -> bool) -> Vec<i32> {
    let cap = i32::try_from(grid.rows.max(grid.cols)).unwrap_or(i32::MAX);
    let mut d: Vec<i32> = (0..grid.len()).map(|i| if feature(i) { 0 } else { cap }).collect();
    let (rows, cols) = (grid.rows as i64, grid.cols as i64);
    let mut sweep = |order: &mut dyn Iterator<Item = (i64, i64)>, steps: [(i64, i64); 4]| {
        for (r, c) in order {
            let i = grid.index(r as usize, c as usize);
            for (dr, dc) in steps {
                let (nr, nc) = (r + dr, c + dc);
                if (0..rows).contains(&nr) && (0..cols).contains(&nc) {
                    d[i] = d[i].min(d[grid.index(nr as usize, nc as usize)].saturating_add(1));
                }
            }
        }
    };
    sweep(&mut (0..rows).flat_map(|r| (0..cols).map(move |c| (r, c))), [(-1, -1), (-1, 0), (-1, 1), (0, -1)]);
    sweep(&mut (0..rows).rev().flat_map(|r| (0..cols).rev().map(move |c| (r, c))), [(1, 1), (1, 0), (1, -1), (0, 1)]);
    d.iter_mut().for_each(|v| *v = (*v).min(cap));
    d
}

/// One seat's strategic map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StrategicMap {
    bounds: (Vec3, Vec3),
    threat_grid: Grid,
    death_grid: Grid,
    empire_grid: Grid,
    exploration_grid: Grid,
    goal_grid: Grid,
    relaxation_coefficient: Fixed,
    relaxation_cycles: i32,
    /// Spread threat after the last pass.
    threat: Vec<Fixed>,
    intrinsic: Vec<Fixed>,
    enemy_craft: Vec<i32>,
    resources: Vec<i32>,
    death: Vec<Fixed>,
    own_stations: Vec<i32>,
    enemy_stations: Vec<i32>,
    to_own: Vec<i32>,
    to_enemy: Vec<i32>,
    explored: Vec<bool>,
    failures: Vec<i32>,
    to_explored: Vec<i32>,
    overall_threat: Fixed,
    /// Empire cell with the most enemy stations, and how many.
    main_enemy_base: (usize, usize, i32),
}

impl StrategicMap {
    /// An empty map over `bounds` with the strategic map settings `config`; `None` when one of the
    /// five cell widths builds no grid ([`Grid::new`]).
    pub fn new(bounds: (Vec3, Vec3), config: &MapConfig) -> Option<StrategicMap> {
        let threat_grid = Grid::new(bounds, config.threat_resolution)?;
        let death_grid = Grid::new(bounds, config.death_resolution)?;
        let empire_grid = Grid::new(bounds, config.empire_resolution)?;
        let exploration_grid = Grid::new(bounds, config.exploration_resolution)?;
        let goal_grid = Grid::new(bounds, config.goal_resolution)?;
        let to_own = distances(&empire_grid, |_| false);
        let to_explored = distances(&exploration_grid, |_| false);
        Some(StrategicMap {
            bounds,
            relaxation_coefficient: config.relaxation_coefficient,
            relaxation_cycles: config.relaxation_cycles,
            threat: vec![Fixed::ZERO; threat_grid.len()],
            intrinsic: vec![Fixed::ZERO; threat_grid.len()],
            enemy_craft: vec![0; threat_grid.len()],
            resources: vec![0; threat_grid.len()],
            death: vec![Fixed::ZERO; death_grid.len()],
            own_stations: vec![0; empire_grid.len()],
            enemy_stations: vec![0; empire_grid.len()],
            to_enemy: to_own.clone(),
            to_own,
            explored: vec![false; exploration_grid.len()],
            failures: vec![0; exploration_grid.len()],
            to_explored,
            overall_threat: Fixed::ZERO,
            main_enemy_base: (0, 0, 0),
            threat_grid,
            death_grid,
            empire_grid,
            exploration_grid,
            goal_grid,
        })
    }

    /// Whether this map has the same grids and settings as `other` (a restored map must).
    pub fn same_layout(&self, other: &StrategicMap) -> bool {
        (self.bounds, self.threat_grid, self.death_grid, self.empire_grid, self.exploration_grid, self.goal_grid)
            == (other.bounds, other.threat_grid, other.death_grid, other.empire_grid, other.exploration_grid, other.goal_grid)
            && (self.relaxation_coefficient, self.relaxation_cycles) == (other.relaxation_coefficient, other.relaxation_cycles)
            && self.threat.len() == self.threat_grid.len() && self.intrinsic.len() == self.threat_grid.len()
            && self.enemy_craft.len() == self.threat_grid.len() && self.resources.len() == self.threat_grid.len()
            && self.death.len() == self.death_grid.len()
            && [&self.own_stations, &self.enemy_stations, &self.to_own, &self.to_enemy].iter().all(|v| v.len() == self.empire_grid.len())
            && self.explored.len() == self.exploration_grid.len() && self.failures.len() == self.exploration_grid.len()
            && self.to_explored.len() == self.exploration_grid.len()
    }

    /// On the map in x and z (the engines skip a unit that is not, and do not log its loss).
    fn on_map(&self, pos: Vec3) -> bool {
        inside(self.bounds, pos)
    }

    /// The map pass: `units` in creation order (ascending id), `resources` the positions of the
    /// resource objects with anything left, `hooks` whether the Fleet Operations hooks' weight and
    /// filter apply, `danger_diminishment` the plan's decay of the death differential.
    pub fn update(&mut self, units: &[MapUnit], resources: &[Vec3], hooks: bool, danger_diminishment: Fixed) {
        self.resources.fill(0);
        for &at in resources {
            if self.on_map(at) {
                let i = self.threat_grid.clamped(at);
                self.resources[i] = self.resources[i].saturating_add(1);
            }
        }
        self.threat.fill(Fixed::ZERO);
        self.intrinsic.fill(Fixed::ZERO);
        self.enemy_craft.fill(0);
        self.own_stations.fill(0);
        self.enemy_stations.fill(0);
        let bounds = self.bounds;
        for u in units.iter().filter(|u| inside(bounds, u.pos)) {
            let counted = !(hooks && u.hook_skips);
            if counted && matches!(u.side, Side::Other | Side::Neutral) {
                let weight = if hooks { add(u.max_hull, u.max_shields) } else { u.max_hull };
                let i = self.threat_grid.clamped(u.pos);
                self.threat[i] = add(self.threat[i], mul(weight, u.attack_power));
            }
            if counted && u.side == Side::Other {
                let i = self.threat_grid.clamped(u.pos);
                self.intrinsic[i] = add(self.intrinsic[i], u.intrinsic_value);
                if !u.station {
                    self.enemy_craft[i] = self.enemy_craft[i].saturating_add(1);
                }
            }
            if u.station && (u.side == Side::Own || (counted && u.side == Side::Other)) {
                let i = self.empire_grid.clamped(u.pos);
                let count = if u.side == Side::Own { &mut self.own_stations[i] } else { &mut self.enemy_stations[i] };
                *count = count.saturating_add(1);
            }
        }
        self.relax();
        self.overall_threat = self.threat.iter().fold(Fixed::ZERO, |a, &b| add(a, b));
        self.to_own = distances(&self.empire_grid, |i| self.own_stations[i] != 0);
        self.to_enemy = distances(&self.empire_grid, |i| self.enemy_stations[i] != 0);
        self.to_explored = distances(&self.exploration_grid, |i| self.explored[i]);
        self.decay(danger_diminishment);
        // Strictly more, first in row-major order; with no enemy station the first cell, count 0.
        let mut best = (0, 0, -1);
        for row in 0..self.empire_grid.rows {
            for col in 0..self.empire_grid.cols {
                let count = self.enemy_stations[self.empire_grid.index(row, col)];
                if count > best.2 {
                    best = (row, col, count);
                }
            }
        }
        self.main_enemy_base = best;
    }

    /// The engines' threat spread, `relaxation_cycles` times with `relaxation_coefficient`: each
    /// cycle reads one buffer and writes the other, then they swap (the second buffer starts as a
    /// copy, and is not copied again). Row-major, a cell above [`SPREAD_FLOOR`] offers its four
    /// side neighbours (up, down, left, right) its value times the coefficient and its four
    /// corners that divided by [`DIAGONAL_DIVISOR`]; a neighbour keeps the larger of its value and
    /// the offer, written as zero when that is below the floor. The cell itself is not rewritten.
    pub fn relax(&mut self) {
        let grid = self.threat_grid;
        let mut source = std::mem::take(&mut self.threat);
        let mut target = source.clone();
        let (rows, cols) = (grid.rows as i64, grid.cols as i64);
        for _ in 0..self.relaxation_cycles.max(0) {
            for r in 0..rows {
                for c in 0..cols {
                    let value = source[grid.index(r as usize, c as usize)];
                    if value <= SPREAD_FLOOR {
                        continue;
                    }
                    let side = mul(value, self.relaxation_coefficient);
                    let corner = side / DIAGONAL_DIVISOR;
                    for (dr, dc, offer) in [(-1, 0, side), (1, 0, side), (0, -1, side), (0, 1, side),
                        (-1, -1, corner), (-1, 1, corner), (1, -1, corner), (1, 1, corner)]
                    {
                        let (nr, nc) = (r + dr, c + dc);
                        if !(0..rows).contains(&nr) || !(0..cols).contains(&nc) {
                            continue;
                        }
                        let cell = &mut target[grid.index(nr as usize, nc as usize)];
                        let merged = (*cell).max(offer);
                        *cell = if merged < SPREAD_FLOOR { Fixed::ZERO } else { merged };
                    }
                }
            }
            std::mem::swap(&mut source, &mut target);
        }
        self.threat = source;
    }

    /// Every cell of the death differential falls toward zero by `step` (to zero when within it).
    fn decay(&mut self, step: Fixed) {
        for v in &mut self.death {
            *v = if v.abs() <= step {
                Fixed::ZERO
            } else if *v > Fixed::ZERO {
                *v - step
            } else {
                *v + step
            };
        }
    }

    /// Log a lost unit's maximum shields at `at` (skipped off the map or outside the grid).
    pub fn log_loss(&mut self, at: Vec3, max_shields: Fixed, loss: Loss) {
        if !self.on_map(at) {
            return;
        }
        if let Some(i) = self.death_grid.checked(at) {
            let delta = match loss {
                Loss::Ours => -max_shields,
                Loss::Theirs => max_shields,
            };
            self.death[i] = add(self.death[i], delta);
        }
    }

    /// Mark the exploration cell under `at` explored (skipped off the map or outside the grid).
    pub fn mark_explored(&mut self, at: Vec3) {
        if self.on_map(at)
            && let Some(i) = self.exploration_grid.checked(at)
        {
            self.explored[i] = true;
        }
    }

    /// Count one exploration failure at `at`: an explore goal's craft got no path there (skipped
    /// off the map; for the goals part).
    pub fn add_exploration_failure(&mut self, at: Vec3) {
        if self.on_map(at)
            && let Some(i) = self.exploration_grid.checked(at)
        {
            self.failures[i] = self.failures[i].saturating_add(1);
        }
    }

    // The readers the goals take a position to. The engines index their grids unchecked (outside,
    // they read past the grid); STA64 answers the empty value there (its rule).

    fn read<T: Copy>(grid: &Grid, layer: &[T], at: Vec3, outside: T) -> T {
        grid.checked(at).map_or(outside, |i| layer[i])
    }

    /// Spread threat in the threat cell of `at`.
    pub fn threat_at(&self, at: Vec3) -> Fixed {
        Self::read(&self.threat_grid, &self.threat, at, Fixed::ZERO)
    }

    /// Summed `intrinsicValue` of the other seats' units in the threat cell of `at`.
    pub fn intrinsic_value_at(&self, at: Vec3) -> Fixed {
        Self::read(&self.threat_grid, &self.intrinsic, at, Fixed::ZERO)
    }

    /// The other seats' craft (not starbases) in the threat cell of `at`.
    pub fn enemy_craft_at(&self, at: Vec3) -> i32 {
        Self::read(&self.threat_grid, &self.enemy_craft, at, 0)
    }

    /// Resource objects with anything left in the threat cell of `at`.
    pub fn resources_at(&self, at: Vec3) -> i32 {
        Self::read(&self.threat_grid, &self.resources, at, 0)
    }

    /// The death differential in the death cell of `at`: negative where the seat and its allies
    /// lost shields, positive where enemies did.
    pub fn death_differential_at(&self, at: Vec3) -> Fixed {
        Self::read(&self.death_grid, &self.death, at, Fixed::ZERO)
    }

    /// The seat's starbases in the empire cell of `at`.
    pub fn own_stations_at(&self, at: Vec3) -> i32 {
        Self::read(&self.empire_grid, &self.own_stations, at, 0)
    }

    /// The other seats' starbases in the empire cell of `at`.
    pub fn enemy_stations_at(&self, at: Vec3) -> i32 {
        Self::read(&self.empire_grid, &self.enemy_stations, at, 0)
    }

    /// Cells (eight-neighbour steps) from the empire cell of `at` to the nearest own starbase.
    pub fn distance_to_own_empire(&self, at: Vec3) -> i32 {
        let cap = i32::try_from(self.empire_grid.rows.max(self.empire_grid.cols)).unwrap_or(i32::MAX);
        Self::read(&self.empire_grid, &self.to_own, at, cap)
    }

    /// Cells from the empire cell of `at` to the nearest enemy starbase.
    pub fn distance_to_enemy_empire(&self, at: Vec3) -> i32 {
        let cap = i32::try_from(self.empire_grid.rows.max(self.empire_grid.cols)).unwrap_or(i32::MAX);
        Self::read(&self.empire_grid, &self.to_enemy, at, cap)
    }

    /// Whether the exploration cell of `at` is explored.
    pub fn is_explored(&self, at: Vec3) -> bool {
        Self::read(&self.exploration_grid, &self.explored, at, false)
    }

    /// Whether the exploration cell of `at` is unexplored and touches explored ground (eight
    /// neighbours), as of the last pass: where an explore goal applies.
    pub fn must_explore(&self, at: Vec3) -> bool {
        Self::read(&self.exploration_grid, &self.to_explored, at, 0) == 1
    }

    /// Exploration failures counted in the exploration cell of `at`.
    pub fn exploration_failures_at(&self, at: Vec3) -> i32 {
        Self::read(&self.exploration_grid, &self.failures, at, 0)
    }

    /// The sum of the spread threat over the map.
    pub fn overall_threat(&self) -> Fixed {
        self.overall_threat
    }

    /// The centre of the empire cell with the most enemy starbases, and how many: the first such
    /// cell in row-major order; the first cell, 0, when there is none. No exploration test.
    pub fn main_enemy_base(&self) -> (Vec3, i32) {
        let (row, col, count) = self.main_enemy_base;
        (self.empire_grid.centre(row, col), count)
    }

    /// The goal grid (one goal of each kind per cell, for the goals part).
    pub fn goal_grid(&self) -> Grid {
        self.goal_grid
    }

    /// The map's bounds the grids are laid over.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.bounds
    }
}

impl SkirmishController {
    /// The seat's strategic map: Armada II family profiles on a map with bounds, when every cell
    /// width of the strategic map settings builds a grid.
    pub(super) fn new_strategic_map(cfg: &super::SkirmishConfig) -> Option<StrategicMap> {
        let map = cfg.map.as_ref().filter(|_| Planner::of(cfg.content.profile()) == Planner::Strategic)?;
        StrategicMap::new(map.bounds, &MapConfig::from_content(cfg.content.strategic_map()))
    }

    /// The strategic map's upkeep for the tick `view` closes, whatever the seat's strategy does:
    /// log the losses in `events`, mark the ground under own and allied craft explored, and run
    /// the map pass on the team's slot, telling the sim of it when the content aims a weapon by it.
    pub(crate) fn observe_strategic_map(&mut self, view: &WorldView, events: &[SimEvent], out: &mut Vec<Command>) {
        let Some(mut map) = self.strategic.take() else { return };
        let seat = self.cfg.player;
        if let Some(me) = view.player(seat) {
            let relation = |owner: PlayerId| me.relations.iter().find(|&&(p, _)| p == owner).map(|&(_, r)| r);
            for e in events {
                if let SimEvent::Lost { owner, at, max_shields, .. } = *e {
                    let loss = match relation(owner) {
                        _ if owner == seat => Some(Loss::Ours),
                        Some(Relation::Ally) => Some(Loss::Ours),
                        Some(Relation::Enemy) => Some(Loss::Theirs),
                        // The neutral owner's or a neutral seat's loss: the engines decide by the dead
                        // unit's team's stance toward each team; the neutral owner's was not read
                        // (interim: no change).
                        _ => None,
                    };
                    if let Some(loss) = loss {
                        map.log_loss(at, max_shields, loss);
                    }
                }
            }
            let db = &self.cfg.content;
            let mut units = Vec::new();
            // A station's distress call forces the pass on the next AI step (read from the executable,
            // static), whether the seat's strategy runs or not.
            let due = map_pass_due(self.strategy_clock(view.clock), self.cfg.params.plan.values().recompute_strategy_period, seat)
                || self.forced_now(view.clock);
            // The sim takes the team's threat peak on the same pass, for a weapon aimed at it.
            if due && db.reads_threat_peak() {
                out.push(Command { player: seat, seq: self.seq, kind: CommandKind::MapPass });
                self.seq += 1;
            }
            for u in &view.units {
                let Some(def) = db.unit(u.def) else { continue };
                let kind = EntityKind::of_def(def);
                let pod = controller::pod_runs_controller(db, def);
                if !pod && !matches!(kind, EntityKind::Craft | EntityKind::Station) {
                    continue;
                }
                let side = if u.owner == seat {
                    Side::Own
                } else if view.player(u.owner).is_none() {
                    Side::Neutral
                } else if relation(u.owner) == Some(Relation::Ally) {
                    Side::Ally
                } else {
                    Side::Other
                };
                if matches!(side, Side::Own | Side::Ally) && !controller::without_controller(db, def) {
                    map.mark_explored(u.pos);
                }
                if pod {
                    continue;
                }
                if due {
                    units.push(MapUnit {
                        side,
                        pos: u.pos,
                        station: def.is_starbase,
                        max_hull: u.hull[1],
                        // Armada II family shields are one pool, which the view shows on every facing.
                        max_shields: u.shields[0][1],
                        attack_power: def.attack_power.unwrap_or(ROOT_CLASS_VALUE),
                        intrinsic_value: def.stats.intrinsic_value.unwrap_or(ROOT_CLASS_VALUE),
                        hook_skips: view.cloak_of(u.id).is_some() || def.fleet_policy.excluded_from_victory,
                    });
                }
            }
            if due {
                let resources: Vec<Vec3> = view.mission_cargo.nodes.iter()
                    .filter(|(_, left)| left.iter().fold(Fixed::ZERO, |a, &b| add(a, b)) > Fixed::ZERO)
                    .filter_map(|&(id, _)| view.unit(id).map(|u| u.pos))
                    .collect();
                let plan = self.cfg.params.plan.values();
                map.update(&units, &resources, has_the_hooks_planner_changes(db.profile()), plan.danger_diminishment);
            }
        }
        self.strategic = Some(map);
    }

    /// The seat's strategic map, if it keeps one.
    pub fn strategic_map(&self) -> Option<&StrategicMap> {
        self.strategic.as_ref()
    }
}

#[cfg(test)]
#[path = "strategic_map_tests.rs"]
mod tests;
