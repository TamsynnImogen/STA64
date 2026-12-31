use super::*;
use bevy::ecs::system::RunSystemOnce;
use sta_sim::{Fixed, PlayerId};

fn sys(enabled: bool, now: i32) -> SystemAppearance {
    SystemAppearance { enabled, health: [Fixed::from_int(now), Fixed::from_int(100)] }
}

#[test]
fn only_a_system_that_does_not_work_has_an_icon() {
    assert_eq!(state_of(&sys(true, 100), false, false), None, "whole");
    assert_eq!(state_of(&sys(true, 1), false, false), None, "damaged, but it works");
    assert_eq!(state_of(&sys(false, 0), false, false), Some(State { to_repair: 1.0, held: false }), "destroyed");
    assert_eq!(state_of(&sys(false, 25), false, false), Some(State { to_repair: 0.75, held: false }), "under repair");
    assert_eq!(state_of(&sys(false, 100), true, false), Some(State { to_repair: 0.0, held: true }), "switched off");
    // The sim switches every system of a derelict off, which sets its held bit too.
    assert_eq!(state_of(&sys(false, 50), true, true), Some(State { to_repair: 0.5, held: false }), "a derelict's does not blink");
    assert_eq!(state_of(&sys(false, 100), true, true), Some(State { to_repair: 0.0, held: false }), "nor a whole one's");
    let none = SystemAppearance { enabled: false, health: [Fixed::ZERO; 2] };
    assert_eq!(state_of(&none, true, true), None, "the class has no such system");
}

/// A ship of the sim under `profile` whose five systems have 50 hit points each, after `edits`: its icons' states from
/// left to right (shields, engines, life support, sensors, weapons). `crew`: at the start, and the capacity.
fn states_in_the_sim(profile: Profile, crew: [i32; 2], edits: &dyn Fn(EntityId) -> Vec<sta_sim::command::Edit>) -> [Option<State>; COUNT] {
    use sta_sim::command::{Command, CommandKind};
    use sta_sim::WorldSource;
    let mut ship = sta_content::UnitDef::new("t_ship", "craft");
    ship.hull = Fixed::from_int(100);
    ship.crew = Fixed::from_int(crew[0]);
    ship.maximum_crew = Some(Fixed::from_int(crew[1]));
    ship.system_hit_points = [Fixed::from_int(50); 5];
    let db = std::sync::Arc::new(sta_content::ContentDb::builder().profile(profile).features(profile.features()).unit(ship).build().unwrap());
    let mut sim = sta_sim::Sim::from_setup(&sta_sim::setup::GameSetup {
        seed: 1, map: std::sync::Arc::new(sta_content::MapDef::empty()), content: db.clone(), players: Vec::new(), options: Default::default(),
    });
    let id = sim.spawn_def(db.key("t_ship").unwrap(), PlayerId(0), sta_sim::Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    for edit in edits(id) {
        sim.step(&[Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(edit) }]);
    }
    let view = sim.view();
    states_of(&view, view.unit(id).unwrap(), view.appearance.systems(id).unwrap())
}

#[test]
fn a_ship_of_the_sim_shows_its_destroyed_systems_and_a_derelict_all_of_them_without_blinking() {
    use sta_sim::command::{Edit, Subsystem};
    let hit = |id, system, points| Edit::SubsystemDamage(id, system, Fixed::from_int(points));
    for profile in Profile::ALL.into_iter().filter(|p| p.is_armada2()) {
        let [shields, engines, life, sensors, weapons] = states_in_the_sim(profile, [100, 100], &|id| vec![hit(id, Subsystem::Weapons, 60), hit(id, Subsystem::Engines, 20)]);
        assert_eq!([shields, engines, life, sensors], [None; 4], "{profile:?}: the damaged engines work");
        assert!(weapons.is_some_and(|s| s.to_repair > 0.9 && !s.held), "{profile:?}: {weapons:?}");
        let states = states_in_the_sim(profile, [100, 100], &|id| vec![hit(id, Subsystem::Engines, 20), Edit::UnitCrew(id, Fixed::ZERO)]);
        assert!(states.iter().all(|s| s.is_some_and(|s| !s.held)), "{profile:?}: {states:?}");
        assert!(states[1].is_some_and(|s| s.to_repair > 0.2 && s.to_repair < 0.5) && states[0].is_some_and(|s| s.to_repair == 0.0), "{profile:?}: {states:?}");
    }
}

#[test]
fn a_ship_without_crew_is_no_derelict() {
    for profile in Profile::ALL.into_iter().filter(|p| p.is_armada2()) {
        for crew in [[0, 0], [0, 100]] {
            assert_eq!(states_in_the_sim(profile, crew, &|_| vec![]), [None; COUNT], "{profile:?}: {crew:?}");
        }
        let off = |id| vec![sta_sim::command::Edit::Subsystem(id, sta_sim::command::Subsystem::Sensors, false)];
        let blinking = Some(State { to_repair: 0.0, held: true });
        assert_eq!(states_in_the_sim(profile, [0, 0], &off), [None, None, None, blinking, None], "{profile:?}: switched off");
    }
}

#[test]
fn a_destroyed_system_is_red_by_what_is_left_to_repair_and_a_held_one_blinks_yellow() {
    let paint = |to_repair, held, blink| Paint::new(State { to_repair, held }, blink, 1.0, RED, YELLOW);
    let grey = [GROUND; 3];
    assert_eq!(paint(1.0, false, true), Paint { inside: RED, outside: grey, share: 1.0 });
    assert_eq!(paint(0.5, false, true), Paint { inside: RED, outside: grey, share: 0.5 });
    assert_eq!(paint(0.995, false, false).share, 1.0);
    assert_eq!(paint(0.005, false, false).share, 0.0);
    assert_eq!(paint(0.5, true, false), paint(0.5, false, false), "between two blinks the repair shows");
    assert_eq!(paint(0.5, true, true), Paint { inside: YELLOW, outside: YELLOW, share: 0.0 });
    assert_eq!([0.0, 0.3, 0.5, 0.7, 0.9].map(blink_on), [false, false, true, true, false]);
}

#[test]
fn the_strength_and_the_colours_per_game() {
    for profile in Profile::ALL {
        let expected = match profile {
            Profile::Fo4 => (1.0, true),
            Profile::Native | Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => (0.5, false),
        };
        let look = game_look(profile, true, 0.0);
        assert_eq!((look.strength, look.sheet_colours), expected, "{profile:?}");
    }
    assert_eq!([0.5, 0.75, 1.0].map(|fade| game_look(Profile::Sta2Classic, false, fade).strength), [0.0, 0.25, 0.5], "with the readout");
}

#[test]
fn a_sheet_colour_that_is_missing_or_black_is_the_fixed_one() {
    let style = SystemIconStyle::from_cfg(None, [None, Some(Rect::new(1.0, 2.0, 11.0, 12.0)), None, None, None], Some(Color::BLACK), Some(Color::srgb(0.25, 0.5, 0.75)));
    assert_eq!((style.critical, style.disabled), (RED, [0.25, 0.5, 0.75]));
    assert_eq!(style.rects[1], Rect::new(1.0, 2.0, 11.0, 12.0));
    assert_eq!(style.rects[0], SystemIconStyle::default().rects[0]);
    assert_eq!(style.sprite, SPRITE);
    assert_eq!(SystemIconStyle::from_cfg(Some(" t_icons "), [None; COUNT], None, None).sprite, "t_icons");
    assert_eq!(SystemIconStyle::from_cfg(Some(""), [None; COUNT], None, None).sprite, SPRITE, "an empty name is none");
}

#[test]
fn the_row_lies_under_the_box_and_scales_with_the_window() {
    let b = Rect::new(100.0, 50.0, 180.0, 130.0);
    let at = row_rects(b, CANVAS_HEIGHT, &SystemIconStyle::default());
    assert_eq!(at[0], Rect::new(76.0, 162.0, 99.0, 185.0));
    assert_eq!(at[4].min, Vec2::new(188.0, 162.0));
    let half = row_rects(b, CANVAS_HEIGHT / 2.0, &SystemIconStyle::default());
    assert_eq!(half[1].min, Vec2::new(122.0, 146.0));
    assert_eq!(half[1].size(), Vec2::splat(11.5));
}

/// A ship of `owner` under `profile` and `look`: whether it shows a row. Unit 1 is a ship, 2 a station.
fn shown(look: UiProfile, unit: u32, owner: u8, hover: Option<(u32, f32)>) -> bool {
    shown_selected(look, unit, owner, hover.map(|(id, fade)| (id, owner, fade)), &[])
}

/// [`shown`] with these units selected; `hover` is the hovered unit, its team and the fade.
fn shown_selected(look: UiProfile, unit: u32, owner: u8, hover: Option<(u32, u8, f32)>, selected: &[u32]) -> bool {
    let fake = sta_content::fake::db();
    let ship = fake.units().find(|d| EntityKind::of_def(d) == EntityKind::Craft).unwrap().odf.clone();
    let station = fake.units().find(|d| EntityKind::of_def(d) == EntityKind::Station).unwrap().odf.clone();
    let def = fake.key(if unit == 1 { &ship } else { &station }).unwrap();
    let mut world = World::new();
    world.insert_resource(look);
    world.insert_resource(ContentRes(std::sync::Arc::new(fake)));
    world.insert_resource(LocalPlayer(Some(PlayerId(1))));
    world.insert_resource(hover.map_or(HoverReadout::default(), |(id, team, fade)| HoverReadout { unit: Some(EntityId(id)), team: Some(PlayerId(team)), fade }));
    world.insert_resource(Selection(selected.iter().map(|id| EntityId(*id)).collect()));
    let u = UnitView {
        id: EntityId(unit), def, owner: PlayerId(owner),
        pos: sta_sim::Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None, autonomy: None,
        flags: sta_sim::view::UnitFlags::SELECTABLE, progress: None,
    };
    world.run_system_once(move |who: Who| who.shows(&u)).unwrap()
}

#[test]
fn fleet_operations_shows_every_own_unit_and_armada_two_the_ships_with_bars() {
    use UiProfile::{Armada1, Armada2, FleetOps};
    for unit in [1, 2] {
        assert!(shown(FleetOps, unit, 1, None), "own, neither hovered nor selected");
        assert!(!shown(FleetOps, unit, 2, None), "another team's");
        assert!(!shown(FleetOps, unit, 2, Some((unit, 1.0))), "another team's, hovered");
    }
    assert!(!shown(Armada2, 1, 1, None), "not hovered");
    assert!(!shown(Armada2, 1, 1, Some((1, 0.5))), "the bars are not up yet");
    assert!(shown(Armada2, 1, 1, Some((1, 0.75))));
    assert!(shown(Armada2, 1, 2, Some((1, 0.75))), "whoever owns it");
    assert!(!shown(Armada2, 1, 1, Some((3, 0.75))), "another unit is hovered");
    assert!(shown_selected(Armada2, 1, 1, Some((3, 1, 0.75)), &[1]), "selected, with a unit of its team hovered");
    assert!(!shown_selected(Armada2, 1, 1, Some((3, 2, 0.75)), &[1]), "selected, with another team's unit hovered");
    assert!(!shown_selected(Armada2, 1, 1, None, &[1]), "selected, nothing hovered");
    assert!(!shown_selected(Armada2, 2, 1, Some((2, 1, 0.75)), &[2]), "no station");
    assert!(!shown(Armada1, 1, 1, Some((1, 1.0))));
}

#[test]
fn a_picture_is_painted_once_per_look() {
    let mut images = Assets::<Image>::default();
    let mut art = SystemArt::default();
    art.faces[1] = Some(Face { pixels: vec![255; 4 * 16], w: 4, h: 4 });
    let half = Paint::new(State { to_repair: 0.5, held: false }, false, 1.0, RED, YELLOW);
    let picture = art.picture(1, &half, &mut images).unwrap();
    assert_eq!(art.picture(1, &half, &mut images).unwrap(), picture);
    assert_eq!(images.len(), 1);
    assert!(art.picture(0, &half, &mut images).is_none(), "no face, no icon");
    let data = images.get(&picture).unwrap().data.clone().unwrap();
    let pixel = |x: usize, y: usize| <[u8; 4]>::try_from(&data[(y * 4 + x) * 4..][..4]).unwrap();
    assert_eq!((pixel(0, 1), pixel(3, 1)), ([255, 0, 0, 255], [51, 51, 51, 255]), "red on the left, repaired on the right");
}

/// An install with a numbered table of five 8 by 8 icons, icon `i` in the grey `grey(i)`. The caller removes the folder.
pub(in super::super) fn authored_icons(name: &str, grey: impl Fn(usize) -> u8) -> (std::path::PathBuf, sta_vfs::Vfs) {
    use std::fs;
    let root = std::env::temp_dir().join(format!("sta64-system-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let data = root.join("Data");
    fs::create_dir_all(data.join("sprites")).unwrap();
    fs::create_dir_all(data.join("textures/rgb")).unwrap();
    let mut table = String::new();
    for i in 0..COUNT {
        table += &format!("{SPRITE}.{i} icons {} 0 8 8\n", i * 8);
    }
    fs::write(data.join("sprites/gui_global.spr"), table).unwrap();
    let mut tga = vec![0u8; 18];
    tga[2] = 2;
    tga[12] = 40;
    tga[14] = 8;
    tga[16] = 24;
    for i in 0..(40 * 8) {
        tga.extend_from_slice(&[grey(i % 40 / 8); 3]);
    }
    fs::write(data.join("textures/rgb/icons.tga"), tga).unwrap();
    let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();
    (root, vfs)
}

/// The art loads through the real path from an authored numbered table: icon `i` takes entry `i`, five distinct pictures.
#[test]
fn the_five_icons_load_from_a_numbered_table_one_entry_each() {
    let (root, vfs) = authored_icons("art", |i| i as u8 * 40);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).init_resource::<SystemArt>().init_resource::<SystemIconStyle>().insert_resource(UiProfile::Armada2).insert_resource(Mounted(vfs)).add_systems(Update, load_art);
    for look in [UiProfile::Armada2, UiProfile::FleetOps] {
        app.insert_resource(look);
        app.update();
        let art = app.world().resource::<SystemArt>();
        let first: Vec<u8> = art.faces.iter().map(|f| f.as_ref().expect("an icon per system").pixels[0]).collect();
        assert_eq!(first, [0, 1, 2, 3, 4].map(|i| i * 40), "icon i takes entry i");
        assert!(art.faces.iter().flatten().all(|f| (f.w, f.h) == (8, 8)));
    }
    // The sheet names another entry the table does not have, then the first one again.
    app.world_mut().resource_mut::<SystemIconStyle>().sprite = "t_other".into();
    app.update();
    assert!(app.world().resource::<SystemArt>().faces.iter().all(Option::is_none), "the sheet's name counts");
    *app.world_mut().resource_mut::<SystemIconStyle>() = SystemIconStyle::default();
    app.update();
    assert!(app.world().resource::<SystemArt>().faces.iter().all(Option::is_some));
    // Another look clears them.
    app.insert_resource(UiProfile::Armada1);
    app.update();
    assert!(app.world().resource::<SystemArt>().faces.iter().all(Option::is_none));
    let _ = std::fs::remove_dir_all(&root);
}

/// Install-gated (`STA64_TEST_A2_STOCK_INSTALL`, read at run time): the install's global sprite table has an entry for
/// each of the five systems under the lookup the loader uses.
#[test]
fn install_every_system_icon_has_its_table_entry() {
    let Some(root) = std::env::var_os("STA64_TEST_A2_STOCK_INSTALL") else {
        eprintln!("SKIP: set STA64_TEST_A2_STOCK_INSTALL");
        return;
    };
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), None).unwrap();
    let table = gui_sprites::read_table(&vfs, "sprites/gui_global.spr");
    let found = (0..COUNT).filter(|&i| icon_entry(&table, SPRITE, i).is_some()).count();
    assert_eq!(found, COUNT, "an entry for every system");
}

#[test]
fn nodes_follow_what_is_wanted() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    let icon = |place| SystemIcon { unit: EntityId(1), place };
    let run = |app: &mut App, want: BTreeMap<SystemIcon, (Rect, Handle<Image>)>| {
        app.world_mut().run_system_once(move |mut c: Commands, mut q: IconQuery| reconcile(&mut c, &mut q, &want)).unwrap();
        app.world_mut().flush();
    };
    let count = |app: &mut App| app.world_mut().query::<&SystemIcon>().iter(app.world()).count();
    let at = |x: f32| (Rect::new(x, 20.0, x + 8.0, 28.0), Handle::default());
    run(&mut app, BTreeMap::from([(icon(0), at(10.0)), (icon(1), at(24.0))]));
    assert_eq!(count(&mut app), 2);
    run(&mut app, BTreeMap::from([(icon(1), at(30.0))]));
    assert_eq!(count(&mut app), 1, "the other icon is gone");
    let n = app.world_mut().query::<&Node>().single(app.world()).unwrap();
    assert_eq!((n.left, n.top, n.width), (Val::Px(30.0), Val::Px(20.0), Val::Px(8.0)));
    run(&mut app, BTreeMap::new());
    assert_eq!(count(&mut app), 0);
}
