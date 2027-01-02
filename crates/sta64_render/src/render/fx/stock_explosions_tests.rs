//! Tests of the Stock look's explosions (#1153). The definitions, sprite tables and content are authored here; time
//! is stepped by hand, never read from the clock of the machine.
use super::*;
use crate::app::configure_sets;
use crate::render::fx::impacts::{ImpactFx, ImpactFxPlugin, BLAST_SPARKS, HIT_SPARKS};
use crate::sim_link::{ContentRes, SimLink, SimLinkPlugin};
use bevy::time::TimeUpdateStrategy;
use sta_content::{ChunkCfg, ContentBuilder, ExplosionTable, Fixed, UnitDef, WeaponDef, WeaponKind};
use sta_sim::PlayerId;
use sta_sim::command::LocalRouter;
use sta_sim::fake::ScriptedSource;
use std::collections::BTreeSet;
use std::time::Duration;

fn fx(v: f64) -> Fixed {
    Fixed::from_f64(v)
}

fn explosion(name: &str, length: Option<f64>, wave: Option<&str>, delay: Option<f64>, minimum: Option<f64>) -> ExplosionDef {
    ExplosionDef {
        name: name.into(),
        class: "fireballexplode".into(),
        sound: None,
        model: Some("cluster".into()),
        length: length.map(fx),
        shockwave: wave.map(Into::into),
        shockwave_delay: delay.map(fx),
        shockwave_minimum: minimum.map(fx),
        rumble: None,
    }
}

fn wave(name: &str) -> ShockwaveDef {
    ShockwaveDef {
        name: name.into(),
        class: "shockwavexplode".into(),
        rays: Some(6),
        color: Some([fx(1.0), fx(0.5), fx(0.25)]),
        texture: Some("ring_tex".into()),
        radius_factor: Some(fx(4.0)),
        fade_factor: Some(fx(0.5)),
        rate: Some(fx(10.0)),
        sound: Some("ring.wav".into()),
        ..ShockwaveDef::default()
    }
}

// ---------------------------------------------------------------------------------------------
// Rules
// ---------------------------------------------------------------------------------------------

#[test]
fn the_fireball_lives_its_length_and_without_the_key_the_engine_default() {
    assert_eq!(fireball_life(&explosion("a", Some(2.5), None, None, None)), 2.5);
    // Before: without the key it lived as long as its sprites.
    assert_eq!(fireball_life(&explosion("a", None, None, None, None)), 1.0, "no key: the engine's default");
}

#[test]
fn the_shockwave_is_due_after_its_delay_above_its_minimum_and_only_when_one_is_named() {
    let d = explosion("a", Some(3.0), Some("ring"), Some(0.45), Some(35.0));
    assert!(!shockwave_due(&d, true, 0.4, 60.0), "before the delay");
    assert!(shockwave_due(&d, true, 0.5, 60.0));
    assert!(!shockwave_due(&d, true, 0.5, 35.0), "the radius must be above the minimum");
    assert!(!shockwave_due(&d, false, 0.5, 60.0), "no shockwave named");
    // Absent keys: zero (the engine's default).
    let bare = explosion("b", None, Some("ring"), None, None);
    assert!(shockwave_due(&bare, true, 0.01, 1.0));
}

#[test]
fn the_ring_grows_by_rate_and_its_outer_edge_twice_that_and_fades_to_nothing_at_its_end() {
    let w = wave("ring");
    // Radius 30, factor 4: ends where the outer edge passes 120, fades from 60 (fade factor 0.5); rate 10.
    let (scale, k) = ring_state(&w, 30.0, 2.0).unwrap();
    assert_eq!((scale, k), (20.0, 1.0), "outer edge at 40: inside the flat part");
    let (_, k) = ring_state(&w, 30.0, 4.5).unwrap();
    assert!((k - (120.0 - 90.0) / 60.0).abs() < 1e-5, "outer edge at 90: linear, got {k}");
    assert!(ring_state(&w, 30.0, 6.0).is_some_and(|(_, k)| k.abs() < 1e-5), "the edge reaches the end: nothing is left");
    assert!(ring_state(&w, 30.0, 6.1).is_none(), "past the end: removed");
}

#[test]
fn a_ring_without_its_keys_takes_the_engine_defaults() {
    // Before: without `rate`, `radiusFactor` or `fadeFactor` there was no ring, and without `color` no tint.
    let bare = ShockwaveDef { name: "bare".into(), class: "shockwavexplode".into(), rays: None, color: None, texture: None, radius_factor: None, fade_factor: None, rate: None, sound: None, ..ShockwaveDef::default() };
    assert_eq!(bare.ray_count(), 10);
    // Rate 10: the outer edge is at 20 t. Radius 30, factor 4: it ends at 120, so at t = 6; it fades from 0.8 of that.
    assert_eq!(ring_state(&bare, 30.0, 2.0), Some((20.0, 1.0)), "outer edge at 40");
    assert_eq!(ring_state(&bare, 30.0, 4.8).map(|(_, k)| k), Some(1.0), "outer edge at 96: the fade starts here");
    let (_, k) = ring_state(&bare, 30.0, 5.4).unwrap();
    assert!((k - (120.0 - 108.0) / 24.0).abs() < 1e-4, "outer edge at 108: linear, got {k}");
    assert!(ring_state(&bare, 30.0, 6.01).is_none(), "past the end: removed");
    // Mid grey by default, times the gain the ring shares with the shield-hit cap in the Armada II family; Armada I
    // and STA64's own content keep the stored colour.
    for profile in sta_content::Profile::ALL {
        let gain = ring_gain(profile);
        assert_eq!(gain, if profile.is_armada2() { crate::render::fx::stock_shield_hits::GAIN } else { 1.0 }, "{profile:?}");
        assert!((ring_tint(&bare, gain, 1.0) - Vec4::splat(0.5 * gain).with_w(1.0)).abs().max_element() < 1e-4, "{profile:?}: mid grey times the gain");
        assert!((ring_tint(&bare, gain, 0.5) - Vec4::splat(0.25 * gain).with_w(1.0)).abs().max_element() < 1e-4, "{profile:?}: the fade multiplies after the gain");
    }
    assert!(!bare.texture_name().is_empty() && !bare_explosion().model_name().is_empty(), "a default texture and model are named");
}

fn bare_explosion() -> ExplosionDef {
    ExplosionDef { name: "bare".into(), class: "fireballexplode".into(), sound: None, model: None, length: None, shockwave: None, shockwave_delay: None, shockwave_minimum: None, rumble: None }
}

#[test]
fn the_ring_mesh_has_three_bands_a_ray_and_mirrors_u_from_ray_to_ray() {
    let mesh = ring_mesh(6);
    let positions: Vec<[f32; 3]> = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().to_vec();
    assert_eq!(positions.len(), 6 * 6, "six vertices a ray");
    assert_eq!(mesh.indices().unwrap().len(), 6 * 3 * 6, "three bands of two triangles a ray");
    let radii: BTreeSet<u32> = positions.iter().map(|p| ((p[0] * p[0] + p[2] * p[2]).sqrt() * 100.0).round() as u32).collect();
    assert_eq!(radii, BTreeSet::from([100, 200]), "from one to two ring radii");
    let heights: BTreeSet<i32> = positions.iter().map(|p| p[1].round() as i32).collect();
    assert_eq!(heights, BTreeSet::from([0, CROSSED_HEIGHT as i32, -CROSSED_HEIGHT as i32]), "one flat band and two crossed");
    let uvs: Vec<[f32; 2]> = match mesh.attribute(Mesh::ATTRIBUTE_UV_0).unwrap() {
        bevy::mesh::VertexAttributeValues::Float32x2(v) => v.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!((uvs[0][0], uvs[6][0], uvs[12][0]), (0.0, 1.0, 0.0), "u alternates with the ray");
    assert_eq!((uvs[0][1], uvs[1][1]), (0.0, 1.0), "v from the inner to the outer edge");
}

fn uvs_of(mesh: &Mesh) -> Vec<[f32; 2]> {
    match mesh.attribute(Mesh::ATTRIBUTE_UV_0).unwrap() {
        bevy::mesh::VertexAttributeValues::Float32x2(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_omega_ring_is_four_rings_of_a_band_up_and_down_at_wave_height_and_top_edge() {
    // Invented keys: rate 50, four rays, outer edges at 0.5 of the base radius, 40 above and below.
    let mesh = omega_mesh(4, 50.0, 0.5, 40.0);
    let positions: Vec<[f32; 3]> = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().to_vec();
    assert_eq!(positions.len(), 12 * 4, "twelve vertices a ray");
    assert_eq!(mesh.indices().unwrap().len(), 16 * 4 * 3, "sixteen triangles a ray");
    let radius = |p: &[f32; 3]| ((p[0] * p[0] + p[2] * p[2]).sqrt() * 10.0).round() as i32;
    let base: BTreeSet<i32> = positions.iter().filter(|p| p[1] == 0.0).map(radius).collect();
    assert_eq!(base, BTreeSet::from([50, 100, 150, 200]), "bases at 0.1, 0.2, 0.3 and 0.4 of the rate");
    let tops: BTreeSet<(i32, i32)> = positions.iter().filter(|p| p[1] != 0.0).map(|p| (radius(p), p[1].round() as i32)).collect();
    assert_eq!(tops.len(), 8, "{tops:?}");
    assert!(tops.contains(&(25, 40)) && tops.contains(&(25, -40)) && tops.contains(&(100, -40)), "{tops:?}");
    let uvs = uvs_of(&mesh);
    assert_eq!((uvs[0], uvs[1], uvs[2], uvs[3][0]), ([0.0, 1.0], [0.0, 0.0], [0.0, 0.0], 1.0), "v one at the base, u by ray parity");
    // Without the keys: the engine's height 30 and top edge 1.0.
    let bare = ShockwaveDef { class: "omegaexplode".into(), rate: Some(fx(50.0)), rays: Some(4), ..ShockwaveDef::default() };
    let positions: Vec<[f32; 3]> = wave_mesh(&bare).attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().to_vec();
    assert_eq!((radius(&positions[1]), positions[1][1]), (50, 30.0));
}

#[test]
fn the_omega_ring_grows_by_time_and_its_colour_steps_to_a_third_when_the_fade_starts() {
    let omega = ShockwaveDef { class: "omegaexplode".into(), fade_factor: Some(fx(0.5)), ..wave("omega") };
    // Rate 10: current radius 20 t. Radius 30, factor 4: ends at 120 (t = 6), fades from 60 (t = 3).
    assert_eq!(ring_state(&omega, 30.0, 2.0), Some((2.0, 1.0)), "the mesh holds the rate: scaled by t");
    let (_, k) = ring_state(&omega, 30.0, 3.05).unwrap();
    assert!((k - (120.0 - 61.0) / (60.0 * 3.0)).abs() < 1e-4, "a third of the plain fade, got {k}");
    assert!(ring_state(&omega, 30.0, 6.1).is_none());
    // The plain ring at the same moment keeps the whole fade.
    assert!(ring_state(&wave("ring"), 30.0, 3.05).unwrap().1 > 0.9);
}

#[test]
fn the_arc_spreads_its_rays_over_wave_arc_about_its_direction_and_joins_the_last_to_the_first() {
    let even = ShockwaveDef { class: "shockwavecannon".into(), arc: Some(fx(90.0)), rays: Some(7), ..ShockwaveDef::default() };
    let mesh = arc_mesh(&even.arc_ray_degrees());
    let positions: Vec<[f32; 3]> = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().to_vec();
    assert_eq!(positions.len(), 7 * 6);
    let angles: Vec<i32> = (0..7).map(|i| positions[i * 6][0].atan2(positions[i * 6][2]).to_degrees().round() as i32).collect();
    assert_eq!(angles, vec![-45, -30, -15, 0, 15, 30, 45], "even over the arc, centred on +Z");
    let indices: Vec<u32> = mesh.indices().unwrap().iter().map(|i| i as u32).collect();
    assert_eq!(indices.len(), 7 * 3 * 6, "every ray joins the next, the last the first");
    assert!(indices.chunks(6).last().unwrap().iter().any(|&i| i < 6), "the last band ends on the first ray");
    // A shockwave of class `shockwavecannon` draws as the arc.
    let arc = ShockwaveDef { class: "shockwavecannon".into(), arc: Some(fx(60.0)), rays: Some(3), ..ShockwaveDef::default() };
    let positions: Vec<[f32; 3]> = wave_mesh(&arc).attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().to_vec();
    assert_eq!(positions[0][0].atan2(positions[0][2]).to_degrees().round() as i32, -30);
}

/// In the Armada II family the arc's rays follow the class's ray table: whole-degree angles a step of
/// `waveArc / (rays - 1)` apart from minus half the arc, so the last ray can fall short of the edge (read from
/// the executables, static). Before: an even spread from edge to edge.
#[test]
fn an_armada_two_arc_draws_its_rays_at_the_ray_tables_angles() {
    let arc = ShockwaveDef { class: "shockwavecannon".into(), arc: Some(fx(60.0)), rays: Some(10), arc_table: true, ..ShockwaveDef::default() };
    let positions: Vec<[f32; 3]> = wave_mesh(&arc).attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().to_vec();
    let angles: Vec<i32> = (0..10).map(|i| positions[i * 6][0].atan2(positions[i * 6][2]).to_degrees().round() as i32).collect();
    assert_eq!(angles, vec![-30, -23, -16, -9, -2, 4, 10, 16, 22, 28]);
    let even = ShockwaveDef { arc_table: false, ..arc };
    let positions: Vec<[f32; 3]> = wave_mesh(&even).attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().to_vec();
    assert_eq!(positions[9 * 6][0].atan2(positions[9 * 6][2]).to_degrees().round() as i32, 30, "Armada I and Native keep the even spread");
}

#[test]
fn a_flipbook_plays_once_and_its_sprite_is_hidden_afterwards() {
    let table = SpriteTable::parse(b"sprite_table\n@referenceWidth=64\n@referenceHeight=64\n@tmaterial=additive\natlas tex_atlas 0 0 32 32 @anim=flip4\nfixed tex_fixed 32 0 32 32\n@animation flip4\noffset 4 1.0 step\n@auto=row\n@keyframes\n");
    let atlas = table.sprite("atlas").unwrap();
    assert_eq!(flipbook_end(&table, atlas), Some(1.0));
    let cell = |age: f32| once_uv(&table, atlas, age).map(|r| r.map(|v| (v * 64.0).round() as i32));
    let cells: Vec<_> = [0.0, 0.3, 0.55, 0.9].map(cell).into_iter().collect();
    assert!(cells.iter().all(Option::is_some), "it shows until its end: {cells:?}");
    assert_eq!(cells.iter().collect::<BTreeSet<_>>().len(), 4, "four cells over a second: {cells:?}");
    assert_eq!(cell(1.0), None, "it has played once");
    assert_eq!(cell(5.0), None, "and does not come back");
    let fixed = table.sprite("fixed").unwrap();
    assert_eq!(flipbook_end(&table, fixed), None);
    assert!(once_uv(&table, fixed, 99.0).is_some(), "a sprite with no flipbook stays for the explosion's life (INTERIM)");
}

const GLOW_TABLE: &[u8] = b"sprite_table\n@referenceWidth=64\n@referenceHeight=64\n@tmaterial=additive\nglow tex_glow 0 0 32 32\n@animation fade\ncolour 3 1.0 linear\n@keyframes\n0.0 (0,0,0)\n0.25 (1,1,1)\n1.0 (0,0,0)\n@animation blink\ndraw 2 1.0 step\n@keyframes\n0.0 1\n0.5 0\n";

#[test]
fn a_node_colour_animation_plays_once_and_a_black_end_hides_the_node() {
    let table = SpriteTable::parse(GLOW_TABLE);
    let node = Vec3::new(0.5, 0.5, 1.0);
    let look = |age: f32| node_look(&table, Some("fade"), node, age);
    assert!(table.animation("fade").is_some(), "the authored animation parsed");
    assert_eq!(look(0.0), None, "black at the start draws nothing");
    let full = look(0.25).expect("shown at the fade-in key");
    assert!((full - node).abs().max_element() < 1e-3, "full node colour at the key: {full}");
    assert!(look(0.6).is_some_and(|c| c.x > 0.0 && c.x < node.x), "fading between the keys");
    assert_eq!(look(1.0), None, "black after the last key");
    assert_eq!(look(30.0), None, "held, not looped back to the first key");
}

#[test]
fn a_node_draw_animation_hides_the_node_when_it_ends_off() {
    let table = SpriteTable::parse(GLOW_TABLE);
    assert_eq!(node_look(&table, Some("blink"), Vec3::ONE, 0.1), Some(Vec3::ONE));
    assert_eq!(node_look(&table, Some("blink"), Vec3::ONE, 0.6), None);
    assert_eq!(node_look(&table, Some("blink"), Vec3::ONE, 40.0), None, "held off");
}

#[test]
fn a_node_with_no_animation_or_an_unknown_one_keeps_its_colour_for_the_whole_life() {
    let table = SpriteTable::parse(GLOW_TABLE);
    let node = Vec3::new(1.0, 0.5, 0.25);
    assert_eq!(node_look(&table, None, node, 99.0), Some(node));
    assert_eq!(node_look(&table, Some("missing"), node, 99.0), Some(node));
    let glow = table.sprite("glow").unwrap();
    assert!(once_uv(&table, glow, 99.0).is_some(), "no flipbook: stays");
}

/// A glow node with a colour track, spawned on a fireball that outlives it: tinted over the track, hidden after it
/// while the fireball still lives; a node without a track beside it stays.
#[test]
fn a_glow_node_fades_in_and_out_on_a_living_fireball() {
    let mut app = drawing_app();
    app.insert_resource(SpriteTables(Arc::new(SpriteTable::parse(GLOW_TABLE))));
    let image = app.world_mut().resource_mut::<Assets<Image>>().add(Image::default());
    let quad = app.world_mut().resource_mut::<Assets<Mesh>>().add(cluster_quad());
    let node = |x: f32, animation: Option<&str>| ClusterNode { sprite: "glow".into(), offset: Vec3::new(x, 0.0, 0.0), size: Vec2::ONE, colour: Vec3::ONE, animation: animation.map(Into::into), billboard: true, texture: Some(image.clone()) };
    let nodes = vec![node(1.0, Some("fade")), node(2.0, None)];
    let root = app
        .world_mut()
        .spawn((
            StockExplosion { unit: EntityId(1), born: 0.0, radius: 30.0, explosion: explosion("a", Some(5.0), None, None, None), wave: None, ring_made: false, axis: Vec3::Y, visuals: true, follow: None },
            Transform::IDENTITY,
        ))
        .id();
    app.world_mut().run_system_once(move |mut cmds: Commands, mut mats: ResMut<Assets<StockShotMaterial>>| spawn_cluster(&mut cmds, root, &nodes, &ClusterQuads::both(quad.clone()), &mut mats)).unwrap();
    let state = |app: &mut App, x: f32| {
        let mut q = app.world_mut().query::<(&Transform, &MeshMaterial3d<StockShotMaterial>, &Visibility)>();
        let (m, v) = q.iter(app.world()).find(|(t, _, _)| (t.translation.x - x).abs() < 0.1).map(|(_, m, v)| (m.clone(), *v)).unwrap();
        (app.world().resource::<Assets<StockShotMaterial>>().get(&m.0).unwrap().params.tint, v)
    };
    step(&mut app);
    assert!(state(&mut app, 1.0).0.x < 0.5, "still dark at the first tick");
    let mut best = 0.0f32;
    for _ in 0..30 {
        step(&mut app);
        best = best.max(state(&mut app, 1.0).0.x);
    }
    assert!(best > 0.5, "it lit up over the fade-in: {best}");
    for _ in 0..90 {
        step(&mut app);
    }
    assert!(app.world().get::<StockExplosion>(root).is_some(), "the fireball still lives");
    assert_eq!(state(&mut app, 1.0).1, Visibility::Hidden, "the glow has faded out");
    assert_eq!(state(&mut app, 2.0).1, Visibility::Inherited, "a node with neither flipbook nor animation stays");
}

// ---------------------------------------------------------------------------------------------
// Which effect each look asks for
// ---------------------------------------------------------------------------------------------

fn content() -> sta_content::ContentDb {
    let mut ship = UnitDef::new("t_ship", "cruiser");
    ship.fx.explosion = Some("boom_ship".into());
    let mut base = UnitDef::new("t_base", "starbase");
    base.fx.explosion = Some("boom_base".into());
    // A unit whose definition does not resolve keeps today's effect.
    let mut lost = UnitDef::new("t_lost", "cruiser");
    lost.fx.explosion = Some("nowhere".into());
    let table = ExplosionTable::from_parts(
        [explosion("boom_ship", Some(1.0), Some("ring"), Some(0.2), Some(10.0)), explosion("boom_base", Some(3.0), Some("ring"), Some(0.2), Some(35.0))],
        [wave("ring")],
        ChunkCfg::default(),
    );
    ContentBuilder::default()
        .weapon(WeaponDef::new("t_torp", "photontorpedo", WeaponKind::Projectile))
        .unit(ship)
        .unit(base)
        .unit(lost)
        .build()
        .unwrap()
        .with_explosions(table)
}

fn timeline(db: &sta_content::ContentDb) -> String {
    let torp = db.key("t_torp").unwrap().0;
    // A ship, a building and a unit without a definition die; a fourth ship is hit on its hull.
    format!(
        "{{ units: [
            {{ id: 1, def: \"t_ship\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}], until: 100 }},
            {{ id: 2, def: \"t_base\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 500, y: 0, z: 0 }} }}], until: 100 }},
            {{ id: 3, def: \"t_lost\", owner: 1, hull: 800, rails: [{{ at: 0, pos: {{ x: 900, y: 0, z: 0 }} }}], until: 100 }},
            {{ id: 4, def: \"t_ship\", owner: 1, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 600 }} }}] }},
        ], events: [{{ at: 20, event: {{ Hit: {{ target: 4, by: 1, weapon: {torp}, facing: 0, shield: 0, hull: 40, at: {{ x: 0, y: 0, z: 590 }} }} }} }}] }}"
    )
}

/// What a run drew: the fireballs and rings (with the frame they were first seen in and the last), the impact
/// effects by kind.
#[derive(Default, Debug)]
struct Drawn {
    fireballs: BTreeSet<(u32, u32)>,
    fireball_frames: std::collections::BTreeMap<u32, (u32, u32)>,
    rings: BTreeSet<u32>,
    impacts: std::collections::BTreeMap<String, BTreeSet<(u32, u64, u8)>>,
}

fn run(profile: RenderProfile) -> Drawn {
    let db = content();
    let src = ScriptedSource::from_json5(&timeline(&db), &db).unwrap();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 45.0)))
        .insert_resource(profile)
        .add_plugins(SimLinkPlugin)
        .insert_resource(ContentRes(Arc::new(db)))
        .insert_resource(SimLink::new(Box::new(src), Box::new(LocalRouter::new()), PlayerId(0)))
        .add_plugins(ImpactFxPlugin);
    configure_sets(&mut app);
    let mut drawn = Drawn::default();
    for f in 0..700u32 {
        app.update();
        let mut q = app.world_mut().query::<&StockExplosion>();
        for x in q.iter(app.world()) {
            drawn.fireballs.insert((x.unit.0, x.born as u32));
            let e = drawn.fireball_frames.entry(x.unit.0).or_insert((f, f));
            e.1 = f;
        }
        let mut q = app.world_mut().query::<&StockRing>();
        drawn.rings.extend(q.iter(app.world()).map(|r| r.unit.0));
        let mut q = app.world_mut().query::<&ImpactFx>();
        for i in q.iter(app.world()) {
            drawn.impacts.entry(format!("{:?}", i.kind)).or_default().insert((i.unit.0, i.fired, i.idx));
        }
    }
    drawn
}

use crate::render::profile::RenderProfile;
use sta_assets::a2fmt::spr::SpriteTable;

#[test]
fn under_stock_a_unit_and_a_building_ask_for_the_stock_effect_and_a_hull_hit_draws_none_of_refits_sparks() {
    let d = run(RenderProfile::Stock);
    let units: BTreeSet<u32> = d.fireballs.iter().map(|f| f.0).collect();
    assert_eq!(units, BTreeSet::from([1, 2]), "the ship and the building each request the stock explosion: {d:?}");
    // The unit whose definition does not resolve keeps today's effect: its fireball, ring and blast sparks.
    let of = |k: &str| d.impacts.get(k).map_or(0, |s| s.iter().filter(|i| i.0 == 3).count());
    assert_eq!((of("Fire"), of("Ring"), of("Spark")), (1, 1, BLAST_SPARKS as usize), "{d:?}");
    // Nothing of today's explosion for the two with a definition, and none of Refit's streaks for the hull hit (the
    // stock spark is `stock_hull_hits.rs`', drawn by the node particles, which this scene does not carry).
    assert!(d.impacts.values().flatten().all(|i| i.0 == 3), "only the unit without a definition draws Refit's explosion: {:?}", d.impacts);
    assert!(d.impacts["Spark"].iter().all(|i| i.0 != 4), "no Refit streak at the hull hit under Stock");
}

#[test]
fn under_the_remaster_look_they_ask_for_todays_effect() {
    let d = run(RenderProfile::Refit);
    assert!(d.fireballs.is_empty() && d.rings.is_empty(), "no stock explosion: {d:?}");
    let of = |k: &str, unit: u32| d.impacts.get(k).map_or(0, |s| s.iter().filter(|i| i.0 == unit).count());
    for unit in [1, 2, 3] {
        assert_eq!((of("Fire", unit), of("Ring", unit), of("Spark", unit)), (1, 1, BLAST_SPARKS as usize), "unit {unit}");
    }
    assert_eq!(of("Spark", 4), HIT_SPARKS as usize, "the hull hit's sparks");
}

#[test]
fn the_ring_follows_the_delay_the_minimum_and_the_length() {
    let d = run(RenderProfile::Stock);
    // The ship's radius is above its definition's minimum, the building's (a higher one) is not: one ring.
    assert_eq!(d.rings, BTreeSet::from([1]), "{d:?}");
    // The building's fireball (a longer length) outlives the ship's.
    let (ship, base) = (d.fireball_frames[&1], d.fireball_frames[&2]);
    assert!(base.1 - base.0 > ship.1 - ship.0, "length 3 outlives length 1: {ship:?} {base:?}");
    assert!(ship.1 - ship.0 > 10, "and the ship's lives some frames: {ship:?}");
}

// ---------------------------------------------------------------------------------------------
// The order of the checks, the unit's frame, and the drawing path
// ---------------------------------------------------------------------------------------------

use crate::clock::AnimClock;
use bevy::ecs::system::RunSystemOnce;

/// Advance the clock by one sim tick, as a frame at the sim's rate does.
fn step(app: &mut App) {
    let mut c = app.world_mut().resource_mut::<AnimClock>();
    for _ in 0..c.begin_frame(1.0 / TICK_HZ as f64) {
        c.ticked();
    }
    c.end_frame();
    app.update();
}

fn request_for(unit: u32, born_age: f32, heading: Vec3, explosion: ExplosionDef, wave: Option<ShockwaveDef>) -> ExplosionRequest {
    ExplosionRequest { unit: EntityId(unit), at: Vec3::new(5.0, 6.0, 7.0), heading, radius: 30.0, born: -(born_age as f64) * TICK_HZ as f64, explosion, wave, follow: None }
}

#[test]
fn the_shockwave_is_checked_before_the_end_of_life_and_the_cluster_stands_in_the_units_frame() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).insert_resource(AnimClock::default()).init_resource::<ExplosionQueue>();
    app.add_systems(Update, (spawn_explosions, update_explosions).chain());
    // A long frame: the first update finds the fireball already past its length (1.0) and its ring's delay (0.9).
    let heading = Vec3::X;
    app.world_mut().resource_mut::<ExplosionQueue>().0.push(request_for(1, 1.1, heading, explosion("a", Some(1.0), Some("ring"), Some(0.9), Some(10.0)), Some(wave("ring"))));
    app.update();
    app.update();
    let rings = app.world_mut().query::<&StockRing>().iter(app.world()).count();
    let fireballs = app.world_mut().query::<&StockExplosion>().iter(app.world()).count();
    assert_eq!((rings, fireballs), (1, 0), "the ring is made, then the fireball ends");
    // A fireball still alive stands in the unit's frame: its forward axis is the heading (less one frame's turn).
    app.world_mut().resource_mut::<ExplosionQueue>().0.push(request_for(2, 0.0, heading, explosion("b", Some(5.0), None, None, None), None));
    app.update();
    let tf = app.world_mut().query::<(&StockExplosion, &Transform)>().iter(app.world()).next().map(|(_, t)| *t).unwrap();
    assert!(tf.forward().as_vec3().dot(heading) > 0.999, "forward {:?} for heading {heading:?}", tf.forward());
    assert_eq!(tf.translation, Vec3::new(5.0, 6.0, 7.0));
}

fn drawing_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<StockShotMaterial>()
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .insert_resource(AnimClock::default())
        .insert_resource(SpriteTables(Arc::new(SpriteTable::parse(
            b"sprite_table\n@referenceWidth=64\n@referenceHeight=64\n@tmaterial=additive\natlas tex_atlas 0 0 32 32 @anim=flip4\n@animation flip4\noffset 4 1.0 step\n@auto=row\n@keyframes\n",
        ))));
    app.add_systems(Update, (update_explosions, animate_sprites, update_rings).chain());
    crate::render::safe_mode::register_mesh_guard(&mut app);
    app
}

/// The drawing path as far as it runs without the mounted files: the cluster's quads (offset, size, billboard), the
/// flipbook cell written to each, the hiding after the flipbook, and the ring's scale, tint and end. What does not run
/// here is `attach_visuals`' loading of the model and textures from the mounted install (it needs the player's
/// files, the texture cache and a render device); its spawn part is `spawn_cluster`, run below with authored nodes.
#[test]
fn the_cluster_is_spawned_animated_and_hidden_and_the_ring_is_tinted_and_ended() {
    let mut app = drawing_app();
    let image = app.world_mut().resource_mut::<Assets<Image>>().add(Image::default());
    let quad = app.world_mut().resource_mut::<Assets<Mesh>>().add(cluster_quad());
    let nodes = vec![
        ClusterNode { sprite: "atlas".into(), offset: Vec3::new(1.0, 2.0, 3.0), size: Vec2::new(4.0, 6.0), colour: Vec3::new(1.0, 0.5, 0.25), animation: None, billboard: true, texture: Some(image.clone()) },
        ClusterNode { sprite: "atlas".into(), offset: Vec3::new(-1.0, 0.0, 0.0), size: Vec2::new(4.0, 6.0), colour: Vec3::ONE, animation: None, billboard: false, texture: Some(image.clone()) },
        ClusterNode { sprite: "atlas".into(), offset: Vec3::ZERO, size: Vec2::ONE, colour: Vec3::ONE, animation: None, billboard: true, texture: None },
    ];
    let root = app
        .world_mut()
        .spawn((
            StockExplosion {
                unit: EntityId(1),
                born: 0.0,
                radius: 30.0,
                explosion: explosion("a", Some(2.0), Some("ring"), Some(0.2), Some(10.0)),
                wave: Some(wave("ring")),
                ring_made: false,
                axis: Vec3::Y,
                visuals: true,
                follow: None,
            },
            Transform::IDENTITY,
        ))
        .id();
    let table = app.world().resource::<SpriteTables>().0.clone();
    assert_eq!(table.sprite("atlas").and_then(|s| flipbook_end(&table, s)), Some(1.0), "the flipbook's length");
    app.world_mut().run_system_once(move |mut cmds: Commands, mut mats: ResMut<Assets<StockShotMaterial>>| spawn_cluster(&mut cmds, root, &nodes, &ClusterQuads::both(quad.clone()), &mut mats)).unwrap();
    app.update();
    let mut q = app.world_mut().query::<(&ExplosionSprite, &Transform, Has<Billboard>)>();
    let mut quads: Vec<(Vec3, Vec3, bool)> = q.iter(app.world()).map(|(_, t, b)| (t.translation, t.scale, b)).collect();
    quads.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    assert_eq!(quads, vec![(Vec3::new(-1.0, 0.0, 0.0), Vec3::new(4.0, 6.0, 1.0), false), (Vec3::ZERO, Vec3::new(2.0, 2.0, 1.0), true), (Vec3::new(1.0, 2.0, 3.0), Vec3::new(8.0, 12.0, 1.0), true)], "a node without a picture is drawn too, plain; a billboard is sized by half extents");

    // The cell written to the first sprite's material follows the age; at the end of the flipbook the sprite is hidden.
    let rect_of = |app: &mut App| {
        let mut q = app.world_mut().query::<(&Transform, &MeshMaterial3d<StockShotMaterial>, &Visibility)>();
        let all: Vec<_> = q.iter(app.world()).map(|(t, _, v)| (t.translation, *v)).collect();
        let now = app.world().resource::<AnimClock>().now();
        let (m, v) = q.iter(app.world()).find(|(t, _, _)| t.translation.x > 0.5).map(|(_, m, v)| (m.clone(), *v)).unwrap_or_else(|| panic!("no sprite at clock {now}: {all:?}"));
        (app.world().resource::<Assets<StockShotMaterial>>().get(&m.0).unwrap().params, v)
    };
    step(&mut app);
    let (first, vis) = rect_of(&mut app);
    assert_eq!(vis, Visibility::Inherited);
    assert_eq!(first.tint, Vec4::new(1.0, 0.5, 0.25, 1.0), "the node's colour");
    for _ in 0..9 {
        step(&mut app);
    }
    let (later, _) = rect_of(&mut app);
    assert_ne!(first.rect, later.rect, "the flipbook advanced");
    for _ in 0..25 {
        step(&mut app);
    }
    assert_eq!(rect_of(&mut app).1, Visibility::Hidden, "hidden once the flipbook has played");

    // The ring: tint and scale follow `ring_state`; it ends where the rules end it.
    let w = wave("ring");
    let ring_image = app.world_mut().resource_mut::<Assets<Image>>().add(Image::default());
    let material = app.world_mut().resource_mut::<Assets<StockShotMaterial>>().add(StockShotMaterial { params: ShotParams { rect: Vec4::ZERO, flags: Vec4::ZERO, tint: Vec4::ZERO }, texture: ring_image });
    let now = app.world().resource::<AnimClock>().now() * TICK_HZ as f64;
    let ring = app.world_mut().spawn((StockRing { unit: EntityId(1), born: now, radius: 30.0, wave: w.clone(), visuals: true }, Transform::IDENTITY, MeshMaterial3d(material.clone()))).id();
    let gain = app.world().get_resource::<ContentRes>().map_or(1.0, |content| ring_gain(content.0.profile()));
    for _ in 0..90 {
        step(&mut app);
        let t = (app.world().resource::<AnimClock>().now() * TICK_HZ as f64 - now) as f32 / TICK_HZ as f32;
        let Some((scale, k)) = ring_state(&w, 30.0, t.max(0.0)) else { continue };
        let tint = app.world().resource::<Assets<StockShotMaterial>>().get(&material).unwrap().params.tint;
        assert!((tint - ring_tint(&w, gain, k)).abs().max_element() < 1e-3, "at {t} s: {tint}");
        assert!((app.world().get::<Transform>(ring).unwrap().scale.x - scale.max(1e-4)).abs() < 1e-3);
    }
    assert!(app.world().get::<Transform>(ring).unwrap().scale.x > 1.0);
    for _ in 0..200 {
        step(&mut app);
    }
    assert!(app.world().get_entity(ring).is_err(), "the ring ended");
}

/// A weapon of the match that makes the explosion's flipbook longer neither slows the explosion nor keeps it alive.
#[test]
fn a_weapons_sprite_duration_leaves_the_explosions_pace_alone() {
    use sta_content::{DefRef, Hardpoint, ShotLook};
    let mut app = drawing_app();
    let mut gun = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
    gun.look = ShotLook { sprite: Some("atlas".into()), sprite_duration: Some(9.0), ..default() };
    let mut ship = UnitDef::new("ship", "craft");
    ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("gun"), node: String::new(), arc: None }];
    let db = ContentBuilder::default().profile(sta_content::Profile::Sta1Classic).weapon(gun).unit(ship).build().unwrap();
    let source = ScriptedSource::from_json5("{units: [{id: 1, def: \"ship\", hull: 1, rails: [{at: 0, pos: {x: 0, y: 0, z: 0}}]}]}", &db).unwrap();
    app.insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0))).insert_resource(ContentRes(Arc::new(db)));
    crate::render::sprites::build_pace(&mut app);
    let image = app.world_mut().resource_mut::<Assets<Image>>().add(Image::default());
    let quad = app.world_mut().resource_mut::<Assets<Mesh>>().add(cluster_quad());
    let nodes = vec![ClusterNode { sprite: "atlas".into(), offset: Vec3::ZERO, size: Vec2::ONE, colour: Vec3::ONE, animation: None, billboard: true, texture: Some(image) }];
    let fireball = StockExplosion {
        unit: EntityId(1), born: 0.0, radius: 30.0, explosion: explosion("a", Some(5.0), None, None, None), wave: None,
        ring_made: false, axis: Vec3::Y, visuals: true, follow: None,
    };
    let root = app.world_mut().spawn((fireball, Transform::IDENTITY)).id();
    app.world_mut().run_system_once(move |mut cmds: Commands, mut mats: ResMut<Assets<StockShotMaterial>>| spawn_cluster(&mut cmds, root, &nodes, &ClusterQuads::both(quad.clone()), &mut mats)).unwrap();
    let shown = |app: &mut App| *app.world_mut().query_filtered::<&Visibility, With<ExplosionSprite>>().single(app.world()).unwrap();
    step(&mut app);
    assert_eq!(app.world().resource::<SpriteTables>().0.animation("flip4").unwrap().length, 9.0, "what lights and shots play at");
    assert_eq!(shown(&mut app), Visibility::Inherited);
    for _ in 0..TICK_HZ + 2 {
        step(&mut app);
    }
    assert_eq!(shown(&mut app), Visibility::Hidden, "the written second is over");
}

/// Every mesh the explosion module hands to the stock shot material carries the attributes its fragment stage reads
/// (#1418: a ring and a cluster quad without a vertex colour made the pipeline fail validation and ended the game).
#[test]
fn every_explosion_mesh_carries_the_attributes_the_material_reads() {
    use crate::render::fx::stock_shots::missing_attributes;
    let meshes: Vec<(String, Mesh)> = [1u32, 6, 16].into_iter().map(|rays| (format!("ring of {rays} rays"), ring_mesh(rays)))
        .chain([1u32, 7].map(|rays| (format!("arc of {rays} rays"), wave_mesh(&ShockwaveDef { class: "shockwavecannon".into(), rays: Some(rays), ..ShockwaveDef::default() }))))
        .chain([("omega ring".to_owned(), omega_mesh(4, 10.0, 1.0, 30.0)), ("cluster quad".to_owned(), cluster_quad())]).collect();
    for (name, mesh) in &meshes {
        assert!(missing_attributes(mesh).is_empty(), "{name} lacks {:?}", missing_attributes(mesh));
        // The colour is white, one per vertex: the look is unchanged.
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(colours)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else { panic!("{name}: colour is not four floats") };
        assert_eq!(colours.len(), mesh.count_vertices(), "{name}");
        assert!(colours.iter().all(|c| *c == [1.0; 4]), "{name}");
    }
    // The check itself catches the defect: the plain unit quad has no colour.
    assert_eq!(missing_attributes(&crate::render::sprites::unit_quad()), ["colour"]);
}

/// With `STA64_GPU_TESTS=1` and a hardware adapter: one stock explosion ring and one cluster quad drawn through the real
/// pipeline: the frame is rendered with no render error (a validation error ends the app) and the effect changes it.
/// Prints SKIP and passes otherwise; never run by default, in CI or on a user's display.
#[test]
fn gpu_a_stock_explosion_draws_through_the_real_pipeline_without_a_render_error() {
    use bevy::asset::RenderAssetUsages;
    use bevy::camera::RenderTarget;
    use bevy::render::RenderPlugin;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    use bevy::window::ExitCondition;
    use std::sync::{Arc, Mutex};

    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 to draw the explosion through the real pipeline");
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
    if let Some(info) = app.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>()
        && crate::shared::adapter::is_software_adapter(info.device_type, &info.name)
    {
        eprintln!("SKIP: only a software adapter is available ({})", info.name);
        return;
    }
    app.add_plugins(crate::render::fx::stock_shots::StockShotsMaterialPlugin).insert_resource(ClearColor(Color::BLACK));
    let sheet = Image::new(Extent3d { width: 2, height: 2, depth_or_array_layers: 1 }, TextureDimension::D2, vec![255u8; 16], TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    let texture = app.world_mut().resource_mut::<Assets<Image>>().add(sheet);
    let params = ShotParams { rect: Vec4::new(0.0, 0.0, 1.0, 1.0), flags: Vec4::ZERO, tint: Vec4::ONE };
    let (quad, ring) = app.world_mut().resource_scope(|_, mut meshes: Mut<Assets<Mesh>>| (meshes.add(cluster_quad()), meshes.add(ring_mesh(6))));
    let material = app.world_mut().resource_mut::<Assets<StockShotMaterial>>().add(StockShotMaterial { params, texture });
    let mut target = Image::new_target_texture(64, 64, TextureFormat::Rgba8UnormSrgb, None);
    target.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(target);
    app.world_mut().spawn((Camera3d::default(), RenderTarget::from(target.clone()), Msaa::Off, Transform::from_xyz(0.0, 0.0, 12.0).looking_at(Vec3::ZERO, Vec3::Y)));
    app.world_mut().spawn((Mesh3d(quad), MeshMaterial3d(material.clone()), Transform::from_scale(Vec3::splat(4.0))));
    app.world_mut().spawn((Mesh3d(ring), MeshMaterial3d(material), Transform::from_xyz(0.0, 0.0, 0.0).with_scale(Vec3::splat(1.5)), bevy::camera::visibility::NoFrustumCulling));
    app.finish();
    app.cleanup();
    // As in the cap test, let the render world extract the meshes and prepare
    // their materials before requesting the single screenshot.
    for _ in 0..60 {
        app.update();
        assert!(app.world().resource::<Messages<AppExit>>().is_empty(), "a render error ended the app");
    }
    let frames = Arc::new(Mutex::new(Vec::<Image>::new()));
    let out = Arc::clone(&frames);
    app.world_mut().spawn(Screenshot::image(target)).observe(move |shot: On<ScreenshotCaptured>| out.lock().unwrap().push(shot.image.clone()));
    for _ in 0..60 {
        app.update();
        assert!(app.world().resource::<Messages<AppExit>>().is_empty(), "a render error ended the app");
        if !frames.lock().unwrap().is_empty() {
            break;
        }
    }
    let frame = frames.lock().unwrap().first().cloned().expect("no capture").try_into_dynamic().unwrap().to_rgba8();
    assert!(frame.pixels().any(|p| p.0[0] > 8 || p.0[1] > 8 || p.0[2] > 8), "the explosion changed the frame");
}

/// #1418 reproduced as tests: the guard runs in the explosion drawing scene, and the two meshes of the defect, the
/// cluster's plain unit quad and a ring without its colour, fail it.
#[cfg(debug_assertions)]
mod defect {
    use super::*;

    fn cluster_scene(quad: Mesh) -> App {
        let mut app = drawing_app();
        let image = app.world_mut().resource_mut::<Assets<Image>>().add(Image::default());
        let quad = app.world_mut().resource_mut::<Assets<Mesh>>().add(quad);
        let nodes = vec![ClusterNode { sprite: "atlas".into(), offset: Vec3::ZERO, size: Vec2::ONE, colour: Vec3::ONE, animation: None, billboard: false, texture: Some(image) }];
        let root = app.world_mut().spawn(Transform::IDENTITY).id();
        app.world_mut().run_system_once(move |mut cmds: Commands, mut mats: ResMut<Assets<StockShotMaterial>>| spawn_cluster(&mut cmds, root, &nodes, &ClusterQuads::both(quad.clone()), &mut mats)).unwrap();
        app
    }

    #[test]
    fn the_real_cluster_quad_passes_the_guard() {
        cluster_scene(cluster_quad()).update();
    }

    #[test]
    #[should_panic(expected = "lacks")]
    fn a_cluster_quad_without_the_colour_fails_the_explosion_scene() {
        cluster_scene(crate::render::sprites::unit_quad()).update();
    }

    #[test]
    #[should_panic(expected = "lacks")]
    fn a_ring_without_the_colour_fails_the_explosion_scene() {
        let mut app = drawing_app();
        let mut ring = ring_mesh(6);
        ring.remove_attribute(Mesh::ATTRIBUTE_COLOR);
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(ring);
        let image = app.world_mut().resource_mut::<Assets<Image>>().add(Image::default());
        let material = app.world_mut().resource_mut::<Assets<StockShotMaterial>>().add(StockShotMaterial { params: ShotParams::default(), texture: image });
        app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(material), Visibility::Inherited));
        app.update();
    }
}

// ---------------------------------------------------------------------------------------------
// Self-destruct (#1476)
// ---------------------------------------------------------------------------------------------

/// A ship whose only special is a self-destruct of radius 60, with a `fireball` and a `selfDestruct` definition.
fn destruct_content(self_destruct: Option<&str>) -> (sta_content::ContentDb, sta_content::UnitDef) {
    let mut weapon = WeaponDef::new("t_destruct", "selfdestruct", WeaponKind::Projectile);
    weapon.a2_special = Some(sta_content::A2SpecialDef {
        target: sta_content::A2Target::Immediate,
        effect: sta_content::A2Effect::SelfDestruct(fx(60.0)),
        duration: 1,
        flight: 0,
        max_targets: 1,
        hit_condition: 0,
        projectile: false,
    });
    let mut ship = UnitDef::new("t_ship", "cruiser");
    ship.fx.explosion = Some("boom_ship".into());
    ship.stats.self_destruct = self_destruct.map(Into::into);
    ship.hardpoints.push(sta_content::Hardpoint { weapon: sta_content::DefRef::new("t_destruct"), node: String::new(), arc: None });
    let table = ExplosionTable::from_parts([explosion("boom_ship", Some(1.0), Some("ring"), None, None), explosion("boom_self", Some(2.0), Some("ring"), None, None)], [wave("ring")], ChunkCfg::default());
    let db = ContentBuilder::default().weapon(weapon).unit(ship).build().unwrap().with_explosions(table);
    let def = db.unit(db.key("t_ship").unwrap()).unwrap().clone();
    (db, def)
}

#[test]
fn a_unit_that_removed_itself_while_counting_down_self_destructed_with_its_launchers_radius() {
    let (db, def) = destruct_content(Some("boom_self"));
    let me = EntityId(7);
    let mut view = sta_sim::WorldView::default();
    assert_eq!(self_destruct_radius(&db, &view, &def, me, Some(me)), None, "not counting down");
    view.a1_specials.active.push((me, 0));
    assert_eq!(self_destruct_radius(&db, &view, &def, me, Some(me)), Some(60.0));
    assert_eq!(self_destruct_radius(&db, &view, &def, me, Some(EntityId(8))), None, "killed by another while counting down");
    assert_eq!(self_destruct_radius(&db, &view, &def, me, None), None);
}

/// An explosion that is a shockwave itself is its ring at once, at the unit's place and radius, with no fireball; a
/// fireball that names one waits for its delay. The match's end takes both.
#[test]
fn an_explosion_that_is_a_shockwave_itself_is_its_ring_from_the_start() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).insert_resource(AnimClock::default()).init_resource::<ExplosionQueue>();
    app.add_systems(Update, spawn_explosions);
    let own = ExplosionDef { class: "shockwavexplode".into(), ..explosion("ring", None, None, Some(9.0), Some(900.0)) };
    app.world_mut().resource_mut::<ExplosionQueue>().0.extend([
        request_for(1, 0.0, Vec3::X, own, Some(wave("ring"))),
        request_for(2, 0.0, Vec3::X, explosion("boom", None, Some("ring"), Some(9.0), None), Some(wave("ring"))),
    ]);
    app.update();
    let world = app.world_mut();
    let rings: Vec<_> = world.query_filtered::<(&StockRing, &Transform), With<MatchEntity>>().iter(world).map(|(r, t)| (r.unit, r.radius, t.translation)).collect();
    assert_eq!(rings, [(EntityId(1), 30.0, Vec3::new(5.0, 6.0, 7.0))]);
    let fireballs: Vec<_> = world.query_filtered::<&StockExplosion, With<MatchEntity>>().iter(world).map(|x| x.unit).collect();
    assert_eq!(fireballs, [EntityId(2)]);
}

/// A mine array and a freighter with latinum aboard go with their `selfDestruct` explosion, sized by the mine's radius
/// and by the load; any other death without a countdown is no such explosion.
#[test]
fn a_mine_and_a_latinum_load_go_with_the_self_destruct_explosion() {
    let (db, mut def) = destruct_content(Some("boom_self"));
    let me = EntityId(7);
    let mut view = sta_sim::WorldView::default();
    let hold = |resource| sta_sim::economy::view::CargoView { entity: me, amount: fx(50.0), capacity: fx(100.0), resource: Some(resource), carried: Some(resource), crew: false };
    let radius = |view: &sta_sim::WorldView, def: &UnitDef, cause| self_explosion_radius(&db, view, def, me, None, cause);
    let detonated = Removal::Detonated { at: sta_sim::Vec3::ZERO, radius: fx(35.0) };
    assert_eq!(radius(&view, &def, detonated), Some(35.0));
    view.mission_cargo.holds = vec![hold(1)];
    assert_eq!(radius(&view, &def, Removal::Exploded), None, "a class without the latinum rule");
    def.latinum_freighter = Some(sta_content::LatinumFreighter { explosion_units: fx(0.5), speed_fraction: fx(1.0), stop_resumes_mining: false });
    assert_eq!(radius(&view, &def, Removal::Exploded), Some(25.0));
    view.mission_cargo.holds = vec![hold(0)];
    assert_eq!(radius(&view, &def, Removal::Exploded), None, "another load");
}

/// A death explosion takes the class radius in the Armada II family, the drawn size elsewhere and for a class without one.
#[test]
fn a_death_explosion_is_sized_by_the_class_radius() {
    use sta_content::Profile;
    for (profile, class_radius, expected) in [
        (Profile::Sta2Classic, 30, 30.0),
        (Profile::Fo3, 30, 30.0),
        (Profile::FleetOps4, 30, 30.0),
        (Profile::Fo4, 30, 30.0),
        (Profile::Fo4, 0, 44.0),
        (Profile::Sta1Classic, 30, 44.0),
        (Profile::Native, 30, 44.0),
    ] {
        let mut ship = UnitDef::new("t_ship", "cruiser");
        ship.build_radius = sta_sim::Fixed::from_int(class_radius);
        let db = ContentBuilder::default().profile(profile).unit(ship).build().unwrap();
        assert_eq!(death_radius(&db, db.key("t_ship").unwrap(), 44.0), expected, "{profile:?} {class_radius}");
    }
}

#[test]
fn a_self_destruct_explodes_with_its_own_definition_and_radius_else_the_fireball() {
    let (db, _) = destruct_content(Some("boom_self"));
    let key = db.key("t_ship").unwrap();
    let r = self_destruct_request(&db, key, EntityId(7), Vec3::ZERO, Vec3::Z, 60.0, 0.0).unwrap();
    assert_eq!((r.explosion.name.as_str(), r.radius), ("boom_self", 60.0));
    // Its ring ends at the self-destruct's radius times `radiusFactor` (4): the outer edge (2 x rate 10 x t) reaches 240 at 12 s.
    let wave = r.wave.unwrap();
    assert!(ring_state(&wave, r.radius, 11.9).is_some() && ring_state(&wave, r.radius, 12.1).is_none());
    let ordinary = request(&db, key, EntityId(7), Vec3::ZERO, Vec3::Z, 20.0, 0.0).unwrap();
    assert_eq!(ordinary.explosion.name, "boom_ship", "an ordinary death keeps the fireball");
    let (bare, _) = destruct_content(None);
    let r = self_destruct_request(&bare, bare.key("t_ship").unwrap(), EntityId(7), Vec3::ZERO, Vec3::Z, 60.0, 0.0).unwrap();
    assert_eq!((r.explosion.name.as_str(), r.radius), ("boom_ship", 60.0), "no selfDestruct definition: the fireball");
}

#[test]
fn overlapping_destruction_stages_expire_independently_of_the_hull_size() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).insert_resource(AnimClock::default()).init_resource::<ExplosionQueue>();
    app.add_systems(Update, (spawn_explosions, update_explosions).chain());
    for (unit, radius, seconds) in [(1, 10., 0.3), (2, 80., 1.4), (3, 200., 0.7), (3, 200., 2.5)] {
        let mut request = request_for(unit, 0., Vec3::X, explosion("stage", Some(seconds), None, None, None), None);
        request.radius = radius;
        app.world_mut().resource_mut::<ExplosionQueue>().0.push(request);
    }
    app.update();
    for (ticks, expected) in [(15, vec![2, 3, 3]), (15, vec![2, 3]), (30, vec![3]), (30, vec![])] {
        for _ in 0..ticks { step(&mut app); }
        let mut live = app.world_mut().query::<&StockExplosion>().iter(app.world()).map(|x| x.unit.0).collect::<Vec<_>>();
        live.sort_unstable();
        assert_eq!(live, expected);
    }
}
