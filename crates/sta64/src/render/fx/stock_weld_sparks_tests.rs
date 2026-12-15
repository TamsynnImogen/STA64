//! Tests of the Stock look's build sparks. The definitions, the sprite table and the frontier edges are authored here;
//! the game clock is stepped by hand, one tick per frame.
use super::*;
use sta_assets::a2fmt::spr::SpriteTable;
use sta_content::{ContentBuilder, ContentDb, UnitDef};
use sta_sim::command::LocalRouter;
use sta_sim::fake::ScriptedSource;
use sta_sim::{EntityId, PlayerId, TICK_HZ};
use std::sync::Arc;

fn odf(text: &str) -> Odf {
    let text = text.to_owned();
    sta_odf::resolve("fixture", &mut |_| Some(text.clone())).unwrap()
}

#[test]
fn the_keys_fall_back_to_the_class_defaults() {
    assert_eq!(weld_spec(&odf("classLabel = \"starbase\"")), WeldSpec { sprite: DEFAULT_SPRITE.into(), half: DEFAULT_RADIUS, speed: DEFAULT_SPEED, anim_speed: DEFAULT_ANIM_SPEED });
    let own = weld_spec(&odf("weldingSpriteName = \"Own_Spark\"\nweldingRadius = 6.5\nweldingSpeed = 2.0\nweldingAnimSpeed = 0.5"));
    assert_eq!(own, WeldSpec { sprite: "own_spark".into(), half: 6.5, speed: 2.0, anim_speed: 0.5 });
    // An empty sprite name keeps the default.
    assert_eq!(weld_spec(&odf("weldingSpriteName = \"\"")).sprite, DEFAULT_SPRITE);
}

#[test]
fn a_spark_runs_its_edge_at_its_speed_and_ends_past_the_far_end() {
    let (a, b) = (Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0));
    assert_eq!(progress(1.0, 1.0, 2.0), Some(0.0));
    assert_eq!(progress(1.0, 1.25, 2.0), Some(0.5));
    assert_eq!(along(a, b, 0.5), Vec3::new(5.0, 0.0, 0.0));
    assert_eq!(progress(1.0, 1.5, 2.0), Some(1.0));
    assert_eq!(progress(1.0, 1.51, 2.0), None);
    // A speed of zero never brings the spark to the end (it ends with its build).
    assert_eq!(progress(0.0, 100.0, 0.0), Some(0.0));
}

/// An invented station with its own spark sprite, size and speed.
fn content() -> ContentDb {
    let mut station = UnitDef::new("t_station", "starbase");
    station.raw = Arc::new(odf("weldingSpriteName = \"t_spark\"\nweldingRadius = 3.0\nweldingSpeed = 2.0\nweldingAnimSpeed = 3.0"));
    ContentBuilder::default().unit(station).build().unwrap()
}

fn table(with_spark: bool) -> SpriteTable {
    let mut text = String::from("sprite_table\n@referenceWidth=64\n@referenceHeight=64\n@tmaterial=additive\n");
    if with_spark {
        text += "t_spark tex_spark 0 0 16 16\n";
    }
    SpriteTable::parse(text.as_bytes())
}

struct Scene {
    app: App,
    root: Entity,
}

/// Unit 1, the station, with its root entity at x = 100.
fn scene(look: RenderProfile, with_spark: bool) -> Scene {
    let db = content();
    let src = ScriptedSource::from_json5(
        "{ units: [ { id: 1, def: \"t_station\", owner: 0, hull: 800, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] } ], events: [] }",
        &db,
    )
    .unwrap();
    let sprites = ShotSprites::build(&table(with_spark), &db);
    let link = SimLink::new(Box::new(src), Box::new(LocalRouter::new()), PlayerId(0));
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(ContentRes(Arc::new(db)))
        .insert_resource(link)
        .insert_resource(sprites)
        .insert_resource(look)
        .init_resource::<AnimClock>()
        .init_resource::<ConstructionEdges>()
        .add_plugins(StockWeldSparksPlugin);
    let root = app.world_mut().spawn((SimEntity(EntityId(1)), GlobalTransform::from_translation(Vec3::new(100.0, 0.0, 0.0)), InheritedVisibility::VISIBLE)).id();
    Scene { app, root }
}

impl Scene {
    /// Publish the frontier as the reveal would: `revealed` chunks, one edge per entry, world space.
    fn frontier(&mut self, revealed: Option<(usize, Vec<(Vec3, Vec3)>)>) {
        let root = self.root;
        let mut edges = self.app.world_mut().resource_mut::<ConstructionEdges>();
        edges.segments.clear();
        if let Some(f) = revealed {
            edges.segments.insert(root, f);
        }
    }

    fn step(&mut self) -> Vec<PoseSprite> {
        self.app.world_mut().resource_mut::<AnimClock>().ticked();
        self.app.update();
        let mut q = self.app.world_mut().query_filtered::<&PoseSprite, With<WeldSpark>>();
        q.iter(self.app.world()).cloned().collect()
    }
}

fn edge() -> (Vec3, Vec3) {
    (Vec3::new(100.0, 0.0, 0.0), Vec3::new(110.0, 0.0, 0.0))
}

#[test]
fn each_newly_revealed_chunk_runs_one_spark_along_every_frontier_edge() {
    let mut s = scene(RenderProfile::Stock, true);
    // Nothing revealed yet: no geometry to weld along.
    s.frontier(Some((0, vec![edge()])));
    assert!(s.step().is_empty());
    s.frontier(Some((1, vec![edge(), (Vec3::new(100.0, 0.0, 0.0), Vec3::new(100.0, 10.0, 0.0))])));
    let first = s.step();
    assert_eq!(first.len(), 2);
    assert!(first.iter().all(|p| p.sprite == "t_spark" && p.half == 3.0));
    // At speed 2 a spark runs its edge in half a second; the count stands, so no new ones come.
    let mut lives = Vec::new();
    for _ in 0..TICK_HZ {
        lives.push(s.step());
    }
    // A fifth of a second on: 0.4 of the way along.
    let fifth = (TICK_HZ / 5) as usize - 1;
    let on_x = lives[fifth].iter().find(|p| p.at.y == 0.0).unwrap();
    assert!((on_x.at - Vec3::new(104.0, 0.0, 0.0)).length() < 1e-3, "{:?}", on_x.at);
    // Its flipbook has run 0.2 s times its `weldingAnimSpeed` of 3, on its own clock.
    assert!((on_x.anim.unwrap() - 0.6).abs() < 1e-3, "{:?}", on_x.anim);
    assert!(lives.last().unwrap().is_empty(), "every spark has passed its far end");
    // The next chunk brings the next batch.
    s.frontier(Some((2, vec![edge()])));
    assert_eq!(s.step().len(), 1);
    // The build ends: its sparks go.
    s.frontier(None);
    assert!(s.step().is_empty());
}

#[test]
fn the_remaster_look_and_a_missing_sprite_draw_no_stock_sparks() {
    let mut refit = scene(RenderProfile::Refit, true);
    refit.frontier(Some((1, vec![edge()])));
    assert!(refit.step().is_empty());
    let mut missing = scene(RenderProfile::Stock, false);
    missing.frontier(Some((1, vec![edge()])));
    assert!(missing.step().is_empty());
}
