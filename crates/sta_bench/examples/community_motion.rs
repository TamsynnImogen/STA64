use sta_bench::pair::install_config;
use sta_content::MapDef;
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{AttackMode, AutonomyKind, AutonomyLevel, Command, CommandKind, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};
use std::{env, path::Path, sync::Arc};

fn pos(x: i32, z: i32) -> Vec3 {
    Vec3 {
        x: Fixed::from_int(x),
        y: Fixed::ZERO,
        z: Fixed::from_int(z),
    }
}
fn main() {
    let args: Vec<_> = env::args().collect();
    let cfg = install_config(
        Path::new(&args[1]),
        (args[2] != "-").then_some(args[2].as_str()),
        &[],
    )
    .unwrap();
    let db = &cfg.content;
    let gunship = db.key(&args[3]).unwrap();
    let target_type = db.key(&args[4]).unwrap();
    let def = db.unit(gunship).unwrap();
    let players = [1, 2]
        .into_iter()
        .map(|n| PlayerSetup {
            id: PlayerId(n),
            team: TeamId(n),
            race: def.race.clone(),
            control: Control::Human,
        })
        .collect();
    let map = MapDef::empty();
    let setup = GameSetup {
        seed: 7,
        content: db.clone(),
        map: Arc::new(map),
        players,
        options: GameOptions::default(),
    };
    println!("order,mode,autonomy,mobile,tick,x,z,target_x,target_z,fires,rejects");
    for search in [false, true] {
        for mode in [
            None,
            Some(AttackMode::FlyBy),
            Some(AttackMode::Circle),
            Some(AttackMode::Cloverleaf),
        ] {
            for level in [
                AutonomyLevel::Low,
                AutonomyLevel::Medium,
                AutonomyLevel::High,
            ] {
                for mobile in [false, true] {
                    let mut sim = Sim::from_setup(&setup);
                    let heading = (Fixed::ZERO, Fixed::ONE);
                    let actor = sim
                        .spawn_def(gunship, PlayerId(1), pos(2000, 2000), heading)
                        .unwrap();
                    let target = sim
                        .spawn_def(target_type, PlayerId(2), pos(2050, 2190), heading)
                        .unwrap();
                    let mut units = vec![actor];
                    if let Some(wing) = args.get(5) {
                        units.push(
                            sim.spawn_def(
                                db.key(wing).unwrap(),
                                PlayerId(1),
                                pos(1940, 2000),
                                heading,
                            )
                            .unwrap(),
                        );
                    }
                    let command = |owner, seq, order| Command {
                        player: PlayerId(owner),
                        seq,
                        kind: CommandKind::Order(order),
                    };
                    let mut commands = vec![command(
                        1,
                        1,
                        Order::Autonomy {
                            units: units.clone(),
                            kind: AutonomyKind::Movement,
                            level,
                        },
                    )];
                    if let Some(mode) = mode {
                        commands.push(command(
                            1,
                            2,
                            Order::AttackMode {
                                units: units.clone(),
                                mode,
                            },
                        ));
                    }
                    commands.push(command(
                        1,
                        3,
                        if search {
                            Order::SearchAndDestroy { units }
                        } else {
                            Order::Attack { units, target }
                        },
                    ));
                    if mobile {
                        commands.push(command(
                            2,
                            1,
                            Order::Move {
                                units: vec![target],
                                to: pos(2080, 2700),
                                queue: false,
                                mode: None,
                            },
                        ));
                    }
                    let mut fires = 0;
                    let mut rejects = 0;
                    for t in 0..211 {
                        let out = sim.step(if t == 0 { &commands } else { &[] });
                        for e in &out.events {
                            match e {
                                SimEvent::Fired { shooter, .. } if *shooter == actor => fires += 1,
                                SimEvent::Rejected { .. } => rejects += 1,
                                _ => {}
                            }
                        }
                        if t % 15 == 0 {
                            let Some(u) = sim.unit(actor) else { break };
                            let Some(v) = sim.unit(target) else { break };
                            println!(
                                "{},{mode:?},{level:?},{mobile},{t},{},{},{},{},{fires},{rejects}",
                                if search { "search" } else { "attack" },
                                u.pos.x.to_f32(),
                                u.pos.z.to_f32(),
                                v.pos.x.to_f32(),
                                v.pos.z.to_f32()
                            );
                        }
                    }
                }
            }
        }
    }
}
