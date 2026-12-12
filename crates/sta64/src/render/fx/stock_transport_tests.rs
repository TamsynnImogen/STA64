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

/// Unit 1 (`t_ship`) is of race `alpha`, which names its own transport sprite; unit 2 (`t_other`) of race `beta`,
/// which names another; unit 3 (`t_yard`) of race `gamma`, which names none.
fn content(profile: Profile) -> ContentDb {
    let race = |odf: &str, class: &str, race: &str| UnitDef { race: race.into(), ..UnitDef::new(odf, class) };
    let mut b = ContentBuilder::default().profile(profile).features(profile.features());
    b = b.unit(race("t_ship", "craft", "alpha")).unit(race("t_other", "craft", "beta")).unit(race("t_yard", "shipyard", "gamma"));
    let db = b.build().unwrap();
    let sprite = |s: &str| sta_content::RaceBoarding { transport_sprite: Some(s.into()), ..Default::default() };
    let rules = db.rules().clone().with_race_boarding(vec![("alpha".into(), sprite("Alpha_Beam")), ("beta".into(), sprite("beta_beam"))]);
    db.with_rules(rules)
}

fn app(profile: Profile, look: RenderProfile) -> App {
    app_with(profile, look, u64::MAX)
}

fn app_with(profile: Profile, look: RenderProfile, vanish: u64) -> App {
    let db = content(profile);
    let unit = |id: u32, x: i32| format!("{{ id: {id}, def: \"t_ship\", owner: 0, hull: 100, rails: [{{ at: 0, pos: {{ x: {x}, y: 0, z: 0 }} }}] }},");
    let text = format!("{{ units: [{}{}{}], events: [] }}", unit(1, 0), unit(2, 100).replace("t_ship", "t_other"), unit(3, 200).replace("t_ship", "t_yard"));
    let source = Script(ScriptedSource::from_json5(&text, &db).unwrap(), vanish);
    let radii = GlowRadii([(db.key("t_ship").unwrap(), Some(12.0)), (db.key("t_other").unwrap(), Some(12.0)), (db.key("t_yard").unwrap(), Some(40.0))].into_iter().collect());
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

/// `(unit, half size, height above the unit)` of every glow, by unit; every glow is Armada I's sprite.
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

/// `(unit, sprite)` of every glow, by unit.
fn sprites(app: &mut App) -> Vec<(u32, String)> {
    let mut v: Vec<_> = app.world_mut().query::<(&TransportGlow, &PoseSprite)>().iter(app.world()).map(|(g, p)| (g.unit.0, p.sprite.clone())).collect();
    v.sort();
    v
}

const ARMADA_TWO: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// #1790: every Armada II-family engine shows the carrier's race's sprite on carrier and target (the target's race
/// names another), at the size and place of Armada I's glow, for as long as the transport runs.
#[test]
fn the_armada_ii_family_draws_the_carriers_race_sprite_on_both_ships() {
    for profile in ARMADA_TWO {
        let mut app = app(profile, RenderProfile::Stock);
        let mut on = 0;
        for _ in 0..30 {
            app.update();
            let tick = app.world().resource::<crate::clock::AnimClock>().tick();
            if (5..20).contains(&tick) {
                assert_eq!(sprites(&mut app), [(1, "alpha_beam".to_owned()), (2, "alpha_beam".to_owned())], "{profile:?} tick {tick}");
                let poses: Vec<_> = app.world_mut().query::<&PoseSprite>().iter(app.world()).map(|p| (p.half, p.at.y)).collect();
                assert_eq!(poses, [(12.0, 12.0); 2], "{profile:?}");
                on += 1;
            } else {
                assert_eq!(sprites(&mut app), [], "{profile:?} tick {tick}");
            }
        }
        assert!(on >= 14, "{profile:?}");
    }
}

/// A carrier whose race names no sprite shows the engine's default one; a script's request shows the default sprite
/// whatever the object's race, and a transport starting on a full slot keeps the sprite already there.
#[test]
fn a_race_without_a_sprite_takes_the_default_and_a_full_slot_keeps_its_sprite() {
    let mut app = app(Profile::Sta2Classic, RenderProfile::Stock);
    request(&mut app, 3);
    request(&mut app, 2);
    run_to(&mut app, 3);
    assert_eq!(sprites(&mut app), [(2, DEFAULT_TRANSPORT_SPRITE.to_owned()), (3, DEFAULT_TRANSPORT_SPRITE.to_owned())]);
    run_to(&mut app, 10);
    assert_eq!(sprites(&mut app), [(1, "alpha_beam".to_owned()), (2, DEFAULT_TRANSPORT_SPRITE.to_owned()), (3, DEFAULT_TRANSPORT_SPRITE.to_owned())]);
    run_to(&mut app, 25);
    app.update();
    assert_eq!(sprites(&mut app), [(3, DEFAULT_TRANSPORT_SPRITE.to_owned())], "the end clears both ends, the script's glow on unit 2 included");
}

#[test]
fn the_race_sprites_are_resolved_with_the_shot_sprites() {
    let text = format!("sprite_table\n@referenceWidth=64\n@referenceHeight=64\n@tmaterial=additive\nalpha_beam authored 0 0 32 32\n{DEFAULT_TRANSPORT_SPRITE} authored 32 0 32 32\n");
    let table = SpriteTable::parse(text.as_bytes());
    let sprites = ShotSprites::build(&table, &content(Profile::Fo3));
    assert!(sprites.get("alpha_beam").is_some() && sprites.get(DEFAULT_TRANSPORT_SPRITE).is_some());
    assert!(sprites.get("beta_beam").is_none(), "not in the table: nothing to draw");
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
fn the_remaster_look_and_the_native_profile_draw_none() {
    for (profile, look) in [(Profile::Sta1Classic, RenderProfile::Refit), (Profile::Sta2Classic, RenderProfile::Refit), (Profile::Fo4, RenderProfile::Refit), (Profile::Native, RenderProfile::Stock)] {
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
    app.world_mut().resource_mut::<TransporterSlots>().add(EntityId(unit));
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
    app.world_mut().resource_mut::<TransporterSlots>().remove(EntityId(3));
    app.world_mut().resource_mut::<TransporterSlots>().remove(EntityId(99));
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
    assert_eq!(app.world().resource::<TransporterSlots>().ids().count(), 0);
}

#[test]
fn a_script_request_draws_nothing_under_the_remaster_look_or_the_native_profile() {
    for (profile, look) in [(Profile::Sta1Classic, RenderProfile::Refit), (Profile::Fo3, RenderProfile::Refit), (Profile::Native, RenderProfile::Stock)] {
        let mut app = app(profile, look);
        request(&mut app, 3);
        for _ in 0..10 {
            app.update();
            assert_eq!(glows(&mut app), [], "{profile:?} {look:?}");
        }
    }
}

fn remove(app: &mut App, unit: u32) {
    app.world_mut().resource_mut::<TransporterSlots>().remove(EntityId(unit));
}

fn units(app: &mut App) -> Vec<u32> {
    glows(app).iter().map(|g| g.0).collect()
}

fn run_to(app: &mut App, tick: u64) {
    while app.world().resource::<crate::clock::AnimClock>().tick() < tick {
        app.update();
    }
}

#[test]
fn a_script_add_during_a_running_transport_does_nothing_and_the_end_clears_it() {
    let mut app = app(Profile::Sta1Classic, RenderProfile::Stock);
    run_to(&mut app, 8);
    request(&mut app, 1);
    assert_eq!(units(&mut app), [1, 2]);
    run_to(&mut app, 25);
    app.update();
    assert_eq!(units(&mut app), Vec::<u32>::new(), "the transport's end empties the slot, the script's add included");
}

#[test]
fn a_script_glow_is_cleared_when_a_transport_on_the_object_ends() {
    let mut app = app(Profile::Sta1Classic, RenderProfile::Stock);
    request(&mut app, 2);
    run_to(&mut app, 3);
    assert_eq!(units(&mut app), [2]);
    run_to(&mut app, 12);
    assert_eq!(units(&mut app), [1, 2]);
    run_to(&mut app, 25);
    app.update();
    assert_eq!(units(&mut app), Vec::<u32>::new());
}

#[test]
fn a_removal_during_a_running_transport_ends_its_glow_for_good() {
    let mut app = app(Profile::Sta1Classic, RenderProfile::Stock);
    run_to(&mut app, 10);
    remove(&mut app, 2);
    app.update();
    assert_eq!(units(&mut app), [1], "only the named object loses it");
    run_to(&mut app, 18);
    assert_eq!(units(&mut app), [1]);
}

#[test]
fn an_add_after_the_removal_works_again_and_a_transport_does_not_fill_a_full_slot_twice() {
    let mut app = app(Profile::Sta1Classic, RenderProfile::Stock);
    request(&mut app, 3);
    request(&mut app, 3);
    run_to(&mut app, 2);
    assert_eq!(units(&mut app), [3]);
    remove(&mut app, 3);
    app.update();
    assert_eq!(units(&mut app), Vec::<u32>::new());
    request(&mut app, 3);
    app.update();
    assert_eq!(units(&mut app), [3]);
}

#[test]
fn a_cleared_slot_does_not_glow_a_unit_that_reuses_the_id() {
    let mut app = app(Profile::Sta1Classic, RenderProfile::Stock);
    request(&mut app, 3);
    run_to(&mut app, 2);
    assert_eq!(units(&mut app), [3]);
    app.world_mut().resource_mut::<TransporterSlots>().clear();
    app.update();
    assert_eq!(units(&mut app), Vec::<u32>::new(), "the unit with the same id starts without a glow");
}
