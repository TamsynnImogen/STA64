//! The transporter effect with authored content: units, sheet and radii invented here (no install).
use std::sync::Arc;
use std::time::Duration;

use bevy::time::TimeUpdateStrategy;
use sta_assets::a2fmt::spr::SpriteTable;
use sta_content::{ContentBuilder, ContentDb, UnitDef, WeaponDef, WeaponKind};
use sta_sim::command::LocalRouter;
use sta_sim::fake::ScriptedSource;
use sta_sim::{PlayerId, TICK_HZ, TickOutput, WorldSource, WorldView};

use super::*;
use crate::app::configure_sets;
use crate::render::fx::stock_shots::ShotSprites;
use crate::render::profile::RenderProfile;
use crate::render::sprites::SpriteTables;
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
    sta_sim::stateless_source!();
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
    // Two chants, the second one with the switch that keeps its glow off.
    let mut dark = WeaponDef::new("w_dark", "areamissile", WeaponKind::Projectile);
    dark.look.chant_glow_off = true;
    b = b.weapon(WeaponDef::new("w_song", "areamissile", WeaponKind::Projectile)).weapon(dark);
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
    let sphere = |radius| Some(ModelSphere { centre: Vec3::ZERO, radius });
    let radii = GlowRadii([(db.key("t_ship").unwrap(), sphere(12.0)), (db.key("t_other").unwrap(), sphere(12.0)), (db.key("t_yard").unwrap(), sphere(40.0))].into_iter().collect());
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

/// The scripted units with chants on them: the unit, the weapon, the tick it starts and the tick it ends. From tick
/// `vanish` on unit 3 is gone.
struct Chants {
    source: ScriptedSource,
    chants: Vec<(u32, ContentKey, u64, u64)>,
    vanish: u64,
}

impl Chants {
    fn patch(&self, view: Arc<WorldView>) -> Arc<WorldView> {
        let mut v = (*view).clone();
        let t = v.tick;
        if t >= self.vanish {
            v.units.retain(|u| u.id != EntityId(3));
        }
        v.a1_specials.statuses = self.chants.iter()
            .filter(|&&(unit, _, from, ends)| (from..ends).contains(&t) && v.units.iter().any(|u| u.id == EntityId(unit)))
            .map(|&(unit, weapon, _, ends)| StatusView { unit: EntityId(unit), kind: StatusKind::Chant { weapon, ends }, until: Some(ends) })
            .collect();
        Arc::new(v)
    }
}

impl WorldSource for Chants {
    sta_sim::stateless_source!();
    fn step(&mut self, c: &[sta_sim::command::Command]) -> TickOutput {
        let mut o = self.source.step(c);
        o.view = self.patch(o.view);
        o
    }
    fn view(&self) -> Arc<WorldView> {
        self.patch(self.source.view())
    }
}

/// An authored table whose chant node names a sprite of another name, in the colour `colour`.
fn chant_table(colour: &str) -> String {
    format!("sprite_table\n@reference=64\n@tmaterial=additive\nhalo authored 0 0 32 32\n@sprite_node {CHANT_NODE} Halo const (3,3) {colour} billboard\n")
}

/// Unit 3 (`t_yard`, radius 40) under `chants` (`(weapon, from, ends)`), with the sprite table `table`.
fn chant_app(profile: Profile, look: RenderProfile, table: &str, chants: &[(&str, u64, u64)], vanish: u64) -> App {
    let mut app = app(profile, look);
    let db = Arc::clone(&app.world().resource::<ContentRes>().0);
    let text = "{ units: [{ id: 3, def: \"t_yard\", owner: 0, hull: 100, rails: [{ at: 0, pos: { x: 200, y: 0, z: 0 } }] }], events: [] }";
    let chants = chants.iter().map(|&(w, from, ends)| (3, db.key(w).unwrap(), from, ends)).collect();
    let source = Chants { source: ScriptedSource::from_json5(text, &db).unwrap(), chants, vanish };
    app.insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)));
    app.insert_resource(SpriteTables(Arc::new(SpriteTable::parse(table.as_bytes()))));
    app
}

/// The ticks up to 40 at which unit 3 has a glow.
fn lit(app: &mut App) -> Vec<u64> {
    let mut on = Vec::new();
    for _ in 0..40 {
        app.update();
        if !sprites(app).is_empty() {
            on.push(app.world().resource::<crate::clock::AnimClock>().tick());
        }
    }
    on.dedup();
    on
}

const ORIGINALS: [Profile; 5] = [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// Every original lights a chanted craft from the chant's start to its end, with the node's own sprite and colour, at
/// the transporter glow's size and place; the Remaster look and the Native profile do not.
#[test]
fn a_chanted_craft_glows_for_the_whole_chant() {
    for profile in ORIGINALS {
        let mut app = chant_app(profile, RenderProfile::Stock, &chant_table("(1,0,0)"), &[("w_song", 5, 20)], u64::MAX);
        assert_eq!(lit(&mut app), (5..20).collect::<Vec<_>>(), "{profile:?}");
        let mut app = chant_app(profile, RenderProfile::Stock, &chant_table("(1,0,0)"), &[("w_song", 5, 20)], u64::MAX);
        run_to(&mut app, 10);
        let poses: Vec<_> = app.world_mut().query::<&PoseSprite>().iter(app.world()).cloned().collect();
        assert_eq!(poses, [PoseSprite { sprite: "halo".into(), at: Vec3::new(200.0, 40.0, 0.0), half: 40.0, colour: Vec3::X, anim: None }], "{profile:?}");
    }
    for (profile, look) in [(Profile::Sta2Classic, RenderProfile::Refit), (Profile::Native, RenderProfile::Stock)] {
        assert_eq!(lit(&mut chant_app(profile, look, &chant_table("(1,0,0)"), &[("w_song", 5, 20)], u64::MAX)), [0; 0], "{profile:?} {look:?}");
    }
}

/// Every chant's end empties the craft's one slot: with two overlapping the glow goes with the first end, a chant that
/// lights nothing empties it too, and a chant that starts afterwards lights it again.
#[test]
fn the_first_end_of_overlapping_chants_puts_out_the_glow() {
    let lit = |chants: &[(&str, u64, u64)]| lit(&mut chant_app(Profile::Fo4, RenderProfile::Stock, &chant_table("(1,0,0)"), chants, u64::MAX));
    let ticks = |spans: &[(u64, u64)]| spans.iter().flat_map(|&(a, b)| a..b).collect::<Vec<_>>();
    assert_eq!(lit(&[("w_song", 5, 20), ("w_song", 12, 30)]), ticks(&[(5, 20)]));
    assert_eq!(lit(&[("w_song", 5, 20), ("w_song", 12, 30), ("w_song", 24, 38)]), ticks(&[(5, 20), (24, 30)]));
    assert_eq!(lit(&[("w_dark", 5, 20)]), ticks(&[]));
    assert_eq!(lit(&[("w_dark", 5, 20), ("w_song", 12, 30)]), ticks(&[(12, 20)]));
}

/// A table without the node, or with a black one (as a mod turns the glow off), shows nothing.
#[test]
fn a_missing_or_black_chant_node_draws_nothing() {
    let black = chant_table("(0,0,0)");
    let sprite_only = black.split("@sprite_node").next().unwrap().to_owned();
    for table in [black, sprite_only] {
        assert_eq!(lit(&mut chant_app(Profile::FleetOps4, RenderProfile::Stock, &table, &[("w_song", 5, 20)], u64::MAX)), [0; 0], "{table}");
    }
}

#[test]
fn a_removed_craft_takes_its_chant_glow_with_it() {
    let mut app = chant_app(Profile::Sta2Classic, RenderProfile::Stock, &chant_table("(1,0,0)"), &[("w_song", 5, 30)], 12);
    assert_eq!(lit(&mut app), (5..12).collect::<Vec<_>>());
    assert_eq!(app.world().resource::<TransporterSlots>().ids().count(), 0);
}

#[test]
fn the_chant_sprite_is_resolved_with_the_shot_sprites_under_the_name_its_node_gives() {
    let table = SpriteTable::parse(chant_table("(1,1,1)").as_bytes());
    assert!(ShotSprites::build(&table, &content(Profile::Sta2Classic)).get("halo").is_some());
}

fn model_with_nodes(nodes: Vec<sta_assets::model::Node>) -> sta_assets::model::Model {
    sta_assets::model::Model {
        format: sta_assets::model::SourceFormat::Sod,
        version: 1.93,
        materials: Vec::new(),
        nodes,
        channels: Vec::new(),
        flipbooks: Vec::new(),
        warnings: Vec::new(),
        pbr: None,
    }
}

fn mat_translate(tx: f32, ty: f32, tz: f32) -> sta_assets::a2fmt::Matrix34 {
    sta_assets::a2fmt::Matrix34 {
        m: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, tx, ty, tz],
    }
}

fn mesh_node(name: &str, positions: Vec<[f32; 3]>) -> sta_assets::model::Node {
    sta_assets::model::Node {
        name: name.into(),
        parent: None,
        children: Vec::new(),
        transform: sta_assets::a2fmt::Matrix34::IDENTITY,
        kind: sta_assets::model::NodeKind::Mesh(sta_assets::model::Mesh {
            positions,
            uvs: Vec::new(),
            groups: Vec::new(),
            two_sided: false,
            flags: 0,
        }),
    }
}

#[test]
fn engine_model_sphere_mesh_only_matches_bounding_box_centre_and_radius() {
    let m = model_with_nodes(vec![mesh_node(
        "hull",
        vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 6.0, 0.0], [0.0, 0.0, 8.0]],
    )]);
    let s = engine_model_sphere(&m, None, 2.0).unwrap();
    // Scaled points span [0..20, 0..12, 0..16], midpoint (10, 6, 8); farthest corner distance sqrt(10^2+6^2+8^2) = sqrt(200).
    assert!((s.centre - Vec3::new(10.0, 6.0, 8.0)).length() < 1e-4, "centre={:?}", s.centre);
    assert!((s.radius - 200.0f32.sqrt()).abs() < 1e-4, "radius={}", s.radius);
}

#[test]
fn engine_model_sphere_counts_billboard_and_oriented_sprite_nodes_outside_mesh() {
    use sta_assets::a2fmt::Matrix34;
    use sta_assets::model::{Node, NodeKind};

    let table = SpriteTable::parse(
        b"sprite_table\n\
          @sprite_node glowb sp const (5,4) (1,1,1) billboard\n\
          @sprite_node glowo sp const (20,10) (1,1,1)\n",
    );

    // 1. Billboard sprite node outside a unit mesh, with scaleSOD = 2:
    //    node translation (10, 0, 0) scales to (20, 0, 0), while billboard half-extents (5, 4) stay unscaled.
    let m_bb = model_with_nodes(vec![
        mesh_node("hull", vec![[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0]]),
        Node {
            name: "glowb_1".into(),
            parent: None,
            children: Vec::new(),
            transform: mat_translate(10.0, 0.0, 0.0),
            kind: NodeKind::Sprite,
        },
    ]);
    let s_bb = engine_model_sphere(&m_bb, Some(&table), 2.0).unwrap();
    // Points: mesh [-2, 2] on x; billboard [15..25] on x, [-4..4] on y -> AABB x: [-2, 25], y: [-4, 4], z: [0, 0].
    // Midpoint = (11.5, 0, 0); farthest point (25, 4, 0) -> dist = hypot(13.5, 4.0).
    assert!((s_bb.centre - Vec3::new(11.5, 0.0, 0.0)).length() < 1e-4, "bb centre={:?}", s_bb.centre);
    assert!((s_bb.radius - 13.5f32.hypot(4.0)).abs() < 1e-4, "bb radius={}", s_bb.radius);

    // 2. Oriented sprite node rotated 90 deg around Y (local X -> +Z) at origin, with scaleSOD = 2:
    //    local half-extents (10, 5, 0) rotate to (0, ±5, ±10) and scale to (0, ±10, ±20).
    let m_ori = model_with_nodes(vec![
        mesh_node("hull", vec![[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0]]),
        Node {
            name: "glowo".into(),
            parent: None,
            children: Vec::new(),
            transform: Matrix34 { m: [0.0, 0.0, 1.0, 0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0] },
            kind: NodeKind::Sprite,
        },
    ]);
    let s_ori = engine_model_sphere(&m_ori, Some(&table), 2.0).unwrap();
    // Midpoint (0, 0, 0); farthest corner (0, 10, 20) -> hypot(10, 20).
    assert!(s_ori.centre.length() < 1e-4, "ori centre={:?}", s_ori.centre);
    assert!((s_ori.radius - 10.0f32.hypot(20.0)).abs() < 1e-4, "ori radius={}", s_ori.radius);
}

#[test]
fn engine_model_sphere_counts_cloud_emitter_boxes_and_ignores_spray_and_beam() {
    use sta_assets::a2fmt::Matrix34;
    use sta_assets::model::{Node, NodeKind};

    let table = SpriteTable::parse(
        b"sprite_table\n\
          dot tex 0 0 1 1\n\
          @sprite_node puff dot const (1,1) (1,1,1)\n\
          @emitter cld\n\
          type=cloud\n\
          sprite=puff\n\
          cloud_radius=15\n\
          @end_emitter\n\
          @emitter spr\n\
          type=spray\n\
          sprite=puff\n\
          cloud_radius=999\n\
          @end_emitter\n\
          @emitter bm\n\
          type=beam\n\
          sprite=puff\n\
          cloud_radius=999\n\
          @end_emitter\n",
    );

    let m = model_with_nodes(vec![
        mesh_node("hull", vec![[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0]]),
        Node {
            name: "e_cloud".into(),
            parent: None,
            children: Vec::new(),
            transform: mat_translate(10.0, 0.0, 0.0),
            kind: NodeKind::Emitter("cld".into()),
        },
        Node {
            name: "e_spray".into(),
            parent: None,
            children: Vec::new(),
            transform: Matrix34::IDENTITY,
            kind: NodeKind::Emitter("spr".into()),
        },
        Node {
            name: "e_beam".into(),
            parent: None,
            children: Vec::new(),
            transform: Matrix34::IDENTITY,
            kind: NodeKind::Emitter("bm".into()),
        },
    ]);

    let s = engine_model_sphere(&m, Some(&table), 1.0).unwrap();
    // Cloud corners at (-5, -15, -15) and (25, 15, 15); mesh [-1, 1] lies inside that AABB.
    // Midpoint = (10, 0, 0); farthest distance = sqrt(15^2 * 3).
    assert!((s.centre - Vec3::new(10.0, 0.0, 0.0)).length() < 1e-4, "centre={:?}", s.centre);
    assert!((s.radius - (15.0f32 * 15.0 * 3.0).sqrt()).abs() < 1e-4, "radius={}", s.radius);
}

#[test]
fn off_centre_sphere_is_added_unrotated_regardless_of_unit_rotation() {
    let db = content(Profile::Sta2Classic);
    // Two transporting ships at different headings (unit 1 facing +Z, unit 2 facing +X) sharing the same off-centre sphere.
    let text = "{ units: [\
        { id: 1, def: \"t_ship\", owner: 0, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 }, heading: [0.0, 1.0] }] },\
        { id: 2, def: \"t_other\", owner: 0, hull: 100, rails: [{ at: 0, pos: { x: 100, y: 0, z: 0 }, heading: [1.0, 0.0] }] }\
    ], events: [] }";
    let source = Script(ScriptedSource::from_json5(text, &db).unwrap(), u64::MAX);
    let off = ModelSphere { centre: Vec3::new(6.0, 3.0, 4.0), radius: 15.0 };
    let radii = GlowRadii([(db.key("t_ship").unwrap(), Some(off)), (db.key("t_other").unwrap(), Some(off))].into_iter().collect());
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ as f64)))
        .add_plugins(SimLinkPlugin)
        .insert_resource(ContentRes(Arc::new(db)))
        .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)))
        .insert_resource(RenderProfile::Stock)
        .add_plugins(crate::render::fx::weapons::WeaponFxPlugin);
    app.insert_resource(radii);
    configure_sets(&mut app);

    run_to(&mut app, 10);
    let mut poses: Vec<_> = app.world_mut().query::<(&TransportGlow, &PoseSprite)>().iter(app.world()).map(|(g, p)| (g.unit.0, p.at, p.half)).collect();
    poses.sort_by_key(|p| p.0);
    // Unrotated offset in Bevy space: to_bevy([6, 3, 4]) = (6, 3, -4); no camera -> +Y * 15.
    assert_eq!(poses.len(), 2);
    assert!((poses[0].1 - Vec3::new(6.0, 18.0, -4.0)).length() < 1e-4, "unit 1 at={:?}", poses[0].1);
    assert!((poses[1].1 - Vec3::new(106.0, 18.0, -4.0)).length() < 1e-4, "unit 2 at={:?}", poses[1].1);
    assert_eq!(poses[0].2, 15.0);
    assert_eq!(poses[1].2, 15.0);
}
