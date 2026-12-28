//! Measure a whole simulation tick with groups of twelve crossing sixty round asteroid fields.
//! Run in release mode with craft count and tick count, e.g. `group_tick_cost 240 1200`.
#![allow(clippy::disallowed_methods)] // This measurement harness times Sim::step from outside the simulation.
use sta_content::{ContentDb, MapDef, Profile, Region, RegionKind, RegionShape};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, MoveMode, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};
use std::sync::Arc;
use std::time::Instant;

fn position(x: i32, z: i32) -> Vec3 {
    Vec3 {
        x: Fixed::from_int(x),
        y: Fixed::ZERO,
        z: Fixed::from_int(z),
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let count: usize = args.next().unwrap_or_else(|| "240".into()).parse().unwrap();
    let ticks: usize = args
        .next()
        .unwrap_or_else(|| "1200".into())
        .parse()
        .unwrap();
    assert!(count > 0 && ticks > 0);
    let fake = sta_content::fake::db();
    let mut builder = ContentDb::builder()
        .profile(Profile::Sta2Classic)
        .features(Profile::Sta2Classic.features());
    for weapon in fake.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    for unit in fake.units() {
        let mut unit = unit.clone();
        unit.radius = Fixed::from_int(if unit.odf == "fx_cruiser" { 45 } else { 35 });
        builder = builder.unit(unit);
    }
    let db = Arc::new(builder.build().unwrap());
    let mut map = MapDef::empty();
    map.bounds = (position(-14000, -14000), position(14000, 14000));
    for row in 0..10 {
        for col in 0..6 {
            let centre = position(-2500 + col * 1000, -6300 + row * 1400 + col % 2 * 360);
            map.regions.push(Region {
                kind: RegionKind::AsteroidField,
                odf: "fx_asteroids".into(),
                shape: RegionShape::Sphere {
                    centre,
                    radius: Fixed::from_int(300),
                },
            });
        }
    }
    let player = PlayerId(1);
    let setup = GameSetup {
        seed: 17,
        map: Arc::new(map),
        content: db.clone(),
        players: vec![PlayerSetup {
            id: player,
            team: TeamId(1),
            race: "fx".into(),
            control: Control::Human,
        }],
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let mut commands = Vec::new();
    let mut waiting = Vec::with_capacity(count);
    for group in 0..count.div_ceil(12) {
        let lane = -6200 + group as i32 % 20 * 640;
        let x = -5600 - group as i32 / 20 * 800;
        let mut units = Vec::new();
        for member in 0..(count - group * 12).min(12) {
            let at = position(x - member as i32 % 4 * 130, lane + member as i32 / 4 * 130);
            let key = db
                .key(if member % 2 == 0 {
                    "fx_cruiser"
                } else {
                    "fx_frigate"
                })
                .unwrap();
            let id = sim
                .spawn_def(key, player, at, (Fixed::ONE, Fixed::ZERO))
                .unwrap();
            units.push(id);
            waiting.push((id, at));
        }
        commands.push(Command {
            player,
            seq: group as u32,
            kind: CommandKind::Order(Order::Move {
                units,
                to: position(-x, lane),
                queue: false,
                mode: Some(MoveMode::Group),
            }),
        });
    }
    let mut elapsed = Vec::with_capacity(ticks);
    let mut first_move = None;
    let mut last_move = None;
    for tick in 0..ticks {
        let start = Instant::now();
        sim.step(if tick == 0 { &commands } else { &[] });
        elapsed.push(start.elapsed().as_secs_f64() * 1000.0);
        // Outside the measured step. A queued order alone does not establish movement.
        let previous = waiting.len();
        waiting.retain(|&(id, start)| sim.unit(id).expect("ordered craft").pos == start);
        if waiting.len() < previous {
            first_move.get_or_insert(tick + 1);
            last_move = Some(tick + 1);
        }
        if tick == 0 && count > 1 {
            assert!(!sim.groups().is_empty());
            assert!(
                sim.groups()
                    .iter()
                    .all(|group| group.mode == MoveMode::Group)
            );
        }
    }
    let first = elapsed[0];
    elapsed.sort_by(f64::total_cmp);
    let (grids, searches) = sim.navigation_build_counts();
    println!(
        "ships={count} ticks={ticks} mean_ms={:.3} median_ms={:.3} p95_ms={:.3} max_ms={:.3} first_ms={first:.3} grids={grids} searches={searches} digest={:016x}",
        elapsed.iter().sum::<f64>() / ticks as f64,
        elapsed[(ticks - 1) / 2],
        elapsed[(95 * ticks).div_ceil(100) - 1],
        elapsed[ticks - 1],
        sim.digest()
    );
    println!(
        "moved={}/{} first_motion_tick={first_move:?} last_observed_motion_tick={last_move:?}",
        count - waiting.len(),
        count
    );
    assert!(
        grids > 0 && searches > 0,
        "workload must exercise the planner"
    );
}
