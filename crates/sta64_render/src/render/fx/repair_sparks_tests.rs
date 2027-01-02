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

/// The bits of the view's `mending_systems`: engines, weapons, shield generator, life support.
const ENGINES: u8 = 1;
const WEAPONS: u8 = 1 << 1;
const SHIELDS: u8 = 1 << 2;
const LIFE_SUPPORT: u8 = 1 << 3;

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

/// Unit 1, a craft with a model of the nodes `eng_a`, `eng_b`, `shd_a`; the view shows its systems `mending` under repair.
fn scene(spark_sprite: bool, mending: u8) -> Scene {
    let db = content();
    let src = ScriptedSource::from_json5(
        "{ units: [ { id: 1, def: \"t_ship\", owner: 0, hull: 800, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] } ], events: [] }",
        &db,
    )
    .unwrap();
    let sprites = ShotSprites::build(&table(spark_sprite), &db);
    let link = SimLink::new(Box::new(src), Box::new(LocalRouter::new()), PlayerId(0));
    let mut view = (**link.curr()).clone();
    view.attrs.mending_systems = vec![(EntityId(1), mending)];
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

    fn mending(&mut self, mending: u8) {
        self.view.attrs.mending_systems = if mending == 0 { Vec::new() } else { vec![(EntityId(1), mending)] };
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
fn damaged_engines_spark_every_half_second_at_their_own_nodes() {
    let mut s = scene(true, ENGINES);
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
fn the_key_sets_the_rate_and_systems_nobody_mends_or_without_a_node_draw_none() {
    // Shields at one second: three in three seconds, give or take the last.
    let mut s = scene(true, SHIELDS);
    let n = s.run(3 * HZ).len();
    assert!((2..=3).contains(&n), "{n}");
    // Weapons list no node the model has; life support's period is zero.
    for mending in [WEAPONS, LIFE_SUPPORT] {
        assert!(scene(true, mending).run(2 * HZ).is_empty(), "{mending}");
    }
    // Without the sprite in the mounted table: none.
    assert!(scene(false, ENGINES).run(2 * HZ).is_empty());
}

/// A damaged system the view does not list as under repair draws none, though it is damaged and nothing holds it off:
/// the crew's repair is off (a script's `CraftCanRepair(false)`), or the craft has none (Native away from a yard).
#[test]
fn a_damaged_system_nobody_mends_draws_none() {
    let mut s = scene(true, ENGINES);
    let health = [Fixed::from_int(40), Fixed::from_int(100)];
    s.view.appearance.systems = vec![(EntityId(1), [Some(sta_sim::appearance::SystemAppearance { enabled: true, health }), None, None, None, None])];
    s.mending(0);
    assert!(s.run(2 * HZ).is_empty());
    s.mending(ENGINES);
    assert!(!s.run(2 * HZ).is_empty());
}

#[test]
fn the_timer_stops_while_nobody_mends_the_system_and_resumes_where_it_stopped() {
    let mut s = scene(true, ENGINES);
    // Run most of the first period, then the system is whole for two seconds: no spark.
    assert!(s.run(HZ * 2 / 5).is_empty());
    s.mending(0);
    assert!(s.run(2 * HZ).is_empty());
    // Damaged again: the next spark comes within the rest of that period, not after a whole one.
    s.mending(ENGINES);
    let first = s.run(HZ / 5);
    assert_eq!(first.len(), 1, "the remainder of the period carried over");
}

#[test]
fn a_served_craft_sparks_at_the_yards_pace() {
    // The shields' period is one second: on game time two or three sparks in three seconds, at a yard one a tick.
    let mut s = scene(true, SHIELDS);
    s.view.attrs.service_pace = vec![(EntityId(1), Fixed::from_int(100))];
    s.mending(SHIELDS);
    let n = s.run(3 * HZ).len() as u32;
    assert!((3 * HZ - 1..=3 * HZ).contains(&n), "{n}");
}
