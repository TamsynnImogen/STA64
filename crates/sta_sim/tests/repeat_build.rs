use std::sync::Arc;

use sta_content::{
    A1SpecialDef, A1SpecialKind, ContentDb, DefRef, Hardpoint, MapDef, MapObject, Profile,
    TechTree, UnitDef, WeaponDef, WeaponKind,
};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order, Target, TeamOp};
use sta_sim::replay::{Recorder, Replay};
use sta_sim::setup::{Control, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

const OWNER: PlayerId = PlayerId(0);
const BUILD_TICKS: u64 = 6;
const COST: i32 = 10;

fn setup(profile: Profile, missile: bool, ratio: Fixed, technology: &str) -> GameSetup {
    fixture(profile, missile, ratio, technology, false)
}

fn fixture(
    profile: Profile,
    missile: bool,
    ratio: Fixed,
    technology: &str,
    prepaid: bool,
) -> GameSetup {
    let mut yard = UnitDef::new("yard", "shipyard");
    if prepaid {
        let mut features = profile.features();
        features.pay_on_queue = true;
        yard.features = Some(features);
    }
    yard.hull = Fixed::from_int(100);
    yard.build.list = vec![DefRef::new("ship"), DefRef::new("scout")];
    yard.hardpoints.push(Hardpoint {
        weapon: DefRef::new("loop"),
        node: "hp".into(),
        arc: None,
    });
    yard.special_energy_max = Fixed::from_int(100);
    let mut weapon = WeaponDef::new("loop", "reflectweapon", WeaponKind::Projectile);
    weapon.a1_special = Some(A1SpecialDef {
        reflect_chance: Some((ratio, Fixed::ZERO)),
        reflect_missile: missile,
        ..A1SpecialDef::new(A1SpecialKind::Reflector)
    });
    let mut ship = UnitDef::new("ship", "craft");
    ship.hull = Fixed::from_int(100);
    ship.stats.possible_craft_names = vec!["Tide".into(), "Wave".into()];
    ship.build.ticks = BUILD_TICKS;
    ship.build.cost = vec![Fixed::from_int(COST)];
    let mut scout = ship.clone();
    scout.odf = "scout".into();
    let mut lab = UnitDef::new("lab", "research");
    lab.hull = Fixed::from_int(100);
    let mut db = ContentDb::builder()
        .profile(profile)
        .features(profile.features())
        .unit(yard)
        .unit(ship)
        .unit(scout)
        .unit(lab)
        .weapon(weapon);
    if !technology.is_empty() {
        let technology = technology.replacen("<techtree>", r#"<techtree><object ODF="loop"/>"#, 1);
        let (tree, warnings) = TechTree::parse("test.xml", &technology);
        assert!(warnings.is_empty(), "{warnings:?}");
        db = db.tech_tree(tree);
    }
    let objects = ["yard", "lab"]
        .into_iter()
        .enumerate()
        .map(|(i, odf)| MapObject {
            odf: odf.into(),
            owner: Some(0),
            pos: Vec3::from_f32([500.0 + i as f32 * 500.0, 0.0, 0.0]),
            heading: (Fixed::ZERO, Fixed::ONE),
            label: None,
            initial: None,
        })
        .collect();
    GameSetup {
        seed: 31,
        map: Arc::new(MapDef {
            objects,
            ..MapDef::empty()
        }),
        content: Arc::new(db.build().unwrap()),
        players: vec![PlayerSetup {
            id: OWNER,
            team: TeamId(0),
            race: "fixture".into(),
            control: Control::Human,
        }],
        options: Default::default(),
    }
}

fn id(sim: &Sim, odf: &str) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    sim.view().units.iter().find(|u| u.def == key).unwrap().id
}

fn key(sim: &Sim, odf: &str) -> ContentKey {
    sim.content().unwrap().key(odf).unwrap()
}

fn toggle(yard: EntityId) -> Command {
    order(
        0,
        Order::Special {
            units: vec![yard],
            slot: 0,
            target: Target::None,
        },
    )
}

fn order(seq: u32, order: Order) -> Command {
    Command {
        player: OWNER,
        seq,
        kind: CommandKind::Order(order),
    }
}

fn build(seq: u32, yard: EntityId, what: ContentKey) -> Command {
    order(
        seq,
        Order::Build {
            builder: yard,
            what,
            at: None,
        },
    )
}

fn edit(kind: Edit) -> Command {
    Command {
        player: PlayerId::BENCH,
        seq: 0,
        kind: CommandKind::Edit(kind),
    }
}

fn stock(amount: i32) -> Command {
    edit(Edit::Cargo(OWNER, 0, Fixed::from_int(amount)))
}

fn built(sim: &Sim, name: &str) -> usize {
    let key = key(sim, name);
    sim.view().units.iter().filter(|u| u.def == key).count()
}

fn queue(sim: &Sim, yard: EntityId) -> Vec<sta_sim::production::view::ProductionJobView> {
    sim.production_view()
        .into_iter()
        .find(|view| view.builder == yard)
        .map_or_else(Vec::new, |view| view.jobs)
}

fn wait(sim: &mut Sim, ticks: u64) {
    for _ in 0..ticks {
        sim.step(&[]);
    }
}

#[test]
fn the_repeat_switch_is_profile_and_missile_specific() {
    for (profile, missile, ratio, count) in [
        (Profile::Sta2Classic, true, Fixed::ZERO, 1),
        (Profile::Fo3, true, Fixed::ZERO, 1),
        (Profile::Fo4, false, Fixed::ZERO, 1),
        (Profile::Fo4, true, Fixed::ONE, 1),
        (Profile::Fo4, true, Fixed::ZERO, 2),
        // The repeat is a patch of the Roots executable; FleetOps4 runs the stock one under the hooks.
        (Profile::FleetOps4, true, Fixed::ZERO, 1),
    ] {
        let mut sim = Sim::from_setup(&setup(profile, missile, ratio, ""));
        let yard = id(&sim, "yard");
        let what = key(&sim, "ship");
        sim.step(&[stock(2 * COST)]);
        let out = sim.step(&[toggle(yard), build(1, yard, what)]);
        assert!(
            out.events
                .iter()
                .any(|event| matches!(event, SimEvent::BuildStarted { .. }))
        );
        assert!(
            sta_sim::specials::a1_special_active(&out.view, yard, 0),
            "{profile:?}, {:?}",
            out.events
        );
        wait(&mut sim, BUILD_TICKS * 3);
        assert_eq!(
            built(&sim, "ship"),
            count,
            "{profile:?}, {missile}, {ratio:?}"
        );
    }
}

#[test]
fn mixed_queue_repeats_in_order_and_full_queue_loses_one_entry() {
    let mut sim = Sim::from_setup(&setup(Profile::Fo4, true, Fixed::ZERO, ""));
    let yard = id(&sim, "yard");
    let ship = key(&sim, "ship");
    let scout = key(&sim, "scout");
    sim.step(&[stock(150)]);
    let mut commands = vec![toggle(yard)];
    commands.extend((1..=10).map(|seq| build(seq, yard, if seq % 2 == 0 { scout } else { ship })));
    sim.step(&commands);
    assert_eq!(queue(&sim, yard).len(), 10);
    wait(&mut sim, BUILD_TICKS);
    assert_eq!(queue(&sim, yard).len(), 9);
    assert_eq!(queue(&sim, yard).last().unwrap().def, scout);
    wait(&mut sim, BUILD_TICKS);
    assert_eq!(queue(&sim, yard).len(), 9);
    assert_eq!((built(&sim, "ship"), built(&sim, "scout")), (1, 1));
    wait(&mut sim, BUILD_TICKS * 2);
    assert_eq!((built(&sim, "ship"), built(&sim, "scout")), (2, 2));
}

#[test]
fn a_completed_ship_and_a_shared_pool_both_count_at_repeat_admission() {
    for members in ["<obj>ship</obj>", "<obj>ship</obj><obj>scout</obj>"] {
        let technology = format!(
            r#"<techtree>
            <capacitylist name="pool" maxCapValue="1">{members}</capacitylist>
            <object ODF="ship"><requirement><capList>pool</capList></requirement></object>
        </techtree>"#
        );
        let mut sim = Sim::from_setup(&setup(Profile::Fo4, true, Fixed::ZERO, &technology));
        let yard = id(&sim, "yard");
        let what = key(&sim, "ship");
        sim.step(&[stock(3 * COST)]);
        sim.step(&[toggle(yard), build(1, yard, what)]);
        if members.contains("scout") {
            let existing = sim.content().unwrap().key("scout").unwrap();
            sim.step(&[edit(Edit::Spawn {
                odf: existing,
                player: OWNER,
                pos: Vec3::from_f32([2500.0, 0.0, 0.0]),
                heading: (Fixed::ZERO, Fixed::ONE),
            })]);
        }
        wait(&mut sim, BUILD_TICKS * 3);
        assert_eq!(built(&sim, "ship"), 1);
        assert!(queue(&sim, yard).is_empty());
        assert_eq!(
            sim.view().player(OWNER).unwrap().resources[0],
            Fixed::from_int(2 * COST)
        );
    }
}

#[test]
fn lost_technology_discards_the_repeat_even_after_toggling_off() {
    let technology = r#"<techtree>
        <object ODF="ship"><requirement><obj>lab</obj></requirement></object>
    </techtree>"#;
    let mut sim = Sim::from_setup(&setup(Profile::Fo4, true, Fixed::ZERO, technology));
    let yard = id(&sim, "yard");
    let lab = id(&sim, "lab");
    let what = key(&sim, "ship");
    sim.step(&[stock(COST)]);
    sim.step(&[toggle(yard), build(1, yard, what)]);
    wait(&mut sim, BUILD_TICKS);
    assert_eq!(queue(&sim, yard).len(), 1, "unfunded repeat waits");
    sim.step(&[toggle(yard)]);
    assert_eq!(
        queue(&sim, yard).len(),
        1,
        "deactivation keeps the waiting job"
    );
    sim.step(&[edit(Edit::Remove(lab))]);
    assert!(
        queue(&sim, yard).is_empty(),
        "a repeated job loses admission when the lab is gone"
    );
    sim.step(&[stock(COST)]);
    wait(&mut sim, BUILD_TICKS * 2);
    assert_eq!(built(&sim, "ship"), 1);
}

#[test]
fn resource_wait_survives_snapshot_and_replay_and_payments_are_single() {
    let setup = setup(Profile::Fo4, true, Fixed::ZERO, "");
    let mut rec = Recorder::with_interval(&setup, 1);
    let yard = id(rec.sim(), "yard");
    let what = key(rec.sim(), "ship");
    rec.step(&[stock(COST)]);
    rec.step(&[toggle(yard), build(1, yard, what)]);
    for _ in 0..BUILD_TICKS * 2 {
        rec.step(&[]);
    }
    assert_eq!(built(rec.sim(), "ship"), 1);
    assert_eq!(queue(rec.sim(), yard).len(), 1);
    let mut restored =
        Sim::from_snapshot(&rec.sim().snapshot(), Some(setup.content.clone())).unwrap();
    let restored_step = restored.step(&[stock(COST)]);
    assert_eq!(
        restored_step.view.digest,
        rec.step(&[stock(COST)]).view.digest
    );
    assert_eq!(
        restored.view().player(OWNER).unwrap().resources[0],
        Fixed::ZERO
    );
    assert_eq!(
        restored.step(&[toggle(yard)]).view.digest,
        rec.step(&[toggle(yard)]).view.digest
    );
    for _ in 0..BUILD_TICKS * 2 {
        assert_eq!(restored.step(&[]).view.digest, rec.step(&[]).view.digest);
    }
    assert_eq!(built(&restored, "ship"), 2);
    assert!(queue(&restored, yard).is_empty());
    let replay = Replay::decode(&rec.finish().encode()).unwrap();
    assert_eq!(
        replay.play(setup.content).unwrap().view().digest,
        restored.view().digest
    );
}

#[test]
fn cancelling_an_unpaid_repeat_or_removing_its_yard_cannot_refund_it() {
    for remove_yard in [false, true] {
        let mut sim = Sim::from_setup(&setup(Profile::Fo4, true, Fixed::ZERO, ""));
        let yard = id(&sim, "yard");
        let what = key(&sim, "ship");
        sim.step(&[stock(COST)]);
        sim.step(&[toggle(yard), build(1, yard, what)]);
        wait(&mut sim, BUILD_TICKS);
        let job = queue(&sim, yard)[0].queue_id.unwrap();
        let change = if remove_yard {
            edit(Edit::Remove(yard))
        } else {
            order(
                2,
                Order::CancelBuild {
                    builder: yard,
                    slot: 0,
                    job,
                },
            )
        };
        sim.step(&[change]);
        assert!(queue(&sim, yard).is_empty());
        assert_eq!(sim.view().player(OWNER).unwrap().resources[0], Fixed::ZERO);
        sim.step(&[stock(4 * COST)]);
        wait(&mut sim, BUILD_TICKS * 3);
        assert_eq!(built(&sim, "ship"), 1);
    }
}

#[test]
fn mounted_repeat_produces_a_second_ship_on_an_authored_yard_in_roots_only() {
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::ModFamily) else {
        return;
    };
    let vfs = found.mount().expect("configured install mounts");
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert!(matches!(db.profile(), Profile::FleetOps4 | Profile::Fo4));
    // Only Roots repeats (a patch of its own executable); a FleetOps4 yard finishes the one ship.
    let repeats = db.profile() == Profile::Fo4;
    let db = Arc::new(db);
    let mut exercised = 0;
    for yard in db.units().filter(|unit| {
        matches!(unit.class.0.as_str(), "shipyard" | "buildyard")
            && !db.unit_features(unit).pay_on_queue
            && !db.is_single_use_yard(unit)
    }) {
        let Some((slot, (_, weapon))) =
            sta_sim::specials::specials_of(&db, yard)
                .enumerate()
                .find(|(_, (_, weapon))| {
                    weapon.a1_special.is_some_and(|special| {
                        special.kind == A1SpecialKind::Reflector
                            && special.reflect_missile
                            && special
                                .reflect_chance
                                .is_some_and(|(ratio, _)| ratio == Fixed::ZERO)
                    })
                })
        else {
            continue;
        };
        for product in yard.build.list.iter().filter_map(|item| db.unit(item.key)) {
            if product.build.ticks == 0 || product.build.ticks > 60_000 {
                continue;
            }
            let setup = GameSetup {
                seed: 77,
                map: Arc::new(MapDef::empty()),
                content: db.clone(),
                players: vec![PlayerSetup {
                    id: OWNER,
                    team: TeamId(0),
                    race: yard.race.clone(),
                    control: Control::Human,
                }],
                options: Default::default(),
            };
            let mut sim = Sim::from_setup(&setup);
            let heading = (Fixed::ZERO, Fixed::ONE);
            let yard_id = sim.spawn_def(yard.key, OWNER, Vec3::ZERO, heading).unwrap();
            let mut placed = vec![yard.key, product.key];
            for def in [weapon.odf.as_str(), product.odf.as_str()]
                .into_iter()
                .filter_map(|odf| db.tech_tree()?.entry(odf))
                .flat_map(|entry| entry.prerequisites())
                .filter_map(|name| db.key(name))
            {
                if !placed.contains(&def) && db.unit(def).is_some() {
                    let pos = Vec3::from_f32([1000.0 * placed.len() as f32, 0.0, -1500.0]);
                    sim.spawn_def(def, OWNER, pos, heading).unwrap();
                    placed.push(def);
                }
            }
            // Installed producers can start with authored preload jobs. Clear
            // them through the player command before testing this product.
            sim.step(&[order(
                0,
                Order::Stop {
                    units: vec![yard_id],
                },
            )]);
            if !queue(&sim, yard_id).is_empty() {
                continue;
            }
            let slots = product.build.cost.len();
            let mut funding: Vec<_> = (0..slots)
                .map(|i| Command {
                    seq: i as u32,
                    ..edit(Edit::Cargo(OWNER, i as u8, Fixed::from_int(1_000_000)))
                })
                .collect();
            let limit = Fixed::from_int(1_000_000);
            for (seq, change) in [
                Edit::MaxOfficers(OWNER, limit),
                Edit::TeamPool(OWNER, TeamOp::CapacityRaw, limit),
                Edit::TeamPool(OWNER, TeamOp::CrewSetA2, limit),
            ]
            .into_iter()
            .enumerate()
            {
                funding.push(Command {
                    seq: (slots + seq) as u32,
                    ..edit(change)
                });
            }
            sim.step(&funding);
            let out = sim.step(&[
                order(
                    0,
                    Order::Special {
                        units: vec![yard_id],
                        slot: slot as u8,
                        target: Target::None,
                    },
                ),
                build(1, yard_id, product.key),
            ]);
            if !sta_sim::specials::a1_special_active(&out.view, yard_id, slot as u8)
                || !out.events.iter().any(|event| matches!(event, SimEvent::BuildStarted { builder, what } if *builder == yard_id && *what == product.key))
            {
                continue;
            }
            exercised += 1;
            let mut completed = 0;
            for _ in 0..2 * product.build.ticks + 50 {
                let out = sim.step(&[]);
                completed += out
                    .events
                    .iter()
                    .filter(|event| {
                        matches!(event,
                            SimEvent::Built { builder, id } if *builder == yard_id
                                && out.view.unit(*id).is_some_and(|unit| unit.def == product.key)
                        )
                    })
                    .count();
                if completed >= 2 {
                    assert!(repeats, "{:?}: a yard repeated", db.profile());
                    return;
                }
                if queue(&sim, yard_id).is_empty() {
                    break;
                }
            }
            if !repeats {
                assert_eq!(completed, 1, "{:?}: the one ship, no repeat", db.profile());
                return;
            }
        }
    }
    assert!(
        exercised > 0,
        "configured mount supplied no admitted, repeat-enabled yard/product fixture"
    );
    panic!("none of the {exercised} mounted yard/product pairs completed a repeated build");
}

#[test]
fn a_shortage_blocks_the_tail_and_toggle_off_keeps_both_unpaid_jobs() {
    let mut sim = Sim::from_setup(&setup(Profile::Fo4, true, Fixed::ZERO, ""));
    let yard = id(&sim, "yard");
    let ship = key(&sim, "ship");
    let scout = key(&sim, "scout");
    sim.step(&[stock(COST)]);
    sim.step(&[toggle(yard), build(1, yard, ship), build(2, yard, scout)]);
    let first_id = queue(&sim, yard)[0].queue_id;
    wait(&mut sim, BUILD_TICKS);
    let jobs = queue(&sim, yard);
    assert_eq!(
        jobs.iter().map(|job| job.def).collect::<Vec<_>>(),
        [scout, ship]
    );
    assert!(jobs.iter().all(|job| !job.paid && !job.started));
    assert_ne!(jobs[1].queue_id, first_id);
    sim.step(&[toggle(yard)]);
    assert_eq!(queue(&sim, yard), jobs);
    sim.step(&[stock(2 * COST)]);
    wait(&mut sim, 2 * BUILD_TICKS);
    assert!(queue(&sim, yard).is_empty());
    assert_eq!((built(&sim, "ship"), built(&sim, "scout")), (2, 1));
    assert_eq!(sim.view().player(OWNER).unwrap().resources[0], Fixed::ZERO);
}

#[test]
fn invalid_deferred_head_is_dropped_before_the_next_job_is_charged() {
    let tech = r#"<techtree><object ODF="ship"><requirement><obj>lab</obj></requirement></object>
        <object ODF="scout"/></techtree>"#;
    let mut sim = Sim::from_setup(&setup(Profile::Fo4, true, Fixed::ZERO, tech));
    let yard = id(&sim, "yard");
    let lab = id(&sim, "lab");
    let ship = key(&sim, "ship");
    let scout = key(&sim, "scout");
    sim.step(&[stock(0)]);
    sim.step(&[build(1, yard, ship), build(2, yard, scout)]);
    assert_eq!(queue(&sim, yard).len(), 2);
    sim.step(&[
        edit(Edit::Remove(lab)),
        Command {
            seq: 1,
            ..stock(COST)
        },
    ]);
    let jobs = queue(&sim, yard);
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].def, scout);
    assert!(jobs[0].paid && jobs[0].started);
    wait(&mut sim, BUILD_TICKS);
    assert_eq!((built(&sim, "ship"), built(&sim, "scout")), (0, 1));
}

#[test]
fn a_prepaid_yard_does_not_create_a_free_copy() {
    let mut sim = Sim::from_setup(&fixture(Profile::Fo4, true, Fixed::ZERO, "", true));
    let yard = id(&sim, "yard");
    let ship = key(&sim, "ship");
    sim.step(&[stock(3 * COST)]);
    sim.step(&[toggle(yard), build(1, yard, ship)]);
    wait(&mut sim, 3 * BUILD_TICKS);
    assert_eq!(built(&sim, "ship"), 1);
    assert!(queue(&sim, yard).is_empty());
    assert_eq!(
        sim.view().player(OWNER).unwrap().resources[0],
        Fixed::from_int(2 * COST)
    );
}

#[test]
fn save_journal_and_replay_keep_their_original_queue_rules() {
    use sta_sim::save::{self, ClientState, InFlight, MapId, MapSource, SaveInfo};
    for (version, expected) in [(35, 1), (sta_sim::replay::FORMAT_VERSION, 2)] {
        let setup = setup(Profile::Fo4, true, Fixed::ZERO, "");
        let mut replay = Replay::new(&setup);
        replay.recording_format = version;
        let mut replay = Replay::decode(&replay.encode()).unwrap();
        let mut sim = Sim::from_setup(&replay.setup(setup.content.clone()).unwrap());
        let yard = id(&sim, "yard");
        let ship = key(&sim, "ship");
        let info = SaveInfo {
            map: Some(MapId {
                path: "maps/fixture".into(),
                hash: 13,
            }),
            local_seat: Some(OWNER),
            ..Default::default()
        };
        for commands in [
            vec![stock(2 * COST)],
            vec![toggle(yard), build(1, yard, ship)],
        ] {
            let tick = sim.view().tick;
            let out = sim.step(&commands);
            replay.log_step(tick, &commands, out.view.tick, out.view.digest, 1);
        }
        let bytes = save::save(
            &sim,
            &replay,
            &info,
            &[],
            &InFlight::default(),
            &ClientState::default(),
        )
        .unwrap();
        let mut loaded = save::load(
            &bytes,
            setup.content.clone(),
            Some(MapSource {
                hash: 13,
                map: setup.map.clone(),
            }),
        )
        .unwrap();
        assert_eq!(loaded.replay.recording_format, version);
        for _ in 0..2 * BUILD_TICKS {
            let tick = sim.view().tick;
            let out = sim.step(&[]);
            assert_eq!(out.view.digest, loaded.sim.step(&[]).view.digest);
            loaded
                .replay
                .log_step(tick, &[], out.view.tick, out.view.digest, 1);
        }
        assert_eq!(built(&sim, "ship"), expected);
        assert_eq!(sim.view().craft_names.len(), if version == 35 { 0 } else { expected });
        assert_eq!(sim.view().craft_names, loaded.sim.view().craft_names);
        let played = Replay::decode(&loaded.replay.encode())
            .unwrap()
            .play(setup.content)
            .unwrap();
        assert_eq!(played.view().digest, sim.view().digest);
    }
}

#[test]
fn a_recloak_delay_spans_the_next_named_build_and_journal_resume() {
    use sta_sim::save::{self, ClientState, InFlight, MapId, MapSource, SaveInfo};
    use sta_sim::view::CloakPhase;
    let mut setup = setup(Profile::Fo4, true, Fixed::ZERO, "");
    let mut cloak = WeaponDef::new("veil", "cloakingdeviceimp", WeaponKind::Beam);
    cloak.energy_cost = Fixed::from_int(13);
    cloak.effect_ticks = 1;
    cloak.refire = 30;
    cloak.fleet_cloak = Some(sta_content::def::FleetCloak {
        initial: false,
        phase: false,
        disable_shields: false,
        shield_delay: 0,
        disable_weapons: true,
        drain: Fixed::ZERO,
    });
    let mut db = ContentDb::builder()
        .profile(Profile::Fo4)
        .features(Profile::Fo4.features())
        .weapon(cloak);
    for w in setup.content.weapons() {
        db = db.weapon(w.clone());
    }
    for mut u in setup.content.units().cloned() {
        if u.odf == "lab" {
            u = UnitDef::new("lab", "craft");
            u.hull = Fixed::from_int(70);
            u.special_energy_max = Fixed::from_int(60);
            u.hardpoints.push(Hardpoint {
                weapon: DefRef::new("veil"),
                node: "hp".into(),
                arc: None,
            });
        }
        db = db.unit(u);
    }
    setup.content = Arc::new(db.build().unwrap());
    let info = SaveInfo {
        map: Some(MapId {
            path: "maps/fixture".into(),
            hash: 13,
        }),
        local_seat: Some(OWNER),
        ..Default::default()
    };
    for version in [35, sta_sim::replay::FORMAT_VERSION] {
        let mut replay = Replay::new(&setup);
        replay.recording_format = version;
        let mut replay = Replay::decode(&replay.encode()).unwrap();
        let mut sim = Sim::from_setup(&replay.setup(setup.content.clone()).unwrap());
        let yard = id(&sim, "yard");
        let scout = id(&sim, "lab");
        let ship = key(&sim, "ship");
        let cloak = |seq, on| {
            order(
                seq,
                Order::Cloak {
                    units: vec![scout],
                    on,
                },
            )
        };
        let energy = |s: &Sim| s.view().unit(scout).unwrap().energy.unwrap()[0];
        for frame in 0..10 {
            let commands = match frame {
                0 => vec![stock(2 * COST)],
                1 => vec![toggle(yard), build(1, yard, ship), cloak(2, true)],
                8 => vec![cloak(3, false)],
                _ => vec![],
            };
            let tick = sim.view().tick;
            let out = sim.step(&commands);
            replay.log_step(tick, &commands, out.view.tick, out.view.digest, 1);
            if frame == 5 {
                assert_eq!(
                    sim.view().cloak_of(scout).unwrap().phase,
                    CloakPhase::Cloaked
                );
            }
        }
        assert_eq!(built(&sim, "ship"), 1);
        assert_eq!(energy(&sim), Fixed::from_int(47));
        assert!(sim.view().cloak_of(scout).is_none());
        let bytes = save::save(
            &sim,
            &replay,
            &info,
            &[],
            &InFlight::default(),
            &ClientState::default(),
        )
        .unwrap();
        let mut loaded = save::load(
            &bytes,
            setup.content.clone(),
            Some(MapSource {
                hash: 13,
                map: setup.map.clone(),
            }),
        )
        .unwrap();
        assert_eq!(loaded.replay.recording_format, version);
        for frame in 10..45 {
            let commands = match frame {
                11 => vec![cloak(4, true)],
                41 => vec![cloak(5, true)],
                _ => vec![],
            };
            let tick = sim.view().tick;
            let out = sim.step(&commands);
            let restored = loaded.sim.step(&commands);
            assert_eq!(
                out.view.digest, restored.view.digest,
                "format {version} frame {frame}"
            );
            assert_eq!(out.view.craft_names, restored.view.craft_names);
            assert_eq!(out.view.cloak_rows, restored.view.cloak_rows);
            loaded
                .replay
                .log_step(tick, &commands, out.view.tick, out.view.digest, 1);
            if frame == 20 {
                assert!(sim.view().cloak_of(scout).is_none());
                assert_eq!(energy(&sim), Fixed::from_int(47));
            }
        }
        let expected = if version == 35 { 1 } else { 2 };
        assert_eq!(built(&sim, "ship"), expected);
        assert_eq!(
            sim.view().craft_names.len(),
            if version == 35 { 0 } else { 2 }
        );
        if version != 35 {
            let names = &sim.view().craft_names;
            assert_ne!(names[0].1.row, names[1].1.row);
        }
        assert_eq!(
            sim.view().player(OWNER).unwrap().resources[0],
            if version == 35 {
                Fixed::from_int(COST)
            } else {
                Fixed::ZERO
            }
        );
        assert_eq!(energy(&sim), Fixed::from_int(34));
        assert_eq!(
            sim.view().cloak_of(scout).unwrap().phase,
            CloakPhase::Cloaked
        );
        let played = Replay::decode(&loaded.replay.encode())
            .unwrap()
            .play(setup.content.clone())
            .unwrap();
        assert_eq!(played.view().digest, sim.view().digest);
    }
}
