//! Tests of the black hole creator's and flux wave's models (#1989). Definitions are authored here; the views come
//! from a scripted world whose `scaled_shots` row is patched in per tick.
use super::*;
use crate::app::configure_sets;
use crate::sim_link::SimLinkPlugin;
use bevy::time::TimeUpdateStrategy;
use sta_content::stock_special::{ModelScale, StockSpecial};
use sta_content::{A2SpecialDef, A2Target, ContentDb, UnitDef, WeaponDef, WeaponKind};
use sta_sim::command::LocalRouter;
use sta_sim::fake::ScriptedSource;
use sta_sim::{Fixed, PlayerId, TickOutput, WorldSource, WorldView};
use std::sync::Arc;
use std::time::Duration;

/// Grows over 10 ticks from scale 1 to 5, drawn at twice that, shrinks over the last 4 of 30.
fn hole() -> WeaponDef {
    let model = ModelScale { initial: Fixed::ONE, max: Fixed::from_int(5), visual: Fixed::from_int(2) };
    let mut w = WeaponDef::new("w_hole", "toggleweapon", WeaponKind::Beam);
    w.look.geometry = Some("WHole.sod".into());
    w.a2_special = Some(A2SpecialDef {
        effect: sta_content::A2Effect::Stock(StockSpecial::Singularity {
            radius: Fixed::from_int(50),
            start: Fixed::from_int(10),
            growth: 10,
            shrink: 4,
            centred: false,
            model,
        }),
        target: A2Target::Immediate,
        duration: 30,
        flight: 0,
        max_targets: 1,
        hit_condition: 0,
        projectile: false,
    });
    w
}

fn content() -> ContentDb {
    ContentDb::builder().weapon(hole()).unit(UnitDef::new("t_ship", "cruiser")).build().unwrap()
}

#[test]
fn the_scale_grows_from_the_initial_to_the_full_scale_holds_and_shrinks_back() {
    let db = content();
    let row = |opened, ends| ScaledShotRow { weapon: db.key("w_hole").unwrap(), owner: PlayerId(0), at: sta_sim::Vec3::ZERO, opened, ends };
    let r = row(100, 130);
    // At the opening: scale 1, drawn at 2; halfway through the growth: 3, drawn at 6; full: 5, drawn at 10.
    assert_eq!(drawn_scale(&db, &r, 100.0), Some(2.0));
    assert_eq!(drawn_scale(&db, &r, 105.0), Some(6.0));
    assert_eq!(drawn_scale(&db, &r, 110.0), Some(10.0));
    assert_eq!(drawn_scale(&db, &r, 120.0), Some(10.0));
    // Two ticks before the end, half of the shrink is left.
    assert_eq!(drawn_scale(&db, &r, 128.0), Some(6.0));
    assert_eq!(fraction(130.0, 100, 130, 10, 4), 0.0);
    assert_eq!(fraction(110.0, 100, 130, 0, 0), 1.0, "no growth or shrink time: full size at once");
    assert_eq!(model_name(&hole()).as_deref(), Some("whole"));
}

/// One black hole at (0, 0, 40) from tick 2 to tick 32.
struct Holes {
    inner: ScriptedSource,
    weapon: sta_sim::ContentKey,
}

impl Holes {
    fn patch(&self, view: Arc<WorldView>) -> Arc<WorldView> {
        let mut v = (*view).clone();
        let at = sta_sim::Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(40) };
        v.appearance.scaled_shots = (2..32)
            .contains(&v.tick)
            .then_some(ScaledShotRow { weapon: self.weapon, owner: PlayerId(1), at, opened: 2, ends: 32 })
            .into_iter()
            .collect();
        Arc::new(v)
    }
}

impl WorldSource for Holes {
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

#[test]
fn a_black_hole_is_its_model_at_its_place_growing_with_the_clock_until_the_sim_drops_it() {
    let db = content();
    let text = "{ units: [{ id: 1, def: \"t_ship\", owner: 0, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }], events: [] }";
    let inner = ScriptedSource::from_json5(text, &db).unwrap();
    let source = Holes { inner, weapon: db.key("w_hole").unwrap() };
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(0.5 / TICK_HZ as f64)))
        .add_plugins(SimLinkPlugin)
        .insert_resource(ContentRes(Arc::new(db)))
        .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)))
        .add_plugins(ScaledOrdnancePlugin);
    configure_sets(&mut app);
    let mut sizes = Vec::new();
    for _ in 0..80 {
        app.update();
        let drawn: Vec<_> = app.world_mut().query::<(&ScaledOrdnance, &OrdnanceModel, &Transform)>().iter(app.world())
            .map(|(_, m, tf)| (m.name.clone(), tf.translation, tf.scale.x)).collect();
        match &drawn[..] {
            [] => {}
            [(name, at, scale)] => {
                assert_eq!((name.as_str(), *at), ("whole", Vec3::new(0.0, 0.0, -40.0)));
                sizes.push(*scale);
            }
            more => panic!("{more:?}"),
        }
    }
    assert!(sizes.len() > 20, "drawn while listed ({} frames)", sizes.len());
    assert!(sizes.first().is_some_and(|s| *s < 4.0) && sizes.contains(&10.0), "{sizes:?}");
    assert!(sizes.windows(2).take(15).all(|w| w[1] >= w[0]), "it grows: {sizes:?}");
    assert_eq!(app.world_mut().query::<&ScaledOrdnance>().iter(app.world()).count(), 0, "gone with its row");
}

/// A black hole creator is an ordnance: one that sets `lightColor` lights the hulls around it while it is drawn, as a
/// shot does (read from the executables, static); one without the key sheds none.
#[test]
fn a_black_hole_with_a_light_colour_sheds_its_light_while_drawn() {
    use crate::render::stock::nebula_light::PointLights;
    let mut lit = hole();
    lit.look.light = Some(sta_content::ShotLight { color: [0.5, 0.25, 1.0], falloff_start: 200.0, falloff_range: 100.0 });
    for (weapon, expect_light) in [(lit, true), (hole(), false)] {
        let db = ContentDb::builder().weapon(weapon).unit(UnitDef::new("t_ship", "cruiser")).build().unwrap();
        let text = "{ units: [{ id: 1, def: \"t_ship\", owner: 0, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }], events: [] }";
        let inner = ScriptedSource::from_json5(text, &db).unwrap();
        let source = Holes { inner, weapon: db.key("w_hole").unwrap() };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(0.5 / TICK_HZ as f64)))
            .add_plugins(SimLinkPlugin)
            .insert_resource(ContentRes(Arc::new(db)))
            .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)))
            .init_resource::<PointLights>()
            .add_systems(Update, super::super::a1::collect_ordnance_lights.in_set(GameSet::Interpolate));
        configure_sets(&mut app);
        let mut frames_lit = 0;
        for _ in 0..80 {
            app.update();
            let lights = &app.world().resource::<PointLights>().ordnance;
            match &lights[..] {
                [] => {}
                [l] => {
                    assert_eq!((l.at, l.colour), (Vec3::new(0.0, 0.0, -40.0), Vec3::new(0.5, 0.25, 1.0)));
                    frames_lit += 1;
                }
                more => panic!("{more:?}"),
            }
        }
        assert_eq!(frames_lit > 20, expect_light, "lit frames: {frames_lit}");
        assert!(app.world().resource::<PointLights>().ordnance.is_empty(), "gone with its row");
    }
}
