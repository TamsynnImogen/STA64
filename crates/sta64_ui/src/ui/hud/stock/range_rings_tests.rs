use std::sync::Arc;

use bevy::ecs::system::RunSystemOnce;
use sta_content::{DefRef, Hardpoint, TechTree, WeaponKind};
use sta_sim::sensors::{SightDisc, SightMap};
use sta_sim::{PlayerId, Vec3 as SimVec3, WorldView};

use super::*;

const HOOKS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

/// A weapon with the ordnance `mode`: weapons of one `mode` are equivalent. With its `showRange`, `visibleRange` and `range`.
fn weapon(name: &str, mode: &str, show: bool, visible: Option<i32>, range: i32) -> WeaponDef {
    let mut w = WeaponDef::new(name, "phaser", WeaponKind::Beam);
    w.ordnance_name = Some(mode.to_owned());
    w.status_match.weapon_type = "phaser".to_owned();
    w.status_match.button_slot = 1;
    w.status_match.ordnance = Some(mode.to_owned());
    w.range = n(range);
    w.fleet_policy.display_range = show;
    w.fleet_policy.visible_range = visible.map(n);
    w
}

fn special(mut w: WeaponDef) -> WeaponDef {
    w.base.special = Some(true);
    w
}

/// One craft class `ship_<n>` per weapon list, and craft `n + 1` of each, own, selected, at x = 100 (n + 1).
fn feed(profile: Profile, weapons: Vec<WeaponDef>, ships: &[&[&str]]) -> HudFeed {
    let mut build = ContentDb::builder().profile(profile).features(profile.features());
    for w in weapons {
        build = build.weapon(w);
    }
    for (index, mounts) in ships.iter().enumerate() {
        let mut ship = UnitDef::new(&format!("ship_{index}"), "craft");
        ship.sensor = n(700);
        ship.hardpoints = mounts.iter().map(|&w| Hardpoint { weapon: DefRef::new(w), node: String::new(), arc: None }).collect();
        build = build.unit(ship);
    }
    let db = Arc::new(build.build().unwrap());
    let units: Vec<_> = (0..ships.len()).map(|index| UnitView {
        id: EntityId(index as u32 + 1), def: db.key(&format!("ship_{index}")).unwrap(), owner: PlayerId(1),
        pos: SimVec3 { x: n(100 * (index as i32 + 1)), ..SimVec3::ZERO }, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None, autonomy: None,
        flags: UnitFlags::SELECTABLE, progress: None,
    }).collect();
    HudFeed {
        selected: units.iter().map(|u| u.id).collect(),
        view: Arc::new(WorldView { units, ..Default::default() }),
        player: PlayerId(1), content: Some(db), ..Default::default()
    }
}

fn key(feed: &HudFeed, name: &str) -> ContentKey {
    feed.content.as_deref().unwrap().key(name).unwrap()
}

fn drawn(feed: &HudFeed, pointed: Pointed) -> Vec<(u32, f32, Color)> {
    rings(feed, pointed).into_iter().map(|r| (r.unit.0, r.radius, r.colour)).collect()
}

#[test]
fn a_button_draws_each_crafts_own_weapon_once() {
    let weapons = || vec![
        weapon("near", "ray", true, Some(50), 300), weapon("far", "ray", true, None, 400),
        weapon("quiet", "ray", false, Some(60), 300), weapon("other", "glow", true, None, 300),
    ];
    // The third craft carries two weapons of the mode, the first counts; the fourth hides its range; the fifth has none.
    let ships: [&[&str]; 5] = [&["near"], &["other", "far"], &["near", "far"], &["quiet", "near"], &["other"]];
    for (profile, colour) in [(Profile::Fo3, PURPLE), (Profile::FleetOps4, RED), (Profile::Fo4, RED)] {
        let feed = feed(profile, weapons(), &ships);
        let rings = drawn(&feed, Pointed::Button(key(&feed, "near")));
        assert_eq!(rings, vec![(1, 50.0, colour), (2, 400.0, colour), (3, 50.0, colour)], "{profile:?}");
    }
}

#[test]
fn a_foreign_or_dying_craft_has_no_ring() {
    let mut feed = feed(Profile::Fo4, vec![weapon("near", "ray", true, None, 300)], &[&["near"], &["near"], &["near"]]);
    let view = Arc::make_mut(&mut feed.view);
    view.units[0].owner = PlayerId(2);
    view.units[1].flags = UnitFlags::DYING;
    assert_eq!(drawn(&feed, Pointed::Button(key(&feed, "near"))), vec![(3, 300.0, RED)]);
    assert!(drawn(&feed, Pointed::Weapons(EntityId(1))).is_empty());
    assert!(drawn(&feed, Pointed::Sensors(EntityId(2))).is_empty());
}

#[test]
fn a_foreign_craft_out_of_sight_has_no_ring() {
    let mut feed = feed(Profile::Fo4, vec![weapon("near", "ray", true, None, 300)], &[&["near"], &["near"]]);
    let near = key(&feed, "near");
    let picture = |feed: &HudFeed, id| drawn(feed, Pointed::Picture(EntityId(id), near)).len();
    let view = Arc::make_mut(&mut feed.view);
    view.units[0].owner = PlayerId(2);
    view.visibility = vec![(PlayerId(1), vec![EntityId(1), EntityId(2)])];
    assert_eq!((picture(&feed, 1), picture(&feed, 2)), (1, 1), "in sight");
    // It cloaks, or the fog closes over it, while its card is still up.
    Arc::make_mut(&mut feed.view).visibility = vec![(PlayerId(1), vec![EntityId(2)])];
    assert_eq!((picture(&feed, 1), picture(&feed, 2)), (0, 1));
    assert!(drawn(&feed, Pointed::Weapons(EntityId(1))).is_empty());
    assert!(drawn(&feed, Pointed::Sensors(EntityId(1))).is_empty());
}

#[test]
fn the_first_equivalent_weapon_of_the_craft_counts_special_or_not() {
    // Two equivalent guns: both pictures draw the first one's ring.
    let guns = vec![weapon("short", "ray", true, None, 300), weapon("long", "ray", true, None, 500)];
    let two = feed(Profile::Fo4, guns, &[&["short", "long"]]);
    for picture in ["short", "long"] {
        assert_eq!(drawn(&two, Pointed::Picture(EntityId(1), key(&two, picture))), vec![(1, 300.0, RED)], "{picture}");
    }
    // A special weapon's button finds a regular weapon that is its equivalent.
    let mixed = vec![special(weapon("lance", "ray", true, None, 600)), weapon("gun", "ray", true, None, 200)];
    let mixed = feed(Profile::Fo4, mixed, &[&["lance"], &["gun"]]);
    assert_eq!(drawn(&mixed, Pointed::Button(key(&mixed, "lance"))), vec![(1, 600.0, RED), (2, 200.0, RED)]);
}

#[test]
fn a_picture_draws_the_ring_of_its_craft_alone() {
    let feed = feed(Profile::Fo4, vec![weapon("near", "ray", true, None, 300)], &[&["near"], &["near"]]);
    assert_eq!(drawn(&feed, Pointed::Picture(EntityId(2), key(&feed, "near"))), vec![(2, 300.0, RED)]);
}

#[test]
fn a_special_weapons_picture_waits_for_its_research() {
    for (profile, asks_key, draws) in [
        (Profile::FleetOps4, false, false), (Profile::Fo4, false, false),
        (Profile::Fo3, false, true), (Profile::Fo3, true, false),
    ] {
        let mut lance = special(weapon("lance", "ray", true, None, 300));
        lance.fleet_policy.hide_without_tech = asks_key;
        let mut feed = feed(profile, vec![lance, weapon("gun", "slug", true, None, 200)], &[&["lance", "gun"], &[]]);
        let tree = |text: &str| TechTree::parse("tree.tt", text).0;
        let db = (**feed.content.as_ref().unwrap()).clone();
        let picture = |feed: &HudFeed, name: &str| !drawn(feed, Pointed::Picture(EntityId(1), key(feed, name))).is_empty();
        // Nobody holds a `lab`; the player holds a `ship_1`.
        feed.content = Some(Arc::new(db.clone().with_tech_tree(tree("lance 1 lab\ngun 1 lab\nlab 0\n"))));
        assert_eq!(picture(&feed, "lance"), draws, "{profile:?} {asks_key}");
        assert!(picture(&feed, "gun"), "a regular weapon never asks, {profile:?}");
        feed.content = Some(Arc::new(db.with_tech_tree(tree("lance 1 ship_1\nship_1 0\n"))));
        assert!(picture(&feed, "lance"), "researched, {profile:?}");
    }
}

#[test]
fn the_authored_radius_is_taken_as_written() {
    for (written, radius) in [(Some(0), None), (Some(-40), Some(40.0)), (None, Some(300.0))] {
        let feed = feed(Profile::Fo4, vec![weapon("near", "ray", true, written, 300)], &[&["near"]]);
        let rings = drawn(&feed, Pointed::Button(key(&feed, "near")));
        assert_eq!(rings.first().map(|r| r.1), radius, "{written:?}");
    }
}

#[test]
fn the_weapons_system_shows_the_longest_reach_of_all_and_of_the_regular_weapons() {
    let weapons = || vec![weapon("gun", "slug", false, Some(5), 200), weapon("beam", "ray", false, None, 250), special(weapon("lance", "glow", false, None, 600))];
    for profile in HOOKS {
        let feed = feed(profile, weapons(), &[&["gun", "beam", "lance"], &["lance"], &[]]);
        assert_eq!(drawn(&feed, Pointed::Weapons(EntityId(1))), vec![(1, 600.0, CYAN), (1, 250.0, RED)], "{profile:?}");
        assert_eq!(drawn(&feed, Pointed::Weapons(EntityId(2))), vec![(2, 600.0, CYAN)], "{profile:?}");
        assert!(drawn(&feed, Pointed::Weapons(EntityId(3))).is_empty(), "{profile:?}");
    }
}

#[test]
fn the_sensors_show_the_range_the_craft_scans_at_now() {
    let mut feed = feed(Profile::Fo4, Vec::new(), &[&[], &[], &[], &[]]);
    assert_eq!(drawn(&feed, Pointed::Sensors(EntityId(1))), vec![(1, 700.0, GREEN)], "no sensor pass: the class's");
    // The first craft's sensors have failed; another scanner stands on the second's spot; the third is blind; the
    // fourth uncovers explored ground only.
    let disc = |x: i32, range: i32| SightDisc { x: n(x), z: Fixed::ZERO, range: n(range) };
    Arc::make_mut(&mut feed.view).sight = Some(SightMap {
        own: vec![(PlayerId(1), vec![disc(100, 80), disc(200, 90), disc(200, 700)]), (PlayerId(2), vec![disc(300, 500)])],
        explored: vec![(PlayerId(1), vec![disc(400, 650)])],
        ..Default::default()
    });
    assert_eq!(drawn(&feed, Pointed::Sensors(EntityId(4))), vec![(4, 650.0, GREEN)]);
    assert_eq!(drawn(&feed, Pointed::Sensors(EntityId(1))), vec![(1, 80.0, GREEN)]);
    assert_eq!(drawn(&feed, Pointed::Sensors(EntityId(2))), vec![(2, 700.0, GREEN)]);
    assert!(drawn(&feed, Pointed::Sensors(EntityId(3))).is_empty());
}

#[test]
fn a_building_in_placement_shows_its_scan_and_regular_weapon_range() {
    let weapons = || vec![weapon("gun", "slug", false, None, 200), special(weapon("lance", "glow", false, None, 600))];
    for profile in Profile::ALL {
        let feed = feed(profile, weapons(), &[&["gun", "lance"]]);
        let want = if HOOKS.contains(&profile) { vec![(700.0, SITE_GREEN), (200.0, RED)] } else { Vec::new() };
        assert_eq!(site_rings(feed.content.as_deref().unwrap(), key(&feed, "ship_0")), want, "{profile:?}");
    }
}

#[test]
fn games_without_the_hooks_draw_no_rings() {
    for profile in Profile::ALL.into_iter().filter(|p| !HOOKS.contains(p)) {
        let feed = feed(profile, vec![weapon("near", "ray", true, None, 300)], &[&["near"]]);
        let near = key(&feed, "near");
        let id = EntityId(1);
        for pointed in [Pointed::Button(near), Pointed::Picture(id, near), Pointed::Sensors(id), Pointed::Weapons(id)] {
            assert!(drawn(&feed, pointed).is_empty(), "{profile:?} {pointed:?}");
        }
    }
}

#[test]
fn the_thing_under_the_pointer_picks_the_rings() {
    let feed = feed(Profile::Fo4, vec![weapon("near", "ray", true, None, 300)], &[&["near"]]);
    let near = key(&feed, "near");
    let mut world = World::new();
    let backdrop = world.spawn_empty().id();
    let picture = world.spawn(WeaponIcon::for_tests(backdrop, EntityId(1), near)).id();
    let system = |world: &mut World, index| world.spawn(ReadoutTarget(EntityId(1), Readout::System(index))).id();
    let (sensors, weapons, engines) = (system(&mut world, SENSORS), system(&mut world, WEAPONS), system(&mut world, 0));
    world.insert_resource(feed);
    world.insert_resource(TipHover::default());
    let here = Vec3::new(100.0, 0.0, 0.0);
    let mut show = |target: Option<Entity>| {
        world.resource_mut::<TipHover>().target = target;
        world.run_system_once(circles).unwrap()
    };
    assert!(show(None).is_empty());
    assert_eq!(show(Some(picture)), vec![(here, 300.0, RED)]);
    assert_eq!(show(Some(sensors)), vec![(here, 700.0, GREEN)]);
    assert_eq!(show(Some(weapons)), vec![(here, 300.0, CYAN), (here, 300.0, RED)]);
    assert!(show(Some(engines)).is_empty());
    assert!(show(Some(backdrop)).is_empty());
    // The ring stands at the drawn craft, not at the sim's last step.
    let hull = world.spawn(GlobalTransform::from_xyz(130.0, 5.0, 0.0)).id();
    world.insert_resource(SimEntities([(EntityId(1), hull)].into()));
    world.resource_mut::<TipHover>().target = Some(picture);
    assert_eq!(world.run_system_once(circles).unwrap(), vec![(Vec3::new(130.0, 5.0, 0.0), 300.0, RED)]);
}

/// The pointer on the sensor or the weapon icon under an own unit draws the unit's rings, unless the HUD is under it.
#[test]
fn a_system_icon_under_a_unit_picks_its_rings() {
    use crate::input::orders::Aim;
    use crate::input::select::AimState;
    use crate::render::overlays::systems::SystemIcon;
    let mut world = World::new();
    world.insert_resource(feed(Profile::Fo4, vec![weapon("near", "ray", true, None, 300)], &[&["near"]]));
    world.insert_resource(TipHover::default());
    world.insert_resource(HudPointer::default());
    world.insert_resource(UiScale(2.0));
    for place in 0..5u8 {
        let node = Node { left: Val::Px(20.0 * f32::from(place)), top: Val::Px(40.0), width: Val::Px(10.0), height: Val::Px(10.0), ..default() };
        world.spawn((SystemIcon { unit: EntityId(1), place }, node));
    }
    let here = Vec3::new(100.0, 0.0, 0.0);
    // In window pixels, twice the nodes' own.
    let at = |world: &mut World, x: f32, y: f32| {
        let ray = Ray3d { origin: Vec3::ZERO, direction: Dir3::NEG_Y };
        world.insert_resource(Aim(Some(AimState { cursor: Vec2::new(x, y), ray, clip_from_world: Mat4::IDENTITY, size: Vec2::splat(200.0) })));
        world.run_system_once(circles).unwrap()
    };
    // From the left: shields, engines, life support, sensors, weapons.
    for x in [10.0, 50.0, 90.0] {
        assert!(at(&mut world, x, 90.0).is_empty(), "{x}");
    }
    assert_eq!(at(&mut world, 130.0, 90.0), vec![(here, 700.0, GREEN)]);
    assert_eq!(at(&mut world, 170.0, 90.0), vec![(here, 300.0, CYAN), (here, 300.0, RED)]);
    assert!(at(&mut world, 130.0, 120.0).is_empty(), "below the icon");
    world.resource_mut::<HudPointer>().0 = true;
    assert!(at(&mut world, 130.0, 90.0).is_empty(), "a panel is over it");
}

/// A craft with one special weapon that has a palette button in place 3.
fn button_feed() -> HudFeed {
    let mut lance = special(weapon("lance", "ray", true, None, 300));
    lance.a2_special = Some(sta_content::A2SpecialDef {
        target: sta_content::A2Target::Immediate, effect: sta_content::A2Effect::RestoreShields(Fixed::ONE),
        duration: 0, flight: 0, max_targets: 1, hit_condition: 0, projectile: false,
    });
    lance.raw = Arc::new(sta_odf::resolve("lance", &mut |_| Some("buttonSlot = 3\n".into())).unwrap());
    feed(Profile::Fo4, vec![lance], &[&["lance"]])
}

#[test]
fn a_special_weapons_button_draws_its_ring_greyed_or_not() {
    use crate::ui::notices::{NoticePlugin, Tooltip};
    use crate::shared::widgets::WidgetState;
    use bevy::picking::{backend::HitData, events::{Pointer, PointerEnter, PointerLeave}, pointer::{Location, PointerId}};
    let mut app = App::new();
    NoticePlugin.build(&mut app);
    app.insert_resource(button_feed());
    let ring = vec![(Vec3::new(100.0, 0.0, 0.0), 300.0, RED)];
    // `TargetMode::RailSpecial(2)`: the third place of Armada I's speed rail, which counts from zero.
    for (act, want) in [
        (Act::Special(3), &ring), (Act::Target(TargetMode::Special(3)), &ring),
        (Act::RailSpecial(2), &ring), (Act::Target(TargetMode::RailSpecial(2)), &ring),
        (Act::Special(4), &Vec::new()), (Act::Stop, &Vec::new()),
    ] {
        for state in [WidgetState::Normal, WidgetState::Disabled] {
            let entity = app.world_mut().spawn((GridCell(act.clone()), state, Tooltip::new("Lance"))).id();
            let pointer = Pointer::new(PointerId::Mouse, Location {
                target: bevy::camera::NormalizedRenderTarget::None { width: 128, height: 128 },
                position: Vec2::ZERO,
            });
            let hit = HitData::new(entity, 0.0, None, None);
            app.world_mut().trigger(PointerEnter { entity, pointer: pointer.clone(), hit: hit.clone(), is_in_bounds: true });
            assert_eq!(&app.world_mut().run_system_once(circles).unwrap(), want, "{act:?} {state:?}");
            app.world_mut().trigger(PointerLeave { entity, pointer, hit, was_in_bounds: true });
            assert!(app.world_mut().run_system_once(circles).unwrap().is_empty(), "left, {act:?} {state:?}");
        }
    }
}
