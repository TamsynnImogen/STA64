//! #1483: hiding nebulae and the Armada I computer seats' idle engagement, over
//! authored content (no game data).

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, Hardpoint, MapDef, PathingRules, Profile, Region, RegionKind, RegionShape, Rules, UnitDef, WeaponDef, WeaponKind};
use sta_core::TeamId;

use crate::command::{AlertState, Command, CommandKind, Edit, Order};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::warp_override_tests::script;
use crate::{EntityId, Fixed, PlayerId, Sim, Vec3, WorldSource};

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// A `nebula_obj` definition from ODF text, as the content loader makes one.
fn nebula(odf: &str, text: &str) -> UnitDef {
    let text = format!("classLabel = \"nebula_obj\"\nunitName = \"{odf}\"\n{text}");
    let stems = [odf.to_owned()];
    let (db, _) = sta_content::odf::load_with(Default::default(), &Default::default(), &stems, &mut |_, version| (version == 0).then(|| text.clone())).unwrap();
    db.units().next().unwrap().clone()
}

/// `e_ship` (gun range 400, radius 20), `e_post` (the same gun, cannot move),
/// `e_sniper` (gun range 600, cannot move), `e_meek` (`canAttack = 0`),
/// `e_target` (unarmed), and the nebulae `e_hide` (hides its contents),
/// `e_dark` (hides, weapons off) and `e_quiet` (weapons off).
fn db(profile: Profile) -> Arc<ContentDb> {
    let gun = |odf: &str, range: i32| {
        let mut w = WeaponDef::new(odf, "phaser", WeaponKind::Beam);
        w.range = Fixed::from_int(range);
        w.damage = Fixed::from_int(10);
        w.refire = 15;
        w.duration = 5;
        w
    };
    let mut ship = UnitDef::new("e_ship", "craft");
    ship.race = "st".into();
    ship.movement = sta_content::MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 1.0);
    ship.radius = Fixed::from_int(20);
    ship.sensor = Fixed::from_int(6000);
    ship.hull = Fixed::from_int(100_000);
    ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("e_gun"), node: "hp01".into(), arc: None }];
    let mut post = ship.clone();
    post.odf = "e_post".into();
    post.movement = sta_content::MoveStats::from_f32(0.0, 0.0, 0.0, 0.0, 0.0);
    let mut sniper = post.clone();
    sniper.odf = "e_sniper".into();
    sniper.hardpoints = vec![Hardpoint { weapon: DefRef::new("e_long"), node: "hp01".into(), arc: None }];
    let mut meek = ship.clone();
    meek.odf = "e_meek".into();
    meek.stats.can_attack = Some(false);
    let mut target = post.clone();
    target.odf = "e_target".into();
    target.hardpoints.clear();
    let calm = "craft_speed_coefficient = 1\n";
    let off = PathingRules { enabled: false, ..Default::default() };
    Arc::new(
        ContentDb::builder()
            .profile(profile)
            .features(profile.features())
            .weapon(gun("e_gun", 400))
            .weapon(gun("e_long", 600))
            .unit(ship)
            .unit(post)
            .unit(sniper)
            .unit(meek)
            .unit(target)
            .unit(nebula("e_hide", &format!("{calm}hideContents = 1\n")))
            .unit(nebula("e_dark", &format!("{calm}hideContents = 1\ndisableWeapons = 1\n")))
            .unit(nebula("e_quiet", &format!("{calm}disableWeapons = 1\n")))
            .build()
            .expect("consistent")
            .with_rules(Rules::default().with_pathing(off)),
    )
}

fn neb(odf: &str, at: Vec3) -> Region {
    Region { kind: RegionKind::Nebula, odf: odf.into(), shape: RegionShape::Sphere { centre: at, radius: Fixed::from_int(100) } }
}

/// Seats 1 and 2 under `controls`, on a map whose minimum corner is the origin.
fn game(profile: Profile, regions: Vec<Region>, controls: [Control; 2]) -> Sim {
    let mut map = MapDef::empty();
    map.bounds = (Vec3 { x: Fixed::ZERO, y: Fixed::from_int(-500), z: Fixed::ZERO }, Vec3 { x: Fixed::from_int(8000), y: Fixed::from_int(500), z: Fixed::from_int(8000) });
    map.regions = regions;
    let [one, two] = controls;
    let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "st".into(), control };
    Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: db(profile), players: vec![seat(1, one), seat(2, two)], options: GameOptions::default() })
}

/// Two human seats: no computer seat takes an order by itself.
fn humans(regions: Vec<Region>) -> Sim {
    game(Profile::Sta1Classic, regions, [Control::Human, Control::Remote])
}

fn put(sim: &mut Sim, odf: &str, owner: u8, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    sim.spawn_def(key, PlayerId(owner), at, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn attack(sim: &mut Sim, player: u8, unit: EntityId, target: EntityId) {
    let o = Order::Attack { units: vec![unit], target };
    sim.step(&[Command { player: PlayerId(player), seq: 0, kind: CommandKind::Order(o) }]);
}

/// The hits `by` landed on `on` over `ticks`.
fn hits(sim: &mut Sim, by: EntityId, on: EntityId, ticks: u32) -> usize {
    let mut n = 0;
    for _ in 0..ticks {
        n += WorldSource::step(sim, &[]).events.iter().filter(|e| matches!(e, SimEvent::Hit { target, by: b, .. } if *target == on && *b == by)).count();
    }
    n
}

#[test]
fn an_ordered_attack_from_outside_never_hits_a_unit_in_a_hiding_nebula() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
        let mut sim = game(profile, vec![neb("e_hide", v(1025, 1025))], [Control::Human, Control::Remote]);
        let hidden = put(&mut sim, "e_target", 2, v(1025, 1025));
        let shooter = put(&mut sim, "e_post", 1, v(1325, 1025));
        attack(&mut sim, 1, shooter, hidden);
        assert_eq!(hits(&mut sim, shooter, hidden, 90), 0, "{profile:?}");
        assert_eq!(sim.weapons.attack_of(shooter), Some(hidden), "{profile:?}: the order stays");
    }
}

#[test]
fn the_fleet_operations_view_lists_the_units_in_a_hiding_nebula() {
    for (profile, listed) in [(Profile::Sta2Classic, false), (Profile::Fo4, true)] {
        let mut sim = game(profile, vec![neb("e_hide", v(1025, 1025))], [Control::Human, Control::Remote]);
        let hidden = put(&mut sim, "e_target", 2, v(1025, 1025));
        put(&mut sim, "e_post", 1, v(1325, 1025));
        sim.step(&[]);
        let expected: &[EntityId] = if listed { &[hidden] } else { &[] };
        assert_eq!(sim.view().target_tests.nebula_hidden, expected, "{profile:?}");
    }
}

#[test]
fn a_shooter_in_a_hiding_nebula_hits_a_unit_in_another() {
    let mut sim = humans(vec![neb("e_hide", v(1025, 1025)), neb("e_hide", v(1325, 1025))]);
    let hidden = put(&mut sim, "e_target", 2, v(1025, 1025));
    let shooter = put(&mut sim, "e_post", 1, v(1325, 1025));
    attack(&mut sim, 1, shooter, hidden);
    assert!(hits(&mut sim, shooter, hidden, 90) > 0);
}

#[test]
fn a_unit_in_a_hiding_nebula_fires_out_and_is_not_answered() {
    let mut sim = humans(vec![neb("e_hide", v(1025, 1025))]);
    let inside = put(&mut sim, "e_post", 2, v(1025, 1025));
    let outside = put(&mut sim, "e_post", 1, v(1325, 1025));
    let mut out = 0;
    let mut back = 0;
    for _ in 0..90 {
        for e in WorldSource::step(&mut sim, &[]).events {
            if let SimEvent::Hit { target, by, .. } = e {
                out += usize::from(by == inside && target == outside);
                back += usize::from(by == outside && target == inside);
            }
        }
    }
    assert!(out > 0, "red fires out of the nebula");
    assert_eq!(back, 0, "nothing outside fires in");
}

/// A computer seat's ship in a weapons-off nebula, shot at from out of its own range.
fn pursuit(controls: [Control; 2], ship: &str, setup: impl FnOnce(&mut Sim, EntityId)) -> (Sim, EntityId, EntityId) {
    let mut sim = game(Profile::Sta1Classic, vec![neb("e_quiet", v(2025, 2025))], controls);
    let ship = put(&mut sim, ship, 2, v(2025, 2025));
    let sniper = put(&mut sim, "e_sniper", 1, v(2475, 2025));
    setup(&mut sim, ship);
    attack(&mut sim, 1, sniper, ship);
    (sim, ship, sniper)
}

fn left_and_fought(sim: &mut Sim, ship: EntityId, sniper: EntityId) -> bool {
    let landed = hits(sim, ship, sniper, 10 * 30);
    landed > 0 && !sim.in_nebula_at(sim.unit(ship).unwrap().pos) && sim.weapons.attack_of(ship) == Some(sniper)
}

#[test]
fn an_idle_or_ai_seat_ship_hit_in_a_weapons_off_nebula_leaves_it_and_fights_the_attacker() {
    for seat in [Control::Idle, Control::Ai("skirmish".into())] {
        let (mut sim, ship, sniper) = pursuit([Control::Human, seat.clone()], "e_ship", |_, _| {});
        assert!(left_and_fought(&mut sim, ship, sniper), "{seat:?}");
    }
}

#[test]
fn the_special_forces_flag_does_not_stop_the_answer() {
    let (mut sim, ship, sniper) = pursuit([Control::Human, Control::Idle], "e_ship", |sim, ship| assert!(script(sim, Edit::SpecialForces(ship, true))));
    assert!(left_and_fought(&mut sim, ship, sniper));
}

#[test]
fn a_human_seat_green_weapons_off_or_can_not_attack_ship_stays_in_the_nebula() {
    let cases: [(&str, [Control; 2], &str, Option<Edit>); 4] = [
        ("human seat", [Control::Remote, Control::Human], "e_ship", None),
        ("green", [Control::Human, Control::Idle], "e_ship", Some(Edit::Alert(EntityId(0), AlertState::Green))),
        ("weapons switched off", [Control::Human, Control::Idle], "e_ship", Some(Edit::Weapons(EntityId(0), false))),
        ("canAttack = 0", [Control::Human, Control::Idle], "e_meek", None),
    ];
    for (name, controls, odf, edit) in cases {
        let (mut sim, ship, sniper) = pursuit(controls, odf, |sim, ship| {
            let edit = match edit {
                Some(Edit::Alert(_, level)) => Some(Edit::Alert(ship, level)),
                Some(Edit::Weapons(_, on)) => Some(Edit::Weapons(ship, on)),
                other => other,
            };
            if let Some(e) = edit {
                assert!(script(sim, e), "{name}");
            }
        });
        let start = sim.unit(ship).unwrap().pos;
        hits(&mut sim, sniper, ship, 10 * 30);
        assert_eq!(sim.unit(ship).unwrap().pos, start, "{name}");
        assert_eq!(sim.weapons.attack_of(ship), None, "{name}");
    }
}

#[test]
fn an_idle_computer_ship_attacks_an_enemy_within_its_range_less_the_margin_edge_to_edge() {
    // Both radii 20, range 400, margin 25: centres 410 apart are 370 apart edge to edge.
    for (gap, engages) in [(410, true), (420, false)] {
        let mut sim = game(Profile::Sta1Classic, Vec::new(), [Control::Human, Control::Idle]);
        let ship = put(&mut sim, "e_ship", 2, v(2000, 2000));
        let target = put(&mut sim, "e_target", 1, v(2000 + gap, 2000));
        sim.step(&[]);
        assert_eq!(sim.weapons.attack_of(ship), engages.then_some(target), "{gap}");
    }
}

#[test]
fn an_idle_computer_ship_does_not_pick_a_target_hidden_from_it() {
    let mut sim = game(Profile::Sta1Classic, vec![neb("e_hide", v(2425, 2025))], [Control::Human, Control::Idle]);
    let ship = put(&mut sim, "e_ship", 2, v(2025, 2025));
    put(&mut sim, "e_target", 1, v(2425, 2025));
    sim.step(&[]);
    assert_eq!(sim.weapons.attack_of(ship), None);
}

#[test]
fn the_idle_seats_survive_a_snapshot_and_older_formats_load_with_none() {
    let sim = game(Profile::Sta1Classic, Vec::new(), [Control::Human, Control::Idle]);
    assert_eq!(sim.idle_seats, [PlayerId(2)]);
    let bytes = sim.snapshot();
    let back = Sim::from_snapshot(&bytes, sim.content.clone()).expect("loads");
    assert_eq!(back.idle_seats, sim.idle_seats);
    assert_eq!(back.digest(), sim.digest());
    // The idle seats record (two bytes: one seat) and the records after it, which format 64 lacks too.
    let tail = crate::snapshot::idle_seats_tail(&bytes);
    let mut old = bytes[..bytes.len() - tail].to_vec();
    old[4..6].copy_from_slice(&crate::snapshot::PRE_IDLE_SEATS_FORMAT.to_le_bytes());
    let back = Sim::from_snapshot(&old, sim.content.clone()).expect("format 64 loads");
    assert!(back.idle_seats.is_empty());
    // An unknown seat is refused.
    for bad in [[1u8, 9], [1, 3]] {
        let mut forged = bytes[..bytes.len() - tail].to_vec();
        forged.extend_from_slice(&bad);
        forged.extend_from_slice(&bytes[bytes.len() - tail + 2..]);
        assert!(Sim::from_snapshot(&forged, sim.content.clone()).is_err(), "{bad:?}");
    }
}

#[test]
fn the_idle_seats_are_hashed_under_armada_i_only() {
    for (profile, differs) in [(Profile::Sta1Classic, true), (Profile::Sta2Classic, false)] {
        let idle = game(profile, Vec::new(), [Control::Human, Control::Idle]);
        let human = game(profile, Vec::new(), [Control::Human, Control::Remote]);
        assert_eq!(idle.digest() != human.digest(), differs, "{profile:?}");
    }
}
