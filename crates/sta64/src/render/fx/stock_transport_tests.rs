//! The transporter effect with authored content: units, sheet and radii invented here (no install).
use std::sync::Arc;
use std::time::Duration;

use bevy::time::TimeUpdateStrategy;
use sta_assets::a2fmt::spr::SpriteTable;
use sta_content::{ContentBuilder, ContentDb, UnitDef};
use sta_sim::command::LocalRouter;
use sta_sim::fake::ScriptedSource;
use sta_sim::{PlayerId, TICK_HZ, TickOutput, WorldSource, WorldView};

use super::*;
use crate::app::configure_sets;
use crate::render::fx::stock_shots::ShotSprites;
use crate::render::profile::RenderProfile;
use crate::sim_link::SimLinkPlugin;

/// Units 1 and 2 transport from tick 5 to tick 20 (1 the carrier); unit 3 takes no part.
/// Unit 3 is a station-class object; from tick `vanish` on it is gone from the view.
struct Script(ScriptedSource, u64);

fn patch(view: Arc<WorldView>, vanish: u64) -> Arc<WorldView> {
    let mut v = (*view).clone();
    if v.tick >= vanish {
        v.units.retain(|u| u.id != EntityId(3));
    }
    if (5..20).contains(&v.tick) {
        v.transport_rows = vec![(EntityId(1), EntityId(2))];
    }
    Arc::new(v)
}

impl WorldSource for Script {
    fn step(&mut self, c: &[sta_sim::command::Command]) -> TickOutput {
        let mut o = self.0.step(c);
        o.view = patch(o.view, self.1);
        o
    }
    fn view(&self) -> Arc<WorldView> {
        patch(self.0.view(), self.1)
    }
}

fn content(profile: Profile) -> ContentDb {
    let mut b = ContentBuilder::default().profile(profile).features(profile.features());
    b = b.unit(UnitDef::new("t_ship", "craft")).unit(UnitDef::new("t_yard", "shipyard"));
    b.build().unwrap()
}

fn app(profile: Profile, look: RenderProfile) -> App {
    app_with(profile, look, u64::MAX)
}

fn app_with(profile: Profile, look: RenderProfile, vanish: u64) -> App {
    let db = content(profile);
    let unit = |id: u32, x: i32| format!("{{ id: {id}, def: \"t_ship\", owner: 0, hull: 100, rails: [{{ at: 0, pos: {{ x: {x}, y: 0, z: 0 }} }}] }},");
    let text = format!("{{ units: [{}{}{}], events: [] }}", unit(1, 0), unit(2, 100), unit(3, 200).replace("t_ship", "t_yard"));
    let source = Script(ScriptedSource::from_json5(&text, &db).unwrap(), vanish);
    let radii = GlowRadii([(db.key("t_ship").unwrap(), Some(12.0)), (db.key("t_yard").unwrap(), Some(40.0))].into_iter().collect());
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ as f64)))
        .add_plugins(SimLinkPlugin)
        .insert_resource(ContentRes(Arc::new(db)))
        .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)))
        .insert_resource(look)
        .add_plugins(crate::render::fx::weapons::WeaponFxPlugin);
    app.insert_resource(radii);
    configure_sets(&mut app);
    app
}

/// `(unit, half size, height above the unit)` of every glow, by unit.
fn glows(app: &mut App) -> Vec<(u32, f32, f32)> {
    let mut v: Vec<_> = app.world_mut().query::<(&TransportGlow, &PoseSprite)>().iter(app.world())
        .map(|(g, p)| {
            assert_eq!(p.sprite, SPRITE);
            (g.unit.0, p.half, p.at.y)
        })
        .collect();
    v.sort_by_key(|g| g.0);
    v
}

#[test]
fn both_ships_glow_for_as_long_as_the_transport_runs_and_no_longer() {
    let mut app = app(Profile::Sta1Classic, RenderProfile::Stock);
    let mut on = 0;
    for _ in 0..30 {
        app.update();
        let tick = app.world().resource::<crate::clock::AnimClock>().tick();
        if (5..20).contains(&tick) {
            // The radius is the half size; with no camera it is moved that far up.
            assert_eq!(glows(&mut app), [(1, 12.0, 12.0), (2, 12.0, 12.0)], "tick {tick}");
            on += 1;
        } else {
            assert_eq!(glows(&mut app), [], "tick {tick}");
        }
    }
    assert!(on >= 14);
}

#[test]
fn the_remaster_look_and_other_game_families_draw_none() {
    for (profile, look) in [(Profile::Sta1Classic, RenderProfile::Refit), (Profile::Sta2Classic, RenderProfile::Stock)] {
        let mut app = app(profile, look);
        for _ in 0..30 {
            app.update();
            assert_eq!(glows(&mut app), [], "{profile:?} {look:?}");
        }
    }
}

#[test]
fn the_sprite_is_resolved_with_the_shot_sprites() {
    let text = format!("sprite_table\n@referenceWidth=64\n@referenceHeight=64\n@tmaterial=additive\n{SPRITE} authored 0 0 32 32\n");
    let table = SpriteTable::parse(text.as_bytes());
    assert!(ShotSprites::build(&table, &content(Profile::Sta1Classic)).get(SPRITE).is_some());
}

fn request(app: &mut App, unit: u32) {
    app.world_mut().resource_mut::<ScriptTransportGlows>().0.insert(EntityId(unit));
}

#[test]
fn a_script_request_glows_a_station_class_object_beside_an_ordinary_transport() {
    let mut app = app(Profile::Sta1Classic, RenderProfile::Stock);
    request(&mut app, 3);
    for _ in 0..30 {
        app.update();
        let tick = app.world().resource::<crate::clock::AnimClock>().tick();
        let mut want = vec![];
        if (5..20).contains(&tick) {
            want = vec![(1, 12.0, 12.0), (2, 12.0, 12.0)];
        }
        want.push((3, 40.0, 40.0));
        assert_eq!(glows(&mut app), want, "tick {tick}");
    }
}

#[test]
fn a_billboard_removal_ends_the_script_glow_and_one_without_a_glow_changes_nothing() {
    let mut app = app(Profile::Sta1Classic, RenderProfile::Stock);
    request(&mut app, 3);
    for _ in 0..8 {
        app.update();
    }
    assert!(glows(&mut app).iter().any(|g| g.0 == 3));
    app.world_mut().resource_mut::<ScriptTransportGlows>().0.remove(&EntityId(3));
    app.world_mut().resource_mut::<ScriptTransportGlows>().0.remove(&EntityId(99));
    app.update();
    assert_eq!(glows(&mut app).iter().map(|g| g.0).collect::<Vec<_>>(), [1, 2]);
}

#[test]
fn a_removed_object_takes_its_glow_and_its_request_with_it() {
    let mut app = app_with(Profile::Sta1Classic, RenderProfile::Stock, 12);
    request(&mut app, 3);
    for _ in 0..30 {
        app.update();
        let tick = app.world().resource::<crate::clock::AnimClock>().tick();
        assert_eq!(glows(&mut app).iter().any(|g| g.0 == 3), tick < 12, "tick {tick}");
    }
    assert!(app.world().resource::<ScriptTransportGlows>().0.is_empty());
}

#[test]
fn a_script_request_draws_nothing_outside_the_stock_armada_i_look() {
    for (profile, look) in [(Profile::Sta1Classic, RenderProfile::Refit), (Profile::Sta2Classic, RenderProfile::Stock)] {
        let mut app = app(profile, look);
        request(&mut app, 3);
        for _ in 0..10 {
            app.update();
            assert_eq!(glows(&mut app), [], "{profile:?} {look:?}");
        }
    }
}
