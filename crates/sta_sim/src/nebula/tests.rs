//! SIM-75 nebula effects, on authored data only.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, PathingRules, Profile, Region, RegionKind, RegionShape, Rules, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::*;
use crate::command::{Command, CommandKind, Order, Subsystem};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::specials::CloakState;
use crate::WorldSource;

pub(crate) fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

pub(crate) fn f(x: f64) -> Fixed {
    Fixed::from_f64(x)
}

/// A `nebula_obj` definition from ODF text, as the content loader makes one.
pub(crate) fn nebula(odf: &str, text: &str) -> UnitDef {
    let text = format!("classLabel = \"nebula_obj\"\nunitName = \"{odf}\"\n{text}");
    let stems = [odf.to_owned()];
    let (db, _) = sta_content::odf::load_with(Default::default(), &Default::default(), &stems, &mut |_, version| (version == 0).then(|| text.clone()))
        .unwrap();
    db.units().next().unwrap().clone()
}

/// Fake content, the cloakers, a cruiser with system hit points, and these
/// authored nebulae (the kinds the tests need, no game data):
/// - `fx_slow`: no keys (the speed coefficient's default)
/// - `fx_coef`: `craft_speed_coefficient = 0.65`
/// - `fx_mixed`: fraction 0.45, coefficient 0.55, `craft_speed_limit = 0`
/// - `fx_drag`: `craft_max_speed_fraction = 0.4`
/// - `fx_cap`: `craft_speed_coefficient = 1`, `craft_speed_limit = 30`
/// - `fx_burn`, `fx_burn2`: 60 damage per second, no variance, shields off
/// - `fx_flicker`: 60 damage per second, `damageVariance = 30`, shields off
/// - `fx_calm`: no slowing, `regenValue = 30`, `repairValue = 3`
/// - `fx_still`, `fx_still2`: no slowing, shields off (nothing else)
/// - `fx_quiet`: no slowing, weapons, life support and cloak off
/// - `fx_clear`: no slowing, `clearEffects`, and shields and weapons off, which it cancels
/// - `fx_danger`, `fx_danger2`, `fx_hide`: `nebulaType` 1, 2 and 3, nothing else
/// - `fx_hurt`: 60 damage per second, no variance, shields left on
/// - `fx_sap`: no slowing, life support off
/// - `fx_nervous`: a cruiser with `percentNebulaWarn` 0.6
pub(crate) fn content(crew_loss: bool) -> Arc<ContentDb> {
    content_in(crew_loss, None)
}

/// As [`content`], under `profile` (none: the fake content's own).
pub(crate) fn content_in(crew_loss: bool, profile: Option<Profile>) -> Arc<ContentDb> {
    content_with_delay(crew_loss, profile, None)
}

pub(crate) fn content_with_delay(crew_loss: bool, profile: Option<Profile>, delay: Option<Fixed>) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let (mut cloakers, mut devices) = crate::specials::fixture::defs();
    let (stock_cloakers, stock_devices) = crate::specials::fixture::stock_defs();
    cloakers.extend(stock_cloakers);
    devices.extend(stock_devices);
    let mut features = fake.features().clone();
    features.crew_loss_on_hit = crew_loss;
    features.shield_zero_hold = profile.is_some_and(Profile::is_armada2);
    // Armada I's single health pool, for a unit without shields.
    features.a1_compat = profile == Some(Profile::Sta1Classic);
    let mut b = ContentDb::builder().profile(profile.unwrap_or(fake.profile())).features(features);
    for w in fake.weapons().cloned().chain(devices) {
        b = b.weapon(w);
    }
    let mut nervous = fake.units().find(|u| u.odf == "fx_cruiser").cloned().unwrap();
    nervous.odf = "fx_nervous".into();
    nervous.stats.percent_nebula_warn = Some(Fixed::from_f64(0.6));
    for mut u in fake.units().cloned().chain(cloakers).chain([nervous]) {
        if u.odf == "fx_cruiser" || u.odf == "fx_nervous" {
            u.system_hit_points = [Fixed::from_int(100); 5];
            u.transport.shield_delay = delay;
        }
        b = b.unit(u);
    }
    let calm = "craft_speed_coefficient = 1\n";
    for (odf, text) in [
        ("fx_slow", String::new()),
        ("fx_coef", "craft_speed_coefficient = 0.65\n".to_owned()),
        ("fx_mixed", "craft_max_speed_fraction = 0.45\ncraft_speed_coefficient = 0.55\ncraft_speed_limit = 0\n".to_owned()),
        ("fx_drag", "craft_max_speed_fraction = 0.4\n".to_owned()),
        ("fx_cap", "craft_speed_coefficient = 1\ncraft_speed_limit = 30\n".to_owned()),
        ("fx_burn", format!("{calm}damageValue = 60\ndamageVariance = 0\ndisableShields = 1\n")),
        ("fx_burn2", format!("{calm}damageValue = 60\ndamageVariance = 0\ndisableShields = 1\n")),
        ("fx_flicker", format!("{calm}damageValue = 60\ndamageVariance = 30\ndisableShields = 1\n")),
        ("fx_calm", format!("{calm}regenValue = 30\nrepairValue = 3\n")),
        ("fx_still", format!("{calm}disableShields = 1\n")),
        ("fx_still2", format!("{calm}disableShields = 1\n")),
        ("fx_quiet", format!("{calm}disableWeapons = 1\ndisableCrew = 1\ndisableCloak = 1\n")),
        ("fx_clear", format!("{calm}disableShields = 1\ndisableWeapons = 1\nclearEffects = 2\n")),
        ("fx_hurt", format!("{calm}damageValue = 60\ndamageVariance = 0\n")),
        ("fx_mend", format!("{calm}damageValue = -60\ndamageVariance = 0\n")),
        ("fx_danger", format!("{calm}nebulaType = 1\n")),
        ("fx_danger2", format!("{calm}nebulaType = 2\n")),
        ("fx_hide", format!("{calm}nebulaType = 3\n")),
        ("fx_sap", format!("{calm}disableCrew = 1\n")),
        ("fx_fading", format!("{calm}damageValue = 60\ndamageVariance = 0\nlifeTimer = 2\n")),
        ("fx_spent", format!("{calm}damageValue = 60\ndamageVariance = 0\nlifeTimer = -1\n")),
    ] {
        b = b.unit(nebula(odf, &text));
    }
    // The planner would route round the nebulae; these tests fly through them.
    let off = PathingRules { enabled: false, ..Default::default() };
    Arc::new(b.build().unwrap().with_rules(Rules::default().with_pathing(off)))
}

pub(crate) fn neb(odf: &str, at: Vec3, radius: i32) -> Region {
    Region { kind: RegionKind::Nebula, odf: odf.into(), shape: RegionShape::Sphere { centre: at, radius: Fixed::from_int(radius) } }
}

/// A sim on a map whose minimum corner is the origin (the cells start there).
pub(crate) fn sim_with(regions: Vec<Region>, db: Arc<ContentDb>) -> Sim {
    let mut map = MapDef::empty();
    map.bounds = (Vec3 { x: Fixed::ZERO, y: Fixed::from_int(-500), z: Fixed::ZERO }, Vec3 { x: Fixed::from_int(8000), y: Fixed::from_int(500), z: Fixed::from_int(8000) });
    map.regions = regions;
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: db, players: vec![seat(1), seat(2)], options: GameOptions::default() })
}

fn sim(regions: Vec<Region>) -> Sim {
    sim_with(regions, content(false))
}

pub(crate) fn put(sim: &mut Sim, odf: &str, player: u8, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    sim.spawn_def(key, PlayerId(player), at, (Fixed::ONE, Fixed::ZERO)).unwrap()
}

fn order(sim: &mut Sim, player: u8, kind: Order) -> Vec<SimEvent> {
    sim.step(&[Command { player: PlayerId(player), seq: 0, kind: CommandKind::Order(kind) }]).events
}

pub(crate) fn run(sim: &mut Sim, ticks: u32) -> Vec<SimEvent> {
    (0..ticks).flat_map(|_| sim.step(&[]).events).collect()
}

fn hull(sim: &Sim, id: EntityId) -> Fixed {
    sim.unit(id).unwrap().hull[0]
}

fn near(a: Fixed, b: Fixed) -> bool {
    (a - b).abs() < f(0.01)
}

const O: Vec3 = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::ZERO };

#[test]
fn a_cell_counts_by_its_centre_and_the_craft_height_does_not() {
    let c = v(1000, 1000);
    let r = Fixed::from_int(100);
    // 1099 lies in the cell centred on 1075, 1101 in the one centred on 1125.
    assert!(covers(v(1099, 1000), O, None, c, r));
    assert!(!covers(v(1101, 1000), O, None, c, r), "within the radius, but its cell's centre is not");
    assert!(!covers(v(1100, 1000), O, None, c, r), "on the sphere, but its cell's centre is 125 out");
    let high = Vec3 { y: Fixed::from_int(4000), ..v(1000, 1000) };
    assert!(covers(high, O, None, c, r), "the craft's height is ignored");
    // The nebula's own height counts: (25, 60, 25) is inside 100, (25, 99, 25) is not.
    assert!(covers(v(1000, 1000), O, None, Vec3 { y: Fixed::from_int(60), ..c }, r));
    assert!(!covers(v(1000, 1000), O, None, Vec3 { y: Fixed::from_int(99), ..c }, r));
}

#[test]
fn cells_count_from_the_map_corner_and_nothing_off_the_map_is_inside() {
    let r = Fixed::from_int(40);
    let origin = v(10, 10);
    // From a corner at 10 the cell of 40 is centred on 35; from 0 it would be 25.
    assert!(covers(v(40, 40), origin, None, v(60, 60), r));
    assert!(!covers(v(40, 40), O, None, v(60, 60), r));
    let end = Some(v(100, 100));
    assert!(!covers(v(5, 40), origin, end, v(10, 40), r), "west of the corner");
    assert!(!covers(v(120, 40), origin, end, v(110, 40), r), "past the far edge");
}

#[test]
fn damage_goes_to_the_hull_once_per_kind() {
    let at = v(1000, 1000);
    let burn = |odfs: &[&str]| {
        let mut s = sim(odfs.iter().map(|o| neb(o, at, 300)).collect());
        let id = put(&mut s, "fx_cruiser", 1, at);
        run(&mut s, 30);
        Fixed::from_int(800) - hull(&s, id)
    };
    assert!(near(burn(&["fx_burn"]), Fixed::from_int(60)), "60 per second, shields held at 0: {:?}", burn(&["fx_burn"]));
    assert!(near(burn(&["fx_burn", "fx_burn"]), Fixed::from_int(60)), "two nebulae of one kind act once");
    assert!(near(burn(&["fx_burn", "fx_burn2"]), Fixed::from_int(120)), "two kinds both act");
}

/// A craft that cannot die keeps a tenth of its hull in a damaging nebula in the Armada II family, one
/// point in Native.
#[test]
fn a_nebula_leaves_a_craft_that_cannot_die_its_floor() {
    let at = v(1000, 1000);
    for (profile, tenth) in [(Profile::Sta2Classic, true), (Profile::Fo3, true), (Profile::FleetOps4, true), (Profile::Fo4, true), (Profile::Native, false)] {
        let mut s = sim_with(vec![neb("fx_burn", at, 300)], content_in(false, Some(profile)));
        let id = put(&mut s, "fx_cruiser", 1, at);
        assert!(s.apply_edit(PlayerId::SCRIPT, &crate::command::Edit::Immortal(id, true)));
        let floor = if tenth { s.unit(id).unwrap().hull[1] / Fixed::from_int(10) } else { Fixed::ONE };
        s.units.get_mut(id).unwrap().hull[0] = floor + Fixed::from_int(20);
        run(&mut s, 60);
        let left = hull(&s, id);
        assert!(left >= floor && left < floor + Fixed::ONE, "{profile:?}: {left:?} of {floor:?}");
        if tenth {
            // Below the tenth, the nebula's damage lifts it there.
            s.units.get_mut(id).unwrap().hull[0] = floor / Fixed::from_int(2);
            run(&mut s, 5);
            let left = hull(&s, id);
            assert!(left >= floor && left < floor + Fixed::ONE, "{profile:?}: lifted to {left:?} of {floor:?}");
        }
    }
}

#[test]
fn each_tick_s_damage_varies_by_damage_variance() {
    let at = v(1000, 1000);
    let mut s = sim(vec![neb("fx_flicker", at, 300)]);
    let id = put(&mut s, "fx_cruiser", 1, at);
    run(&mut s, 1);
    let mut hits = Vec::new();
    for _ in 0..60 {
        let before = hull(&s, id);
        run(&mut s, 1);
        hits.push(before - hull(&s, id));
    }
    // (60 + 30 x U[-1, 1]) / 30 per tick: between 1 and 3, not always the same.
    assert!(hits.iter().all(|h| *h >= f(0.99) && *h <= f(3.01)), "{hits:?}");
    assert!(hits.iter().any(|h| *h < f(1.9)) && hits.iter().any(|h| *h > f(2.1)), "the draw varies: {hits:?}");
}

/// A negative `damageValue` with no variance deals nothing: each draw is floored at zero, so it
/// neither harms nor restores hull or shields. Invented values.
#[test]
fn a_negative_damage_without_variance_does_nothing() {
    let at = v(1000, 1000);
    let mut s = sim(vec![neb("fx_mend", at, 300)]);
    let id = put(&mut s, "fx_cruiser", 1, at);
    let cap = s.unit(id).unwrap().shields.caps()[0];
    let u = s.units.get_mut(id).unwrap();
    u.hull[0] = Fixed::from_int(500);
    u.shields.now[0] = cap;
    run(&mut s, 30);
    assert_eq!(hull(&s, id), Fixed::from_int(500));
    assert_eq!(s.unit(id).unwrap().shields.now[0], cap, "no shield above its cap");
}

#[test]
fn a_craft_just_outside_takes_nothing() {
    let mut s = sim(vec![neb("fx_burn", v(1000, 1000), 100)]);
    let inside = put(&mut s, "fx_cruiser", 1, v(1099, 1000));
    let outside = put(&mut s, "fx_cruiser", 1, v(1101, 1000));
    run(&mut s, 30);
    assert!(hull(&s, inside) < Fixed::from_int(800));
    assert_eq!(hull(&s, outside), Fixed::from_int(800));
    assert!(s.unit(outside).unwrap().shields.now[0] > Fixed::ZERO, "its shields are its own");
}

#[test]
fn damage_can_destroy() {
    let at = v(1000, 1000);
    let mut s = sim(vec![neb("fx_burn", at, 300)]);
    let id = put(&mut s, "fx_cruiser", 1, at);
    let events = run(&mut s, 30 * 14);
    assert!(s.unit(id).is_none());
    assert!(events.iter().any(|e| matches!(e, SimEvent::Destroyed { id: d, .. } if *d == id)));
}

/// The fastest the cruiser goes on a long move through the nebula `odf`
/// (none: open space) under `profile`, and its own top speed.
fn top_speed_in(profile: Profile, odf: Option<&str>) -> (Fixed, Fixed) {
    let mut s = sim_with(odf.map(|o| vec![neb(o, v(2500, 1000), 2400)]).unwrap_or_default(), content_in(false, Some(profile)));
    let id = put(&mut s, "fx_cruiser", 1, v(500, 1000));
    order(&mut s, 1, Order::Move { units: vec![id], to: v(4500, 1000), queue: false, mode: None });
    let mut top = Fixed::ZERO;
    for _ in 0..600 {
        s.step(&[]);
        top = top.max(s.unit(id).unwrap().speed);
    }
    let u = s.unit(id).unwrap();
    assert_eq!(u.stats, s.content().unwrap().unit(u.def).unwrap().movement, "the caps last one step only");
    (top, u.stats.max_speed.max(u.stats.warp_speed))
}

/// The Armada II family profiles (Native, Fleet Operations 3 and 4, stock
/// Armada II) all take the measured rule.
const A2_FAMILY: [Profile; 4] = [Profile::Native, Profile::Fo3, Profile::Fo4, Profile::Sta2Classic];

#[test]
fn a2_without_a_fraction_the_speed_is_unchanged() {
    for profile in A2_FAMILY {
        let (open, own) = top_speed_in(profile, None);
        assert!(open > own / Fixed::from_int(2) + f(1.0), "{profile:?}: the open-space run is fast enough to tell: {open:?}");
        // Absent coefficient, a coefficient of 0.65, a limit with coefficient 1:
        // none of them slows the craft.
        for odf in ["fx_slow", "fx_coef", "fx_cap"] {
            let (top, _) = top_speed_in(profile, Some(odf));
            assert_eq!(top, open, "{profile:?} {odf}");
        }
    }
}

#[test]
fn a2_a_max_speed_fraction_caps_at_that_share_of_impulse() {
    for profile in A2_FAMILY {
        let (top, _) = top_speed_in(profile, Some("fx_drag"));
        let impulse = Fixed::from_int(140);
        assert!(top <= impulse * f(0.4f32 as f64) + f(0.01), "{profile:?}: {top:?}");
        assert!(top > impulse * f(0.3), "{profile:?}: {top:?}");
    }
}

/// A kind with a fraction, a coefficient and a limit of 0: the fraction decides
/// (the limit does not hold the craft, the coefficient does not slow it more).
#[test]
fn the_fraction_decides_over_the_coefficient_and_the_limit() {
    let impulse = Fixed::from_int(140);
    for profile in A2_FAMILY.into_iter().chain([Profile::Sta1Classic]) {
        let (top, _) = top_speed_in(profile, Some("fx_mixed"));
        assert!(top <= impulse * f(0.45f32 as f64) + f(0.01), "{profile:?}: {top:?}");
        assert!(top > impulse * f(0.4), "{profile:?}: {top:?}");
    }
}

/// Interim, not measured: Armada I keeps the coefficient rule.
#[test]
fn a1_keeps_the_coefficient_rule() {
    let p = Profile::Sta1Classic;
    let (open, own) = top_speed_in(p, None);
    assert!(open > own / Fixed::from_int(2) + f(1.0), "the open-space run is fast enough to tell: {open:?}");
    let (slow, own) = top_speed_in(p, Some("fx_slow"));
    assert!(slow <= own / Fixed::from_int(2) + f(0.01), "an absent coefficient halves: {slow:?} of {own:?}");
    let (half, own) = top_speed_in(p, Some("fx_coef"));
    assert!(half <= own * f(0.65) + f(0.01) && half > own * f(0.6), "{half:?} of {own:?}");
    let (top, _) = top_speed_in(p, Some("fx_cap"));
    assert!(top <= Fixed::from_int(30) + f(0.01) && top > Fixed::from_int(25), "{top:?}");
    let (drag, _) = top_speed_in(p, Some("fx_drag"));
    assert!(drag <= Fixed::from_int(140) * f(0.4f32 as f64) + f(0.01), "{drag:?}");
}

#[test]
fn regeneration_adds_shields_and_repair_mends_live_systems() {
    let at = v(1000, 1000);
    let drained = |regions: Vec<Region>| {
        let mut s = sim(regions);
        let id = put(&mut s, "fx_cruiser", 1, at);
        s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
        assert!(s.edit_subsystem_damage(id, Subsystem::Engines, Fixed::from_int(50)));
        assert!(s.edit_subsystem_damage(id, Subsystem::Sensors, Fixed::from_int(100)));
        run(&mut s, 30);
        let shields = s.unit(id).unwrap().shields.now[0];
        (shields, s.subsystem_state(id, Subsystem::Engines).unwrap().1, s.subsystem_state(id, Subsystem::Sensors).unwrap().1)
    };
    let (open, engines_open, _) = drained(vec![]);
    let (calm, engines, sensors) = drained(vec![neb("fx_calm", at, 300)]);
    assert!(near(calm - open, Fixed::from_int(30)), "30 a second over the recharge: {:?}", calm - open);
    assert_eq!(engines_open, Fixed::from_int(50));
    assert!(near(engines, Fixed::from_int(47)), "3 a second: {engines:?}");
    assert_eq!(sensors, Fixed::from_int(100), "STA64's own rules leave a destroyed system alone");
}

const EVERY_GAME: [(Profile, bool); 6] = [
    (Profile::Sta2Classic, true), (Profile::Fo3, true), (Profile::FleetOps4, true), (Profile::Fo4, true),
    (Profile::Sta1Classic, false), (Profile::Native, false),
];

/// `repairValue` in the Armada II family also mends a system a hit destroyed, and the system is on again once it is
/// whole. Elsewhere only the craft's own repair, if any, does.
#[test]
fn a_repairing_nebula_brings_a_destroyed_system_back_in_the_armada_ii_family() {
    let at = v(1000, 1000);
    for (profile, mends) in EVERY_GAME {
        let mut s = sim_with(vec![neb("fx_calm", at, 300)], content_in(false, Some(profile)));
        let id = put(&mut s, "fx_cruiser", 1, at);
        assert!(s.edit_subsystem_damage(id, Subsystem::Sensors, Fixed::from_int(100)));
        run(&mut s, 30);
        let left = s.subsystem_state(id, Subsystem::Sensors).unwrap().1;
        // 3 points a second from the nebula, about one from the craft's own repair.
        assert_eq!(left < f(97.5), mends, "{profile:?}: {left:?}");
        if mends {
            run(&mut s, 30 * 40);
            assert_eq!(s.subsystem_state(id, Subsystem::Sensors), Some((true, Fixed::ZERO)), "{profile:?}");
        }
    }
}

/// `disableWeapons` and `disableCrew` in the Armada II family: the systems stay off for a second after the craft has
/// left, also over a save. Elsewhere no timer runs.
#[test]
fn weapons_and_life_support_stay_off_a_second_after_leaving_in_the_armada_ii_family() {
    for (profile, timed) in EVERY_GAME {
        let db = content_in(false, Some(profile));
        let mut s = sim_with(vec![neb("fx_quiet", v(1000, 1000), 120)], db.clone());
        let id = put(&mut s, "fx_cruiser", 1, v(1000, 1000));
        let on = |s: &Sim| [Subsystem::Weapons, Subsystem::LifeSupport].map(|sub| s.subsystem_state(id, sub).unwrap().0);
        s.step(&[]);
        assert_eq!(on(&s), [!timed; 2], "{profile:?}: inside");
        let depart = CommandKind::Edit(crate::command::Edit::Position(id, v(1000, 1300)));
        s.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: depart }]);
        let mut loaded = Sim::from_snapshot(&s.snapshot(), Some(db)).unwrap();
        run(&mut loaded, TICK_HZ - 3);
        assert_eq!(on(&loaded), [!timed; 2], "{profile:?}: just outside");
        loaded.step(&[]);
        assert_eq!(on(&loaded), [true; 2], "{profile:?}: a second later");
    }
}

/// In the Armada II family a damaged system that a nebula switched off comes back only once it is whole.
#[test]
fn a_damaged_system_stays_off_after_the_nebula_until_it_is_whole() {
    for (profile, _) in EVERY_GAME.into_iter().filter(|g| g.1) {
        for damage in [0, 2] {
            let mut s = sim_with(vec![neb("fx_quiet", v(1000, 1000), 120)], content_in(false, Some(profile)));
            let id = put(&mut s, "fx_cruiser", 1, v(1000, 1000));
            assert!(s.edit_subsystem_damage(id, Subsystem::Weapons, Fixed::from_int(damage)));
            s.step(&[]);
            s.units.get_mut(id).unwrap().pos = v(1000, 1300);
            let back = (1..900).find(|_| {
                s.step(&[]);
                s.subsystem_state(id, Subsystem::Weapons).unwrap().0
            });
            let back = back.unwrap_or_else(|| panic!("{profile:?}: the weapons came back"));
            assert_eq!(s.subsystem_state(id, Subsystem::Weapons).unwrap().1, Fixed::ZERO, "{profile:?}: whole again");
            assert_eq!(back > TICK_HZ + 5, damage > 0, "{profile:?}, damage {damage}: after {back} ticks");
        }
    }
}

/// The same for a system with nothing damaged that is short of a maximum a script wrote past its class's points: it
/// stays off after the nebula until the crew has mended it up to that maximum. Before: it stayed off only on a craft
/// that had some other damage.
#[test]
fn a_system_short_of_a_written_maximum_stays_off_after_the_nebula_until_it_is_whole() {
    for (profile, _) in EVERY_GAME.into_iter().filter(|g| g.1) {
        let mut s = sim_with(vec![neb("fx_quiet", v(1000, 1000), 120)], content_in(false, Some(profile)));
        let id = put(&mut s, "fx_cruiser", 1, v(1000, 1000));
        assert!(s.edit_craft_system(id, Subsystem::Weapons, crate::command::SystemField::MaxHitpoints(102)));
        assert!(s.subsystems.get(id).is_none(), "{profile:?}: nothing damaged");
        s.step(&[]);
        s.units.get_mut(id).unwrap().pos = v(1000, 1300);
        let back = (1..900).find(|_| {
            s.step(&[]);
            s.subsystem_state(id, Subsystem::Weapons).unwrap().0
        });
        let back = back.unwrap_or_else(|| panic!("{profile:?}: the weapons came back"));
        let [now, max, _] = s.system_points(id, 1).unwrap();
        assert_eq!((now, max), (Fixed::from_int(102), Fixed::from_int(102)), "{profile:?}: whole again");
        assert!(back > TICK_HZ + 5, "{profile:?}: after {back} ticks");
    }
}

/// `disableWeapons` spares freighters, and colony ships in every game that has them. Life support goes off in both.
#[test]
fn a_weapons_nebula_spares_freighters_and_colony_ships() {
    let at = v(1000, 1000);
    for (profile, timed) in EVERY_GAME {
        let base = content_in(false, Some(profile));
        let mut b = ContentDb::builder().profile(profile).features(base.features().clone());
        for w in base.weapons() {
            b = b.weapon(w.clone());
        }
        for u in base.units() {
            b = b.unit(u.clone());
        }
        let cruiser = base.units().find(|u| u.odf == "fx_cruiser").unwrap();
        for class in ["freighter", "colony"] {
            let mut u = cruiser.clone();
            u.odf = format!("t_{class}");
            u.class = sta_content::ClassLabel::new(class);
            b = b.unit(u);
        }
        let db = Arc::new(b.build().unwrap());
        let mut s = sim_with(vec![neb("fx_quiet", at, 300)], db.clone());
        let ids = ["fx_cruiser", "t_freighter", "t_colony"].map(|odf| put(&mut s, odf, 1, at));
        let inside = s.nebula_contents();
        let holds = s.nebula_systems(&db, &inside);
        let held = ids.map(|id| holds.held.contains(&id));
        assert_eq!(held, [true, false, profile == Profile::Sta1Classic], "{profile:?}");
        assert_eq!(ids.map(|id| holds.life_support_off.contains(&id)), [true; 3], "{profile:?}");
        s.step(&[]);
        let weapons_timed = ids.map(|id| s.specials.a2_held(id, Subsystem::Weapons, s.clock));
        assert_eq!(weapons_timed, [timed, false, false], "{profile:?}");
    }
}

/// No nebula starts a disable timer on the engines, whatever else it switches off, and damaged engines are not held
/// off until they are whole as the other systems are: a craft can always fly out. The shield generator has its own
/// rules (`shields`).
#[test]
fn no_nebula_switches_the_engines_off() {
    let all = nebula("t_all", "disableWeapons = 1\ndisableShields = 1\ndisableCrew = 1\ndisableSensors = 1\ndisableCloak = 1\n");
    let all = all.nebula_effects.unwrap();
    for (profile, _) in EVERY_GAME {
        let db = content_in(false, Some(profile));
        for sub in [Subsystem::Engines, Subsystem::Shields] {
            assert!(!rules::starts_disable_timer(&db, &all, sub), "{profile:?}: {sub:?}");
        }
        let mut s = sim_with(vec![neb("fx_quiet", v(1000, 1000), 120)], db);
        let id = put(&mut s, "fx_cruiser", 1, v(1000, 1000));
        assert!(s.edit_subsystem_damage(id, Subsystem::Engines, Fixed::from_int(50)));
        for _ in 0..TICK_HZ + 5 {
            s.step(&[]);
            assert!(s.subsystem_state(id, Subsystem::Engines).unwrap().0 && !s.system_switched_off(id, 0), "{profile:?}");
        }
    }
}

#[test]
fn nebula_regeneration_waits_for_an_empty_shield_pool_hold() {
    let at = v(1000, 1000);
    let mut s = sim_with(vec![neb("fx_calm", at, 300)], content_in(false, Some(Profile::Sta2Classic)));
    let id = put(&mut s, "fx_cruiser", 1, at);
    s.units.get_mut(id).unwrap().shields.now[0] = Fixed::ZERO;
    s.zero_shield_holds.hold(id, 0, 2);
    run(&mut s, 2);
    assert_eq!(s.unit(id).unwrap().shields.now[0], Fixed::ZERO);
    run(&mut s, 1);
    assert!(s.unit(id).unwrap().shields.now[0] > Fixed::ZERO);
}

#[test]
fn sensor_nebula_uses_damaged_scan_and_preserves_the_one_second_hold_across_saves() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
        let source = content_in(false, Some(profile));
        let mut builder = ContentDb::builder().profile(profile).features(source.features().clone());
        for weapon in source.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in source.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_cruiser" {
                unit.stats.damaged_scan = Some(Fixed::from_int(100));
            }
            builder = builder.unit(unit);
        }
        let db = Arc::new(builder.unit(nebula("sensor_haze", "disableSensors = 1")).build().unwrap());
        let mut sim = sim_with(vec![neb("sensor_haze", v(1000, 1000), 120)], db.clone());
        let ship = put(&mut sim, "fx_cruiser", 1, v(1000, 1000));
        let target = put(&mut sim, "fx_frigate", 2, v(1500, 1300));
        let sees_target = |sim: &Sim| sim.view().visible_to(PlayerId(1)).into_iter().any(|unit| unit.id == target);
        assert!(sees_target(&sim));
        sim.step(&[]);
        assert_eq!(sim.view().sensor_range_overrides, [(ship, Fixed::from_int(100))]);
        assert!(!sees_target(&sim));
        assert!(!sim.subsystem_state(ship, Subsystem::Sensors).unwrap().0);

        let depart = Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(
            crate::command::Edit::Position(ship, v(1000, 1300)),
        ) };
        sim.step(&[depart]);
        assert!(!sees_target(&sim));
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        run(&mut loaded, TICK_HZ - 3);
        assert!(!sees_target(&loaded));
        assert_eq!(loaded.view().sensor_range_overrides, [(ship, Fixed::from_int(100))]);
        loaded.step(&[]);
        assert!(sees_target(&loaded));
        assert!(loaded.view().sensor_range_overrides.is_empty());
        assert!(loaded.subsystem_state(ship, Subsystem::Sensors).unwrap().0);
    }
}

#[test]
fn weapons_hold_fire_inside() {
    let fired = |regions: Vec<Region>| {
        let mut s = sim(regions);
        let a = put(&mut s, "fx_cruiser", 1, v(1000, 1000));
        let _b = put(&mut s, "fx_frigate", 2, v(1200, 1000));
        run(&mut s, 150).iter().filter(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == a)).count()
    };
    assert!(fired(vec![]) > 0, "the cruiser fires in open space");
    assert_eq!(fired(vec![neb("fx_quiet", v(1100, 1000), 400)]), 0);
}

#[test]
fn life_support_off_drains_crew_under_the_casualty_model() {
    let crew = |regions: Vec<Region>| {
        let mut s = sim_with(regions, content(true));
        let id = put(&mut s, "fx_cruiser", 1, v(1000, 1000));
        run(&mut s, 30);
        s.unit(id).unwrap().crew.unwrap()[0]
    };
    assert_eq!(crew(vec![]), Fixed::from_int(300));
    assert!(crew(vec![neb("fx_quiet", v(1000, 1000), 300)]) < Fixed::from_int(300));
}

#[test]
fn no_cloak_inside() {
    let cloaked = |regions: Vec<Region>| {
        let mut s = sim(regions);
        let id = put(&mut s, "fx_cloaker", 1, v(1000, 1000));
        order(&mut s, 1, Order::Cloak { units: vec![id], on: true });
        run(&mut s, 60);
        s.specials.cloak_state(id)
    };
    assert_eq!(cloaked(vec![]), Some(CloakState::Cloaked));
    assert_ne!(cloaked(vec![neb("fx_quiet", v(1000, 1000), 300)]), Some(CloakState::Cloaked));
}

/// Armada II family (read from the executables, static): the nebula's effect routine returns at
/// once for a phased craft, so a fully phase-cloaked craft keeps its cloak in a `disableCloak`
/// nebula; a plain cloak is decloaked once fully cloaked.
#[test]
fn a_phased_craft_takes_no_nebula_effect() {
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        // Cloaked outside, then moved in: the Fleet Operations decloak would also stop an engage.
        let cloaked = |odf: &str| {
            let mut s = sim_with(vec![neb("fx_quiet", v(1000, 1000), 300)], content_in(false, Some(profile)));
            let id = put(&mut s, odf, 1, v(4000, 4000));
            order(&mut s, 1, Order::Cloak { units: vec![id], on: true });
            run(&mut s, 40);
            s.units.get_mut(id).unwrap().pos = v(1000, 1000);
            run(&mut s, 20);
            s.specials.cloak_state(id)
        };
        assert_eq!(cloaked("fx_cloaker_phase"), Some(CloakState::Cloaked), "{profile:?}");
        assert_ne!(cloaked("fx_cloaker_plain"), Some(CloakState::Cloaked), "{profile:?}");
    }
}

/// Stock Armada II's nebula decloak acts only on a full cloak: an engaging craft finishes its
/// engage first; the Fleet Operations hooks' decloak takes the engage straight into a full
/// disengage (read from the executables and the hook DLLs, static). Armada I's nebula call is not
/// traced and keeps STA64's earlier rule: the engage is stopped at once.
#[test]
fn a_disable_cloak_nebula_lets_a_stock_engage_finish() {
    for (profile, finishes) in [(Profile::Sta2Classic, true), (Profile::Fo3, false), (Profile::Sta1Classic, false)] {
        let mut s = sim_with(vec![neb("fx_quiet", v(1000, 1000), 300)], content_in(false, Some(profile)));
        let id = put(&mut s, "fx_cloaker_plain", 1, v(1000, 1000));
        let mut ev = order(&mut s, 1, Order::Cloak { units: vec![id], on: true });
        ev.extend(run(&mut s, 40));
        let became_cloaked = ev.iter().any(|e| matches!(e, SimEvent::CloakChanged { on: true, .. }));
        assert_eq!(became_cloaked, finishes, "{profile:?}");
        assert!(!matches!(s.specials.cloak_state(id), Some(CloakState::Cloaked | CloakState::Engaging(_))), "{profile:?}");
    }
}

#[test]
fn a_map_without_effect_nebulae_has_no_rows() {
    let mut s = sim(vec![]);
    assert!(s.nebula_contents().is_empty());
}

#[test]
fn nebula_repair_skips_a_permanently_disabled_system_in_the_armada_ii_family() {
    use crate::command::{Edit, SystemField};
    let at = v(1000, 1000);
    // Content built without a profile (STA64's own) keeps mending it.
    for (profile, flagged, held) in [(Some(Profile::Fo4), true, true), (Some(Profile::Fo4), false, false), (Some(Profile::Sta2Classic), true, true), (None, true, false)] {
        let mut s = sim_with(vec![neb("fx_calm", at, 300)], content_with_delay(false, profile, None));
        let id = put(&mut s, "fx_cruiser", 1, at);
        assert!(s.edit_subsystem_damage(id, Subsystem::Engines, Fixed::from_int(50)));
        if flagged {
            let edit = Edit::CraftSystem(id, Subsystem::Engines, SystemField::PermanentDisable(true));
            s.step(&[Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(edit) }]);
        }
        run(&mut s, 30);
        let damage = s.subsystem_state(id, Subsystem::Engines).unwrap().1;
        assert_eq!(damage == Fixed::from_int(50), held, "{profile:?} flagged {flagged}: {damage:?}");
    }
}

#[test]
fn armada_one_weapons_destroyed_by_a_nebula_resume_after_full_repair() {
    let profile = Profile::Sta1Classic;
    let mut craft = UnitDef::new("fx_tug", "craft");
    craft.hull = f(100.);
    craft.crew = f(50.);
    craft.maximum_crew = Some(f(50.));
    craft.system_hit_points[1] = Fixed::ONE;
    craft.casualty.system_hit_percent[1] = f(100.);
    craft.casualty.hull_hit_percent = Some(Fixed::ZERO);
    craft.repair.system_times[1] = Some(Fixed::ONE);
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(craft).unit(nebula("fx_burn", "damageValue = 60\ndamageVariance = 0\n")).build().unwrap();
    let at = v(1000, 1000);
    let mut sim = sim_with(vec![neb("fx_burn", at, 100)], Arc::new(db));
    let tug = put(&mut sim, "fx_tug", 1, at);
    sim.step(&[]);
    assert!(!sim.subsystem_state(tug, Subsystem::Weapons).unwrap().0);
    sim.units.get_mut(tug).unwrap().pos = v(1500, 1500);
    run(&mut sim, 60);
    assert_eq!(sim.subsystem_state(tug, Subsystem::Weapons), Some((true, Fixed::ZERO)));
}

/// `clearEffects` takes a special's hold off a craft inside, and the nebula's own holds never act beside it (read from
/// the executables, static; every game alike). Before: the key did nothing.
#[test]
fn a_clearing_nebula_ends_what_specials_hold_and_holds_nothing_itself() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (kind, cleared) in [("fx_clear", true), ("fx_danger", false)] {
            let mut s = sim_with(vec![neb(kind, v(1000, 1000), 300)], content_in(false, Some(profile)));
            let id = put(&mut s, "fx_cruiser", 1, v(1000, 1000));
            s.specials.hold_engines_for_test(id, 1000);
            run(&mut s, 3);
            let held = s.specials.engines_held(id, s.clock);
            assert_eq!(held, !cleared, "{profile:?} {kind}");
            let u = s.unit(id).unwrap();
            assert!(u.shields.now.iter().any(|p| *p > Fixed::ZERO) || u.shields.max == Fixed::ZERO, "{profile:?} {kind}: its shields stay up");
        }
    }
}
