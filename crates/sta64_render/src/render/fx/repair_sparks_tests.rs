//! Tests of the sparks of damaged systems. The definitions, the sprite table and the models are authored here; the game
//! clock is stepped by hand, one tick per frame.
use super::*;
use crate::app::configure_sets;
use sta_assets::a2fmt::spr::SpriteTable;
use sta_content::ContentBuilder;
use sta_sim::PlayerId;
use sta_sim::command::LocalRouter;
use sta_sim::fake::ScriptedSource;
use std::sync::Arc;

const HZ: u32 = TICK_HZ;

fn system(enabled: bool, now: i32) -> Option<SystemAppearance> {
    Some(SystemAppearance { enabled, health: [Fixed::from_int(now), Fixed::from_int(100)] })
}

/// An invented sprite table: the repair spark's name, or only another sprite.
fn table(spark: bool) -> SpriteTable {
    let mut text = String::from("sprite_table\n@referenceWidth=128\n@referenceHeight=128\n@tmaterial=additive\n");
    if spark {
        text += &format!("{REPAIR_SPARK_SPRITE} tex_spark 0 0 32 32\n");
    }
    text += "other tex_other 0 32 32 32\n";
    SpriteTable::parse(text.as_bytes())
}

/// An invented craft: engines list two nodes the model has, weapons one it lacks; shields spark every second.
fn content() -> ContentDb {
    let mut ship = UnitDef::new("t_ship", "cruiser");
    ship.system_hit_points = [Fixed::from_int(100); 5];
    ship.stats.system_target_hardpoints[0] = vec!["eng_a".into(), "Eng_B".into()];
    ship.stats.system_target_hardpoints[1] = vec!["not_in_model".into()];
    ship.stats.system_target_hardpoints[2] = vec!["shd_a".into()];
    ship.stats.system_spark_time[2] = Some(Fixed::ONE);
    ship.stats.system_spark_time[3] = Some(Fixed::ZERO);
    ship.stats.system_target_hardpoints[3] = vec!["eng_a".into()];
    ContentBuilder::default().unit(ship).build().unwrap()
}

struct Scene {
    app: App,
    view: sta_sim::WorldView,
    nodes: BTreeMap<&'static str, Entity>,
}

/// Unit 1, a craft with a model of the nodes `eng_a`, `eng_b`, `shd_a`; its systems as `systems` says.
fn scene(spark_sprite: bool, systems: [Option<SystemAppearance>; 5], crew: Option<[Fixed; 2]>) -> Scene {
    let db = content();
    let src = ScriptedSource::from_json5(
        "{ units: [ { id: 1, def: \"t_ship\", owner: 0, hull: 800, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] } ], events: [] }",
        &db,
    )
    .unwrap();
    let sprites = ShotSprites::build(&table(spark_sprite), &db);
    let link = SimLink::new(Box::new(src), Box::new(LocalRouter::new()), PlayerId(0));
    let mut view = (**link.curr()).clone();
    view.appearance.systems = vec![(EntityId(1), systems)];
    if let Some(u) = view.units.iter_mut().find(|u| u.id == EntityId(1)) {
        u.crew = crew;
    }
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(ContentRes(Arc::new(db)))
        .insert_resource(link)
        .insert_resource(sprites)
        .init_resource::<AnimClock>()
        .init_resource::<NodeParticles>()
        .init_resource::<SimEntities>()
        .add_plugins(RepairSparksPlugin);
    configure_sets(&mut app);
    let root = app.world_mut().spawn((GlobalTransform::default(), InheritedVisibility::VISIBLE, SelectRadius(50.0))).id();
    let mut nodes = BTreeMap::new();
    for (name, at) in [("eng_a", Vec3::new(0.0, 0.0, 20.0)), ("eng_b", Vec3::new(5.0, 0.0, 20.0)), ("shd_a", Vec3::new(0.0, 5.0, 0.0))] {
        nodes.insert(name, app.world_mut().spawn((Name::new(name), GlobalTransform::from_translation(at), ChildOf(root))).id());
    }
    app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(1), root);
    app.world_mut().resource_mut::<SimLink>().feed(Arc::new(view.clone()));
    Scene { app, view, nodes }
}

impl Scene {
    /// Run `ticks` frames of one tick each, freeing the particle slots every frame so the cap never hides a spark.
    fn run(&mut self, ticks: u32) -> Vec<Flare> {
        let mut out = Vec::new();
        for _ in 0..ticks {
            self.app.world_mut().resource_mut::<AnimClock>().ticked();
            self.app.update();
            let spawned: Vec<(Entity, Flare)> = self.app.world_mut().query::<(Entity, &Flare)>().iter(self.app.world()).map(|(e, f)| (e, f.clone())).collect();
            for (e, f) in spawned {
                self.app.world_mut().resource_mut::<NodeParticles>().release(e);
                self.app.world_mut().entity_mut(e).despawn();
                out.push(f);
            }
        }
        out
    }

    fn systems(&mut self, systems: [Option<SystemAppearance>; 5]) {
        self.view.appearance.systems = vec![(EntityId(1), systems)];
        let view = Arc::new(self.view.clone());
        self.app.world_mut().resource_mut::<SimLink>().feed(view);
    }
}

#[test]
fn the_period_is_the_odf_key_or_half_a_second_and_none_at_or_below_zero() {
    let db = content();
    let def = db.unit(db.key("t_ship").unwrap()).unwrap();
    assert_eq!(spark_period(def, 0), Some(DEFAULT_SPARK_TIME), "the key left out");
    assert_eq!(spark_period(def, 2), Some(1.0), "the key");
    assert_eq!(spark_period(def, 3), None, "zero: none (the original hangs)");
}

#[test]
fn the_timer_keeps_its_remainder_and_a_long_frame_raises_one_spark() {
    let mut t = 0.0;
    assert!(!advance(&mut t, 0.3, 0.5));
    assert!(!advance(&mut t, 0.2, 0.5), "exactly one period is not past it");
    assert!(advance(&mut t, 0.1, 0.5));
    assert!((t - 0.1).abs() < 1e-6, "the remainder stays: {t}");
    let mut t = 0.0;
    assert!(advance(&mut t, 1.2, 0.5), "three periods passed: one spark");
    assert!((t - 0.2).abs() < 1e-6, "{t}");
    let mut t = 0.0;
    assert!(advance(&mut t, 1.0, 0.5));
    assert!((t - 0.5).abs() < 1e-6, "dropped back to one period at most: {t}");
}

#[test]
fn a_damaged_system_sparks_unless_switched_or_held_off_and_a_destroyed_one_does() {
    assert!(repairing(&system(true, 40).unwrap(), false), "damaged");
    assert!(!repairing(&system(true, 100).unwrap(), false), "whole");
    assert!(!repairing(&system(false, 40).unwrap(), true), "damaged and switched off or disabled for a time");
    assert!(repairing(&system(false, 0).unwrap(), false), "destroyed: its crew repairs it");
    assert!(repairing(&system(false, 40).unwrap(), false), "off only until it is whole");
}

#[test]
fn damaged_engines_spark_every_half_second_at_their_own_nodes() {
    let mut s = scene(true, [system(true, 40), None, None, None, None], None);
    let sparks = s.run(3 * HZ);
    // Three seconds of half-second periods: the sixth crosses on the last tick or one after, so five or six.
    assert!((5..=6).contains(&sparks.len()), "{} sparks", sparks.len());
    let (a, b) = (s.nodes["eng_a"], s.nodes["eng_b"]);
    for f in &sparks {
        assert_eq!(f.kind, FlareKind::RepairSpark);
        assert_eq!(f.object, EntityId(1));
        assert_eq!(f.sprite, REPAIR_SPARK_SPRITE);
        assert_eq!(f.colour, Vec3::ONE);
        assert!((f.half - 50.0 * REPAIR_SPARK_SIZE_FACTOR).abs() < 1e-4, "{}", f.half);
        assert_eq!(f.life, stock_flares::SPARK_LIFE * HZ as f32);
        assert!(matches!(f.anchor, Anchor::Node(Some(n)) if n == a || n == b), "{:?}", f.anchor);
    }
    let gaps: Vec<f64> = sparks.windows(2).map(|w| (w[1].born - w[0].born) / f64::from(HZ)).collect();
    assert!(gaps.iter().all(|g| (g - 0.5).abs() < 0.05), "{gaps:?}");
}

#[test]
fn the_key_sets_the_rate_and_whole_off_derelict_or_nodeless_systems_draw_none() {
    // Shields at one second: three in three seconds, give or take the last.
    let mut s = scene(true, [None, None, system(true, 10), None, None], None);
    let n = s.run(3 * HZ).len();
    assert!((2..=3).contains(&n), "{n}");
    // Before: every system whole, or switched off, draws none; weapons list no node the model has; life support's
    // period is zero.
    for systems in [
        [system(true, 100), system(true, 100), None, None, None],
        [system(false, 40), None, None, None, None],
        [None, system(true, 40), None, None, None],
        [None, None, None, system(true, 40), None],
    ] {
        let mut s = scene(true, systems, None);
        // The engines' switch, where they are off.
        s.view.attrs.held_systems = vec![(EntityId(1), 1)];
        if systems[0].is_some_and(|s| !s.enabled) {
            s.systems(systems);
        }
        assert!(s.run(2 * HZ).is_empty(), "{systems:?}");
    }
    // A derelict crew repairs nothing.
    let mut s = scene(true, [system(true, 40), None, None, None, None], Some([Fixed::ZERO, Fixed::from_int(50)]));
    assert!(s.run(2 * HZ).is_empty());
    // Crewed: it does.
    let mut s = scene(true, [system(true, 40), None, None, None, None], Some([Fixed::from_int(20), Fixed::from_int(50)]));
    assert!(!s.run(2 * HZ).is_empty());
    // Without the sprite in the mounted table: none.
    let mut s = scene(false, [system(true, 40), None, None, None, None], None);
    assert!(s.run(2 * HZ).is_empty());
}

#[test]
fn the_timer_stops_while_the_system_is_whole_and_resumes_where_it_stopped() {
    let mut s = scene(true, [system(true, 40), None, None, None, None], None);
    // Run most of the first period (eleven ticks of game time), then the system is whole for two seconds: no spark.
    assert!(s.run(HZ * 2 / 5).is_empty());
    s.systems([system(true, 100), None, None, None, None]);
    assert!(s.run(2 * HZ).is_empty());
    // Damaged again: the next spark comes within the rest of that period, not after a whole one.
    s.systems([system(true, 40), None, None, None, None]);
    let first = s.run(HZ / 5);
    assert_eq!(first.len(), 1, "the remainder of the period carried over");
}
