//! Armada II's stock random-map arithmetic, read from the executable. Map
//! assembly stays separate from the simulation. Geometry uses the mounted
//! class radii and checks its placed objects directly.
//! The Gaussian samples come from the player's executable at runtime.

use sha2::{Digest, Sha256};
use sta_bzn::{A2ObjectReferences, Map, MapObject, MapPath};

use super::{ASTEROID_FIELD, BELTS, BLACK_HOLE, Classes, LATINUM, MAP_HEIGHT, MOON, MOON_INFINITE, NEBULAE, NEBULA_KINDS, PAIR_TRIES, PLANETS, PLACE_TRIES, RESOURCES, START_PLANET, Sequence, WORMHOLE, ANOMALIES, assemble};

const START_MARGIN: f32 = 200.0;
const PLACEMENT_MARGIN: f32 = START_MARGIN + 1000.0;
const FOOTPRINT_MARGIN: f32 = 100.0;
const FRACTION: f64 = 0.00001_f32 as f64;

type Point = [f32; 3];

/// The authenticated stock samples for the belt wander, independent of the
/// integer stream. No executable code is loaded.
pub struct Gaussian([f32; 256]);

impl Gaussian {
    /// Import the data table from an installed Armada II 1.1 executable. The
    /// CD and GOG builds we checked carry the same read-only data table.
    pub fn from_executable(bytes: &[u8]) -> Option<Self> {
        // The sample table is a file-relative slice of the known read-only section.
        const TABLE_OFFSET: usize = 0xeec4;
        const TABLE_DIGEST: [u8; 32] = [
            0x58, 0xda, 0xc3, 0x94, 0x04, 0xb9, 0x07, 0xbf, 0x70, 0x42, 0xc2, 0x73, 0x12, 0x65, 0x31, 0xfc,
            0x33, 0x78, 0xcd, 0xdd, 0xc7, 0x1d, 0x03, 0xb3, 0xf1, 0xc4, 0x64, 0xc2, 0xe9, 0xdd, 0xb0, 0x99,
        ];
        if bytes.get(..2)? != b"MZ" { return None; }
        let word = |data: &[u8], offset: usize| data.get(offset..offset + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
        let dword = |data: &[u8], offset: usize| data.get(offset..offset + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let headers = bytes.get(dword(bytes, 60)? as usize..)?;
        if headers.get(..4)? != b"PE\0\0" || word(headers, 4)? != 0x014c || word(headers, 24)? != 0x010b {
            return None;
        }
        let sections = headers.get(24 + usize::from(word(headers, 20)?)..)?;
        let read_only = sections.chunks_exact(40).take(usize::from(word(headers, 6)?))
            .find(|section| section.get(..8) == Some(b".rdata\0\0"))?;
        let size = dword(read_only, 16)? as usize;
        let start = dword(read_only, 20)? as usize;
        let data = bytes.get(start..)?.get(..size)?.get(TABLE_OFFSET..TABLE_OFFSET + 1024)?;
        if Sha256::digest(data).as_slice() != TABLE_DIGEST { return None; }
        let samples = std::array::from_fn(|i| f32::from_bits(dword(data, 4 * i).expect("validated table length")));
        Some(Self(samples))
    }
}

struct Random<'a> {
    integer: Sequence,
    gaussian: &'a Gaussian,
    gaussian_at: u32,
}

impl<'a> Random<'a> {
    fn new(seed: u32, gaussian: &'a Gaussian) -> Self {
        Self { integer: Sequence::new(seed), gaussian, gaussian_at: ((seed as i32) % 256) as u32 }
    }

    fn below(&mut self, bound: u32) -> u32 {
        self.integer.below(bound)
    }

    fn count(&mut self, (lo, hi): (u32, u32)) -> u32 {
        lo + self.below(hi - lo + 1)
    }

    /// Store only where the original stored a single-precision coordinate.
    fn scaled(&mut self, scale: f32) -> f64 {
        f64::from(self.below(100_001)) * f64::from(scale) * FRACTION
    }

    fn normal(&mut self) -> f64 {
        if self.gaussian_at >= 256 { self.gaussian_at = 0; }
        let sample = self.gaussian.0[self.gaussian_at as usize];
        self.gaussian_at += 1;
        f64::from(sample)
    }
}

#[derive(Clone, Copy)]
struct Start {
    position: Point,
    camera: Point,
}

fn starts(extent: f32, count: usize, random: &mut Random<'_>) -> Vec<Start> {
    let mid = extent * 0.5;
    let min = START_MARGIN;
    let max = (f64::from(extent) - f64::from(START_MARGIN)) as f32;
    let mut positions = vec![
        [min, 0.0, min], [min, 0.0, max], [max, 0.0, min], [max, 0.0, max],
        [mid, 0.0, max], [mid, 0.0, min], [max, 0.0, mid], [min, 0.0, mid],
    ];
    while positions.len() > count {
        let drop = random.below(positions.len() as u32) as usize;
        positions.remove(drop);
    }
    let camera = |v: f32| {
        if v == mid { mid } else if v < mid { add(v, 100.0) } else { add(v, -100.0) }
    };
    positions.into_iter().map(|position| {
        let [x, y, z] = position;
        Start { position, camera: [camera(x), y, camera(z)] }
    }).collect()
}

fn distance_squared(a: Point, b: Point) -> f64 {
    let [x, y, z] = std::array::from_fn(|i| f64::from(a[i]) - f64::from(b[i]));
    x * x + y * y + z * z
}

fn add(value: f32, offset: f64) -> f32 {
    (f64::from(value) + offset) as f32
}

struct Generator<'a> {
    random: Random<'a>,
    classes: &'a mut dyn Classes,
    extent: f32,
    starts: Vec<Start>,
    occupied: Vec<(Point, f32, bool)>,
    objects: Vec<MapObject>,
    paths: Vec<MapPath>,
    legacy: bool,
}

impl Generator<'_> {
    fn add(&mut self, odf: &str, position: Point) {
        let radius = self.classes.radius_float(odf);
        // The stock nebula kinds in this generator and latinum fields pass the
        // native station-placement filter. The sphere test runs independently.
        let blocks_footprint = odf != LATINUM && !odf.starts_with("mnebula");
        self.occupied.push((position, radius, blocks_footprint));
        let entity_id = self.objects.len() as i32 + 1;
        let [x, y, z] = position;
        self.objects.push(MapObject {
            odf: odf.to_owned(), entity_id, label: format!("{odf}{entity_id}"),
            initial_position: Some(position),
            transform: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, x, y, z],
            ..MapObject::default()
        });
    }

    fn add_stack(&mut self, odf: &str, point: Point, half_spacing: f32) {
        if self.legacy {
            self.add(odf, point);
            return;
        }
        let [x, _, z] = point;
        let spacing = 2.0 * half_spacing;
        if !spacing.is_finite() || spacing <= 0.0 {
            return;
        }
        let mut y = MAP_HEIGHT * 0.5 - half_spacing;
        for _ in 0..(MAP_HEIGHT / spacing) as u32 {
            self.add(odf, [x, y, z]);
            y -= spacing;
        }
    }

    fn footprint_clear(&self, [x, _, z]: Point, radius: f32) -> bool {
        let lo = FOOTPRINT_MARGIN + radius;
        let hi = self.extent - FOOTPRINT_MARGIN - radius;
        lo < x && x < hi && lo < z && z < hi
            && !self.occupied.iter().any(|&([ox, _, oz], other, blocks)| {
                let gap = radius + other;
                blocks && (x - ox).abs() < gap && (z - oz).abs() < gap
            })
    }

    fn place(&mut self, odf: &str, clearance: f32) -> Option<Point> {
        let radius = self.classes.radius_float(odf);
        let edge = f64::from(PLACEMENT_MARGIN);
        let width = ((f64::from(self.extent) - edge).trunc() - edge) as f32;
        let object_gap = f64::from(clearance.max(radius)) + 300.0;
        let start_gap = f64::from(clearance.max(2000.0)) + f64::from(radius);
        for attempt in 1..=PLACE_TRIES {
            let x = (self.random.scaled(width) + edge) as f32;
            let z = (self.random.scaled(width) + edge) as f32;
            let y = (self.random.scaled(200.0) - 100.0) as f32;
            // The original makes one more draw after the last test.
            if attempt == PLACE_TRIES { break; }
            let pos = [x, y, z];
            if !self.legacy && !self.footprint_clear(pos, radius) {
                continue;
            }
            if self.occupied.iter().any(|&(other, other_radius, _)| {
                let distance = distance_squared(other, pos).sqrt() as f32;
                f64::from(distance) < object_gap + f64::from(other_radius)
            }) {
                continue;
            }
            if self.starts.iter().any(|start| distance_squared(start.position, pos) < start_gap * start_gap) {
                continue;
            }
            return Some(pos);
        }
        None
    }

    fn spawn(&mut self, odf: &str, clearance: f32) {
        if let Some(point) = self.place(odf, clearance) { self.add(odf, point); }
    }

    fn start_objects(&mut self) {
        let mid = self.extent * 0.5;
        let toward = |p: f32, distance: f64, at_middle: f64| {
            let offset = if p == mid { at_middle } else if p < mid { distance } else { -distance };
            add(p, offset)
        };
        for (i, start) in self.starts.clone().into_iter().enumerate() {
            let [x, _, z] = start.position;
            self.paths.push(MapPath { label: format!("Camera_{}", i + 1), points: vec![start.camera], ..MapPath::default() });
            self.add(MOON, [toward(x, 1000.0, -500.0), 0.0, toward(z, 1000.0, -500.0)]);
            self.add(LATINUM, [toward(x, 1000.0, 500.0), 0.0, toward(z, 500.0, 500.0)]);
            self.add(START_PLANET, [toward(x, 1400.0, 0.0), 0.0, toward(z, 1400.0, 0.0)]);
        }
    }

    fn resources(&mut self) {
        for _ in 0..self.random.count(RESOURCES) {
            let kind = self.random.scaled(1.0);
            let planet = f64::from(0.35_f32);
            if kind < planet {
                let odf = PLANETS[self.random.below(PLANETS.len() as u32) as usize];
                let clearance = self.classes.radius_float(odf) * 5.0;
                self.spawn(odf, clearance);
            } else if kind < planet + f64::from(0.30_f32) {
                self.spawn(LATINUM, 1000.0);
            } else {
                let odf = if self.random.scaled(1.0) < f64::from(0.20_f32) { MOON_INFINITE } else { MOON };
                self.spawn(odf, 1000.0);
            }
        }
    }

    fn anomalies(&mut self) {
        for _ in 0..self.random.count(ANOMALIES) {
            if self.random.scaled(1.0) < f64::from(0.10_f32) {
                self.spawn(BLACK_HOLE, 1000.0);
                continue;
            }
            let Some(first) = self.place(WORMHOLE, 300.0) else { continue; };
            let mut attempts = 0;
            loop {
                if self.legacy && attempts == PAIR_TRIES { break; }
                attempts += 1;
                let Some(second) = self.place(WORMHOLE, 300.0) else { break; };
                if distance_squared(first, second) < 250_000.0 { continue; }
                let at = self.objects.len();
                self.add(WORMHOLE, first);
                self.add(WORMHOLE, second);
                let a = at as u32 + 1;
                let b = a + 1;
                self.objects[at].a2_references = Some(A2ObjectReferences { object: a, payload: Some(b) });
                self.objects[at + 1].a2_references = Some(A2ObjectReferences { object: b, payload: Some(a) });
                break;
            }
        }
    }

    fn belts(&mut self) {
        for i in 0..self.random.count(BELTS) {
            let Some(mut point) = self.place(ASTEROID_FIELD, 900.0) else { continue; };
            let long = if self.random.below(2) == 0 { 2 } else { 0 };
            let across = 2 - long;
            let count = self.random.count((6, 10));
            let direction = if point[long] < self.extent * 0.5 { 1.0 } else { -1.0 };
            let mut points = Vec::with_capacity(count as usize);
            let spacing = if self.legacy { 0.0 } else { self.classes.asteroid_field_radius(ASTEROID_FIELD) * 0.65 };
            self.add_stack(ASTEROID_FIELD, point, spacing);
            for _ in 0..count {
                points.push(point);
                point[long] = add(point[long], f64::from(self.random.below(300)) * direction);
                point[across] = add(point[across], self.random.normal() * 300.0);
                self.add_stack(ASTEROID_FIELD, point, spacing);
            }
            if !self.legacy { points.reverse(); }
            self.paths.push(MapPath { label: format!("Asteroid {i}"), points, path_type: 3, ..MapPath::default() });
        }
    }

    fn nebulae(&mut self) {
        for i in 0..self.random.count(NEBULAE) {
            let radius = (500 + self.random.below(300)) as f32;
            let kind = self.random.count((NEBULA_KINDS.start, NEBULA_KINDS.end - 1));
            let odf = format!("mnebula{kind}");
            let Some(origin) = self.place(&odf, radius) else { continue; };
            let [x, y, z] = origin;
            let mut points = vec![[x + radius, y, z], [x, y, z + radius], [x - radius, y, z], [x, y, z - radius]];
            let (left, right, top, bottom) = (points[2][0], points[0][0], points[3][2], points[1][2]);
            if !self.legacy { points.reverse(); }
            self.paths.push(MapPath { label: format!("Nebula {i}"), points, path_type: 4, nebula_type: kind as i32, ..MapPath::default() });
            let large = self.classes.large_nebula(&odf);
            let spacing = if large { 500.0 } else { 160.0 };
            let jitter = (f64::from(spacing) * f64::from(1.0_f32 / 3.0)) as f32;
            let centre = f64::from(jitter * 0.5);
            let rows = ((f64::from(bottom) - f64::from(top)) / f64::from(spacing)) as usize;
            let columns = ((f64::from(right) - f64::from(left)) / f64::from(spacing)) as usize;
            let mut row_at = top + spacing * 0.5;
            let mut column_at = left + spacing * 0.5;
            for _ in 0..rows {
                for _ in 0..columns {
                    let distance = (f64::from(column_at) - f64::from(x)).abs() + (f64::from(row_at) - f64::from(z)).abs();
                    if distance <= f64::from(radius) {
                        let px = (self.random.scaled(jitter) + f64::from(column_at) - centre) as f32;
                        let pz = (self.random.scaled(jitter) + f64::from(row_at) - centre) as f32;
                        self.add(&odf, [px, 0.0, pz]);
                    }
                    column_at += spacing;
                }
                column_at = left;
                row_at += spacing;
            }
            self.add_stack(&odf, origin, if large { 249.0 } else { 80.0 });
        }
    }
}

/// Generate stock geometry from the original game's independent random streams.
pub fn generate(seed: u32, players: u8, classes: &mut dyn Classes, gaussian: &Gaussian) -> Map {
    generate_map(seed, players, classes, gaussian, false)
}

/// Re-create seed maps saved by earlier clients with the first stock generator.
pub fn generate_legacy(seed: u32, players: u8, classes: &mut dyn Classes, gaussian: &Gaussian) -> Map {
    generate_map(seed, players, classes, gaussian, true)
}

fn generate_map(seed: u32, players: u8, classes: &mut dyn Classes, gaussian: &Gaussian, legacy: bool) -> Map {
    let required = u32::from(players.clamp(1, 8));
    let mut random = Random::new(seed, gaussian);
    let extent = (random.scaled(5000.0) + 10_000.0) as f32;
    let count = random.count((required, 8));
    let starts = starts(extent, count as usize, &mut random);
    let mut generator = Generator { random, classes, extent, starts, occupied: Vec::new(), objects: Vec::new(), paths: Vec::new(), legacy };
    generator.start_objects();
    generator.resources();
    generator.anomalies();
    generator.belts();
    generator.nebulae();
    assemble(seed, "normal", extent, generator.starts.into_iter().map(|start| start.position).collect(), generator.objects, generator.paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gaussian_cursor_is_separate_from_the_integer_stream() {
        let table = Gaussian(std::array::from_fn(|i| i as f32));
        let mut random = Random::new(255, &table);
        let mut integers = Sequence::new(255);
        assert_eq!(random.normal(), 255.0);
        assert_eq!(random.below(100_001), integers.below(100_001));
        assert_eq!(random.normal(), 0.0);
        assert_eq!(random.normal(), 1.0);
        assert_eq!(random.below(256), integers.below(256));
        assert_eq!(Random::new(u32::MAX, &table).normal(), 0.0);
        assert_eq!(Random::new(0, &table).below(256), Sequence::new(1).below(256));
    }

    #[test]
    fn malformed_executables_do_not_supply_random_samples() {
        assert!(Gaussian::from_executable(b"MZ").is_none());
        let mut bad = [0_u8; 64];
        bad[..2].copy_from_slice(b"MZ");
        bad[60..].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Gaussian::from_executable(&bad).is_none());
    }

    #[test]
    fn stock_generation_is_deterministic_with_fractional_geometry_and_linked_gates() {
        let table = Gaussian([0.5; 256]);
        let make = |seed| generate(seed, 2, &mut super::super::StockSizes, &table);
        let map = make(4);
        assert_eq!(map, make(4));
        assert_ne!(map, make(5));
        assert!(map.size[0].fract() != 0.0);
        let count = map.start_count as usize;
        assert!((2..=8).contains(&count));
        assert_eq!(map.paths.iter().filter(|path| path.label.starts_with("Camera_")).count(), count);
        for group in map.objects[..3 * count].chunks_exact(3) {
            assert_eq!(group.iter().map(|object| object.odf.as_str()).collect::<Vec<_>>(), [MOON, LATINUM, START_PLANET]);
        }
        let gates = map.objects.iter().filter(|object| object.odf == WORMHOLE).collect::<Vec<_>>();
        assert!(!gates.is_empty());
        for object in gates {
            let link = object.a2_references.unwrap();
            let partner = &map.objects[link.payload.unwrap() as usize - 1];
            assert_eq!(partner.a2_references.unwrap().payload, Some(link.object));
        }
        let restored = sta_bzn::parse(&sta_bzn::write::write(&map).unwrap()).unwrap();
        assert_eq!(restored.size, map.size);
        assert_eq!(restored.start_locs, map.start_locs);
        assert_eq!(restored.paths, map.paths);
    }

    #[test]
    fn stock_belts_store_the_path_in_front_insert_order_and_stack_each_point() {
        let table = Gaussian([0.5; 256]);
        let generate = |legacy| {
            let mut sizes = super::super::StockSizes;
            let mut generator = Generator {
                random: Random::new(4, &table), classes: &mut sizes, extent: 12_000.0,
                starts: Vec::new(), occupied: Vec::new(), objects: Vec::new(), paths: Vec::new(), legacy,
            };
            generator.belts();
            (generator.objects, generator.paths)
        };
        let (older_objects, older_paths) = generate(true);
        let (objects, paths) = generate(false);
        let stack = &objects[..9];
        let older_first = older_objects[0].initial_position.unwrap();
        assert_eq!(stack.iter().map(|o| o.initial_position.unwrap()[1]).collect::<Vec<_>>(),
            [1120.0, 860.0, 600.0, 340.0, 80.0, -180.0, -440.0, -700.0, -960.0]);
        assert!(stack.iter().all(|o| {
            let now = o.initial_position.unwrap();
            now[0] == older_first[0] && now[2] == older_first[2]
        }));
        assert_eq!(paths[0].points.iter().copied().rev().collect::<Vec<_>>(), older_paths[0].points);
    }

    #[test]
    fn stock_placement_rejects_overlapping_footprints_and_honours_the_map_edge() {
        let table = Gaussian([0.5; 256]);
        let mut sizes = super::super::StockSizes;
        let mut generator = Generator {
            random: Random::new(4, &table), classes: &mut sizes, extent: 12_000.0,
            starts: Vec::new(), occupied: Vec::new(), objects: Vec::new(), paths: Vec::new(), legacy: false,
        };
        let origin = [6000.0, 0.0, 6000.0];
        let diagonal = [6900.0, 0.0, 6900.0];
        generator.occupied.push((origin, 500.0, true));
        assert!(!generator.footprint_clear(diagonal, 500.0));
        generator.occupied[0].2 = false;
        assert!(generator.footprint_clear(diagonal, 500.0));
        assert!(!generator.footprint_clear([600.0, 0.0, 5000.0], 500.0));
        assert!(generator.footprint_clear([601.0, 0.0, 5000.0], 500.0));
    }
}
