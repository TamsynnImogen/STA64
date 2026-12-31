//! `Map:getVisibility(pos, player)`: whether a seat sees a spot now, has seen it, or never has.
//!
//! The original answers from two grids of 128 square cells along the map's longer side: the fog grid
//! (seen now) and the shroud grid (ever seen), scanned at most once a second. The call asks for the
//! one seat's own mark, so ground only its allies see does not count, and a spot off the grid is
//! shrouded (read from the loader source and the executable, static).
//!
//! The grids here are filled from the sensor discs the simulation puts into every view
//! ([`sta_sim::sensors::SightMap`]), which are the same on every machine, never from the fog a client
//! draws. A load runs the script again from the start, so they need no place in a save. Interim: a
//! cell counts as scanned when its centre is in range, and the cell the scanner stands in always; how
//! the original fills the rim of a disc is not read.

use sta_core::{PlayerId, TICK_HZ, Tick, Vec3};
use sta_sim::WorldView;
use sta_sim::sensors::SightDisc;

use super::Ctx;

/// Cells along the map's longer side (read from the executable, static).
const CELLS: f64 = 128.0;
/// The time from one scan to the next, ticks (read from the executable, static).
const SCAN_TICKS: Tick = TICK_HZ as Tick;

/// What `Map:getVisibility` answers, by the loader's numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Visibility {
    Shrouded = 0,
    Fogged = 1,
    Visible = 2,
}

/// The two grids, one bit per seat in each cell.
#[derive(Debug, Default)]
pub struct Store {
    grid: Option<Grid>,
    scanned_at: Tick,
}

#[derive(Debug)]
struct Grid {
    min_x: f64,
    max_z: f64,
    cell: f64,
    columns: usize,
    rows: usize,
    fog: Vec<u32>,
    shroud: Vec<u32>,
}

impl Grid {
    fn new(bounds: (Vec3, Vec3)) -> Option<Grid> {
        let ((x0, _, z0), (x1, _, z1)) = (super::pos_f64(bounds.0), super::pos_f64(bounds.1));
        let cell = (x1 - x0).max(z1 - z0) / CELLS;
        if cell <= 0.0 {
            return None;
        }
        let along = |extent: f64| (extent / cell).ceil().clamp(1.0, CELLS) as usize;
        let (columns, rows) = (along(x1 - x0), along(z1 - z0));
        Some(Grid { min_x: x0, max_z: z1, cell, columns, rows, fog: vec![0; columns * rows], shroud: vec![0; columns * rows] })
    }

    /// The cell of a spot; rows run from the map's highest z down.
    fn cell_at(&self, x: f64, z: f64) -> Option<usize> {
        let (column, row) = ((x - self.min_x) / self.cell, (self.max_z - z) / self.cell);
        let inside = column >= 0.0 && row >= 0.0 && column < self.columns as f64 && row < self.rows as f64;
        inside.then(|| row as usize * self.columns + column as usize)
    }

    /// Calls `mark` with every cell the disc scans.
    fn scan(&self, disc: SightDisc, mut mark: impl FnMut(usize)) {
        let (x, z, range) = (f64::from(disc.x.to_f32()), f64::from(disc.z.to_f32()), f64::from(disc.range.to_f32()));
        if let Some(own) = self.cell_at(x, z) {
            mark(own);
        }
        let span = |from: f64, to: f64, count: usize| {
            let clamp = |v: f64| (v / self.cell).floor().clamp(0.0, count as f64) as usize;
            clamp(from)..(clamp(to) + 1).min(count)
        };
        for row in span(self.max_z - z - range, self.max_z - z + range, self.rows) {
            for column in span(x - range - self.min_x, x + range - self.min_x, self.columns) {
                let dx = self.min_x + (column as f64 + 0.5) * self.cell - x;
                let dz = self.max_z - (row as f64 + 0.5) * self.cell - z;
                if dx * dx + dz * dz < range * range {
                    mark(row * self.columns + column);
                }
            }
        }
    }

    fn rescan(&mut self, view: &WorldView) {
        let Some(sight) = &view.sight else { return };
        let (mut fog, mut shroud) = (std::mem::take(&mut self.fog), std::mem::take(&mut self.shroud));
        fog.fill(0);
        let bit = |seat: PlayerId| 1u32.checked_shl(u32::from(seat.0)).unwrap_or(0);
        for (seat, discs) in &sight.own {
            for &disc in discs {
                self.scan(disc, |i| {
                    fog[i] |= bit(*seat);
                    shroud[i] |= bit(*seat);
                });
            }
        }
        // `clearsFog = 0`: explores without showing the ground now.
        for (seat, discs) in &sight.explored {
            for &disc in discs {
                self.scan(disc, |i| shroud[i] |= bit(*seat));
            }
        }
        (self.fog, self.shroud) = (fog, shroud);
    }
}

/// Scans the view's sight when a second has gone by since the last scan. Only for the profiles whose
/// loader has the call.
pub(crate) fn note_view(c: &mut Ctx) {
    if !c.content.as_ref().is_some_and(|db| db.profile().has_fo_hook()) {
        return;
    }
    let tick = c.view.tick;
    if c.sight.grid.is_none() {
        c.sight.grid = c.map_bounds.and_then(Grid::new);
    } else if tick < c.sight.scanned_at.saturating_add(SCAN_TICKS) {
        return;
    }
    c.sight.scanned_at = tick;
    if let Some(grid) = &mut c.sight.grid {
        grid.rescan(&c.view);
    }
}

/// `ClearShroud()`: every seat forgets the ground it has seen; the next scan marks what it sees then.
pub(crate) fn clear_shroud(c: &mut Ctx) {
    if let Some(grid) = &mut c.sight.grid {
        grid.shroud.fill(0);
    }
}

/// What `seat` knows of the spot; `None` when the game passed no map bounds or no sight.
pub(crate) fn visibility(c: &mut Ctx, x: f64, z: f64, seat: PlayerId) -> Option<Visibility> {
    c.view.sight.as_ref()?;
    if c.sight.grid.is_none() {
        note_view(c);
    }
    let grid = c.sight.grid.as_ref()?;
    let bit = 1u32.checked_shl(u32::from(seat.0)).unwrap_or(0);
    let marked = |cells: &[u32]| grid.cell_at(x, z).is_some_and(|i| cells[i] & bit != 0);
    Some(match (marked(&grid.shroud), marked(&grid.fog)) {
        (false, _) => Visibility::Shrouded,
        (true, false) => Visibility::Fogged,
        (true, true) => Visibility::Visible,
    })
}
