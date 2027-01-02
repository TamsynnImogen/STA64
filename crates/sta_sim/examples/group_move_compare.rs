//! A comparison, not a test: what a player gets from a multi-ship move today (one order per ship, each with the
//! offset it has from the selection's centre kept: `target + (ship - centre)`) against one multi-craft order
//! (`Order::Move` / `Order::MoveWarp` with all the ships, so the sim's group record places them). Authored content
//! only: `fake::db()` with and without `fake::formations()`.
//!
//! Run: `cargo run -p sta_sim --example group_move_compare`. The numbers are measuring output, in floats on purpose (it
//! decides nothing in the sim).
#![allow(clippy::disallowed_methods)]
use std::sync::Arc;

use sta_content::{ContentDb, MapDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};

fn fx(n: i32) -> Fixed {
    Fixed::from_int(n)
}

fn v(x: f32, z: f32) -> Vec3 {
    Vec3 { x: Fixed::from_f64(x as f64), y: Fixed::ZERO, z: Fixed::from_f64(z as f64) }
}

fn seat(id: u8) -> PlayerSetup {
    PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human }
}

/// `fake::db()` with warp speeds on the two craft (the cruiser 140 and the frigate 200 at impulse), and the authored
/// formations when asked.
fn content(formations: bool) -> Arc<ContentDb> {
    let base = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(sta_content::Profile::Native).features(sta_content::Profile::Native.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        match u.raw.name.as_str() {
            "fx_cruiser" => u.movement.warp_speed = fx(420),
            "fx_frigate" => u.movement.warp_speed = fx(600),
            _ => {}
        }
        b = b.unit(u);
    }
    let mut db = b.build().expect("builds");
    if formations {
        db = db.with_formations(sta_content::fake::formations());
    }
    Arc::new(db)
}

struct Ship {
    def: &'static str,
    at: (f32, f32),
}

fn cruisers(points: &[(f32, f32)]) -> Vec<Ship> {
    points.iter().map(|&at| Ship { def: "fx_cruiser", at }).collect()
}

fn scenarios() -> Vec<(&'static str, Vec<Ship>, (f32, f32))> {
    let block = |cx: f32, cz: f32, n: usize| -> Vec<(f32, f32)> { (0..n).map(|i| (cx + (i % 3) as f32 * 80.0 - 80.0, cz + (i / 3) as f32 * 80.0)).collect() };
    let mut two = block(-1500.0, 0.0, 3);
    two.extend(block(1500.0, 0.0, 3));
    let abreast: Vec<(f32, f32)> = (0..8).map(|i| (-700.0 + i as f32 * 200.0, 0.0)).collect();
    let column: Vec<(f32, f32)> = (0..8).map(|i| (0.0, -700.0 + i as f32 * 200.0)).collect();
    let mixed: Vec<Ship> = block(0.0, 0.0, 6).into_iter().enumerate().map(|(i, at)| Ship { def: if i % 2 == 0 { "fx_cruiser" } else { "fx_frigate" }, at }).collect();
    vec![
        ("tight bunch of 6", cruisers(&block(0.0, 0.0, 6)), (0.0, 3000.0)),
        ("two bunches 3000 apart", cruisers(&two), (0.0, 3000.0)),
        ("line abreast of 8 (across the way)", cruisers(&abreast), (0.0, 3000.0)),
        ("column of 8 (along the way)", cruisers(&column), (0.0, 4000.0)),
        ("mixed speeds (3 cruisers, 3 frigates)", mixed, (0.0, 3000.0)),
    ]
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    PerShip,
    OneOrder,
}

struct Result {
    start: Vec<(f32, f32)>,
    end: Vec<(f32, f32)>,
    paths: Vec<Vec<(f32, f32)>>,
    idle_at: Vec<Option<u32>>,
    groups: usize,
}

fn xz(p: Vec3) -> (f32, f32) {
    (p.x.to_f32(), p.z.to_f32())
}

fn run(db: &Arc<ContentDb>, ships: &[Ship], target: (f32, f32), way: Way, warp: bool) -> Result {
    let mut sim = Sim::from_setup(&GameSetup { seed: 11, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default() });
    let ids: Vec<EntityId> = ships
        .iter()
        .map(|s| {
            let key = db.key(s.def).unwrap();
            sim.spawn_def(key, PlayerId(0), v(s.at.0, s.at.1), (Fixed::ZERO, Fixed::ONE)).unwrap()
        })
        .collect();
    let start: Vec<(f32, f32)> = ids.iter().map(|&id| xz(sim.unit(id).unwrap().pos)).collect();
    let centre = (start.iter().map(|p| p.0).sum::<f32>() / start.len() as f32, start.iter().map(|p| p.1).sum::<f32>() / start.len() as f32);
    let order = |units: Vec<EntityId>, to: Vec3| if warp { Order::MoveWarp { units, to, queue: false, mode: None } } else { Order::Move { units, to, queue: false, mode: None } };
    let cmds: Vec<Command> = match way {
        Way::PerShip => ids
            .iter()
            .zip(&start)
            .enumerate()
            .map(|(i, (&id, p))| Command { player: PlayerId(0), seq: i as u32, kind: CommandKind::Order(order(vec![id], v(target.0 + (p.0 - centre.0), target.1 + (p.1 - centre.1)))) })
            .collect(),
        Way::OneOrder => vec![Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order(ids.clone(), v(target.0, target.1))) }],
    };
    sim.step(&cmds);
    let mut paths: Vec<Vec<(f32, f32)>> = ids.iter().map(|&id| vec![xz(sim.unit(id).unwrap().pos)]).collect();
    let mut idle_at = vec![None; ids.len()];
    let groups = sim.groups().len();
    for tick in 1..6000u32 {
        sim.step(&[]);
        for (i, &id) in ids.iter().enumerate() {
            let u = sim.unit(id).unwrap();
            paths[i].push(xz(u.pos));
            if idle_at[i].is_none() && u.target.is_none() {
                idle_at[i] = Some(tick);
            }
        }
        if idle_at.iter().all(Option::is_some) {
            break;
        }
    }
    let end = paths.iter().map(|p| *p.last().unwrap()).collect();
    Result { start, end, paths, idle_at, groups }
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn centroid(p: &[(f32, f32)]) -> (f32, f32) {
    (p.iter().map(|q| q.0).sum::<f32>() / p.len() as f32, p.iter().map(|q| q.1).sum::<f32>() / p.len() as f32)
}

fn min_pair(p: &[(f32, f32)]) -> f32 {
    let mut m = f32::MAX;
    for i in 0..p.len() {
        for j in i + 1..p.len() {
            m = m.min(dist(p[i], p[j]));
        }
    }
    m
}

fn cross(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> f32 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

/// Whether two ships' paths cross: segments of their tracks (every fifth tick) intersect while the ships are at different
/// moments; a crossing is where the two tracks intersect, wherever in time.
fn crossings(paths: &[Vec<(f32, f32)>]) -> usize {
    let thin: Vec<Vec<(f32, f32)>> = paths.iter().map(|p| p.iter().step_by(5).copied().collect()).collect();
    let mut n = 0;
    for i in 0..thin.len() {
        for j in i + 1..thin.len() {
            let hit = thin[i].windows(2).any(|a| thin[j].windows(2).any(|b| cross(a[0], a[1], b[0]) * cross(a[0], a[1], b[1]) < 0.0 && cross(b[0], b[1], a[0]) * cross(b[0], b[1], a[1]) < 0.0));
            n += usize::from(hit);
        }
    }
    n
}

/// The smallest distance any two ships come to during the run.
fn closest_run(paths: &[Vec<(f32, f32)>]) -> f32 {
    let len = paths.iter().map(Vec::len).min().unwrap();
    (0..len).map(|t| min_pair(&paths.iter().map(|p| p[t]).collect::<Vec<_>>())).fold(f32::MAX, f32::min)
}

fn report(label: &str, r: &Result, target: (f32, f32)) {
    let (c0, c1) = (centroid(&r.start), centroid(&r.end));
    // How far the final layout is from the layout the ships started in (centre-relative, same ship): 0 = kept.
    let shape: f32 = (r.start.iter().zip(&r.end).map(|(s, e)| dist((s.0 - c0.0, s.1 - c0.1), (e.0 - c1.0, e.1 - c1.1)).powi(2)).sum::<f32>() / r.start.len() as f32).sqrt();
    let spread: f32 = (r.end.iter().map(|e| dist(*e, c1).powi(2)).sum::<f32>() / r.end.len() as f32).sqrt();
    let moved: f32 = r.start.iter().zip(&r.end).map(|(s, e)| dist(*s, *e)).sum::<f32>() / r.start.len() as f32;
    let idle: Vec<u32> = r.idle_at.iter().map(|t| t.unwrap_or(6000)).collect();
    println!(
        "  {label:<10} groups {:>1} | end: centre off target {:>6.0}, smallest gap {:>5.0}, spread {:>5.0}, layout change {:>5.0} | way: crossing pairs {:>2}, closest {:>5.0} | time: first {:>5.1} s, last {:>5.1} s | path/ship {:>5.0}",
        r.groups,
        dist(c1, target),
        min_pair(&r.end),
        spread,
        shape,
        crossings(&r.paths),
        closest_run(&r.paths),
        *idle.iter().min().unwrap() as f32 / 30.0,
        *idle.iter().max().unwrap() as f32 / 30.0,
        moved
    );
}

fn main() {
    for formations in [true, false] {
        let db = content(formations);
        println!("=== content {} ===", if formations { "with formation files (authored line of five, box of four; built-in sheet beyond)" } else { "without formation files (SIM-02 fallback)" });
        for warp in [false, true] {
            println!("--- {} ---", if warp { "warp move" } else { "plain move" });
            for (name, ships, target) in scenarios() {
                println!("{name}, to ({:.0}, {:.0})", target.0, target.1);
                for (label, way) in [("per ship", Way::PerShip), ("one order", Way::OneOrder)] {
                    let r = run(&db, &ships, target, way, warp);
                    report(label, &r, target);
                }
            }
        }
    }
}
