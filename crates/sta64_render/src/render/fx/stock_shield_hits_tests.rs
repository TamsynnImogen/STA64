//! Tests of the Stock look's shield hit. The definitions, sprite tables, models and textures are authored here
//! (no install); time is stepped by hand (one sim tick per frame), never read from the clock of the machine.
use super::*;
use crate::app::configure_sets;
use crate::render::fx::impacts::{ImpactFx, ImpactFxPlugin, ImpactKind};
use crate::render::profile::RenderProfile;
use crate::sim_link::SimLinkPlugin;
use bevy::time::TimeUpdateStrategy;
use sta_assets::a2fmt::Matrix34;
use sta_assets::a2fmt::spr::SpriteTable;
use sta_assets::model::{Group, LightingMaterial, Maps, Mesh as ModelMesh, Model, Node, NodeKind, SourceFormat};
use sta_content::{ContentBuilder, ContentDb, ShotLook, UnitDef, WeaponKind};
use sta_sim::command::LocalRouter;
use sta_sim::fake::ScriptedSource;
use sta_sim::{Fixed, PlayerId, TickOutput, WorldSource, WorldView};
use std::sync::Arc;
use std::time::Duration;

// ---------------------------------------------------------------------------------------------
// Rules
// ---------------------------------------------------------------------------------------------

/// Armada I's one pool is in the view's hull and its shields are empty: the colour fraction comes from the hull
/// there, and from the shields elsewhere.
#[test]
fn on_armada_ones_single_pool_the_fraction_is_the_hulls() {
    let n = |v: i32| Fixed::from_int(v);
    let u = sta_sim::UnitView {
        id: sta_sim::EntityId(1),
        def: sta_core::ContentKey::NONE,
        owner: PlayerId(1),
        pos: sta_sim::Vec3 { x: n(0), y: n(0), z: n(0) },
        heading: (n(0), n(1)),
        speed: n(0),
        hull: [n(75), n(100)],
        shields: [[n(0), n(0)]; 4],
        crew: None,
        energy: None,
        autonomy: None,
        flags: sta_sim::view::UnitFlags::SELECTABLE,
        progress: None,
    };
    assert_eq!(view_fraction(&u, true), 0.75);
    assert_eq!(view_fraction(&u, false), 0.0);
    let shielded = sta_sim::UnitView { shields: [[n(1), n(4)]; 4], ..u };
    assert_eq!(view_fraction(&shielded, false), 0.25);
}

/// An Armada I scene: the single pool (`a1_compat`, no shields in the view) with a chain pulsar, an Engine Overload
/// and an ordinary torpedo.
fn armada_one() -> Scene {
    let special = |odf: &str, class: &str, kind: WeaponKind, sprite: &str, a1: sta_content::A1SpecialKind| {
        let mut w = weapon(odf, class, kind, ShotLook { life_span: Some(1.0), ..look(sprite) });
        w.a1_special = Some(sta_content::A1SpecialDef {
            kind: a1,
            duration_ticks: 30,
            flight_ticks: 30,
            radius: Fixed::from_int(300),
            limit: 1,
            bonus_damage: Fixed::from_int(0),
            reflect_missile: false,
            reflect_beam: false,
            reflect_chance: None,
            hit_condition: 0,
            shields_returned: Fixed::from_int(0),
            detect_class: 0,
        });
        w
    };
    let mut features = sta_content::Features::default();
    features.a1_compat = true;
    let db = ContentBuilder::default()
        .features(features)
        .weapon(special("w_chain", "chainpulsar", WeaponKind::Projectile, "torpspr", sta_content::A1SpecialKind::ChainPulsar))
        .weapon(special("w_overload", "phaser", WeaponKind::Beam, "beamspr", sta_content::A1SpecialKind::EngineOverload))
        .weapon(weapon("w_torp", "photontorpedo", WeaponKind::Projectile, look("torpspr")))
        .weapon(phaser(1))
        .weapon({
            let mut w = weapon("w_torp_ign", "photontorpedo", WeaponKind::Projectile, look("torpspr"));
            w.base.ignore_shield = Some(true);
            w
        })
        .unit(UnitDef::new("t_ship", "cruiser"))
        .unit(UnitDef::new("t_target", "cruiser"))
        .build()
        .unwrap();
    Scene { db, pool: [0, 0], pool_change: None, target_def: "t_target", target_until: None, events: Vec::new(), sides: None, held: None, hull: None, disrupted: false }
}

/// The caps' fractions, and the most impact flares and hull-hit sparks shown at once, over a second.
fn a1_hits(scene: Scene) -> (Vec<f32>, usize, usize) {
    let mut app = scene.app(Some(RenderProfile::Stock));
    let (mut fractions, mut flares, mut sparks) = (Vec::new(), 0, 0);
    for _ in 0..60 {
        app.update();
        let now = caps(&mut app);
        if now.len() > fractions.len() {
            fractions = now.iter().map(|c| c.fraction).collect();
        }
        flares = flares.max(impact_flares(&mut app));
        sparks = sparks.max(app.world_mut().query::<&crate::render::fx::stock_flares::Flare>().iter(app.world()).filter(|f| f.kind == crate::render::fx::stock_flares::FlareKind::HullHit).count());
    }
    (fractions, flares, sparks)
}

#[test]
fn every_hit_on_armada_ones_single_pool_flashes_the_shield_and_leaves_no_spark() {
    // The target shows 400 of 400 hull: green. A projectile that takes hull, a special beam that takes nothing.
    assert_eq!(a1_hits(armada_one().hit(20, "w_torp", 0, 10)), (vec![1.0], 0, 0));
    assert_eq!(a1_hits(armada_one().hit(20, "w_chain", 0, 10)), (vec![1.0], 0, 0));
    assert_eq!(a1_hits(armada_one().hit(4, "w_overload", 0, 0)), (vec![1.0], 0, 0));
    // A projectile's cap has the level after its damage, which the view shows.
    let mut low = armada_one().hit(20, "w_torp", 0, 100);
    low.hull = Some([100, 400]);
    assert_eq!(a1_hits(low).0, vec![0.25]);
}

#[test]
fn an_armada_one_beam_flashes_with_the_level_from_before_its_damage_and_raises_no_flare() {
    // The view shows 100 of 400 after the tick in which the beam took 100: the cap has 200 of 400.
    let mut beam = armada_one().fire(4, "w_phaser").hit(4, "w_phaser", 0, 100);
    beam.hull = Some([100, 400]);
    assert_eq!(a1_hits(beam), (vec![0.5], 0, 0));
}

#[test]
fn armada_ones_shield_flash_stops_while_the_pool_is_off() {
    let off = |scene: Scene| assert_eq!(a1_hits(scene).0, Vec::<f32>::new());
    // A Shield Disruptor holds the shields off: neither a projectile nor a beam flashes.
    for mut scene in [armada_one().hit(20, "w_torp", 0, 10), armada_one().fire(4, "w_phaser").hit(4, "w_phaser", 0, 10)] {
        scene.disrupted = true;
        off(scene);
    }
    // An empty pool that the hit took nothing from.
    let mut empty = armada_one().hit(20, "w_torp", 0, 0);
    empty.hull = Some([0, 400]);
    off(empty);
    // A weapon that ignores shields.
    off(armada_one().hit(20, "w_torp_ign", 0, 10));
}

#[test]
fn the_colour_follows_the_shield_fraction_with_the_gain() {
    // Full shields are green, empty ones red, in between the two; the gain multiplies all of it.
    assert_eq!(cap_colour(1.0), Vec3::new(0.0, GAIN, 0.0));
    assert_eq!(cap_colour(0.0), Vec3::new(GAIN, 0.0, 0.0));
    assert_eq!(cap_colour(0.5), Vec3::new(0.5 * GAIN, 0.5 * GAIN, 0.0));
    let c = cap_colour(0.1);
    assert!((c - GAIN * Vec3::new(0.9, 0.1, 0.0)).length() < 1e-6);
    // Out of range is clamped, never negative.
    assert_eq!(cap_colour(1.5), cap_colour(1.0));
    assert_eq!(cap_colour(-1.0), cap_colour(0.0));
}

#[test]
fn a_neutral_impact_tint_preserves_the_mounted_art_even_at_low_shields() {
    for fraction in [0.0, 0.01, 0.25, 0.75, 1.0] {
        assert_eq!(impact_colour(false, fraction), Vec3::splat(GAIN));
        assert_eq!(impact_colour(true, fraction), cap_colour(fraction));
    }
}

/// Roots: a class with `downBuffer` exactly zero has its shields read as full by the hook, so it never shows its
/// critical cap; the other Fleet Operations games keep the shield level. Invented values.
#[test]
fn a_roots_class_with_zero_down_buffer_never_shows_the_critical_cap() {
    let mut unit = UnitDef::new("fixture", "craft");
    unit.raw = Arc::new(sta_odf::resolve("fixture", &mut |_| Some("ShieldHit = \"Normal\"\nShieldHitCritical = \"Critical\"\ndownBuffer = 0\n".into())).unwrap());
    assert_eq!(impact_model(Profile::Fo4, Some(&unit), 0.01).as_deref(), Some("normal"));
    for profile in [Profile::FleetOps4, Profile::Fo3] {
        assert_eq!(impact_model(profile, Some(&unit), 0.01).as_deref(), Some("critical"), "{profile:?}");
    }
}

#[test]
fn fleet_operations_selects_the_authored_critical_cap_at_or_below_twenty_percent() {
    let mut unit = UnitDef::new("fixture", "craft");
    unit.raw = Arc::new(sta_odf::resolve("fixture", &mut |name| match name {
        "fixture" | "fixture.odf" => Some("#include \"parent.odf\"\nShieldHitCritical = \"CRITICAL.SOD\"".into()),
        "parent" | "parent.odf" => Some("ShieldHit = \"Normal\"".into()),
        _ => None,
    }).unwrap());
    // Every FO hook build reads the per-craft keys; the default cap differs per game.
    for profile in [Profile::Fo4, Profile::FleetOps4, Profile::Fo3] {
        let just_below = f32::from_bits(0.2_f32.to_bits() - 1);
        for (fraction, expected) in [(1.0, "normal"), (0.2, "normal"), (just_below, "critical"), (0.01, "critical")] {
            assert_eq!(impact_model(profile, Some(&unit), fraction).as_deref(), Some(expected), "{profile:?}");
        }
    }
    // Every hook renames the engine's first type: FO 3.x too.
    for profile in [Profile::Fo4, Profile::FleetOps4, Profile::Fo3] {
        assert_eq!(default_cap_model(profile), "shield_hit");
    }
    for profile in [Profile::Sta2Classic, Profile::Sta1Classic, Profile::Native] {
        assert_eq!(impact_model(profile, Some(&unit), 0.01), None);
    }
    for profile in [Profile::Sta2Classic, Profile::Sta1Classic, Profile::Native] {
        assert_eq!(default_cap_model(profile), DEFAULT_MODEL);
    }
}

/// `shieldGeometryName` picks the type by name from the game's list, without regard to letter case in Armada I and the
/// Armada II family (exactly in Native); Armada I knows every type but the last; the Fleet Operations hooks rename the
/// first four.
#[test]
fn the_shield_geometry_name_picks_the_type_by_name_per_game() {
    let named = |name: Option<&str>| {
        let mut w = phaser(1);
        w.look.shield_geometry = name.map(Into::into);
        w
    };
    let mixed = |name: &str| name.chars().enumerate().map(|(i, c)| if i % 2 == 0 { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }).collect::<String>();
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let types = shield_types(profile);
        assert_eq!(shield_type(profile, &named(None)), Some(0), "{profile:?}");
        assert_eq!(shield_type(profile, &named(Some(types[1]))), Some(1), "{profile:?}");
        assert_eq!(shield_type(profile, &named(Some(types[7]))), Some(7), "{profile:?}");
        // Letter case does not matter.
        assert_eq!(shield_type(profile, &named(Some(&mixed(types[4])))), Some(4), "{profile:?}");
        assert_eq!(shield_type(profile, &named(Some(&mixed(types[6])))), Some(6), "{profile:?}");
        assert_eq!(shield_type(profile, &named(Some(&types[7].to_ascii_lowercase()))), Some(7), "{profile:?}");
        assert_eq!(shield_type(profile, &named(Some("no_such_type"))), None, "{profile:?}");
    }
    // The hooks' renamed names are types there, and the stock names of those four are not.
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert_eq!(shield_type(profile, &named(Some(FLEET_OPS_SHIELD_TYPES[3]))), Some(3), "{profile:?}");
        assert_eq!(shield_type(profile, &named(Some(SHIELD_TYPES[3]))), None, "{profile:?}");
    }
    assert_eq!(shield_type(Profile::Sta2Classic, &named(Some(SHIELD_TYPES[3]))), Some(3));
    assert_eq!(shield_type(Profile::Sta2Classic, &named(Some(FLEET_OPS_SHIELD_TYPES[3]))), None);
    assert_eq!(shield_type(Profile::Sta1Classic, &named(Some(SHIELD_TYPES[1]))), Some(1));
    assert_eq!(shield_type(Profile::Sta1Classic, &named(Some(&mixed(SHIELD_TYPES[2])))), Some(2));
    assert_eq!(shield_type(Profile::Sta1Classic, &named(Some(SHIELD_TYPES[6]))), Some(6));
    assert_eq!(shield_type(Profile::Sta1Classic, &named(Some(SHIELD_TYPES[7]))), None);
    // Native keeps the exact comparison.
    assert_eq!(shield_type(Profile::Native, &named(Some(SHIELD_TYPES[7]))), Some(7));
    assert_eq!(shield_type(Profile::Native, &named(Some(&mixed(SHIELD_TYPES[4])))), None);
}

/// A type other than the plain hit draws its stock model (the hooks' renamed one under a Fleet Operations hook), or
/// under a hook the craft's key for that type when it has one; the plain hit keeps its own rule. A name not in the
/// list draws the craft's `ShieldDown` model in Roots, else the plain hit.
#[test]
fn a_shield_type_draws_its_stock_model_or_the_crafts_key_under_a_hook() {
    let mut unit = UnitDef::new("fixture", "craft");
    unit.raw = Arc::new(sta_odf::resolve("fixture", &mut |_| Some("ShieldAdd = \"MyAdd.sod\"\nShieldHit = \"MyHit\"\nShieldDown = \"MyDown\"".into())).unwrap());
    let bare = UnitDef::new("bare", "craft");
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert_eq!(type_model(profile, Some(&unit), 1.0, Some(2)).as_deref(), Some("myadd"), "{profile:?}");
        assert_eq!(type_model(profile, Some(&unit), 1.0, Some(3)).as_deref(), Some(FLEET_OPS_SHIELD_TYPES[3]), "{profile:?}");
        assert_eq!(type_model(profile, Some(&unit), 1.0, Some(0)).as_deref(), Some("myhit"), "{profile:?}");
        // An unknown name without the craft's key: the plain hit (the default cap).
        assert_eq!(type_model(profile, Some(&bare), 1.0, None), None, "{profile:?}");
    }
    assert_eq!(type_model(Profile::Fo4, Some(&unit), 1.0, None).as_deref(), Some("mydown"));
    for profile in [Profile::Fo3, Profile::FleetOps4] {
        assert_eq!(type_model(profile, Some(&unit), 1.0, None).as_deref(), Some("myhit"), "{profile:?}");
    }
    assert_eq!(type_model(Profile::Sta2Classic, Some(&unit), 1.0, Some(2)).as_deref(), Some(SHIELD_TYPES[2]));
    assert_eq!(type_model(Profile::Sta2Classic, Some(&unit), 1.0, Some(7)).as_deref(), Some("weclairlink1"));
    assert_eq!(type_model(Profile::Sta2Classic, Some(&unit), 1.0, Some(0)), None);
    assert_eq!(type_model(Profile::Sta2Classic, Some(&unit), 1.0, None), None);
}

#[test]
fn a_beams_level_is_what_the_view_shows_plus_what_its_hit_took() {
    // After the tick the pool shows 30 of 100; the beam's hit took 20 from it: the level before the beam is 0.5.
    assert_eq!(beam_fraction_before(30.0, 20.0, 100.0), 0.5);
    // A projectile's is the pool after its damage.
    assert_eq!(shield_fraction(30.0, 100.0), 0.3);
    // Never above full, never with a pool of no size.
    assert_eq!(beam_fraction_before(90.0, 40.0, 100.0), 1.0);
    assert_eq!(shield_fraction(5.0, 0.0), 0.0);
    // A hit that took nothing leaves the level as it is.
    assert_eq!(beam_fraction_before(30.0, 0.0, 100.0), 0.3);
}

#[test]
fn a_caps_life_is_the_ordnances_shield_duration_else_the_default_in_ticks() {
    let mut def = WeaponDef::new("w", "phaser", WeaponKind::Beam);
    assert_eq!(cap_life_ticks(&def), DEFAULT_DURATION * TICK_HZ as f32);
    def.base.shield_duration = Some(Fixed::from_int(3));
    assert_eq!(cap_life_ticks(&def), 3.0 * TICK_HZ as f32);
    def.base.shield_duration = Some(Fixed::from_int(1));
    assert_eq!(cap_life_ticks(&def), TICK_HZ as f32);
}

#[test]
fn a_cap_is_cut_at_the_exact_tick_with_no_fade() {
    // A three second cap: live up to the last instant before its end, gone from the tick it ends.
    let life = 3.0 * TICK_HZ as f32;
    let born = 17.25;
    assert!(cap_live(born, born, life));
    assert!(cap_live(born + f64::from(life) - 0.001, born, life));
    assert!(!cap_live(born + f64::from(life), born, life));
    assert!(!cap_live(born + f64::from(life) + 40.0, born, life));
}

fn flipbook_table() -> SpriteTable {
    // Sixteen frames in half a second, a four by four sheet read row by row.
    SpriteTable::parse(b"sprite_table\n@referenceWidth=64\n@referenceHeight=64\n@animation cells\noffset 16 0.5 step\n@auto=square\n@keyframes\n")
}

#[test]
fn the_flipbook_cell_comes_from_the_game_time_the_same_for_every_cap() {
    let t = flipbook_table();
    let cell = |game: f32| flipbook_rect(&t, Some(("cells", 0.0)), game);
    // Sixteen frames in half a second, by the helper's rule: the slot is floor(time * 16 / (length + 0.05)), so a slot is
    // 0.55 / 16 long and the last cell is not reached within the half second.
    let frame = 0.55 / 16.0;
    // Frame k at the middle of its slot: column k % 4, row k / 4, a quarter of the sheet each.
    for k in 0..15u32 {
        let r = cell((k as f32 + 0.5) * frame);
        assert_eq!((r.x, r.y, r.z, r.w), ((k % 4) as f32 * 0.25, (k / 4) as f32 * 0.25, 1.0, 1.0), "frame {k}");
    }
    // Just before the loop ends it still shows the cell before the last one.
    assert_eq!(cell(0.4999).x, 0.5);
    assert_eq!(cell(0.4999).y, 0.75);
    // It loops: half a second on is the first cell again; a time long after a hit's birth is whatever the clock says.
    assert_eq!(cell(0.5 + 0.5 * frame), cell(0.5 * frame));
    assert_eq!(cell(0.5 * 240.0 + 5.5 * frame), cell(5.5 * frame));
    // The model's own time offset shifts it; no animation, or an unknown one, leaves the model's coordinates.
    assert_eq!(flipbook_rect(&t, Some(("cells", 3.0 * frame)), 0.5 * frame), cell(3.5 * frame));
    assert_eq!(flipbook_rect(&t, None, 1.0), Vec4::new(0.0, 0.0, 1.0, 1.0));
    assert_eq!(flipbook_rect(&t, Some(("nosuch", 0.0)), 1.0), Vec4::new(0.0, 0.0, 1.0, 1.0));
}

/// The ripple of a hit: under every Fleet Operations hook each cap starts at the first cell and runs from its own hit,
/// so two caps born apart show different cells; elsewhere all show the game clock's cell. Before: the game clock's for all.
#[test]
fn under_the_fleet_ops_hooks_each_caps_flipbook_starts_at_its_hit() {
    let table = flipbook_table();
    let frame = 0.55 / 16.0;
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Native, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        // The clock stands at tick 40; a cap hit just now and one hit six ticks before, each of two surfaces.
        let mut clock = AnimClock::new(crate::clock::ClockMode::Wall, 0);
        for _ in 0..40 {
            clock.ticked();
        }
        let now = clock.now();
        let book = Some(("cells".to_owned(), 0.0));
        let mut app = App::new();
        app.init_resource::<Assets<StockShotMaterial>>()
            .insert_resource(SpriteTables(Arc::new(flipbook_table())))
            .insert_resource(clock)
            .insert_resource(ShieldCapAssets {
                mesh: default(), texture: default(), flipbook: book.clone(), r_db: 5.0, smooth_ripple: false,
                extras: CapExtras { layers: vec![(default(), default(), book)], from_hit: flipbook_starts_at_hit(profile), ..default() },
            })
            .add_systems(Update, (attach_visuals, animate_caps).chain());
        let caps = [0.0, 6.0].map(|ago| {
            let born = now * TICK_HZ as f64 - ago;
            app.world_mut().spawn(ShieldCap {
                target: EntityId(4), shooter: EntityId(3), weapon: ContentKey(2),
                follows: None, sector: None, born, life: 30.0, model: None,
                fraction: 1.0, colour: Vec3::ONE, dir: Vec3::X, shown: true, drawn: Vec3::ONE,
            }).id()
        });
        app.update();
        let cells = caps.map(|root| {
            let mut surfaces = app.world_mut().query::<(&CapSurface, &MeshMaterial3d<StockShotMaterial>)>();
            let materials = app.world().resource::<Assets<StockShotMaterial>>();
            let rects: Vec<Vec4> = surfaces.iter(app.world()).filter(|(s, _)| s.root == root).map(|(_, m)| materials.get(&m.0).unwrap().params.rect).collect();
            assert_eq!(rects.len(), 2, "{profile:?}");
            assert_eq!(rects[0], rects[1], "{profile:?}: both surfaces show one cell");
            rects[0]
        });
        let cell = |t: f64| flipbook_rect(&table, Some(("cells", 0.0)), t as f32);
        if profile.has_fo_hook() {
            assert_eq!(cells, [cell(0.0), cell(6.0 / TICK_HZ as f64)], "{profile:?}");
            assert_eq!(cells[0], cell(0.5 * frame), "{profile:?}: the first cell at the hit");
            assert_ne!(cells[0], cells[1], "{profile:?}");
        } else {
            assert_eq!(cells, [cell(now); 2], "{profile:?}");
            assert_ne!(cells[0], cell(0.0), "{profile:?}");
        }
    }
}

#[test]
fn the_flipbook_stands_while_the_game_is_paused() {
    // The cell is a function of the game clock, which does not run while paused; the wall clock does not enter.
    let t = flipbook_table();
    let mut clock = AnimClock::new(crate::clock::ClockMode::Wall, 0);
    let frame = |clock: &mut AnimClock, dt: f64| {
        for _ in 0..clock.begin_frame(dt) {
            clock.ticked();
        }
        clock.end_frame();
    };
    for _ in 0..7 {
        frame(&mut clock, 0.05);
    }
    let wall = clock.wall();
    clock.set_paused(true);
    let before = flipbook_rect(&t, Some(("cells", 0.0)), clock.now() as f32);
    for _ in 0..40 {
        frame(&mut clock, 0.05);
        assert_eq!(flipbook_rect(&t, Some(("cells", 0.0)), clock.now() as f32), before, "the cell moved while paused");
    }
    assert!(clock.wall() > wall, "the wall clock ran on");
}

// ---------------------------------------------------------------------------------------------
// Frame
// ---------------------------------------------------------------------------------------------

/// The cap's frame as one matrix: the ellipsoid's, then the turn of the pole.
fn world(frame: &Transform, turn: &Transform) -> bevy::math::Affine3A {
    frame.compute_affine() * turn.compute_affine()
}

#[test]
fn the_pole_faces_the_hit_on_the_ellipsoid_and_stands_a_database_radius_scale_outside_it() {
    let centre = Vec3::new(10.0, -4.0, 250.0);
    let (rot, axes) = crate::render::fx::impacts::shield_axes(Vec3::new(0.6, 0.0, -0.8), 20.0);
    let r_db = 4.5;
    for dir in [Vec3::new(1.0, 0.0, 0.0), Vec3::new(-0.3, 0.8, 0.5).normalize(), Vec3::Y, Vec3::NEG_Z, Vec3::Z] {
        let (frame, turn) = cap_frame(centre, rot, axes, r_db, dir);
        let pole = world(&frame, &turn).transform_point3(POLE * 5.0);
        // The point of the ellipsoid in that direction of its unit sphere, and the pole at 5 / r_db times it.
        let hit = centre + rot * (axes * dir);
        assert!((pole - centre - (hit - centre) * (5.0 / r_db)).length() < 1e-3, "{dir}: {pole} vs {hit}");
        // Seen from the centre the pole is where the hit is.
        assert!(dir_toward(rot, axes, pole - centre).distance(dir) < 1e-4, "{dir}");
    }
}

#[test]
fn the_cap_stretches_with_an_anisotropic_ellipsoid_by_its_axes_over_the_database_radius() {
    let (rot, axes) = (Quat::IDENTITY, Vec3::new(30.0, 10.0, 60.0));
    let (frame, turn) = cap_frame(Vec3::ZERO, rot, axes, 4.0, POLE);
    let m = world(&frame, &turn);
    // With the pole already at the pole, a model point one unit along each axis is stretched by that axis over the radius.
    assert!((m.transform_point3(Vec3::X) - Vec3::new(7.5, 0.0, 0.0)).length() < 1e-4);
    assert!((m.transform_point3(Vec3::Y) - Vec3::new(0.0, 2.5, 0.0)).length() < 1e-4);
    assert!((m.transform_point3(Vec3::NEG_Z) - Vec3::new(0.0, 0.0, -15.0)).length() < 1e-4);
    // The stretch is in the target's frame, after the turn of the pole: turned to the +x pole the cap's own z reaches
    // along the ellipsoid's x axis, its length is the x axis's.
    let (frame, turn) = cap_frame(Vec3::ZERO, rot, axes, 4.0, Vec3::X);
    let m = world(&frame, &turn);
    assert!((m.transform_point3(POLE) - Vec3::new(7.5, 0.0, 0.0)).length() < 1e-4);
    // The ellipsoid follows the target's heading.
    let turned = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    let (frame, turn) = cap_frame(Vec3::ZERO, turned, axes, 4.0, POLE);
    assert!((world(&frame, &turn).transform_point3(Vec3::X) - turned * Vec3::new(7.5, 0.0, 0.0)).length() < 1e-4);
}

// ---------------------------------------------------------------------------------------------
// The model
// ---------------------------------------------------------------------------------------------

const RIM: usize = 8;

/// An authored spherical cap: radius 5, from z 2.5 to the pole at z 5, `RIM` vertices at the rim.
fn cap_mesh(rim: usize) -> ModelMesh {
    let rim_r = 5.0 * (std::f32::consts::FRAC_PI_3).sin();
    let mut positions = vec![[0.0, 0.0, 5.0]];
    for k in 0..rim {
        let a = k as f32 / rim as f32 * std::f32::consts::TAU;
        positions.push([rim_r * a.cos(), rim_r * a.sin(), 2.5]);
    }
    let uvs = vec![[0.0, 0.0], [0.25, 0.0], [0.25, 0.25], [0.0, 0.25]];
    let faces = (0..rim).map(|k| [(0, 0), (1 + k as u32, 1), (1 + ((k + 1) % rim) as u32, 2)]).collect();
    ModelMesh { positions, uvs, groups: vec![Group { material: "m".into(), blend: "additive".into(), maps: Maps { diffuse: Some("authored_cap".into()), ..Default::default() }, faces }], two_sided: true, flags: 0 }
}

fn node(name: &str, parent: Option<usize>, children: Vec<usize>, kind: NodeKind) -> Node {
    Node { name: name.into(), parent, children, transform: Matrix34::IDENTITY, kind }
}

/// Three levels of detail under a `geometry` node: the finest has `RIM` rim vertices, the coarser ones fewer.
fn authored_model() -> Model {
    Model {
        format: SourceFormat::Sod,
        version: 1.7,
        materials: vec![LightingMaterial { name: "m".into(), ambient: [1.0; 3], diffuse: [1.0; 3], specular: [0.0; 3], power: 1.0, model: 0, self_illuminating: false }],
        nodes: vec![
            node("geometry", None, vec![1, 2, 3], NodeKind::Null),
            node("lod0_cap", Some(0), vec![], NodeKind::Mesh(cap_mesh(RIM))),
            node("lod1_cap", Some(0), vec![], NodeKind::Mesh(cap_mesh(4))),
            node("lod2_cap", Some(0), vec![], NodeKind::Mesh(cap_mesh(3))),
        ],
        channels: Vec::new(),
        flipbooks: vec![("lod0_cap".into(), "cells".into(), 0.0)],
        warnings: Vec::new(),
        pbr: None,
    }
}

#[test]
fn the_database_radius_is_the_farthest_vertex_from_the_centre_of_the_bounding_box() {
    let m = authored_model();
    // The box is x, y within the rim radius and z 2.5 to 5: its centre is at z 3.75; the rim is the farthest.
    let rim = 5.0 * (std::f32::consts::FRAC_PI_3).sin();
    let want = (rim * rim + 1.25 * 1.25).sqrt();
    let got = database_radius(&m).unwrap();
    assert!((got - want).abs() < 1e-3, "{got} vs {want}");
    // Every vertex of every mesh is within it of the box centre.
    let (min, max) = m.bounds().unwrap();
    let c = (Vec3::from(min) + Vec3::from(max)) * 0.5;
    for (i, n) in m.nodes.iter().enumerate() {
        if let Some(mesh) = n.mesh() {
            for p in &mesh.positions {
                assert!((Vec3::from(m.model_transform(i).transform_point(*p)) - c).length() <= got + 1e-4);
            }
        }
    }
    // No mesh, no radius.
    assert!(database_radius(&Model { nodes: vec![node("n", None, vec![], NodeKind::Null)], ..authored_model() }).is_none());
}

#[test]
fn the_cap_is_drawn_from_the_finest_level_of_detail_only_in_render_space_with_its_texture_and_flipbook() {
    let geo = cap_geometry(&authored_model()).unwrap();
    assert!(!geo.smooth_ripple);
    // One level: the pole and the rim, one triangle per rim edge.
    let positions = geo.mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().to_vec();
    assert_eq!(geo.mesh.indices().unwrap().len(), 3 * RIM);
    // A coarser level would add its own vertices: this one has the pole and, per rim vertex, one corner for each of its two triangles.
    assert_eq!(positions.len(), 1 + 2 * RIM);
    // The model's z is mirrored with the rest of the render space: the pole is at -z, which is the pole's axis.
    assert_eq!(Vec3::from(positions[0]), POLE * 5.0);
    assert!(positions[1..].iter().all(|p| p[2] == -2.5));
    let normals = geo.mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap().as_float3().unwrap();
    assert_eq!(normals[0], POLE.to_array());
    assert!(normals[1..].iter().all(|n| (n[2] + 0.5).abs() < 1e-5));
    let Some(bevy::mesh::VertexAttributeValues::Float32x4(colours)) = geo.mesh.attribute(Mesh::ATTRIBUTE_COLOR) else {
        panic!("missing rim distance");
    };
    assert_eq!(colours[0][0], 1.0);
    assert!(colours[1..].iter().all(|c| c[0] == 0.0));
    assert_eq!(geo.texture.as_deref(), Some("authored_cap"));
    assert_eq!(geo.flipbook, Some(("cells".to_owned(), 0.0)));
    // The radius is the whole model's, the coarser levels included (they are meshes of the model).
    assert!((geo.r_db - database_radius(&authored_model()).unwrap()).abs() < 1e-6);
    // The vertex colour is white, so the tint alone colours the cap.
    let col = geo.mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap();
    assert_eq!(col.len(), positions.len());
}

#[test]
fn the_stock_flipbook_is_rebuilt_as_a_dense_round_cap_at_the_authored_scale() {
    let mut model = authored_model();
    let NodeKind::Mesh(mesh) = &mut model.nodes[1].kind else { unreachable!() };
    mesh.groups[0].maps.diffuse = Some("Xshldx01".into());
    model.flipbooks[0].1 = "tex4x4".into();

    let geo = cap_geometry(&model).unwrap();
    assert!(geo.smooth_ripple);
    let positions = geo.mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
    assert_eq!(Vec3::from(positions[0]), POLE * geo.r_db);
    assert!(geo.mesh.indices().unwrap().len() > 3 * RIM * 32);
    assert!(positions.iter().all(|p| (Vec3::from(*p).length() - geo.r_db).abs() < 1e-5));
    let rim = positions.iter().map(|p| -p[2]).fold(f32::INFINITY, f32::min);
    assert!((rim - geo.r_db * 0.5).abs() < 1e-5);
    assert!(positions.iter().filter(|p| (-p[2] - rim).abs() < 1e-5).count() > RIM);
    assert_eq!(geo.r_db, database_radius(&model).unwrap());
}

#[test]
fn the_hull_fitted_cap_and_beam_share_the_scaled_and_offset_shield_surface() {
    use super::super::impacts::ShieldHull;
    use super::super::stock_shots::{Body, beam_end};

    let mut model = authored_model();
    model.nodes.truncate(2);
    model.nodes[0].children = vec![1];
    let NodeKind::Mesh(mesh) = &mut model.nodes[1].kind else { unreachable!() };
    let centre = Vec3::new(10.0, 2.0, 6.0);
    mesh.positions = [Vec3::X * 4.0, Vec3::Y * 2.0, Vec3::Z]
        .into_iter().flat_map(|v| [(centre + v).to_array(), (centre - v).to_array()]).collect();
    let hull = ShieldHull::from_model(&model, model.bounds().unwrap()).unwrap().scaled(2.0, Some(1.0));
    let mut body = Body::point(Vec3::new(50.0, 0.0, 100.0));
    body.heading = Vec3::X;
    body.radius = 20.0;
    body.shields_up = true;
    body.shield_hull = Some(hull);
    let (centre, rot, axes) = body.shield_frame();
    assert!(centre.distance(body.centre + rot * Vec3::new(20.0, 4.0, -12.0)) < 1e-5);
    assert_eq!(axes, Vec3::new(9.0, 4.5, 2.25));
    let surface = centre + rot * (POLE * axes);
    let end = beam_end(centre + rot * (POLE * 60.0), &body, false);
    assert!(end.distance(surface) < 1e-5);
    let direction = dir_toward(rot, axes, end - centre);
    let (frame, turn) = cap_frame(centre, rot, axes, 5.0, direction);
    let cap_pole = frame.transform_point(turn.transform_point(POLE * 5.0));
    assert!(cap_pole.distance(end) < 1e-5);
}

// ---------------------------------------------------------------------------------------------
// In a world
// ---------------------------------------------------------------------------------------------

const TABLE: &str = "sprite_table\n@referenceWidth=128\n@referenceHeight=128\n@tmaterial=additive\nbeamspr tex_beam 0 0 32 32\ntorpspr tex_torp 0 32 32 32\nexplosion1 tex_impact 0 64 32 32\n";

fn look(sprite: &str) -> ShotLook {
    ShotLook { sprite: Some(sprite.into()), radius: Some(4.0), ..default() }
}

fn weapon(odf: &str, class: &str, kind: WeaponKind, look: ShotLook) -> WeaponDef {
    let mut w = WeaponDef::new(odf, class, kind);
    w.look = look;
    w.range = Fixed::from_int(1000);
    if kind == WeaponKind::Projectile {
        w.shot_speed = Fixed::from_int(300);
    }
    w
}

/// A phaser with a one-second life, a fifth of it to grow, and the given `shieldDuration` seconds.
fn phaser(duration: i32) -> WeaponDef {
    let mut w = weapon("w_phaser", "phaser", WeaponKind::Beam, ShotLook { life_span: Some(1.0), travel_time_fraction: Some(0.2), ..look("beamspr") });
    w.base.shield_duration = Some(Fixed::from_int(duration));
    w
}

fn content(duration: i32) -> ContentDb {
    content_with(duration, false)
}

/// [`content`] with the beam landing at the end of a thirty-tick life (`beam_damage_at_end`) when `at_end`.
fn content_with(duration: i32, at_end: bool) -> ContentDb {
    content_for_profile(duration, at_end, sta_content::Profile::Native)
}

fn content_for_profile(duration: i32, at_end: bool, profile: sta_content::Profile) -> ContentDb {
    let mut features = sta_content::Features::default();
    features.beam_damage_at_end = at_end;
    let phaser = |d: i32| {
        let mut w = phaser(d);
        if at_end {
            w.duration = 30;
        }
        w
    };
    let mut ign = weapon("w_torp_ign", "photontorpedo", WeaponKind::Projectile, look("torpspr"));
    ign.base.ignore_shield = Some(true);
    let mut ign_beam = phaser(duration);
    ign_beam.odf = "w_phaser_ign".into();
    ign_beam.base.ignore_shield = Some(true);
    ContentBuilder::default()
        .profile(profile)
        .features(features)
        .weapon(phaser(duration))
        .weapon(ign_beam)
        .weapon(weapon("w_torp", "photontorpedo", WeaponKind::Projectile, look("torpspr")))
        .weapon(ign)
        // A beam of a class with no stock drawing, and a projectile of one.
        .weapon(weapon("w_tractor", "tractor_bm", WeaponKind::Beam, ShotLook { life_span: Some(1.0), ..look("beamspr") }))
        .weapon(weapon("w_odd", "somethingnew", WeaponKind::Projectile, look("torpspr")))
        .unit(UnitDef::new("t_ship", "cruiser"))
        .unit(UnitDef::new("t_target", "cruiser"))
        .unit(UnitDef::new("t_planet", "planet"))
        .build()
        .unwrap()
}

/// A scripted source whose units 2 and above show the given pool on every facing.
struct Shielded {
    inner: ScriptedSource,
    pool: [i32; 2],
    pool_change: Option<(Tick, [i32; 2])>,
    /// Another pool for each facing (fore, aft, port, starboard) instead of `pool` on all four.
    sides: Option<[[i32; 2]; 4]>,
    /// The sim holds unit 1's beam at unit 2 in the views of these ticks (from, until, weapon).
    held: Option<(u64, u64, ContentKey)>,
    /// Unit 2's hull (Armada I's single pool) instead of the scripted one.
    hull: Option<[i32; 2]>,
    /// A Shield Disruptor holds unit 2's shields off.
    disrupted: bool,
}

impl Shielded {
    fn patch(&self, view: Arc<WorldView>) -> Arc<WorldView> {
        let mut v = (*view).clone();
        if let Some((from, until, weapon)) = self.held
            && (from..until).contains(&v.tick)
        {
            v.beam_rows = vec![sta_sim::view::BeamRow { shooter: EntityId(1), weapon, target: EntityId(2), ends: until, attachment: None }];
        }
        for u in v.units.iter_mut().filter(|u| u.id.0 >= 2) {
            let pool = self.pool_change.filter(|&(tick, _)| v.tick >= tick).map_or(self.pool, |(_, pool)| pool);
            // With per-side starting levels, pool_change only changes the fore sector.
            let mut pools = self.sides.unwrap_or([pool; 4]);
            if self.pool_change.is_some_and(|(tick, _)| v.tick >= tick) {
                pools[0] = pool;
            }
            u.shields = pools.map(|p| [Fixed::from_int(p[0]), Fixed::from_int(p[1])]);
        }
        for u in v.units.iter_mut().filter(|u| u.id.0 >= 2) {
            if let Some(hull) = self.hull {
                u.hull = hull.map(Fixed::from_int);
            }
        }
        if self.disrupted {
            v.a1_specials.statuses = vec![sta_sim::specials::StatusView { unit: EntityId(2), kind: sta_sim::specials::StatusKind::ShieldsDisabled, until: None }];
        }
        Arc::new(v)
    }
}

impl WorldSource for Shielded {
    sta_sim::stateless_source!();
    fn step(&mut self, c: &[sta_sim::command::Command]) -> TickOutput {
        let mut o = self.inner.step(c);
        o.view = self.patch(o.view);
        o
    }
    fn view(&self) -> Arc<WorldView> {
        self.patch(self.inner.view())
    }
}

struct Scene {
    db: ContentDb,
    /// The pool unit 2 shows: `[now, max]`.
    pool: [i32; 2],
    pool_change: Option<(Tick, [i32; 2])>,
    target_def: &'static str,
    /// The tick unit 2 is removed from the view.
    target_until: Option<u64>,
    /// `(tick, what)`: a shot at unit 2 or the hit it makes.
    events: Vec<(u64, String)>,
    /// Per-facing pools for unit 2, when they differ.
    sides: Option<[[i32; 2]; 4]>,
    /// The ticks (from, until) whose views carry the beam as one the sim holds.
    held: Option<(u64, u64)>,
    hull: Option<[i32; 2]>,
    disrupted: bool,
}

impl Scene {
    fn new(duration: i32) -> Scene {
        Scene { db: content(duration), pool: [30, 100], pool_change: None, target_def: "t_target", target_until: None, events: Vec::new(), sides: None, held: None, hull: None, disrupted: false }
    }
    /// The beam fired at tick 4 lands at the end of its thirty-tick life (`beam_damage_at_end`), which the sim holds it for.
    fn at_end(mut self, duration: i32) -> Scene {
        self.db = content_with(duration, true);
        self.held = Some((4, 34));
        self
    }
    fn fire(mut self, at: u64, weapon: &str) -> Self {
        let k = self.db.key(weapon).unwrap().0;
        self.events.push((at, format!("Fired: {{ shooter: 1, weapon: {k}, hardpoint: 0, target: {{ Entity: 2 }} }}")));
        self
    }
    /// The hit of a shot: what the shield and the hull took.
    fn hit(mut self, at: u64, weapon: &str, shield: i32, hull: i32) -> Self {
        let k = self.db.key(weapon).unwrap().0;
        self.events.push((at, format!("Hit: {{ target: 2, by: 1, weapon: {k}, facing: 0, shield: {shield}, hull: {hull}, at: {{ x: 0, y: 0, z: 600 }} }}")));
        self
    }
    fn app(&self, profile: Option<RenderProfile>) -> App {
        let ev: String = self.events.iter().map(|(at, e)| format!("{{ at: {at}, event: {{ {e} }} }},")).collect();
        let text = format!(
            "{{ units: [
                {{ id: 1, def: \"t_ship\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
                {{ id: 2, def: \"{}\", owner: 1, hull: 400, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 600 }} }}]{} }},
            ], events: [{ev}] }}",
            self.target_def,
            self.target_until.map_or(String::new(), |t| format!(", until: {t}"))
        );
        let inner = ScriptedSource::from_json5(&text, &self.db).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<crate::render::fx::quad::FxQuadMaterial>>()
            .init_resource::<Assets<crate::render::fx::shield::ShieldMaterial>>()
            .init_resource::<Assets<crate::render::fx::fire::FireMaterial>>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ as f64)))
            .add_plugins(SimLinkPlugin)
            .insert_resource(ContentRes(Arc::new(self.db.clone())))
            .insert_resource(SpriteTables(Arc::new(SpriteTable::parse(TABLE.as_bytes()))))
            .insert_resource(SimLink::new(Box::new(Shielded { inner, pool: self.pool, pool_change: self.pool_change, sides: self.sides, held: self.held.map(|(a, b)| (a, b, self.db.key("w_phaser").unwrap())), hull: self.hull, disrupted: self.disrupted }), Box::new(LocalRouter::new()), PlayerId(0)));
        if let Some(p) = profile {
            app.insert_resource(p);
        }
        app.add_plugins((crate::render::fx::weapons::WeaponFxPlugin, ImpactFxPlugin));
        configure_sets(&mut app);
        app
    }
}

fn sector_scene(authored: bool, at_end: bool) -> Scene {
    let mut target = UnitDef::new("t_target", "cruiser");
    if authored {
        target.shield_facings = Some([Fixed::from_int(100); 4]);
        target.shields.max = Fixed::from_int(400);
    }
    let mut special = weapon("w_bubble", "photontorpedo", WeaponKind::Projectile, look("torpspr"));
    special.look.shield_geometry = Some(SHIELD_TYPES[4].into());
    let mut beam = phaser(2);
    if at_end {
        beam.duration = 30;
    }
    let mut scene = Scene::new(2);
    let mut features = sta_content::Features::default();
    features.shield_zero_hold = true;
    features.directional_shields = true;
    features.beam_damage_at_end = at_end;
    scene.db = ContentBuilder::default()
        .profile(Profile::Sta2Classic)
        .features(features)
        .weapon(beam)
        .weapon(weapon("w_torp", "photontorpedo", WeaponKind::Projectile, look("torpspr")))
        .weapon(special)
        .unit(UnitDef::new("t_ship", "cruiser"))
        .unit(target)
        .build()
        .unwrap();
    if at_end {
        scene.held = Some((4, 34));
    }
    scene
}

fn down_count(app: &mut App) -> usize {
    app.world_mut().query::<&crate::render::fx::stock_shields_down::ShieldsDown>().iter(app.world()).count()
}

fn tick_to(app: &mut App, tick: u64) {
    for _ in 0..=tick + 4 {
        if app.world().resource::<SimLink>().curr().tick >= tick {
            return;
        }
        app.update();
    }
    panic!("did not reach tick {tick}");
}

#[test]
fn sector_depletion_stops_old_and_new_plain_hits_and_only_the_paired_collapse() {
    for look in [RenderProfile::Stock, RenderProfile::Refit] {
        let mut scene = sector_scene(true, false).hit(4, "w_torp", 15, 0).hit(7, "w_torp", 85, 0);
        scene.sides = Some([[85, 100], [100, 100], [60, 100], [100, 100]]);
        scene.pool_change = Some((7, [0, 100]));
        scene.events.push((7, "ShieldsDown: { id: 2, facing: 0 }".into()));
        let mut app = scene.app(Some(look));
        tick_to(&mut app, 5);
        assert_eq!(caps(&mut app).len() + shells(&mut app), 1, "{look:?} partial");
        tick_to(&mut app, 8);
        assert_eq!((caps(&mut app).len(), shells(&mut app), down_count(&mut app)), (0, 0, 0), "{look:?} empty fore");
        scene.events.push((10, "ShieldsDown: { id: 2, facing: 0 }".into()));
        let mut app = scene.app(Some(look));
        tick_to(&mut app, 11);
        // The other sectors still hold charge: the lasting effect needs all of them empty.
        assert_eq!((down_count(&mut app), shells(&mut app)), (0, usize::from(look == RenderProfile::Refit)), "{look:?} standalone down");
    }
}

#[test]
fn sector_rule_preserves_ordinary_collapse_other_arcs_and_special_models() {
    for (authored, weapon, want_down) in [(false, "w_torp", 1), (true, "w_bubble", 0)] {
        let mut scene = sector_scene(authored, false).hit(4, weapon, 20, 0);
        scene.sides = Some([[0, 100], [100, 100], [75, 100], [100, 100]]);
        scene.events.push((4, "ShieldsDown: { id: 2, facing: 0 }".into()));
        let mut app = scene.app(Some(RenderProfile::Stock));
        tick_to(&mut app, 5);
        let hits = caps(&mut app);
        assert_eq!(hits.len(), 1, "{weapon}");
        if authored {
            assert_eq!(hits[0].model.as_deref(), Some(SHIELD_TYPES[4]));
        }
        assert_eq!(down_count(&mut app), want_down, "{weapon}");
    }
    let mut scene = sector_scene(true, false).hit(4, "w_torp", 25, 0).hit(5, "w_torp", 20, 0);
    scene.events[0].1 = scene.events[0].1.replace("facing: 0", "facing: 2");
    scene.sides = Some([[0, 100], [100, 100], [75, 100], [100, 100]]);
    scene.events.push((5, "ShieldsDown: { id: 2, facing: 0 }".into()));
    let mut app = scene.app(Some(RenderProfile::Stock));
    tick_to(&mut app, 6);
    assert_eq!(caps(&mut app).iter().map(|c| c.fraction).collect::<Vec<_>>(), [0.75]);
    assert_eq!(down_count(&mut app), 0);
}

#[test]
fn sector_beams_follow_the_hit_arc_and_cannot_revive_an_empty_one() {
    // The hit names the fore sector even though the firer is currently aft.
    for absorbed in [0, 25] {
        let mut scene = sector_scene(true, false).fire(4, "w_phaser").hit(4, "w_phaser", absorbed, 15);
        scene.sides = Some([[0, 100], [100, 100], [60, 100], [100, 100]]);
        assert_eq!(caps_and_flares(&scene).0, 0, "absorbed {absorbed}");
        scene.pool_change = Some((8, [50, 100]));
        assert_eq!(caps_and_flares(&scene).0, 0, "recharged before arrival, absorbed {absorbed}");
    }
    let mut scene = sector_scene(true, false).fire(4, "w_phaser").hit(4, "w_phaser", 25, 0);
    scene.sides = Some([[75, 100], [100, 100], [60, 100], [100, 100]]);
    scene.pool_change = Some((18, [90, 100]));
    let mut app = scene.app(Some(RenderProfile::Stock));
    tick_to(&mut app, 14);
    assert_eq!(caps(&mut app)[0].fraction, 0.75);
    tick_to(&mut app, 20);
    assert_eq!(caps(&mut app)[0].fraction, 0.9);
    // A beam that has yet to deliver its damage sees the current aft pool.
    let mut scene = sector_scene(true, true).fire(4, "w_phaser");
    scene.sides = Some([[100, 100], [30, 100], [90, 100], [80, 100]]);
    let mut app = scene.app(Some(RenderProfile::Stock));
    tick_to(&mut app, 14);
    assert_eq!(caps(&mut app)[0].fraction, 0.3);
}

#[test]
fn sector_regeneration_allows_a_fresh_impact_without_resurrecting_an_old_one() {
    let mut scene = sector_scene(true, false).hit(4, "w_torp", 25, 0).hit(10, "w_torp", 10, 0);
    scene.events.insert(1, (4, "ShieldsDown: { id: 2, facing: 0 }".into()));
    scene.sides = Some([[0, 100], [100, 100], [100, 100], [100, 100]]);
    scene.pool_change = Some((7, [40, 100]));
    let mut app = scene.app(Some(RenderProfile::Stock));
    tick_to(&mut app, 8);
    assert_eq!((caps(&mut app).len(), down_count(&mut app)), (0, 0));
    tick_to(&mut app, 11);
    assert_eq!(caps(&mut app).iter().map(|c| c.fraction).collect::<Vec<_>>(), [0.4]);
}

#[test]
fn sector_rule_requires_a_matching_weapon_hit_and_keeps_an_unrelated_down_event() {
    for (by, down_side) in [(71, 0), (1, 1)] {
        let mut scene = sector_scene(true, false).hit(4, "w_torp", 20, 0);
        scene.events[0].1 = scene.events[0].1.replace("by: 1", &format!("by: {by}"));
        scene.events.push((4, format!("ShieldsDown: {{ id: 2, facing: {down_side} }}")));
        scene.sides = Some([[0, 100], [0, 100], [50, 100], [100, 100]]);
        let mut app = scene.app(Some(RenderProfile::Stock));
        tick_to(&mut app, 6);
        assert_eq!(down_count(&mut app), 0, "two sectors hold charge");
        scene.sides = Some([[0, 100]; 4]);
        let mut app = scene.app(Some(RenderProfile::Stock));
        tick_to(&mut app, 6);
        assert_eq!(down_count(&mut app), 1);
        assert_eq!(caps(&mut app).len(), usize::from(by == 71));
    }
}

/// The sectors of unit 2 all empty from tick 0, so its effect runs from the first view.
fn emptied(authored: bool) -> Scene {
    let mut scene = sector_scene(authored, false);
    scene.sides = Some([[0, 100]; 4]);
    scene
}

#[test]
fn a_shot_at_an_empty_authored_sector_ends_the_running_effect_and_starts_none() {
    // `by` 71 is a shooter that is gone: its hit goes to the whole charge.
    for (authored, by, want) in [(true, 1, 0), (true, 71, 1), (false, 1, 1)] {
        let mut scene = emptied(authored).hit(8, "w_torp", 0, 20).hit(12, "w_torp", 0, 20);
        for (_, ev) in &mut scene.events {
            *ev = ev.replace("by: 1", &format!("by: {by}"));
        }
        let mut app = scene.app(Some(RenderProfile::Stock));
        tick_to(&mut app, 5);
        assert_eq!(down_count(&mut app), 1, "authored {authored}: loaded with every sector empty");
        for tick in [9, 13] {
            tick_to(&mut app, tick);
            assert_eq!(down_count(&mut app), want, "authored {authored}, by {by}, tick {tick}");
        }
    }
}

#[test]
fn an_effect_on_authored_sectors_ends_when_one_of_them_has_charge_again() {
    let mut scene = emptied(true);
    scene.pool_change = Some((10, [30, 100]));
    let mut app = scene.app(Some(RenderProfile::Stock));
    tick_to(&mut app, 5);
    assert_eq!(down_count(&mut app), 1);
    tick_to(&mut app, 12);
    assert_eq!(down_count(&mut app), 0);
}

#[test]
fn sector_stock_fallback_stops_its_ripple_when_a_full_sector_drains() {
    let mut scene = sector_scene(true, false).hit(4, "w_torp", 5, 0).hit(8, "w_torp", 100, 0);
    scene.sides = Some([[100, 100]; 4]);
    scene.pool_change = Some((8, [0, 100]));
    scene.events.push((8, "ShieldsDown: { id: 2, facing: 0 }".into()));
    let mut app = scene.app(Some(RenderProfile::Stock));
    app.insert_resource(crate::shared::mounted::Mounted(sta_vfs::Vfs::default()))
        .init_resource::<crate::render::textures::TextureCache>()
        .init_resource::<Assets<Image>>();
    tick_to(&mut app, 6);
    assert!(app.world().resource::<CapLoadState>().unavailable());
    assert_eq!(shells(&mut app), 1);
    tick_to(&mut app, 9);
    assert_eq!((shells(&mut app), down_count(&mut app)), (0, 0));
}

fn caps(app: &mut App) -> Vec<ShieldCap> {
    let mut v: Vec<ShieldCap> = app.world_mut().query::<&ShieldCap>().iter(app.world()).cloned().collect();
    v.sort_by(|a, b| a.born.total_cmp(&b.born));
    v
}

fn shells(app: &mut App) -> usize {
    app.world_mut().query::<&ImpactFx>().iter(app.world()).filter(|f| f.kind == ImpactKind::Shield).count()
}

fn sparks(app: &mut App) -> usize {
    app.world_mut().query::<&ImpactFx>().iter(app.world()).filter(|f| f.kind == ImpactKind::Spark).count()
}

/// Every cap the app shows over `frames` frames, once each, with the frame counts it was alive for.
fn run(app: &mut App, frames: usize) -> Vec<(ShieldCap, usize)> {
    let mut all: Vec<(ShieldCap, usize)> = Vec::new();
    for _ in 0..frames {
        app.update();
        for c in caps(app) {
            match all.iter_mut().find(|(g, _)| g.target == c.target && g.weapon == c.weapon && g.born == c.born && g.shooter == c.shooter) {
                Some((_, n)) => *n += 1,
                None => all.push((c, 1)),
            }
        }
    }
    all
}

#[test]
fn the_effect_is_registered_as_stock_and_the_shell_is_a_refit_thing() {
    let mut app = App::new();
    app.add_plugins(StockShieldHitsPlugin);
    assert!(app.world().resource::<ProfileEffects>().has_stock(Effect::ShieldHits));
    // `Impacts` stays Refit's: hull sparks, explosions and smoke are drawn in both looks.
    assert!(!app.world().resource::<ProfileEffects>().has_stock(Effect::Impacts));
    let effects = app.world().resource::<ProfileEffects>();
    assert!(crate::render::fx::impacts::refit_shield_shell(Some(&RenderProfile::Refit), Some(effects)));
    assert!(!crate::render::fx::impacts::refit_shield_shell(Some(&RenderProfile::Stock), Some(effects)));
    // Without the profile resources (the windowless tests) the Refit shell is what is drawn.
    assert!(crate::render::fx::impacts::refit_shield_shell(None, None));
    assert!(crate::render::fx::impacts::refit_shield_shell(Some(&RenderProfile::Stock), None));
}

#[test]
fn a_stock_beam_makes_one_cap_when_it_arrives_with_the_level_before_its_damage_and_the_pole_at_its_end() {
    // The sim applies the beam's damage on the fire tick: 20 taken, the pool shows 30 of 100, so 50 of 100 before it.
    let scene = Scene::new(1).fire(4, "w_phaser").hit(4, "w_phaser", 20, 0);
    let mut app = scene.app(Some(RenderProfile::Stock));
    let seen = run(&mut app, 70);
    assert_eq!(seen.len(), 1, "one cap per beam");
    let (c, frames) = &seen[0];
    assert_eq!((c.target, c.shooter), (EntityId(2), EntityId(1)));
    // Born when the beam reaches the target: a fifth of its 30 ticks after it was fired.
    assert!((9.9..11.5).contains(&c.born), "born at tick {}", c.born);
    assert_eq!(c.life, TICK_HZ as f32, "the ordnance's shieldDuration");
    assert_eq!(c.fraction, 0.5);
    assert_eq!(c.colour, cap_colour(0.5));
    assert!(c.follows.is_some());
    assert!((c.dir.length() - 1.0).abs() < 1e-4);
    // The beam comes from the shooter at the origin: the pole is on the side of the target facing it.
    let (rot, axes) = crate::render::fx::impacts::shield_axes(Vec3::NEG_Z, crate::render::fx::impacts::DEFAULT_RADIUS);
    let toward = crate::render::units::to_bevy([0.0; 3]) - crate::render::units::to_bevy([0.0, 0.0, 600.0]);
    assert!(c.dir.distance(dir_toward(rot, axes, toward)) < 1e-3, "pole {}", c.dir);
    // A hard cut after its second: alive for as many frames as ticks it lives (give or take the frame it is made in).
    assert!((TICK_HZ as usize - 1..=TICK_HZ as usize + 1).contains(frames), "{frames} frames");
    assert!(caps(&mut app).is_empty(), "the cap is gone");
}

#[test]
fn stock_a2_refreshes_an_attached_beam_tint_and_keeps_the_sample_after_detachment() {
    let mut scene = Scene::new(2).at_end(2);
    scene.db = content_for_profile(2, true, sta_content::Profile::Sta2Classic);
    scene.pool = [75, 100];
    scene.pool_change = Some((16, [25, 100]));
    let scene = scene.fire(4, "w_phaser");
    let mut app = scene.app(Some(RenderProfile::Stock));
    for _ in 0..15 { app.update(); }
    assert_eq!(caps(&mut app)[0].colour, cap_colour(0.75));
    for _ in 0..10 { app.update(); }
    assert_eq!(caps(&mut app)[0].colour, cap_colour(0.25));
    for _ in 0..15 { app.update(); }
    assert_eq!(caps(&mut app)[0].colour, cap_colour(0.25));
}

#[test]
fn a_fleet_ops_cap_consumes_the_mounted_damage_tint_switch() {
    let mut scene = Scene::new(1);
    let mut rules = sta_content::Rules::default();
    rules.shots.shield_effect_damage_colored = Some(false);
    scene.db = content_for_profile(1, false, sta_content::Profile::Fo4).with_rules(rules);
    let scene = scene.hit(4, "w_torp", 5, 0);
    let mut app = scene.app(Some(RenderProfile::Stock));
    let seen = run(&mut app, 8);
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0.colour, Vec3::splat(GAIN));
}

#[test]
fn a_cap_shorter_than_its_beam_ends_early_and_never_comes_back() {
    // The beam runs 30 ticks; a 0.3 second cap born at its arrival ends well before the beam does.
    let mut scene = Scene::new(1);
    let mut w = phaser(1);
    w.base.shield_duration = Some(Fixed::from_f64(0.3));
    scene.db = ContentBuilder::default().weapon(w).unit(UnitDef::new("t_ship", "cruiser")).unit(UnitDef::new("t_target", "cruiser")).build().unwrap();
    let scene = scene.fire(4, "w_phaser").hit(4, "w_phaser", 20, 0);
    let mut app = scene.app(Some(RenderProfile::Stock));
    let (mut born, mut gone_at, mut beam_gone) = (None, None, None);
    for f in 0..60u64 {
        app.update();
        let live = !caps(&mut app).is_empty();
        let beam = app.world_mut().query::<&StockShot>().iter(app.world()).any(|s| s.path == ShotPath::Ribbon);
        if live && born.is_none() {
            born = Some(f);
        }
        if born.is_some() && !live && gone_at.is_none() {
            gone_at = Some(f);
            assert!(beam, "the beam had already ended when its cap did");
        }
        if gone_at.is_some() {
            assert!(!live, "the cap came back at frame {f}");
        }
        if born.is_some() && !beam && beam_gone.is_none() {
            beam_gone = Some(f);
        }
    }
    let (born, gone_at, beam_gone) = (born.expect("a cap"), gone_at.expect("it ended"), beam_gone.expect("the beam ended"));
    // 0.3 s is 9 ticks.
    assert!((8..=10).contains(&(gone_at - born)), "lived {} frames", gone_at - born);
    assert!(beam_gone > gone_at + 5, "the beam ended at {beam_gone}, the cap at {gone_at}");
}

#[test]
fn a_projectile_hit_makes_a_cap_at_the_event_with_the_level_after_its_damage_pole_toward_the_shooter() {
    let scene = Scene::new(1).fire(4, "w_torp").hit(20, "w_torp", 20, 10);
    let mut app = scene.app(Some(RenderProfile::Stock));
    let seen = run(&mut app, 70);
    assert_eq!(seen.len(), 1);
    let (c, _) = &seen[0];
    assert!((19.0..22.0).contains(&c.born), "born at tick {}", c.born);
    // The pool after the tick: 30 of 100. No beam to follow.
    assert_eq!((c.fraction, c.follows), (0.3, None));
    assert_eq!(c.colour, cap_colour(0.3));
    // The default duration: the torpedo's ordnance carries no shieldDuration.
    assert_eq!(c.life, DEFAULT_DURATION * TICK_HZ as f32);
    let (rot, axes) = crate::render::fx::impacts::shield_axes(Vec3::NEG_Z, crate::render::fx::impacts::DEFAULT_RADIUS);
    // The shooter at the origin, the target at z 600 (render space mirrors z): the pole is the side facing the shooter.
    let toward = crate::render::units::to_bevy([0.0; 3]) - crate::render::units::to_bevy([0.0, 0.0, 600.0]);
    assert!(c.dir.distance(dir_toward(rot, axes, toward)) < 1e-3, "pole {}", c.dir);
}

#[test]
fn a_shot_of_a_class_with_no_stock_drawing_makes_its_cap_at_the_event_toward_the_shooter() {
    // A projectile and a beam, neither drawn the stock way: at the event, as every other shield-absorbing hit.
    let scene = Scene::new(1).fire(4, "w_odd").hit(10, "w_odd", 20, 0).fire(40, "w_tractor").hit(40, "w_tractor", 20, 0);
    let mut app = scene.app(Some(RenderProfile::Stock));
    let seen = run(&mut app, 100);
    assert_eq!(seen.len(), 2, "{:?}", seen.iter().map(|s| s.0.born).collect::<Vec<_>>());
    assert!((9.0..12.0).contains(&seen[0].0.born) && (39.0..42.0).contains(&seen[1].0.born));
    assert!(seen.iter().all(|(c, _)| c.follows.is_none() && c.fraction == 0.3));
    let (rot, axes) = crate::render::fx::impacts::shield_axes(Vec3::NEG_Z, crate::render::fx::impacts::DEFAULT_RADIUS);
    let toward = crate::render::units::to_bevy([0.0; 3]) - crate::render::units::to_bevy([0.0, 0.0, 600.0]);
    assert!(seen.iter().all(|(c, _)| c.dir.distance(dir_toward(rot, axes, toward)) < 1e-3));
}

#[test]
fn caps_are_not_limited_merged_or_pruned() {
    // Twelve hits in a row on one target: twelve caps, all alive together at the end of the burst.
    let mut scene = Scene::new(1).fire(4, "w_torp");
    for k in 0..12 {
        scene = scene.hit(10 + k, "w_torp", 5, 0);
    }
    let mut app = scene.app(Some(RenderProfile::Stock));
    let mut most = 0;
    for _ in 0..40 {
        app.update();
        most = most.max(caps(&mut app).len());
    }
    assert_eq!(most, 12);
}

#[test]
fn no_cap_for_ignore_shield_a_planet_shields_down_or_a_hit_the_shield_did_not_take() {
    let cases: Vec<(&str, Scene)> = vec![
        ("ignoreShield projectile", Scene::new(1).fire(4, "w_torp_ign").hit(10, "w_torp_ign", 20, 0)),
        ("ignoreShield beam", Scene::new(1).fire(4, "w_phaser_ign").hit(4, "w_phaser_ign", 20, 0)),
        ("a planet, projectile", {
            let mut s = Scene::new(1).fire(4, "w_torp").hit(10, "w_torp", 20, 0);
            s.target_def = "t_planet";
            s
        }),
        ("a planet, beam", {
            let mut s = Scene::new(1).fire(4, "w_phaser").hit(4, "w_phaser", 20, 0);
            s.target_def = "t_planet";
            s
        }),
        // Shields down: nothing absorbed, the pool shows zero. The hull hit draws sparks.
        ("shields down, projectile", {
            let mut s = Scene::new(1).fire(4, "w_torp").hit(10, "w_torp", 0, 30);
            s.pool = [0, 100];
            s
        }),
        ("shields down, beam", {
            let mut s = Scene::new(1).fire(4, "w_phaser").hit(4, "w_phaser", 0, 30);
            s.pool = [0, 100];
            s
        }),
    ];
    for (what, scene) in cases {
        let mut app = scene.app(Some(RenderProfile::Stock));
        let seen = run(&mut app, 70);
        assert!(seen.is_empty(), "{what}: a cap was made");
    }
}

/// Armada II family: a torpedo that meets raised shields draws its cap though its damage goes to the hull or it does
/// none, whatever its `damageMode` (Fleet Operations hooks); with the shields down where it lands, or under
/// `ignoreShield`, none. So do the family's pulses and bolts. A class that is none of these still draws none when the
/// shield absorbed nothing of its hit.
#[test]
fn a_torpedo_draws_its_cap_on_raised_shields_whatever_it_does_there() {
    let scene = |profile: Profile, class: &str, mode: i32, ignore: bool| {
        let mut shot = weapon("w_hull", class, WeaponKind::Projectile, look("torpspr"));
        shot.base.ignore_shield = Some(ignore);
        shot.uni_ordnance = Some(Box::new(sta_content::def::UniOrdnanceDef {
            damage_mode: mode, rolls: 0, effects: default(), drain_rates: [Fixed::ZERO; 4], extra_weapon: None,
            extra_timer_reset: true, boarding_rate: Fixed::ZERO, boarding_subtract: false,
        }));
        let mut scene = Scene::new(1);
        scene.db = ContentBuilder::default()
            .profile(profile)
            .weapon(shot)
            .weapon(weapon("w_torp", "photontorpedo", WeaponKind::Projectile, look("torpspr")))
            .unit(UnitDef::new("t_ship", "cruiser"))
            .unit(UnitDef::new("t_target", "cruiser"))
            .build()
            .unwrap();
        scene
    };
    let count = |scene: Scene| run(&mut scene.app(Some(RenderProfile::Stock)), 30).len();
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert_eq!(count(scene(profile, "unitorpedo", 1, false).hit(10, "w_hull", 0, 30)), 1, "{profile:?}");
        assert_eq!(count(scene(profile, "unitorpedo", 1, false).hit(10, "w_hull", 0, 0)), 1, "{profile:?}: no damage at all");
        assert_eq!(count(scene(profile, "unitorpedo", 1, true).hit(10, "w_hull", 0, 30)), 0, "{profile:?}: ignoreShield");
        for mode in [0, 2] {
            assert_eq!(count(scene(profile, "unitorpedo", mode, false).hit(10, "w_hull", 0, 0)), 1, "{profile:?}: damageMode {mode}, no damage");
        }
        assert_eq!(count(scene(profile, "somethingnew", 1, false).hit(10, "w_hull", 0, 30)), 0, "{profile:?}: another class");
        let down = |scene: Scene| Scene { pool: [0, 100], ..scene };
        assert_eq!(count(down(scene(profile, "unitorpedo", 1, false)).hit(10, "w_hull", 0, 30)), 0, "{profile:?}: shields down");
        // In one tick with the torpedo that empties the shields: up before it (two caps), down after it (its own only).
        let before = down(scene(profile, "unitorpedo", 1, false)).hit(10, "w_hull", 0, 30).hit(10, "w_torp", 20, 0);
        assert_eq!(caps_at_once(&before), 2, "{profile:?}: before the emptying hit");
        let after = down(scene(profile, "unitorpedo", 1, false)).hit(10, "w_torp", 20, 0).hit(10, "w_hull", 0, 30);
        assert_eq!(caps_at_once(&after), 1, "{profile:?}: after the emptying hit");
    }
    // The engine's own torpedoes run the same routine; a special one often does no damage.
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert_eq!(count(scene(profile, "polerontorpedo", 0, false).hit(10, "w_hull", 0, 0)), 1, "{profile:?}");
        assert_eq!(count(scene(profile, "polerontorpedo", 0, true).hit(10, "w_hull", 0, 0)), 0, "{profile:?}: ignoreShield");
        // So do its pulses and bolts: a cap on raised shields that absorb nothing of the hit.
        for class in ["pphaser", "plasmacannon", "chainpulsar"] {
            assert_eq!(count(scene(profile, class, 0, false).hit(10, "w_hull", 0, 0)), 1, "{profile:?} {class}");
            assert_eq!(count(scene(profile, class, 0, true).hit(10, "w_hull", 0, 0)), 0, "{profile:?} {class}: ignoreShield");
            let down = Scene { pool: [0, 100], ..scene(profile, class, 0, false) };
            assert_eq!(count(down.hit(10, "w_hull", 0, 30)), 0, "{profile:?} {class}: shields down");
        }
    }
}

/// The most caps `scene` shows at once.
fn caps_at_once(scene: &Scene) -> usize {
    caps_and_flares(scene).0
}

fn impact_flares(app: &mut App) -> usize {
    app.world_mut().query::<&crate::render::fx::stock_flares::Flare>().iter(app.world()).filter(|f| f.kind == crate::render::fx::stock_flares::FlareKind::Impact).count()
}

/// Runs `scene` and gives the most caps and the most impact flares seen at once, and the caps' fractions.
fn caps_and_flares(scene: &Scene) -> (usize, usize, Vec<f32>) {
    let mut app = scene.app(Some(RenderProfile::Stock));
    let (mut c, mut f, mut fr) = (0, 0, Vec::new());
    for _ in 0..60 {
        app.update();
        let now = caps(&mut app);
        c = c.max(now.len());
        if now.len() > fr.len() {
            fr = now.iter().map(|x| x.fraction).collect();
        }
        f = f.max(impact_flares(&mut app));
    }
    (c, f, fr)
}

#[test]
fn a_beam_the_shield_absorbed_makes_a_cap_even_if_it_emptied_the_shield_and_one_it_did_not_the_flare() {
    // The beam emptied the pool (the view shows 0 of 100 after its damage, 20 taken): a cap at the level before (0.2), no flare.
    let mut empties = Scene::new(1).fire(4, "w_phaser").hit(4, "w_phaser", 20, 0);
    empties.pool = [0, 100];
    let (c, f, fr) = caps_and_flares(&empties);
    assert_eq!((c, f), (1, 0), "an absorbed beam: a cap and no impact flare");
    assert_eq!(fr, vec![0.2]);
    // The shield did not take it (shields were already down): the impact flare, no cap.
    let mut down = Scene::new(1).fire(4, "w_phaser").hit(4, "w_phaser", 0, 30);
    down.pool = [0, 100];
    assert_eq!(caps_and_flares(&down).0, 0);
    assert_eq!(caps_and_flares(&down).1, 1);
    // Shields up and absorbing, not emptied: a cap, no flare, as before.
    let up = Scene::new(1).fire(4, "w_phaser").hit(4, "w_phaser", 20, 0);
    let (c, f, _) = caps_and_flares(&up);
    assert_eq!((c, f), (1, 0));
}

#[test]
fn under_beam_damage_at_end_the_cap_takes_the_level_of_the_side_it_lands_on_from_the_view_not_from_a_late_hit() {
    // The shooter is aft of the target (the aft pool is the one that will take the hit), each side holds another level.
    // The sim applies the beam's damage at the end of its life, thirty ticks on: at arrival the view shows the level
    // before it, and the `Hit` that comes later (20 taken) must not be added to it nor matched to the cap.
    let sides = [[100, 100], [25, 100], [90, 100], [80, 100]];
    let mut scene = Scene::new(1).at_end(1).fire(4, "w_phaser").hit(34, "w_phaser", 20, 0);
    scene.sides = Some(sides);
    let (c, f, fr) = caps_and_flares(&scene);
    assert_eq!((c, f), (1, 0), "one cap, no flare");
    assert_eq!(fr, vec![0.25], "the aft pool as the view shows it at arrival");
    // Without the switch the cap keeps today's level: the pool of the facing the hit names (here fore, whatever the
    // geometry) plus what it took, from the record of the fire tick's hit (INTERIM).
    let mut off = Scene::new(1).fire(4, "w_phaser").hit(4, "w_phaser", 20, 0);
    off.sides = Some(sides);
    let (_, _, fr) = caps_and_flares(&off);
    assert_eq!(fr, vec![1.0], "the switch off: the old reading, unchanged");
}

#[test]
fn beams_on_one_tick_and_pool_all_see_the_level_before_all_of_that_ticks_damage() {
    // Two beams in one tick took 20 and 10 from a pool that shows 30 of 100 afterwards: both were fired at a pool of 60.
    let scene = Scene::new(1).fire(4, "w_phaser").fire(4, "w_phaser").hit(4, "w_phaser", 20, 0).hit(4, "w_phaser", 10, 0);
    let (c, _, fr) = caps_and_flares(&scene);
    assert_eq!(c, 2);
    assert!(fr.iter().all(|f| (f - 0.6).abs() < 1e-6), "{fr:?}");
}

#[test]
fn the_cap_model_is_dropped_and_loaded_again_when_the_mounted_files_change_and_a_failed_load_is_retried() {
    use crate::render::textures::TextureCache;
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(crate::shared::mounted::Mounted(sta_vfs::Vfs::default()))
        .init_resource::<TextureCache>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<CapLoadState>();
    app.add_systems(Update, reset_on_remount.run_if(resource_exists_and_changed::<crate::shared::mounted::Mounted>));
    app.update();
    let assets = ShieldCapAssets { extras: default(), mesh: default(), texture: default(), flipbook: None, r_db: 4.0, smooth_ripple: false };
    app.insert_resource(assets);
    app.world_mut().resource_mut::<CapLoadState>().tried = true;
    app.update();
    assert!(app.world().get_resource::<ShieldCapAssets>().is_some() && app.world().resource::<CapLoadState>().tried, "nothing changed: kept");
    // Another game or mod is mounted: the old cap goes and the load may be tried again.
    app.world_mut().resource_mut::<crate::shared::mounted::Mounted>().0 = sta_vfs::Vfs::default();
    app.update();
    assert!(app.world().get_resource::<ShieldCapAssets>().is_none());
    assert!(!app.world().resource::<CapLoadState>().tried, "a failed load is tried again after a change");
}

/// A hit with shield and hull both taking damage, in a world under `profile`: the caps and the Refit shells it makes.
fn one_hit(profile: Option<RenderProfile>) -> (usize, usize, usize) {
    let scene = Scene::new(1).fire(4, "w_torp").hit(10, "w_torp", 20, 30);
    let mut app = scene.app(profile);
    let (mut caps_seen, mut shells_seen, mut sparks_seen) = (0, 0, 0);
    for _ in 0..40 {
        app.update();
        caps_seen = caps_seen.max(caps(&mut app).len());
        shells_seen = shells_seen.max(shells(&mut app));
        sparks_seen = sparks_seen.max(sparks(&mut app));
    }
    (caps_seen, shells_seen, sparks_seen)
}

#[test]
fn the_remaster_look_still_spawns_its_shield_shell_and_no_stock_cap_and_stock_the_reverse() {
    // Remaster (Refit) look: the shell, the hull sparks, no cap.
    let (cap, shell, spark) = one_hit(Some(RenderProfile::Refit));
    assert_eq!((cap, shell), (0, 1), "under Refit one shell and no stock cap");
    assert!(spark > 0, "the hull sparks stay");
    // Without profile resources (today's windowless path) it is Refit's, too.
    assert_eq!(one_hit(None).0, 0);
    assert_eq!(one_hit(None).1, 1);
    // Stock look: the cap, no Refit shell; and none of Refit's hull streaks either (the stock spark is
    // `stock_hull_hits.rs`', #1153).
    let (cap, shell, stock_spark) = one_hit(Some(RenderProfile::Stock));
    assert_eq!((cap, shell), (1, 0), "under Stock one cap and no Refit shell");
    assert_eq!(stock_spark, 0, "no Refit hull streak under Stock");
}

#[test]
fn stock_uses_the_procedural_ripple_when_the_mount_has_no_cap() {
    let scene = Scene::new(1).fire(4, "w_torp").hit(10, "w_torp", 20, 0);
    let mut app = scene.app(Some(RenderProfile::Stock));
    app.insert_resource(crate::shared::mounted::Mounted(sta_vfs::Vfs::default()))
        .init_resource::<crate::render::textures::TextureCache>()
        .init_resource::<Assets<Image>>();
    let mut saw_ripple = false;
    for _ in 0..40 {
        app.update();
        assert!(caps(&mut app).is_empty());
        saw_ripple |= shells(&mut app) > 0;
    }
    assert!(app.world().resource::<CapLoadState>().unavailable());
    assert!(saw_ripple);
}

#[test]
fn shields_going_down_draws_the_procedural_shell_only_under_refit() {
    let down = |profile| {
        let mut scene = Scene::new(1);
        scene.events.push((10, "ShieldsDown: { id: 2, facing: 1 }".into()));
        let mut app = scene.app(Some(profile));
        let mut most = 0;
        for _ in 0..30 {
            app.update();
            most = most.max(shells(&mut app));
            assert!(caps(&mut app).is_empty());
        }
        most
    };
    assert_eq!(down(RenderProfile::Stock), 0);
    assert_eq!(down(RenderProfile::Refit), 1);
}

#[test]
fn a_cap_ends_with_its_target() {
    let mut scene = Scene::new(3).fire(4, "w_torp").hit(10, "w_torp", 20, 0);
    scene.target_until = Some(20);
    let mut app = scene.app(Some(RenderProfile::Stock));
    let mut alive = 0;
    for _ in 0..60 {
        app.update();
        alive += usize::from(!caps(&mut app).is_empty());
    }
    // A three second cap would run for 90 ticks; its target left the view at tick 20.
    assert!((5..=15).contains(&alive), "{alive} frames");
    assert!(caps(&mut app).is_empty());
}

// ---------------------------------------------------------------------------------------------
// The frame
// ---------------------------------------------------------------------------------------------

/// With `STA64_GPU_TESTS=1` and a hardware adapter: an AUTHORED cap model and texture (no install) drawn through the
/// production material, visual spawn and flipbook systems and the production frame and life functions, read back
/// from the frame:
/// - additive: over a grey clear colour the cap's colour is added to it, and two caps on one spot add up;
/// - the colour follows the shield fraction: green at 1, red at 0, the two halves between, times the gain, a product of
///   the texture's stored numbers (a texel stored as 64 shows as 128), clamped at full; Native content's of linear light;
/// - the flipbook cell follows the game clock: two cells of the authored sheet, two game times;
/// - the pole faces the hit: a cap whose pole is toward the camera covers the centre, one whose pole is toward +x
///   covers the right of it and not the centre;
/// - a hard cut at the life's end: lit one tick before it, gone at it.
///
/// Prints SKIP and passes otherwise.
#[test]
fn gpu_the_cap_adds_in_its_level_colour_in_its_cell_with_the_pole_at_the_hit_and_is_cut_at_the_end() {
    use bevy::asset::RenderAssetUsages;
    use bevy::camera::RenderTarget;
    use bevy::image::ImageSampler;
    use bevy::render::RenderPlugin;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    use bevy::window::ExitCondition;
    use std::sync::Mutex;

    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 to draw the shield cap test");
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .set(ImagePlugin::default_linear())
            .disable::<bevy::log::LogPlugin>()
            .disable::<bevy::winit::WinitPlugin>(),
    );
    if let Some(info) = app.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>() {
        eprintln!("adapter: {} ({:?})", info.name, info.device_type);
        if crate::shared::adapter::is_software_adapter(info.device_type, &info.name) {
            eprintln!("SKIP: only a software adapter is available ({})", info.name);
            return;
        }
    }
    app.add_plugins(crate::render::fx::stock_shots::StockShotsMaterialPlugin).insert_resource(ClearColor(Color::BLACK));

    // The sheet: 4 x 4 cells of 16 x 16 texels. Cell 0 is a quarter, cell 5 (column 1, row 1) an eighth, all else full.
    let mut data = Vec::new();
    for y in 0..64usize {
        for x in 0..64usize {
            let v = match (x / 16, y / 16) {
                (0, 0) => 64u8,
                (1, 1) => 32,
                _ => 255,
            };
            data.extend_from_slice(&[v, v, v, 255]);
        }
    }
    let mut sheet = Image::new(Extent3d { width: 64, height: 64, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    sheet.sampler = ImageSampler::nearest();
    let texture = app.world_mut().resource_mut::<Assets<Image>>().add(sheet);
    let geo = cap_parts(&authored_model(), Profile::Sta2Classic).into_iter().next().unwrap();
    let r_db = geo.r_db;
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(geo.mesh);
    app.insert_resource(ShieldCapAssets { extras: CapExtras { legacy: true, tint_style: shield_tint_style(Profile::Sta2Classic), ..default() }, mesh, texture, flipbook: geo.flipbook, r_db, smooth_ripple: geo.smooth_ripple });
    app.insert_resource(SpriteTables(Arc::new(flipbook_table())));
    app.insert_resource(AnimClock::new(crate::clock::ClockMode::Wall, 0));
    // The production visual spawn and flipbook, and the production frame and cut (`cap_frame`, `cap_live`).
    fn place(mut cmds: Commands, clock: Res<AnimClock>, mut caps: Query<(Entity, &ShieldCap, &mut Transform, Option<&CapVisual>), Without<CapMesh>>, mut turns: Query<&mut Transform, (With<CapMesh>, Without<ShieldCap>)>) {
        let now = clock.now() * TICK_HZ as f64;
        for (e, cap, mut tf, visual) in &mut caps {
            if !cap_live(now, cap.born, cap.life) {
                cmds.entity(e).despawn();
                continue;
            }
            let (frame, turn) = cap_frame(Vec3::ZERO, Quat::IDENTITY, Vec3::splat(20.0), 4.507_f32, cap.dir);
            *tf = frame;
            if let Some(CapVisual(c)) = visual
                && let Ok(mut t) = turns.get_mut(*c)
            {
                *t = turn;
            }
        }
    }
    app.add_systems(Update, (attach_visuals, animate_caps, place).chain());
    crate::render::safe_mode::register_mesh_guard(&mut app);

    let eye = Vec3::new(0.0, 0.0, 64.0 / (std::f32::consts::FRAC_PI_8).tan());
    let mut target = Image::new_target_texture(128, 128, TextureFormat::Rgba8UnormSrgb, None);
    target.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(target);
    app.world_mut().spawn((
        Camera3d::default(),
        RenderTarget::from(target.clone()),
        Msaa::Off,
        bevy::core_pipeline::tonemapping::Tonemapping::None,
        Transform::from_translation(eye).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    app.finish();
    app.cleanup();
    for _ in 0..60 {
        app.update();
    }
    let capture = |app: &mut App| {
        let frames = Arc::new(Mutex::new(Vec::<Image>::new()));
        let out = Arc::clone(&frames);
        app.world_mut().spawn(Screenshot::image(target.clone())).observe(move |shot: On<ScreenshotCaptured>| out.lock().unwrap().push(shot.image.clone()));
        for _ in 0..60 {
            app.update();
            if !frames.lock().unwrap().is_empty() {
                break;
            }
        }
        let frame = frames.lock().unwrap().first().cloned().expect("no capture");
        frame.try_into_dynamic().unwrap().to_rgba8()
    };
    let srgb = |v: f32| (255.0 * if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }).round() as i32;
    let near = |got: [u8; 3], want: [i32; 3]| got.iter().zip(want).all(|(g, w)| (i32::from(*g) - w).abs() <= 12);
    let life = 24.0;
    let cap = |dir: Vec3, f: f32| ShieldCap {
        target: EntityId(2),
        shooter: EntityId(1),
        weapon: ContentKey(1),
        follows: None, sector: None,
        born: 0.0,
        life,
        model: None,
        fraction: f,
        colour: cap_colour(f),
        dir,
        shown: true,
        drawn: Vec3::ONE,
    };
    let set_tick = |app: &mut App, tick: u64| {
        let mut clock = AnimClock::new(crate::clock::ClockMode::Wall, 0);
        for _ in 0..tick {
            clock.ticked();
        }
        app.insert_resource(clock);
    };
    let clear = |app: &mut App| {
        let caps: Vec<Entity> = app.world_mut().query_filtered::<Entity, With<ShieldCap>>().iter(app.world()).collect();
        for e in caps {
            app.world_mut().entity_mut(e).despawn();
        }
    };
    let show = |app: &mut App, caps: Vec<ShieldCap>, tick: u64, bg: f32| {
        clear(app);
        app.world_mut().resource_mut::<ClearColor>().0 = Color::linear_rgb(bg, bg, bg);
        set_tick(app, tick);
        for c in caps {
            app.world_mut().spawn((c, Transform::IDENTITY, Visibility::Inherited));
        }
        for _ in 0..4 {
            app.update();
        }
    };
    let px = |img: &image::RgbaImage, x: u32, y: u32| {
        let p = img.get_pixel(x, y).0;
        [p[0], p[1], p[2]]
    };

    // The light of a stored number, and what the cap adds of a texel stored as `texel` at `level`.
    let light = |stored: f32| if stored <= 0.040_45 { stored / 12.92 } else { ((stored + 0.055) / 1.055).powf(2.4) };
    let adds = |texel: f32, level: f32| light((GAIN * level * texel / 255.0).min(1.0));
    // Face on, cell 0 (stored 64), at the three levels: the colour times the gain, the centre only.
    for (f, want) in [(1.0, [0, 128, 0]), (0.0, [128, 0, 0]), (0.5, [64, 64, 0])] {
        show(&mut app, vec![cap(Vec3::Z, f)], 0, 0.0);
        let img = capture(&mut app);
        assert!(near(px(&img, 64, 64), want), "f {f}: centre {:?}, wanted {want:?}", px(&img, 64, 64));
        assert!(near(px(&img, 64 + 34, 64), [0, 0, 0]) && near(px(&img, 6, 6), [0, 0, 0]) && near(px(&img, 64, 64 - 34), [0, 0, 0]), "f {f}: outside the cap is black");
    }
    // Added to what is there, the texture's alpha darkens nothing: a grey of 0.2 plus the cap's green.
    show(&mut app, vec![cap(Vec3::Z, 1.0)], 0, 0.2);
    let img = capture(&mut app);
    assert!(near(px(&img, 64, 64), [srgb(0.2), srgb(0.2 + adds(64.0, 1.0)), srgb(0.2)]), "additive over grey: {:?}", px(&img, 64, 64));
    assert!(near(px(&img, 6, 6), [srgb(0.2); 3]), "the grey outside is untouched");
    // Two caps on one spot add up (in linear light, not as stored numbers as the original does: docs/todo).
    show(&mut app, vec![cap(Vec3::Z, 1.0), cap(Vec3::Z, 1.0)], 0, 0.0);
    let img = capture(&mut app);
    assert!(near(px(&img, 64, 64), [0, srgb(2.0 * adds(64.0, 1.0)), 0]), "two caps: {:?}", px(&img, 64, 64));

    // The flipbook cell follows the game clock: at tick 6 of the game (a fifth of a second) the sheet shows cell 5, stored 32.
    show(&mut app, vec![cap(Vec3::Z, 1.0)], 6, 0.0);
    let img = capture(&mut app);
    assert!(near(px(&img, 64, 64), [0, 64, 0]), "cell 5: {:?}", px(&img, 64, 64));

    // The pole faces the hit: toward +x the cap lies right of the centre and leaves the centre bare.
    show(&mut app, vec![cap(Vec3::X, 1.0)], 0, 0.0);
    let img = capture(&mut app);
    // Seen from the side the ray crosses the dome twice, front and back, and both add (the dome has no depth write).
    // The sum is STA64's blending in linear light, not the original's, which adds stored numbers and clamps them at
    // full (docs/todo/fix-shield-hit-effects.md).
    assert!(near(px(&img, 64 + 17, 64), [0, srgb(2.0 * adds(64.0, 1.0)), 0]), "pole toward +x, right of the centre: {:?}", px(&img, 64 + 17, 64));
    assert!(near(px(&img, 64 - 17, 64), [0, 0, 0]) && near(px(&img, 64, 64), [0, 0, 0]), "pole toward +x leaves the centre and the left bare");

    // A hard cut at the end of its life: lit one tick before, gone at it.
    show(&mut app, vec![cap(Vec3::Z, 1.0)], 23, 0.0);
    let img = capture(&mut app);
    assert!(px(&img, 64, 64)[1] > 100, "lit one tick before its end: {:?}", px(&img, 64, 64));
    show(&mut app, vec![cap(Vec3::Z, 1.0)], 24, 0.0);
    let img = capture(&mut app);
    assert!(near(px(&img, 64, 64), [0, 0, 0]), "gone at its end: {:?}", px(&img, 64, 64));

    // Native content's gain multiplies linear light.
    app.world_mut().resource_mut::<ShieldCapAssets>().extras.legacy = false;
    show(&mut app, vec![cap(Vec3::Z, 1.0)], 0, 0.0);
    let img = capture(&mut app);
    assert!(near(px(&img, 64, 64), [0, srgb(GAIN * light(64.0 / 255.0)), 0]), "Native: {:?}", px(&img, 64, 64));
}

// ---------------------------------------------------------------------------------------------
// Install
// ---------------------------------------------------------------------------------------------

/// With an install variable (docs/GATED_TESTS.md): the default shield-hit model resolves and loads, the radius of its
/// database is positive and every vertex lies within it of the box centre, its texture is mounted and its
/// flipbook is an animation of the sprite table. Skips without an install.
#[test]
fn install_the_default_model_resolves_loads_and_every_vertex_lies_within_its_database_radius() {
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
    let root = found.root_string();
    let m = found.active_mod.clone();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), m.as_deref()).unwrap();
    let default = default_cap_model(Profile::detect(&vfs));
    let Some((path, model)) = crate::render::fx::mining_beam::load_named_model(&vfs, default, "test") else {
        panic!("the default shield-hit model {default} is not in the install at {root}");
    };
    eprintln!("the default shield-hit model resolved to {path}");
    if reads_cap_keys(Profile::detect(&vfs)) {
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (content, _) = ContentDb::load(&vfs, &index).unwrap();
        let variants: Vec<_> = content.units().filter_map(|def| {
            let ordinary = impact_model(content.profile(), Some(def), 1.0)?;
            let critical = impact_model(content.profile(), Some(def), 0.1)?;
            (ordinary != critical).then_some((ordinary, critical))
        }).collect();
        if variants.is_empty() {
            eprintln!("SKIP: this mount has no craft with distinct authored shield impact caps");
        } else {
            assert!(variants.into_iter().any(|(normal, critical)| {
                [normal, critical].iter().all(|name| {
                    crate::render::fx::mining_beam::load_named_model(&vfs, name, "test").is_some()
                })
            }), "the mount has distinct authored caps but no readable pair");
        }
    }

    let r_db = database_radius(&model).expect("the model has meshes");
    assert!(r_db > 0.0, "{r_db}");
    let (min, max) = model.bounds().unwrap();
    let c = (Vec3::from(min) + Vec3::from(max)) * 0.5;
    let mut vertices = 0;
    for (i, n) in model.nodes.iter().enumerate() {
        if let Some(mesh) = n.mesh() {
            for p in &mesh.positions {
                vertices += 1;
                assert!((Vec3::from(model.model_transform(i).transform_point(*p)) - c).length() <= r_db + 1e-3);
            }
        }
    }
    assert!(vertices > 0);
    let geo = cap_geometry(&model).expect("a cap geometry");
    assert!((geo.r_db - r_db).abs() < 1e-6);
    let texture = geo.texture.as_deref().expect("the cap names a texture");
    assert!(sta_assets::find_texture(&vfs, texture).is_some(), "the texture {texture} is not mounted");
    let table = sta_assets::load_sprite_table(&vfs);
    let (anim, _) = geo.flipbook.as_ref().expect("the cap names a flipbook");
    assert!(table.animation(anim).is_some(), "the flipbook {anim} is in no sprite table");
}

/// A named model or texture that cannot be loaded falls back to the default cap, and is reported once by its name,
/// however many crafts or parts use it. Before: silently.
#[test]
fn a_named_cap_or_texture_that_does_not_load_is_reported_once() {
    let part = |texture: Option<&str>| {
        let mut part = cap_geometry(&authored_model()).unwrap();
        part.texture = texture.map(Into::into);
        part
    };
    let mut problems = BTreeSet::new();
    let load = |name: &str, problems: &mut BTreeSet<String>| {
        let parts = match name {
            "whole" => vec![part(Some("there"))],
            "partly" => vec![part(Some("Gone")), part(Some("there")), part(None)],
            "bare" => vec![part(Some("gone"))],
            _ => return None,
        };
        let drawn = textured(parts, |texture| (texture == "there").then_some(()), None, problems).len();
        (drawn > 0).then_some(drawn)
    };
    let names = ["whole", "partly", "bare", "absent"].map(str::to_owned).into();
    let caps = named_caps(names, "plain", &mut problems, load);
    assert_eq!((caps.len(), caps["whole"], caps["partly"]), (2, 1, 1));
    let naming = |name: &str| problems.iter().filter(|p| p.contains(&format!(" {name} "))).count();
    assert_eq!((naming("gone"), naming("bare"), naming("absent"), problems.len()), (1, 1, 1, 3), "{problems:?}");
    assert!(problems.iter().filter(|p| p.contains("the model")).all(|p| p.ends_with("plain")), "{problems:?}");
}

/// The original games draw a part whose named texture is missing in its colour alone; one that names none is no part.
#[test]
fn a_part_without_its_texture_is_drawn_plain_where_the_game_does() {
    let part = |texture: Option<&str>| {
        let mut part = cap_geometry(&authored_model()).unwrap();
        part.texture = texture.map(Into::into);
        part
    };
    let mut problems = BTreeSet::new();
    let drawn = textured(vec![part(Some("gone")), part(None), part(Some("there"))], |t| (t == "there").then_some(1), Some(&0), &mut problems);
    assert_eq!(drawn.iter().map(|(_, texture)| *texture).collect::<Vec<_>>(), [0, 1]);
    assert!(problems.len() == 1 && problems.iter().all(|p| p.ends_with("drawn plain")), "{problems:?}");
}

/// The cap's mesh carries the attributes the stock shot material reads (#1418).
#[test]
fn the_cap_mesh_carries_the_attributes_the_material_reads() {
    let geo = cap_geometry(&authored_model()).unwrap();
    assert!(crate::render::fx::stock_shots::missing_attributes(&geo.mesh).is_empty());
}

/// The guard runs in the shield cap's scene (the plugin registers it): a cap mesh without its colour fails the scene.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "lacks")]
fn a_cap_mesh_without_the_colour_fails_the_shield_cap_scene() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default())).init_asset::<Mesh>().init_asset::<Image>().init_asset::<StockShotMaterial>();
    app.add_plugins(StockShieldHitsPlugin);
    let mut mesh = cap_geometry(&authored_model()).unwrap().mesh;
    mesh.remove_attribute(Mesh::ATTRIBUTE_COLOR);
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
    let material = app.world_mut().resource_mut::<Assets<StockShotMaterial>>().add(StockShotMaterial { params: ShotParams::default(), texture: Handle::default() });
    app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(material), Visibility::Inherited));
    app.update();
}

#[test]
fn roots_scales_the_shield_collision_by_a_crafts_non_zero_shield_scale() {
    let with = |text: &str| {
        let mut unit = UnitDef::new("fixture", "craft");
        let text = text.to_owned();
        unit.raw = Arc::new(sta_odf::resolve("fixture", &mut |_| Some(text.clone())).unwrap());
        unit.stats.shield_scale = unit.raw.f32("shieldScale").map(|s| sta_sim::Fixed::from_f64(f64::from(s)));
        unit
    };
    let (big, zero, none, negative) = (with("shieldScale = 1.5"), with("shieldScale = 0"), with("maxShields = 10"), with("shieldScale = -1.5"));
    assert_eq!(shield_collision_scale(Profile::Fo4, Some(&big)), 1.5);
    // Zero (the Roots default) and an absent key leave the ellipsoid as it is; so does a negative value (STA64's rule).
    assert_eq!(shield_collision_scale(Profile::Fo4, Some(&zero)), 1.0);
    assert_eq!(shield_collision_scale(Profile::Fo4, Some(&negative)), 1.0);
    assert_eq!(shield_collision_scale(Profile::Fo4, Some(&none)), 1.0);
    assert_eq!(shield_collision_scale(Profile::Fo4, None), 1.0);
    // No other game reads the key.
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Native] {
        assert_eq!(shield_collision_scale(profile, Some(&big)), 1.0, "{profile:?}");
    }
}

/// Roots: every craft's shield draw (caps, shields-down drawing, special bubbles share this factor) takes its positive
/// `shieldScale`, at its own size and at a drawn scale alike, once (no compounding); no other profile reads the key;
/// a negative key acts as absent.
#[test]
fn roots_shield_draw_takes_shield_scale_on_every_craft() {
    let with = |text: &str| {
        let mut unit = UnitDef::new("fixture", "craft");
        let text = text.to_owned();
        unit.raw = Arc::new(sta_odf::resolve("fixture", &mut |_| Some(text.clone())).unwrap());
        unit.stats.shield_scale = unit.raw.f32("shieldScale").map(|s| sta_sim::Fixed::from_f64(f64::from(s)));
        unit
    };
    let (keyed, plain, negative) = (with("shieldScale = 1.2"), with("maxShields = 10"), with("shieldScale = -1.2"));
    let close = |a: Vec3, b: f32| (a - Vec3::splat(b)).abs().max_element() < 1e-6;
    let drawn = Some(Vec3::splat(1.5));
    // A craft at its own size takes the key under Roots.
    assert!(close(shield_draw_scale(Profile::Fo4, Some(&keyed), None), 1.2));
    // A drawn-scaled craft: the scale times the key, and asking again gives the same (the key is not applied in place).
    assert!(close(shield_draw_scale(Profile::Fo4, Some(&keyed), drawn), 1.8));
    assert!(close(shield_draw_scale(Profile::Fo4, Some(&keyed), drawn), 1.8));
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Native] {
        assert_eq!(shield_draw_scale(profile, Some(&keyed), None), Vec3::ONE, "own size, only Roots reads the key: {profile:?}");
        assert_eq!(shield_draw_scale(profile, Some(&keyed), drawn), Vec3::splat(1.5), "{profile:?}");
    }
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert_eq!(shield_draw_scale(profile, Some(&plain), None), Vec3::ONE, "{profile:?}");
        assert_eq!(shield_draw_scale(profile, Some(&negative), drawn), Vec3::splat(1.5), "{profile:?}");
    }
}

#[test]
fn legacy_caps_keep_their_uvs_and_never_paint_the_hit_atlas_on_another_surface() {
    let mut model = authored_model();
    let NodeKind::Mesh(mesh) = &mut model.nodes[1].kind else { unreachable!() };
    mesh.groups[0].maps.diffuse = Some(DEFAULT_MODEL.into());
    model.flipbooks[0].1 = "tex4x4".into();
    let mut backing = cap_mesh(5);
    backing.groups[0].maps.diffuse = Some("backing".into());
    model.nodes[0].children.push(4);
    model.nodes.push(node("back", Some(0), vec![], NodeKind::Mesh(backing)));
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::Fo4, Profile::FleetOps4] {
        let parts = cap_parts(&model, profile);
        assert_eq!(parts.len(), 2);
        assert!(!parts[0].smooth_ripple);
        assert_eq!(parts[0].mesh.indices().unwrap().len(), 3 * RIM);
        assert_eq!(parts[0].flipbook, model.flipbooks.first().map(|(_, a, t)| (a.clone(), *t)));
        assert_eq!(parts[1].texture.as_deref(), Some("backing"));
        assert!(parts[1].flipbook.is_none());
        assert_eq!(parts[1].mesh.indices().unwrap().len(), 15);
    }
}

/// The caps of Armada II, Fleet Operations and Roots multiply the texture's stored numbers; Armada I's (not measured) and
/// Native content's multiply its linear light. Before: every cap multiplied linear light.
#[test]
fn a_caps_tint_multiplies_stored_numbers_only_where_the_engine_is_known_to() {
    let cases = [
        (Profile::Sta1Classic, 0.0), (Profile::Native, 1.0), (Profile::Sta2Classic, 3.0),
        (Profile::Fo3, 3.0), (Profile::FleetOps4, 3.0), (Profile::Fo4, 3.0),
    ];
    for (profile, want) in cases {
        let (legacy, tint_style) = (profile != Profile::Native, shield_tint_style(profile));
        let mut app = App::new();
        app.init_resource::<Assets<StockShotMaterial>>()
            .insert_resource(ShieldCapAssets {
                mesh: default(), texture: default(), flipbook: None, r_db: 5.0, smooth_ripple: false,
                extras: CapExtras { legacy, tint_style, layers: vec![default()], ..default() },
            })
            .add_systems(Update, attach_visuals);
        app.world_mut().spawn(ShieldCap {
            target: EntityId(4), shooter: EntityId(3), weapon: ContentKey(2),
            follows: None, sector: None, born: 0.0, life: 10.0, model: None,
            fraction: 1.0, colour: Vec3::splat(GAIN), dir: Vec3::X, shown: true, drawn: Vec3::ONE,
        });
        app.update();
        let styles: Vec<f32> = app.world().resource::<Assets<StockShotMaterial>>().iter().map(|(_, m)| m.params.flags.y).collect();
        assert_eq!(styles, [want; 2], "{profile:?}: the cap and its second surface");
    }
}

#[test]
fn simultaneous_hits_face_their_own_contact_on_the_first_frame() {
    let mut app = App::new();
    app.init_resource::<Assets<StockShotMaterial>>()
        .insert_resource(ShieldCapAssets {
            mesh: default(), texture: default(), flipbook: None, r_db: 5.0,
            smooth_ripple: false, extras: CapExtras { legacy: true, ..default() },
        })
        .add_systems(Update, attach_visuals);
    let impacts = [Vec3::X, Vec3::NEG_Y, Vec3::Z].map(|dir| {
        let id = app.world_mut().spawn(ShieldCap {
            target: EntityId(4), shooter: EntityId(3), weapon: ContentKey(2),
            follows: None, sector: None, born: 0.0, life: 10.0, model: None,
            fraction: 0.3, colour: Vec3::ONE, dir, shown: true, drawn: Vec3::ONE,
        }).id();
        (id, dir)
    });
    app.update();
    for (root, dir) in impacts {
        let visual = app.world().get::<CapVisual>(root).unwrap().0;
        let turn = app.world().get::<Transform>(visual).unwrap().rotation;
        assert!((turn * POLE - dir).length() < 1e-5);
    }
}

#[test]
fn the_fleet_ops_hooks_double_the_cap_as_their_rescale_switch_says() {
    use sta_content::Profile;
    use sta_content::rules::ShotCfg;
    let rescale = |on: Option<bool>| ShotCfg { shield_effect_rescale: on, ..ShotCfg::default() };
    for (profile, on, want) in [
        // Armada I, Armada II and Native: no doubling, whatever the switch.
        (Profile::Sta1Classic, Some(true), 1.0),
        (Profile::Sta2Classic, Some(true), 1.0),
        (Profile::Native, Some(true), 1.0),
        // FO 3.x: always doubled.
        (Profile::Fo3, None, 2.0),
        (Profile::Fo3, Some(false), 2.0),
        // FO 4 and Roots: doubled only by the switch (the key is [`shield_draw_scale`], on top).
        (Profile::FleetOps4, Some(true), 2.0),
        (Profile::FleetOps4, Some(false), 1.0),
        (Profile::FleetOps4, None, 1.0),
        (Profile::Fo4, Some(true), 2.0),
        (Profile::Fo4, Some(false), 1.0),
        (Profile::Fo4, None, 1.0),
    ] {
        assert_eq!(cap_scale(profile, &rescale(on)), want, "{profile:?} {on:?}");
    }
}

/// Roots: the cap's total factor is the doubling of the rescale switch times the key times the drawn scale, each once.
#[test]
fn roots_cap_takes_the_doubling_and_the_key_together() {
    use sta_content::rules::ShotCfg;
    let mut unit = UnitDef::new("fixture", "craft");
    unit.raw = Arc::new(sta_odf::resolve("fixture", &mut |_| Some("shieldScale = 1.25".to_owned())).unwrap());
    unit.stats.shield_scale = unit.raw.f32("shieldScale").map(|s| sta_sim::Fixed::from_f64(f64::from(s)));
    let shots = ShotCfg { shield_effect_rescale: Some(true), ..ShotCfg::default() };
    let total = |profile, drawn: Option<f32>| (cap_scale(profile, &shots) * shield_draw_scale(profile, Some(&unit), drawn.map(Vec3::splat))).x;
    assert!((total(Profile::Fo4, None) - 2.5).abs() < 1e-6);
    assert!((total(Profile::Fo4, Some(1.5)) - 3.75).abs() < 1e-6);
    assert!((total(Profile::FleetOps4, None) - 2.0).abs() < 1e-6);
    assert!((total(Profile::Fo3, None) - 2.0).abs() < 1e-6);
    assert!((total(Profile::Sta2Classic, None) - 1.0).abs() < 1e-6);
}

/// One craft: its caps, shields-down bands and special bubbles are drawn on the same shell (the same factor) under
/// every Fleet Operations hook: FO 3.x doubles all three always, and reads no `shieldScale`.
#[test]
fn caps_and_shields_down_share_one_shell() {
    use sta_content::rules::ShotCfg;
    let mut unit = UnitDef::new("fixture", "craft");
    unit.raw = Arc::new(sta_odf::resolve("fixture", &mut |_| Some("shieldScale = 1.25".to_owned())).unwrap());
    unit.stats.shield_scale = unit.raw.f32("shieldScale").map(|s| sta_sim::Fixed::from_f64(f64::from(s)));
    let shots = ShotCfg { shield_effect_rescale: Some(true), ..ShotCfg::default() };
    for drawn in [None, Some(Vec3::splat(1.5)), Some(Vec3::new(0.5, 0.5, 2.0))] {
        for profile in [Profile::Fo4, Profile::FleetOps4, Profile::Fo3] {
            let cap = cap_scale(profile, &shots) * shield_draw_scale(profile, Some(&unit), drawn);
            assert!((shield_shell_scale(profile, &shots, Some(&unit), drawn) - cap).abs().max_element() < 1e-6, "{profile:?} {drawn:?}");
        }
    }
    // The FO 3.x hook asks no switch: its bands and bubbles double without `SHIELD_EFFECT_RESCALE` too.
    assert_eq!(shield_shell_scale(Profile::Fo3, &ShotCfg::default(), Some(&unit), None), Vec3::splat(2.0));
    assert_eq!(shield_shell_scale(Profile::FleetOps4, &ShotCfg::default(), Some(&unit), None), Vec3::ONE, "no doubling without the switch");
    assert_eq!(shield_shell_scale(Profile::Sta2Classic, &shots, Some(&unit), None), Vec3::ONE);
}

/// The drawing asks the simulation's rule for `shieldScale`, so a shot meets the shield where it is drawn: a value too
/// small for the simulation's numbers is absent for both, where the drawing alone used to draw a shield of no size.
#[test]
fn the_drawn_shield_scale_is_the_one_shots_meet() {
    let with = |scale: f64| {
        let mut unit = UnitDef::new("fixture", "craft");
        unit.stats.shield_scale = Some(Fixed::from_f64(scale));
        unit
    };
    for scale in [1.5, 0.25, 1.0e-12, 0.0, -2.0] {
        let unit = with(scale);
        let contact = unit.shield_contact_scale(Profile::Fo4).map_or(1.0, |s| s.to_f32());
        assert_eq!(shield_collision_scale(Profile::Fo4, Some(&unit)), contact, "{scale}");
    }
    assert_eq!(shield_collision_scale(Profile::Fo4, Some(&with(1.0e-12))), 1.0, "below the fixed-point step: absent");
    // The written text alone no longer decides: the parsed value does.
    let mut raw_only = UnitDef::new("fixture", "craft");
    raw_only.raw = Arc::new(sta_odf::resolve("fixture", &mut |_| Some("shieldScale = 1.5".to_owned())).unwrap());
    assert_eq!(shield_collision_scale(Profile::Fo4, Some(&raw_only)), 1.0);
}

/// An uneven scale effect (a wormhole transit's stretch along the craft's length) stretches each cap along its own
/// pole, whichever way the cap faces, not the ellipsoid along the craft's length: a cap whose pole points across the
/// craft is drawn longer across the craft. The new cap's child carries the scale from its first frame.
#[test]
fn an_uneven_drawn_scale_stretches_each_cap_along_its_own_pole() {
    let stretch = Vec3::new(0.5, 0.5, 2.0);
    let (frame, turn) = cap_frame(Vec3::ZERO, Quat::IDENTITY, Vec3::splat(10.0), 10.0, Vec3::X);
    let turn = Transform { scale: stretch, ..turn };
    let world = frame.to_matrix() * turn.to_matrix();
    // The cap's pole (its own z) now points across the craft (x) and is the stretched axis.
    let pole = world.transform_vector3(POLE);
    assert!((pole.normalize() - Vec3::X).length() < 1e-5, "{pole}");
    assert!((pole.length() - 2.0).abs() < 1e-5, "the pole is stretched: {pole}");
    let side = world.transform_vector3(Vec3::X);
    assert!((side.length() - 0.5).abs() < 1e-5, "across the pole it is thinned: {side}");
    assert!(world.transform_vector3(Vec3::Y).length() < 0.51, "nothing along the craft's length grows");
    // A new cap's visual takes the stored scale on its turned child at once.
    let mut app = App::new();
    app.init_resource::<Assets<StockShotMaterial>>()
        .insert_resource(ShieldCapAssets {
            mesh: default(), texture: default(), flipbook: None, r_db: 5.0,
            smooth_ripple: false, extras: CapExtras { legacy: true, ..default() },
        })
        .add_systems(Update, attach_visuals);
    let root = app.world_mut().spawn(ShieldCap {
        target: EntityId(4), shooter: EntityId(3), weapon: ContentKey(2),
        follows: None, sector: None, born: 0.0, life: 10.0, model: None,
        fraction: 0.3, colour: Vec3::ONE, dir: Vec3::X, shown: true, drawn: stretch,
    }).id();
    app.update();
    let visual = app.world().get::<CapVisual>(root).unwrap().0;
    assert_eq!(app.world().get::<Transform>(visual).unwrap().scale, stretch);
}
