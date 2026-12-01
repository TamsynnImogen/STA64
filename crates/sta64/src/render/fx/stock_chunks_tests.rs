//! Tests of the Stock look's hull pieces (#1433). Hulls, content and the chunk keys are authored here; time is stepped
//! by hand (one sim tick a frame), never read from the clock of the machine.
use super::*;
use crate::app::configure_sets;
use crate::sim_link::{SimLink, SimLinkPlugin};
use bevy::time::TimeUpdateStrategy;
use sta_content::{ContentBuilder, ExplosionTable, Fixed, Profile, UnitDef};
use sta_sim::PlayerId;
use sta_sim::command::LocalRouter;
use sta_sim::fake::ScriptedSource;
use std::sync::Arc;
use std::time::Duration;

fn fx(v: f64) -> Fixed {
    Fixed::from_f64(v)
}

/// A flat grid of `n` by `n` squares of side `cell` in the part's xz plane, two triangles each.
fn grid(n: usize, cell: f32) -> Vec<HullTriangle> {
    let p = |x: usize, z: usize| [x as f32 * cell, 0.0, z as f32 * cell];
    let uv = |x: usize, z: usize| [x as f32 / n as f32, z as f32 / n as f32];
    let mut out = Vec::new();
    for z in 0..n {
        for x in 0..n {
            for [a, b, c] in [[(x, z), (x + 1, z), (x, z + 1)], [(x + 1, z), (x + 1, z + 1), (x, z + 1)]] {
                out.push(HullTriangle { positions: [p(a.0, a.1), p(b.0, b.1), p(c.0, c.1)], normals: [[0.0, 1.0, 0.0]; 3], uvs: [uv(a.0, a.1), uv(b.0, b.1), uv(c.0, c.1)] });
            }
        }
    }
    out
}

fn cfg(max_velocity: f64) -> ChunkCfg {
    ChunkCfg { max_velocity: Some(fx(max_velocity)), lifetime_average: Some(fx(2.0)), lifetime_deviation: Some(fx(0.5)), max_angular_velocity: Some(fx(3.0)), size_factor: Some(fx(0.5)), ..Default::default() }
}

#[test]
fn the_settings_are_the_keys_and_else_the_executables_defaults() {
    let d = Settings::from_cfg(&ChunkCfg::default());
    assert_eq!((d.max_chunks, d.size_factor, d.lifetime_average, d.lifetime_deviation, d.max_angular_velocity, d.max_velocity), (DEFAULT_MAX_CHUNKS, DEFAULT_SIZE_FACTOR, DEFAULT_LIFETIME_AVERAGE, DEFAULT_LIFETIME_DEVIATION, DEFAULT_MAX_ANGULAR_VELOCITY, DEFAULT_MAX_VELOCITY));
    let set = Settings::from_cfg(&ChunkCfg { max_chunks: Some(7), size_factor: Some(fx(0.25)), lifetime_average: Some(fx(1.5)), lifetime_deviation: Some(fx(0.125)), max_angular_velocity: Some(fx(2.0)), max_velocity: Some(fx(30.0)), ..Default::default() });
    assert_eq!(set, Settings { max_chunks: 7, size_factor: 0.25, lifetime_average: 1.5, lifetime_deviation: 0.125, max_angular_velocity: 2.0, max_velocity: 30.0 });
    // Keys that are read and not applied change nothing.
    let unused = Settings::from_cfg(&ChunkCfg { density: Some(fx(9.0)), max_lifetime: Some(fx(9.0)), ..Default::default() });
    assert_eq!(unused, d);
}

#[test]
fn a_cut_takes_every_triangle_once_and_a_larger_size_factor_makes_fewer_patches() {
    let tris = grid(8, 10.0);
    let (fine, radius) = cut(&tris, 0.1);
    let (coarse, _) = cut(&tris, 0.6);
    for patches in [&fine, &coarse] {
        let mut all: Vec<usize> = patches.iter().flatten().copied().collect();
        all.sort_unstable();
        assert_eq!(all, (0..tris.len()).collect::<Vec<_>>(), "every triangle is in one patch");
    }
    assert!(radius > 0.0 && fine.len() > coarse.len() && coarse.len() > 1, "{} patches against {}", fine.len(), coarse.len());
    // Every member lies within the reach of its patch's first triangle.
    for patch in &coarse {
        let seed = centroid(&tris[patch[0]]);
        assert!(patch.iter().all(|&i| (centroid(&tris[i]) - seed).length() <= 0.6 * radius + 1e-3));
    }
    // A zero factor makes a piece of each triangle.
    assert_eq!(cut(&tris, 0.0).0.len(), tris.len());
}

#[test]
fn a_piece_is_a_patch_about_its_own_centre_with_every_attribute_the_material_reads() {
    let tris = grid(2, 10.0);
    let (mesh, centre) = piece_mesh(&tris, &[0, 1]);
    assert_eq!(mesh.asset_usage, RenderAssetUsages::RENDER_WORLD, "made for the renderer alone: nothing reads it after");
    for a in [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL, Mesh::ATTRIBUTE_UV_0] {
        assert!(mesh.contains_attribute(a.id), "{} is missing", a.name);
    }
    assert_eq!(mesh.count_vertices(), 6);
    let positions = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().to_vec();
    let mean = positions.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / positions.len() as f32;
    assert!(mean.length() < 10.0, "the vertices are about the patch's centre, not the part's");
    assert!(centre.length() > 0.0);
}

/// A scene of unit 5 (drawn, with one hull part at x 1000) and the events; `drawn` has the unit's entity in the table.
fn scene(events: &str, chunks: ChunkCfg, profile: Profile, look: Option<RenderProfile>, drawn: bool) -> App {
    scene_until(events, chunks, profile, look, drawn, "")
}

/// [`scene`] with `until` as the rest of unit 5's rail (its removal from the view, `", until: 8"`).
fn scene_until(events: &str, chunks: ChunkCfg, profile: Profile, look: Option<RenderProfile>, drawn: bool, until: &str) -> App {
    let db = ContentBuilder::default().profile(profile).unit(UnitDef::new("t_ship", "cruiser")).build().unwrap().with_explosions(ExplosionTable::from_parts(std::iter::empty(), std::iter::empty(), chunks));
    let text = format!(
        "{{ units: [
            {{ id: 1, def: \"t_ship\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
            {{ id: 5, def: \"t_ship\", owner: 1, hull: 800, rails: [{{ at: 0, pos: {{ x: 1000, y: 0, z: 0 }} }}]{until} }},
        ], events: [{events}] }}"
    );
    let src = ScriptedSource::from_json5(&text, &db).unwrap();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ as f64)))
        .add_plugins(SimLinkPlugin)
        .init_resource::<SimEntities>()
        .insert_resource(ContentRes(Arc::new(db)))
        .insert_resource(SimLink::new(Box::new(src), Box::new(LocalRouter::new()), PlayerId(0)));
    if let Some(p) = look {
        app.insert_resource(p);
    }
    app.add_plugins(StockHullPiecesPlugin);
    configure_sets(&mut app);
    let root = app.world_mut().spawn((Transform::default(), GlobalTransform::default())).id();
    let material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
    app.world_mut().spawn((HullPart::default(), HullTriangles(grid(8, 10.0).into()), GlobalTransform::from_translation(Vec3::new(1000.0, 0.0, 0.0)), MeshMaterial3d(material), ChildOf(root)));
    if drawn {
        app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(5), root);
    }
    app
}

fn destroyed(at: u32, by: &str) -> String {
    format!("{{ at: {at}, event: {{ Destroyed: {{ id: 5, by: {by} }} }} }},")
}

/// Every mesh made for the renderer alone, as the engine's extraction leaves it.
fn take_meshes(app: &mut App) {
    let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
    let ids: Vec<_> = meshes.iter().filter(|(_, m)| m.asset_usage == RenderAssetUsages::RENDER_WORLD && m.try_attribute_option(Mesh::ATTRIBUTE_POSITION.id).is_ok()).map(|(id, _)| id).collect();
    for id in ids {
        if let Some(mut m) = meshes.get_mut(id) {
            let _ = m.take_gpu_data();
        }
    }
}

fn pieces(app: &mut App) -> Vec<HullPiece> {
    app.world_mut().query::<&HullPiece>().iter(app.world()).cloned().collect()
}

/// The most pieces alive at once over `frames` frames, with the meshes taken after each.
fn most_pieces(app: &mut App, frames: u32) -> usize {
    let mut most = 0;
    for _ in 0..frames {
        app.update();
        most = most.max(pieces(app).len());
        take_meshes(app);
    }
    most
}

#[test]
fn a_unit_destroyed_by_another_throws_pieces_of_its_hull_by_the_keys_and_they_end_at_their_life() {
    let mut app = scene(&destroyed(5, "1"), cfg(50.0), Profile::Sta2Classic, Some(RenderProfile::Stock), true);
    let want = cut(&grid(8, 10.0), 0.5).0.len();
    let mut frames = 0;
    while pieces(&mut app).is_empty() && frames < 20 {
        app.update();
        frames += 1;
    }
    assert!((4..20).contains(&frames), "none before the removal's tick, then at once: {frames} frames");
    let made = pieces(&mut app);
    assert_eq!(made.len(), want, "one piece for each patch of the hull");
    for p in &made {
        assert!(p.velocity.length() <= 50.0 + 1e-3, "speed within the key: {}", p.velocity.length());
        assert!(p.spin.abs() <= 3.0 + 1e-6, "spin within the key");
        assert!((1.5..=2.5).contains(&p.life), "life {} within the key's average and deviation", p.life);
        assert!(p.origin.x >= 1000.0 - 1e-3 && p.origin.x <= 1080.0 + 1e-3 && p.origin.z >= -1e-3 && p.origin.z <= 80.0 + 1e-3, "cut from the part's place: {}", p.origin);
    }
    assert!(made.iter().any(|p| p.velocity.length() > 1.0), "they fly");
    // Their meshes were made for the renderer alone with every attribute the material reads (the guard's rule).
    {
        let mut q = app.world_mut().query_filtered::<&Mesh3d, With<HullPiece>>();
        let handles: Vec<_> = q.iter(app.world()).map(|m| m.0.clone()).collect();
        let meshes = app.world().resource::<Assets<Mesh>>();
        for h in handles {
            let m = meshes.get(&h).unwrap();
            assert_eq!(m.asset_usage, RenderAssetUsages::RENDER_WORLD);
            assert!([Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL, Mesh::ATTRIBUTE_UV_0].iter().all(|a| m.contains_attribute(a.id)));
        }
    }
    // The renderer takes the meshes; the pieces go on flying and end after their life (at most 2.5 s here).
    let mut moved = false;
    let before = pieces(&mut app)[0].origin;
    for _ in 0..90 {
        take_meshes(&mut app);
        app.update();
        let now: Vec<Vec3> = app.world_mut().query_filtered::<&Transform, With<HullPiece>>().iter(app.world()).map(|t| t.translation).collect();
        moved |= now.iter().any(|t| t.distance(before) > 1.0);
    }
    assert!(moved, "the pieces moved after their meshes were taken");
    assert!(pieces(&mut app).is_empty(), "every piece is gone after its life");
}

#[test]
fn a_removal_that_names_no_killer_or_of_a_unit_not_drawn_or_under_the_remaster_look_throws_none() {
    let stock = Some(RenderProfile::Stock);
    assert!(most_pieces(&mut scene(&destroyed(5, "1"), cfg(50.0), Profile::Sta2Classic, stock, true), 20) > 0, "the case that does throw");
    assert_eq!(most_pieces(&mut scene(&destroyed(5, "null"), cfg(50.0), Profile::Sta2Classic, stock, true), 20), 0, "no killer: a decommission or a scripted removal");
    assert_eq!(most_pieces(&mut scene(&destroyed(5, "1"), cfg(50.0), Profile::Sta2Classic, stock, false), 20), 0, "a unit the player cannot see has no drawn entity");
    assert_eq!(most_pieces(&mut scene(&destroyed(5, "1"), cfg(50.0), Profile::Sta2Classic, Some(RenderProfile::Refit), true), 20), 0, "the Remaster look keeps its own debris");
    assert_eq!(most_pieces(&mut scene(&destroyed(5, "1"), cfg(50.0), Profile::Sta2Classic, None, true), 20), 0, "no look chosen: nothing");
}

#[test]
fn over_the_cap_the_oldest_piece_is_freed_and_the_new_one_is_still_made() {
    let mut chunks = cfg(50.0);
    chunks.max_chunks = Some(3);
    assert!(cut(&grid(8, 10.0), 0.5).0.len() > 3);
    // Two removals of the same hull, seven ticks apart: never more than the cap alive, and after the second only its pieces.
    let mut app = scene(&(destroyed(5, "1") + &destroyed(12, "1")), chunks, Profile::Sta2Classic, Some(RenderProfile::Stock), true);
    let (mut most, mut first_born, mut last) = (0, None, Vec::new());
    for _ in 0..30 {
        app.update();
        let now = pieces(&mut app);
        most = most.max(now.len());
        if first_born.is_none() && !now.is_empty() {
            first_born = Some(now[0].born);
        }
        last = now;
    }
    assert_eq!(most, 3, "never over the cap, and it is reached");
    let first_born = first_born.unwrap();
    assert_eq!(last.len(), 3);
    assert!(last.iter().all(|p| p.born > first_born), "the oldest are gone, the newest are there: {:?}", last.iter().map(|p| p.born).collect::<Vec<_>>());
}

#[test]
fn a_hull_destroyed_again_takes_the_piece_meshes_made_the_first_time() {
    let mut app = scene(&(destroyed(5, "1") + &destroyed(40, "1")), cfg(50.0), Profile::Sta2Classic, Some(RenderProfile::Stock), true);
    let mut counts = Vec::new();
    for _ in 0..70 {
        app.update();
        counts.push((pieces(&mut app).len(), app.world().resource::<Assets<Mesh>>().len()));
    }
    let after_first = counts.iter().find(|c| c.0 > 0).unwrap().1;
    let second = counts.iter().rev().find(|c| c.0 > 0).unwrap();
    assert!(second.0 > 0 && second.1 == after_first, "the second death spawned pieces without new meshes: {counts:?}");
}

/// The real unit sync removes the unit's entity the frame it leaves the view: the pieces must be cut before that, so the
/// two systems stay in this order (a test that fails if they are ever reordered).
#[test]
fn the_pieces_are_cut_before_the_unit_sync_removes_the_unit() {
    use crate::app::GameSet;
    let mut app = scene_until(&destroyed(8, "1"), cfg(50.0), Profile::Sta2Classic, Some(RenderProfile::Stock), true, ", until: 8");
    app.init_resource::<crate::render::units::LocalPlayer>().add_systems(Update, crate::render::units::sync_units.in_set(GameSet::Interpolate));
    let most = most_pieces(&mut app, 20);
    assert!(most > 0, "pieces were cut although the sync removed the unit in the same frame");
    // The unit really did leave: its entity is gone from the table.
    assert!(app.world().resource::<SimEntities>().0.get(&EntityId(5)).is_none());
}

/// The reading for the other families is Armada II's (INTERIM, not read for them): the same pieces under each content
/// profile.
#[test]
fn the_mod_family_and_the_first_game_follow_the_same_reading_as_armada_two() {
    let count = |profile| most_pieces(&mut scene(&destroyed(5, "1"), cfg(50.0), profile, Some(RenderProfile::Stock), true), 20);
    let a2 = count(Profile::Sta2Classic);
    assert!(a2 > 0);
    for profile in [Profile::Fo3, Profile::Fo4, Profile::Sta1Classic] {
        assert_eq!(count(profile), a2, "{profile:?}");
    }
}
