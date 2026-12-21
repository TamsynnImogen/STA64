//! Armada I's tactical scout order and shared exploration grid.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use crate::Sim;
use crate::world::Fnv;

/// The shipped strategic AI configuration's exploration cell width.
const CELL: i64 = 400i64 << 32;
const RADIUS_STEP: Fixed = Fixed::from_int(500);
const ARRIVAL: Fixed = Fixed::from_int(100);

type Cell = (i32, i32);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Exploration {
    visited: BTreeMap<PlayerId, BTreeSet<Cell>>,
}

impl Exploration {
    pub(crate) fn is_empty(&self) -> bool {
        self.visited.is_empty()
    }

    fn mark(&mut self, owner: PlayerId, cell: Option<Cell>) {
        if owner.is_player() && let Some(cell) = cell {
            self.visited.entry(owner).or_default().insert(cell);
        }
    }

    pub(crate) fn valid(&self, bounds: Option<(Vec3, Vec3)>) -> bool {
        let grid = bounds.and_then(Grid::new);
        self.visited.iter().all(|(owner, cells)| owner.is_player() && !cells.is_empty()
            && grid.is_some_and(|grid| cells.iter().all(|&(row, col)| grid.contains(row, col))))
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() {
            return;
        }
        h.str("armada-i-exploration");
        h.u64(self.visited.len() as u64);
        for (owner, cells) in &self.visited {
            h.u64(u64::from(owner.0));
            h.u64(cells.len() as u64);
            for &(row, col) in cells {
                h.u64(row as u64);
                h.u64(col as u64);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct A1Scout {
    origin: Vec3,
    radius: Fixed,
    aim: Option<Vec3>,
    last_move: Tick,
    last_pos: Vec3,
}

impl A1Scout {
    pub(super) fn new(origin: Vec3, tick: Tick) -> Self {
        Self { origin, radius: RADIUS_STEP, aim: None, last_move: tick, last_pos: origin }
    }

    pub(super) fn valid(self) -> bool {
        self.radius > Fixed::ZERO
    }

    pub(super) fn hash_into(self, h: &mut Fnv) {
        for p in [self.origin, self.last_pos].into_iter().chain(self.aim) {
            for c in [p.x, p.y, p.z] {
                h.fixed(c);
            }
        }
        h.u64(u64::from(self.aim.is_some()));
        h.fixed(self.radius);
        h.u64(self.last_move);
    }
}

#[derive(Clone, Copy)]
struct Grid {
    min_x: Fixed,
    max_z: Fixed,
    width: Fixed,
    rows: i32,
    cols: i32,
}

impl Grid {
    fn new((lo, hi): (Vec3, Vec3)) -> Option<Self> {
        let width = hi.x - lo.x;
        let height = hi.z - lo.z;
        let tiles = |span: Fixed| {
            let bits = span.to_bits();
            i32::try_from(bits / CELL + i64::from(bits % CELL != 0)).ok()
        };
        (width > Fixed::ZERO && height > Fixed::ZERO).then_some(())?;
        Some(Self { min_x: lo.x, max_z: hi.z, width, rows: tiles(height)?, cols: tiles(width)? })
    }

    fn contains(self, row: i32, col: i32) -> bool {
        (0..self.rows).contains(&row) && (0..self.cols).contains(&col)
    }

    fn index(self, x: Fixed, z: Fixed) -> Cell {
        let component = |v: Fixed, origin: Fixed| ((i128::from(v.to_bits()) - i128::from(origin.to_bits())).div_euclid(i128::from(CELL))) as i32;
        (component(self.max_z, z), component(x, self.min_x))
    }

    fn cell(self, p: Vec3) -> Option<Cell> {
        let (row, col) = self.index(p.x, p.z);
        self.contains(row, col).then_some((row, col))
    }

    fn centre(self, row: i32, col: i32, height: Fixed) -> Vec3 {
        let offset = |index| Fixed::from_bits(i64::from(index) * CELL + CELL / 2);
        Vec3 { x: self.min_x + offset(col), y: height, z: self.max_z - offset(row) }
    }

    fn closest(
        self, job: A1Scout, from: Vec3, height: Fixed, visited: Option<&BTreeSet<Cell>>,
        passable: impl Fn(Vec3) -> bool,
    ) -> Option<Vec3> {
        let (top, left) = self.index(job.origin.x - job.radius, job.origin.z + job.radius);
        let (bottom, right) = self.index(job.origin.x + job.radius, job.origin.z - job.radius);
        let radius = square(i128::from(job.radius.to_bits()));
        let mut best = None;
        for row in top.max(0)..=bottom.min(self.rows - 1) {
            for col in left.max(0)..=right.min(self.cols - 1) {
                if visited.is_some_and(|set| set.contains(&(row, col))) {
                    continue;
                }
                let p = self.centre(row, col, height);
                let distance = planar_distance_squared(p, from);
                if best.is_none_or(|(old, _)| distance < old) && planar_distance_squared(p, job.origin) < radius && passable(p) {
                    best = Some((distance, p));
                }
            }
        }
        best.map(|(_, at)| at)
    }
}

fn square(delta: i128) -> u128 {
    let value = delta.unsigned_abs();
    value.saturating_mul(value)
}

fn planar_distance_squared(a: Vec3, b: Vec3) -> u128 {
    let delta = |a: Fixed, b: Fixed| square(i128::from(a.to_bits()) - i128::from(b.to_bits()));
    delta(a.x, b.x).saturating_add(delta(a.z, b.z))
}

fn distance_squared(a: Vec3, b: Vec3) -> u128 {
    planar_distance_squared(a, b).saturating_add(square(i128::from(a.y.to_bits()) - i128::from(b.y.to_bits())))
}

impl Sim {
    pub(super) fn a1_scout_supported(&self) -> bool {
        self.bounds.and_then(Grid::new).is_some() && self.content.as_ref()
            .is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic && !db.rules().legacy_a1_scouting())
    }

    /// Scout-class craft register the cell they currently occupy in their owner's grid.
    pub(super) fn mark_a1_exploration(&mut self) {
        let (Some(grid), Some(db)) = (self.bounds.and_then(Grid::new), self.content.as_deref()) else { return };
        for unit in self.units.iter().filter(|u| u.owner.is_player() && !self.dying.contains(u.id)) {
            if db.unit(unit.def).is_some_and(|def| def.a1_scout) {
                self.a1_exploration.mark(unit.owner, grid.cell(unit.pos));
            }
        }
    }

    pub(super) fn step_a1_scout(&mut self, id: EntityId, pos: Vec3, owner: PlayerId, has_target: bool, mut job: A1Scout) -> A1Scout {
        let (Some(grid), Some(content)) = (self.bounds.and_then(Grid::new), self.content.as_deref()) else { return job };
        let area = content.rules().a1_combat_area();
        let height = (area.floor + area.ceiling) / Fixed::from_int(2);
        if distance_squared(pos, job.last_pos) > square(i128::from(Fixed::ONE.to_bits())) {
            job.last_pos = pos;
            job.last_move = self.clock;
        }
        let stalled = (self.clock / u64::from(TICK_HZ)).saturating_sub(job.last_move / u64::from(TICK_HZ)) > 6;
        if let Some(aim) = job.aim {
            let arrived = distance_squared(pos, aim) < square(i128::from(ARRIVAL.to_bits()));
            if arrived || stalled || !has_target {
                self.a1_exploration.mark(owner, grid.cell(aim));
                job.aim = None;
            }
        }
        if job.aim.is_none() {
            let terrain = self.a1_scout_terrain();
            let passable = |p| terrain.allows(p);
            job.aim = grid.closest(job, pos, height, self.a1_exploration.visited.get(&owner), passable);
            if job.aim.is_none() {
                if job.radius < grid.width * Fixed::from_int(2).sqrt() {
                    job.radius = job.radius + RADIUS_STEP;
                } else if self.ai_seats.binary_search(&owner).is_err() {
                    self.a1_exploration.visited.remove(&owner);
                    job.radius = ARRIVAL;
                }
            }
        }
        self.set_target(id, job.aim);
        job
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sta_content::{ContentDb, MapDef, MapObject, MoveStats, Profile, Region, RegionKind, RegionShape};
    use sta_core::TeamId;

    use super::*;
    use crate::command::{Command, CommandKind, Order};
    use crate::replay::{PRE_A1_SCOUT_FORMAT, Recorder, Replay};
    use crate::setup::{Control, GameSetup, PlayerSetup};
    use crate::source::WorldSource;

    fn at(x: i32, z: i32) -> Vec3 {
        Vec3 { x: Fixed::from_int(x), y: Fixed::from_int(40), z: Fixed::from_int(z) }
    }

    fn scenario() -> GameSetup {
        let (parsed, _) = sta_content::odf::load_with(
            Profile::Sta1Classic, &Default::default(), &["scout".into()],
            &mut |_, layer| (layer == 0).then(|| format!("classLabel = \"wingman\"\nunitName = \"Scout\"\nscout = 1\nmaxHealth = 100\nmaxCrew = 10\naiName = \"{}\"",
                sta_content::Controller::Craft.ai_name())),
        ).unwrap();
        let mut unit = parsed.units().next().unwrap().clone();
        unit.movement = MoveStats::from_f32(40.0, 40.0, 4.0, 50.0, 1.0);
        let db = ContentDb::builder().profile(Profile::Sta1Classic).unit(unit).build().unwrap();
        let mut map = MapDef::empty();
        map.bounds = (Vec3::ZERO, Vec3 { y: Fixed::from_int(80), ..at(1600, 1600) });
        map.objects = [at(600, 600), at(200, 600)].into_iter().map(|pos| MapObject {
            odf: "scout".into(), owner: Some(0), pos, heading: (Fixed::ONE, Fixed::ZERO), label: None, initial: None,
        }).collect();
        map.regions.push(Region {
            kind: RegionKind::AsteroidField, odf: "rocks".into(),
            shape: RegionShape::Sphere { centre: at(600, 1000), radius: Fixed::from_int(30) },
        });
        GameSetup { seed: 8, map: Arc::new(map), content: Arc::new(db), players: vec![
            PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "test".into(), control: Control::Human },
        ], options: Default::default() }
    }

    fn scout() -> Command {
        Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::Scout { units: vec![EntityId(1)] }) }
    }

    #[test]
    fn a_scout_skips_the_cells_its_team_visited_and_the_cells_over_costly_terrain() {
        let setup = scenario();
        let mut sim = Sim::from_setup(&setup);
        sim.step(&[scout()]);
        let Some(crate::orders::Job::A1Scout(job)) = sim.scripted.job(EntityId(1)) else { panic!("expected an Armada I scout") };
        assert_eq!(job.aim, Some(at(1000, 600)));
        assert_eq!(sim.a1_exploration.visited[&PlayerId(0)], BTreeSet::from([(2, 0), (2, 1)]));
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(setup.content.clone())).unwrap();
        for _ in 0..320 {
            assert_eq!(restored.step(&[]).view.digest, sim.step(&[]).view.digest);
        }
    }

    #[test]
    fn an_older_replay_keeps_its_scout_order_and_consumes_the_same_random_numbers() {
        let mut setup = scenario();
        let modern = setup.content.clone();
        setup.content = Arc::new(modern.with_legacy_a1_scouting());
        let mut recorder = Recorder::with_interval(&setup, 1);
        recorder.step(&[scout()]);
        for _ in 0..80 {
            recorder.step(&[]);
        }
        assert!(matches!(recorder.sim().scripted.job(EntityId(1)), Some(crate::orders::Job::Scout { .. })));
        let digest = recorder.sim().digest();
        let mut restored = Sim::from_snapshot(&recorder.sim().snapshot(), Some(modern.clone())).unwrap();
        assert_eq!(restored.digest(), digest);
        assert!(restored.content.as_ref().unwrap().rules().legacy_a1_scouting());
        let replay = Replay::decode(&recorder.finish().encode()).unwrap();
        assert_eq!(replay.recording_format, PRE_A1_SCOUT_FORMAT);
        let mut played = replay.play(modern).unwrap();
        assert_eq!(played.digest(), digest);
        for _ in 0..80 {
            assert_eq!(restored.step(&[]).view.digest, played.step(&[]).view.digest);
        }
    }
}
