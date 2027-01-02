//! Tests of the Stock look's hull pieces (#1433). Hulls, content and the chunk keys are authored here, compared against
//! the named constants, never against a game's values; time is stepped by hand (one sim tick a frame), never read from
//! the clock of the machine; the client's random numbers are seeded.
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

fn tri(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> HullTriangle {
    HullTriangle { positions: [a, b, c], normals: [[0.0, 1.0, 0.0]; 3], uvs: [[0.0; 2]; 3] }
}

/// A small triangle at `x` on the x axis.
fn speck(x: f32) -> HullTriangle {
    tri([x, 0.0, 0.0], [x + 0.1, 0.0, 0.0], [x, 0.0, 0.1])
}

fn cfg(max_velocity: f64) -> ChunkCfg {
    ChunkCfg { max_velocity: Some(fx(max_velocity)), lifetime_average: Some(fx(2.0)), lifetime_deviation: Some(fx(0.5)), max_angular_velocity: Some(fx(3.0)), size_factor: Some(fx(0.3)), ..Default::default() }
}

const A2: ChunkRules = ChunkRules::Armada2 { fo_gate: false };

#[test]
fn the_rules_follow_the_profile() {
    assert_eq!(ChunkRules::of(Profile::Sta2Classic), A2);
    assert_eq!(ChunkRules::of(Profile::Native), A2);
    assert_eq!(ChunkRules::of(Profile::Fo3), A2, "Fleet Operations 3.x does not read explosionChunks");
    assert_eq!(ChunkRules::of(Profile::FleetOps4), ChunkRules::Armada2 { fo_gate: true });
    assert_eq!(ChunkRules::of(Profile::Fo4), ChunkRules::Armada2 { fo_gate: true });
    assert_eq!(ChunkRules::of(Profile::Sta1Classic), ChunkRules::Armada1);
}

#[test]
fn each_game_reads_its_own_keys_and_else_its_executables_defaults() {
    let d = Settings::from_cfg(&ChunkCfg::default(), A2);
    assert_eq!((d.max_chunks, d.size_factor, d.lifetime_average, d.lifetime_deviation, d.max_angular_velocity, d.max_velocity), (DEFAULT_MAX_CHUNKS, DEFAULT_SIZE_FACTOR, DEFAULT_LIFETIME_AVERAGE, DEFAULT_LIFETIME_DEVIATION, DEFAULT_MAX_ANGULAR_VELOCITY, DEFAULT_MAX_VELOCITY));
    let all = ChunkCfg { max_chunks: Some(7), size_factor: Some(fx(0.25)), lifetime_average: Some(fx(1.5)), lifetime_deviation: Some(fx(0.125)), max_angular_velocity: Some(fx(2.0)), max_velocity: Some(fx(30.0)), density: Some(fx(0.5)), max_lifetime: Some(fx(6.0)) };
    let set = Settings::from_cfg(&all, A2);
    assert_eq!((set.max_chunks, set.size_factor, set.lifetime_average, set.lifetime_deviation, set.max_angular_velocity, set.max_velocity), (7, 0.25, 1.5, 0.125, 2.0, 30.0));
    // Armada II does not read the density and the maximum lifetime.
    assert_eq!(Settings::from_cfg(&ChunkCfg { density: Some(fx(9.0)), max_lifetime: Some(fx(9.0)), ..Default::default() }, A2), d);
    let a1 = Settings::from_cfg(&ChunkCfg::default(), ChunkRules::Armada1);
    assert_eq!((a1.max_chunks, a1.density, a1.max_lifetime, a1.max_angular_velocity, a1.max_velocity), (A1_DEFAULT_MAX_CHUNKS, A1_DEFAULT_DENSITY, A1_DEFAULT_MAX_LIFETIME, A1_DEFAULT_MAX_ANGULAR_VELOCITY, A1_DEFAULT_MAX_VELOCITY));
    let set = Settings::from_cfg(&all, ChunkRules::Armada1);
    assert_eq!((set.max_chunks, set.density, set.max_lifetime, set.max_angular_velocity, set.max_velocity), (7, 0.5, 6.0, 2.0, 30.0));
    // Armada I does not read the size factor and the lifetime average and deviation.
    assert_eq!(Settings::from_cfg(&ChunkCfg { size_factor: Some(fx(9.0)), lifetime_average: Some(fx(9.0)), lifetime_deviation: Some(fx(9.0)), ..Default::default() }, ChunkRules::Armada1), a1);
}

#[test]
fn a_cut_takes_every_face_once_differs_per_seed_and_a_larger_size_makes_fewer_pieces() {
    let tris = grid(8, 10.0);
    let count = |size: f32| -> usize { (0..20).map(|s| cut(&tris, size, &mut PieceRng::new(s)).len()).sum() };
    for seed in 0..5 {
        let pieces = cut(&tris, 20.0, &mut PieceRng::new(seed));
        let mut all: Vec<usize> = pieces.iter().flatten().copied().collect();
        all.sort_unstable();
        assert_eq!(all, (0..tris.len()).collect::<Vec<_>>(), "every face is in exactly one piece");
    }
    let shapes: std::collections::BTreeSet<Vec<Vec<usize>>> = (0..5).map(|s| cut(&tris, 20.0, &mut PieceRng::new(s))).collect();
    assert!(shapes.len() > 1, "the cut is random per death");
    assert!(count(5.0) > count(20.0) && count(20.0) > count(60.0), "{} {} {}", count(5.0), count(20.0), count(60.0));
    // A size of zero takes nothing in: one face a piece; a size past the hull, one piece.
    assert_eq!(cut(&tris, 0.0, &mut PieceRng::new(1)).len(), tris.len());
    assert_eq!(cut(&tris, 1000.0, &mut PieceRng::new(1)).len(), 1);
}

#[test]
fn a_face_joins_by_any_vertex_strictly_within_the_size_not_by_its_centre() {
    // Face 1 has one vertex 0.5 from face 0's corner and its centre far away.
    let tris = [tri([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]), tri([0.5, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 0.0, 1.0])];
    for seed in 0..8 {
        assert_eq!(cut(&tris, 1.0, &mut PieceRng::new(seed)).len(), 1, "joined by the near vertex");
        assert_eq!(cut(&tris, 0.4, &mut PieceRng::new(seed)).len(), 2);
    }
    // Strictly within: a vertex exactly at the size stays out.
    assert_eq!(cut_with(&tris, 0.5, |_| 0).len(), 2);
}

#[test]
fn the_reference_point_is_the_face_at_the_picked_index_of_the_whole_list() {
    // Faces at x 0, 50, 100 and 0.5; a size of 1 joins only the first and the last.
    let tris = [speck(0.0), speck(50.0), speck(100.0), speck(0.5)];
    // Pick index 1 (face 1), leaving [0, 3, 2]; then index 1 again: face 3, but the reference is face 1's corner (the
    // original's quirk), so face 0 does not join it.
    assert_eq!(cut_with(&tris, 1.0, |_| 1), vec![vec![1], vec![3], vec![2], vec![0]]);
    // Picked first, face 0 is its own reference and takes face 3.
    assert_eq!(cut_with(&tris, 1.0, |_| 0)[0], vec![0, 3]);
}

#[test]
fn armada_one_makes_pieces_by_a_running_density_sum() {
    assert_eq!(a1_counts(4, 0.5), [0, 0, 1, 0], "0.5, 1.0 (not above one), 1.5, 1.0");
    assert_eq!(a1_counts(10, 1.0).iter().sum::<u32>(), 9, "a density of one skips the first face");
    assert_eq!(a1_counts(10, 2.0), [1, 2, 2, 2, 2, 2, 2, 2, 2, 2], "several pieces of one face");
    assert_eq!(a1_counts(3, 0.0), [0, 0, 0]);
    assert!(a1_counts(5, 1.0e6).iter().all(|&n| n == A1_PIECES_PER_FACE_MAX));
}

#[test]
fn a_piece_is_its_faces_about_the_centre_of_their_distinct_vertices_with_every_attribute_the_material_reads() {
    let tris = grid(2, 10.0);
    let (mesh, centre, radius) = piece_mesh(&tris, &[0, 1]);
    assert_eq!(mesh.asset_usage, RenderAssetUsages::RENDER_WORLD, "made for the renderer alone: nothing reads it after");
    for a in [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL, Mesh::ATTRIBUTE_UV_0] {
        assert!(mesh.contains_attribute(a.id), "{} is missing", a.name);
    }
    assert_eq!(mesh.count_vertices(), 6);
    // The two faces make one square of four distinct corners: its centre, not the mean of the six corners.
    assert!((centre - Vec3::new(5.0, 0.0, 5.0)).length() < 1e-4, "{centre}");
    assert!((radius - 50f32.sqrt()).abs() < 1e-4);
}

#[test]
fn armada_two_flight_follows_the_keys_and_the_large_model_and_piece_rules() {
    let s = Settings::from_cfg(&cfg(50.0), A2);
    let mut rng = PieceRng::new(3);
    let small: Vec<Motion> = (0..400).map(|_| motion_a2(&mut rng, &s, LARGE_RADIUS, 1.0)).collect();
    assert!(small.iter().all(|m| m.velocity.length() <= 50.0 + 1e-3));
    assert!(small.iter().all(|m| (1.5..=2.5).contains(&m.life)), "life within the average and deviation");
    assert!(small.iter().all(|m| m.spin.abs().max_element() <= 3.0 + 1e-5), "spin within the key on each axis");
    // Per-axis rates: the spin vectors point every way and some are longer than the key (no single random axis).
    assert!(small.iter().any(|m| m.spin.length() > 3.0 + 1e-3));
    assert!(small.iter().any(|m| m.velocity.y > 40.0) && small.iter().any(|m| m.velocity.y < -40.0), "directions on the whole sphere");
    // A model four times the large radius throws up to twice as fast; a piece four times it spins a quarter as fast.
    let large: Vec<Motion> = (0..400).map(|_| motion_a2(&mut rng, &s, 4.0 * LARGE_RADIUS, 4.0 * LARGE_RADIUS)).collect();
    assert!(large.iter().all(|m| m.velocity.length() <= 100.0 + 1e-3) && large.iter().any(|m| m.velocity.length() > 50.0));
    assert!(large.iter().all(|m| m.spin.abs().max_element() <= 0.75 + 1e-5));
}

#[test]
fn armada_one_flight_follows_its_keys() {
    let s = Settings::from_cfg(&ChunkCfg { max_velocity: Some(fx(40.0)), max_angular_velocity: Some(fx(2.0)), max_lifetime: Some(fx(5.0)), ..Default::default() }, ChunkRules::Armada1);
    let mut rng = PieceRng::new(9);
    let all: Vec<Motion> = (0..400).map(|_| motion_a1(&mut rng, &s)).collect();
    assert!(all.iter().all(|m| (0.0..=5.0).contains(&m.life)));
    assert!(all.iter().any(|m| m.life < 1.0) && all.iter().any(|m| m.life > 4.0), "uniform from zero");
    assert!(all.iter().all(|m| m.velocity.length() <= 40.0 + 1e-3));
    assert!(all.iter().all(|m| m.spin.abs().max_element() <= 2.0 + 1e-5));
}

/// An authored scene: unit 5 (owner 1, at x 1000) is removed by `events`; it has the given hull parts when `drawn`.
struct Scene {
    events: String,
    chunks: ChunkCfg,
    profile: Profile,
    look: Option<RenderProfile>,
    drawn: bool,
    until: &'static str,
    patch: fn(&mut UnitDef),
    /// Each part's triangles and translation.
    parts: Vec<(Vec<HullTriangle>, Vec3)>,
}

impl Scene {
    fn new(events: String) -> Scene {
        Scene { events, chunks: cfg(50.0), profile: Profile::Sta2Classic, look: Some(RenderProfile::Stock), drawn: true, until: "", patch: |_| {}, parts: vec![(grid(8, 10.0), Vec3::new(1000.0, 0.0, 0.0))] }
    }

    fn build(self) -> App {
        let mut def = UnitDef::new("t_ship", "cruiser");
        (self.patch)(&mut def);
        let db = ContentBuilder::default().profile(self.profile).unit(def).build().unwrap().with_explosions(ExplosionTable::from_parts(std::iter::empty(), std::iter::empty(), self.chunks));
        let text = format!(
            "{{ units: [
                {{ id: 1, def: \"t_ship\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
                {{ id: 5, def: \"t_ship\", owner: 1, hull: 800, rails: [{{ at: 0, pos: {{ x: 1000, y: 0, z: 0 }} }}]{} }},
            ], events: [{}] }}",
            self.until, self.events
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
        if let Some(p) = self.look {
            app.insert_resource(p);
        }
        app.add_plugins(StockHullPiecesPlugin);
        configure_sets(&mut app);
        let root = app.world_mut().spawn((Transform::default(), GlobalTransform::default())).id();
        let material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
        for (tris, at) in self.parts {
            app.world_mut().spawn((HullPart::default(), HullTriangles(tris.into()), GlobalTransform::from_translation(at), MeshMaterial3d(material.clone()), ChildOf(root)));
        }
        if self.drawn {
            app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(5), root);
        }
        app
    }
}

fn destroyed(at: u32, cause: &str) -> String {
    format!("{{ at: {at}, event: {{ Destroyed: {{ id: 5, by: 1, cause: \"{cause}\" }} }} }},")
}

fn exploded(at: u32) -> String {
    destroyed(at, "Exploded")
}

/// A model under construction that is taken away leaves only the faces revealed so far, and its private mesh goes.
#[test]
fn a_construction_effect_breaks_up_into_its_revealed_faces() {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let mut app = Scene::new(String::new()).build();
    app.update();
    let world = app.world_mut();
    let partial = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 1.0, 0.0], [0.0, 1.0, 0.0]])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 4])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2]));
    let partial = world.resource_mut::<Assets<Mesh>>().add(partial);
    let material = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
    let root = world.spawn(Transform::default()).id();
    let source = Arc::new(crate::render::construction::ConstructionSource { stage_indices: vec![], stage_edges: vec![], stage_segments: vec![], faces: None });
    world.spawn((
        HullPart::default(),
        HullTriangles(grid(8, 10.0).into()),
        ConstructionPart { owner: root, original: Handle::default(), partial: partial.clone(), source, completed: 1, build_seconds: None },
        GlobalTransform::default(),
        MeshMaterial3d(material),
        ChildOf(root),
    ));
    world.run_system_once(move |mut cmds: Commands, mut shatter: Shatter| shatter.shatter(&mut cmds, root)).unwrap();
    world.flush();
    assert_eq!((pieces(&mut app).len(), faces(&mut app)), (1, 1));
    assert!(app.world().resource::<Assets<Mesh>>().get(&partial).is_none());
}

/// The pieces are cut out by the picture's alpha exactly where the ship was: a part the hull look draws whole although
/// its material would cut it (a bump-flagged mesh in the games that never cut one, a part drawn with relief) is whole in
/// the pieces too, in an explosion and when a model breaks up.
#[test]
fn the_pieces_of_a_cut_out_part_are_cut_where_the_hull_was() {
    use bevy::ecs::system::RunSystemOnce;
    let flagged = HullPart { bump_flag: true, ..default() };
    let relief = HullPart { bump_flag: true, mapped_bump: true, ..default() };
    for (case, part, never_cut, cut) in [
        ("a plain part", HullPart::default(), true, true),
        ("a bump-flagged mesh where the game never cuts one", flagged, true, false),
        ("a bump-flagged mesh without relief elsewhere", flagged, false, true),
        ("a part drawn with relief", relief, false, false),
    ] {
        for explosion in [true, false] {
            let mut app = Scene::new(if explosion { exploded(5) } else { String::new() }).build();
            let mut view = HullView::default();
            view.set_stock(true);
            view.set_bump_uncut(never_cut);
            let world = app.world_mut();
            world.insert_resource(view.clone());
            let own = StandardMaterial { alpha_mode: AlphaMode::Mask(0.5), normal_map_texture: part.mapped_bump.then(Handle::default), ..default() };
            assert_eq!(crate::render::hulls::hull_material(&own, &part, &view).params.cut.x > 0.5, cut, "{case}: on the ship");
            let own = world.resource_mut::<Assets<StandardMaterial>>().add(own);
            let (entity, root) = world.query_filtered::<(Entity, &ChildOf), With<HullPart>>().single(world).map(|(e, c)| (e, c.parent())).unwrap();
            world.entity_mut(entity).insert((part, MeshMaterial3d(own.clone())));
            if explosion {
                run_until_pieces(&mut app);
            } else {
                app.world_mut().run_system_once(move |mut cmds: Commands, mut shatter: Shatter| shatter.shatter(&mut cmds, root)).unwrap();
            }
            let world = app.world_mut();
            let thrown: Vec<_> = world.query_filtered::<&MeshMaterial3d<StandardMaterial>, With<HullPiece>>().iter(world).map(|m| m.0.clone()).collect();
            assert!(!thrown.is_empty(), "{case}");
            let materials = world.resource::<Assets<StandardMaterial>>();
            for piece in thrown {
                assert_eq!(matches!(materials.get(&piece).unwrap().alpha_mode, AlphaMode::Mask(_)), cut, "{case}: in the pieces");
                assert_eq!(piece == own, cut, "{case}: the part's own material serves where nothing differs");
            }
            assert!(matches!(materials.get(&own).unwrap().alpha_mode, AlphaMode::Mask(_)), "{case}: the shared material is left as it is");
        }
    }
}

/// A hull that is hidden (a unit being recycled) and one still under construction throw no pieces of the whole model.
#[test]
fn a_hidden_or_unfinished_hull_throws_none() {
    for case in ["plain", "hidden", "unfinished"] {
        let mut app = Scene::new(exploded(5)).build();
        let part = app.world_mut().query_filtered::<Entity, With<HullPart>>().single(app.world()).unwrap();
        match case {
            "hidden" => {
                app.world_mut().entity_mut(part).insert(InheritedVisibility::HIDDEN);
            }
            "unfinished" => {
                let source = Arc::new(crate::render::construction::ConstructionSource { stage_indices: vec![], stage_edges: vec![], stage_segments: vec![], faces: None });
                app.world_mut().entity_mut(part).insert(ConstructionPart { owner: part, original: Handle::default(), partial: Handle::default(), source, completed: 1, build_seconds: None });
            }
            _ => {}
        }
        assert_eq!(most_pieces(&mut app, 20) > 0, case == "plain", "{case}");
    }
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

/// The faces of the live pieces, from their meshes (before the renderer takes them).
fn faces(app: &mut App) -> usize {
    let mut q = app.world_mut().query_filtered::<&Mesh3d, With<HullPiece>>();
    let handles: Vec<_> = q.iter(app.world()).map(|m| m.0.clone()).collect();
    let meshes = app.world().resource::<Assets<Mesh>>();
    handles.iter().map(|h| meshes.get(h).unwrap().count_vertices() / 3).sum()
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

fn run_until_pieces(app: &mut App) -> u32 {
    let mut frames = 0;
    while pieces(app).is_empty() && frames < 20 {
        app.update();
        frames += 1;
    }
    frames
}

#[test]
fn a_unit_that_explodes_where_the_player_sees_it_throws_pieces_of_its_hull_by_the_keys_and_they_end_at_their_life() {
    let mut app = Scene::new(exploded(5)).build();
    let frames = run_until_pieces(&mut app);
    assert!((4..20).contains(&frames), "none before the removal's tick, then at once: {frames} frames");
    let made = pieces(&mut app);
    assert!(made.len() > 1, "{} pieces", made.len());
    assert_eq!(faces(&mut app), 128, "every face of the hull, each in one piece");
    for p in &made {
        assert!(p.velocity.length() <= 50.0 + 1e-3, "speed within the key: {}", p.velocity.length());
        assert!(p.spin.abs().max_element() <= 3.0 + 1e-5, "spin within the key");
        assert!((1.5..=2.5).contains(&p.life), "life {} within the key's average and deviation", p.life);
        assert!(p.origin.x >= 1000.0 - 1e-3 && p.origin.x <= 1080.0 + 1e-3 && p.origin.z >= -1e-3 && p.origin.z <= 80.0 + 1e-3, "cut from the part's place: {}", p.origin);
    }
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
    assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 0, "their meshes went with them");
}

#[test]
fn a_removal_that_is_no_explosion_or_of_a_unit_not_seen_or_under_the_remaster_look_throws_none() {
    let count = |s: Scene| most_pieces(&mut s.build(), 20);
    assert!(count(Scene::new(exploded(5))) > 0, "the case that does throw");
    // There is no camera in this scene at all: being seen is the local player's view, not the screen.
    assert_eq!(count(Scene::new(destroyed(5, "Decommissioned"))), 0, "destroyed while being decommissioned");
    assert_eq!(count(Scene::new(destroyed(5, "Removed"))), 0, "a scripted removal");
    assert_eq!(count(Scene { drawn: false, ..Scene::new(exploded(5)) }), 0, "a unit the local player cannot see has no drawn entity");
    assert_eq!(count(Scene { look: Some(RenderProfile::Refit), ..Scene::new(exploded(5)) }), 0, "the Remaster look keeps its own debris");
    assert_eq!(count(Scene { look: None, ..Scene::new(exploded(5)) }), 0, "no look chosen: nothing");
    assert_eq!(count(Scene { patch: |d| d.hidden = true, ..Scene::new(exploded(5)) }), 0, "a hidden class");
}

#[test]
fn the_evolution_and_roots_class_key_switches_the_pieces_off_under_their_profiles_only() {
    let count = |profile, off: bool| {
        let patch: fn(&mut UnitDef) = if off { |d| d.fx.no_explosion_chunks = true } else { |_| {} };
        most_pieces(&mut Scene { profile, patch, ..Scene::new(exploded(5)) }.build(), 20)
    };
    for profile in [Profile::FleetOps4, Profile::Fo4] {
        assert!(count(profile, false) > 0, "{profile:?}");
        assert_eq!(count(profile, true), 0, "{profile:?}");
    }
    assert!(count(Profile::Sta2Classic, true) > 0, "stock Armada II does not read the key");
    assert!(count(Profile::Fo3, true) > 0, "Fleet Operations 3.x does not read the key");
}

#[test]
fn the_size_is_the_whole_models_radius_for_every_part() {
    // A small part next to a far one: the model's radius is large, so the small part, cut with that size, is one piece.
    let small = grid(4, 1.0);
    let alone = Scene { chunks: ChunkCfg { size_factor: Some(fx(0.3)), ..cfg(50.0) }, parts: vec![(small.clone(), Vec3::new(1000.0, 0.0, 0.0))], ..Scene::new(exploded(5)) };
    let mut app = alone.build();
    run_until_pieces(&mut app);
    assert!(pieces(&mut app).len() > 1, "alone, the part is its own model and breaks up");
    let far = speck(0.0);
    let with_far = Scene { chunks: ChunkCfg { size_factor: Some(fx(0.3)), ..cfg(50.0) }, parts: vec![(small, Vec3::new(1000.0, 0.0, 0.0)), (vec![far], Vec3::new(1000.0, 0.0, 400.0))], ..Scene::new(exploded(5)) };
    let mut app = with_far.build();
    run_until_pieces(&mut app);
    assert_eq!(pieces(&mut app).len(), 2, "one piece of the small part, one of the far one");
}

#[test]
fn over_the_cap_the_oldest_piece_is_freed_and_the_new_one_is_still_made_so_one_more_lives() {
    let mut chunks = cfg(50.0);
    chunks.max_chunks = Some(3);
    chunks.size_factor = Some(fx(0.0));
    // Two removals of the same hull, seven ticks apart: never more than the cap plus one alive, and after the second
    // only its pieces.
    let mut app = Scene { chunks, ..Scene::new(exploded(5) + &exploded(12)) }.build();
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
    assert_eq!(most, 4, "the cap plus one, and it is reached");
    let first_born = first_born.unwrap();
    assert_eq!(last.len(), 4);
    assert!(last.iter().all(|p| p.born > first_born), "the oldest are gone, the newest are there: {:?}", last.iter().map(|p| p.born).collect::<Vec<_>>());
    // A cap of zero still keeps one piece.
    let mut app = Scene { chunks: ChunkCfg { max_chunks: Some(0), size_factor: Some(fx(0.0)), ..cfg(50.0) }, ..Scene::new(exploded(5)) }.build();
    assert_eq!(most_pieces(&mut app, 20), 1);
}

#[test]
fn the_pieces_hold_still_while_the_game_is_paused() {
    let mut app = Scene::new(exploded(5)).build();
    run_until_pieces(&mut app);
    app.update();
    app.world_mut().resource_mut::<AnimClock>().set_paused(true);
    app.update();
    let at = |app: &mut App| -> Vec<(Vec3, Quat)> { app.world_mut().query_filtered::<&Transform, With<HullPiece>>().iter(app.world()).map(|t| (t.translation, t.rotation)).collect() };
    let before = at(&mut app);
    for _ in 0..200 {
        app.update();
    }
    assert_eq!(at(&mut app), before, "nothing moves and no life runs out while paused");
    app.world_mut().resource_mut::<AnimClock>().set_paused(false);
    for _ in 0..90 {
        app.update();
    }
    assert!(pieces(&mut app).is_empty(), "they run out once the game goes on");
}

#[test]
fn armada_one_makes_a_piece_of_each_face_by_the_density_with_its_own_keys() {
    let chunks = ChunkCfg { density: Some(fx(2.0)), max_lifetime: Some(fx(1.0)), max_velocity: Some(fx(20.0)), ..Default::default() };
    let mut app = Scene { profile: Profile::Sta1Classic, chunks, patch: |d| d.hidden = true, ..Scene::new(exploded(5)) }.build();
    run_until_pieces(&mut app);
    let made = pieces(&mut app);
    assert_eq!(made.len(), a1_counts(128, 2.0).iter().sum::<u32>() as usize, "a hidden class is no rule of Armada I's");
    assert_eq!(faces(&mut app), made.len(), "one face a piece");
    assert!(made.iter().all(|p| (0.0..=1.0).contains(&p.life) && p.velocity.length() <= 20.0 + 1e-3));
}

/// The real unit sync removes the unit's entity the frame it leaves the view: the pieces must be cut before that, so the
/// two systems stay in this order (a test that fails if they are ever reordered).
#[test]
fn the_pieces_are_cut_before_the_unit_sync_removes_the_unit() {
    use crate::app::GameSet;
    let mut app = Scene { until: ", until: 8", ..Scene::new(exploded(8)) }.build();
    app.init_resource::<crate::shared::local_player::LocalPlayer>().add_systems(Update, crate::render::units::sync_units.in_set(GameSet::Interpolate));
    let most = most_pieces(&mut app, 20);
    assert!(most > 0, "pieces were cut although the sync removed the unit in the same frame");
    // The unit really did leave: its entity is gone from the table.
    assert!(!app.world().resource::<SimEntities>().0.contains_key(&EntityId(5)));
}

/// Opt-in real-GPU frame test (`STA64_GPU_TESTS=1` and a hardware adapter; `STA64_GPU_OUT` keeps the PNGs outside the
/// repository): an authored flat hull, seen from above, explodes; one second of game time later its pieces are drawn
/// away from where the hull was, through the real extraction and pipelines, with no panic from their render-only meshes
/// (the case of #1426).
#[test]
fn the_frame_after_an_explosion_shows_the_pieces_away_from_the_units_place_on_gpu() {
    use bevy::camera::RenderTarget;
    use bevy::core_pipeline::tonemapping::Tonemapping;
    use bevy::render::RenderPlugin;
    use bevy::render::render_resource::TextureFormat;
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    use bevy::window::ExitCondition;
    use std::sync::Mutex;
    const SIZE: u32 = 128;
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1");
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    let chunks = ChunkCfg { size_factor: Some(fx(0.05)), max_velocity: Some(fx(60.0)), lifetime_average: Some(fx(30.0)), lifetime_deviation: Some(fx(0.0)), max_angular_velocity: Some(fx(1.0)), ..Default::default() };
    let db = ContentBuilder::default().profile(Profile::Sta2Classic).unit(UnitDef::new("t_ship", "cruiser")).build().unwrap().with_explosions(ExplosionTable::from_parts(std::iter::empty(), std::iter::empty(), chunks));
    let text = format!(
        "{{ units: [ {{ id: 5, def: \"t_ship\", owner: 1, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }} ], events: [{}] }}",
        exploded(45)
    );
    let src = ScriptedSource::from_json5(&text, &db).unwrap();
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>(),
    );
    app.insert_resource(ClearColor(Color::BLACK))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ as f64)))
        .add_plugins(SimLinkPlugin)
        .init_resource::<SimEntities>()
        .insert_resource(ContentRes(Arc::new(db)))
        .insert_resource(SimLink::new(Box::new(src), Box::new(LocalRouter::new()), PlayerId(0)))
        .insert_resource(RenderProfile::Stock)
        .add_plugins(StockHullPiecesPlugin);
    configure_sets(&mut app);
    let mut image = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    app.world_mut().spawn((Camera3d::default(), RenderTarget::from(target.clone()), Msaa::Off, Tonemapping::None, Transform::from_xyz(0.0, 300.0, 0.0).looking_at(Vec3::ZERO, Vec3::NEG_Z)));
    // The hull: an 80 by 80 grid about the unit's place, drawn white and unlit from both sides.
    let tris = grid(8, 10.0);
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, tris.iter().flat_map(|t| t.positions).collect::<Vec<_>>());
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, tris.iter().flat_map(|t| t.normals).collect::<Vec<_>>());
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, tris.iter().flat_map(|t| t.uvs).collect::<Vec<_>>());
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
    let material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::WHITE, unlit: true, double_sided: true, cull_mode: None, ..default() });
    let root = app.world_mut().spawn((Transform::default(), Visibility::default())).id();
    app.world_mut().spawn((HullPart::default(), HullTriangles(tris.into()), Mesh3d(mesh), MeshMaterial3d(material), Transform::from_xyz(-40.0, 0.0, -40.0), Visibility::default(), ChildOf(root)));
    app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(5), root);
    app.finish();
    app.cleanup();
    for _ in 0..4 {
        app.update();
    }
    let adapter = app
        .world()
        .get_resource::<bevy::render::renderer::RenderAdapterInfo>()
        .cloned()
        .or_else(|| app.get_sub_app(bevy::render::RenderApp).and_then(|r| r.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>().cloned()));
    let Some(adapter) = adapter else { return };
    if crate::shared::adapter::is_software_adapter(adapter.device_type, &adapter.name) {
        eprintln!("SKIP: only a software adapter is available ({})", adapter.name);
        return;
    }
    let shoot = |app: &mut App, name: &str| -> Vec<bool> {
        let out = Arc::new(Mutex::new(None::<Image>));
        let sink = Arc::clone(&out);
        app.world_mut().spawn(Screenshot::image(target.clone())).observe(move |shot: On<ScreenshotCaptured>| {
            *sink.lock().unwrap() = Some(shot.image.clone());
        });
        for _ in 0..240 {
            app.update();
            if out.lock().unwrap().is_some() {
                break;
            }
        }
        let img = out.lock().unwrap().clone().expect("a capture").try_into_dynamic().unwrap().to_rgba8();
        if let Ok(dir) = std::env::var("STA64_GPU_OUT") {
            std::fs::create_dir_all(&dir).unwrap();
            img.save(std::path::Path::new(&dir).join(format!("hull-pieces-{name}.png"))).unwrap();
        }
        img.pixels().map(|p| p.0[0] > 64).collect()
    };
    let hull = shoot(&mut app, "before");
    assert!(pieces(&mut app).is_empty(), "the capture came before the explosion");
    let lit = |mask: &[bool]| mask.iter().filter(|&&p| p).count();
    assert!(lit(&hull) > 200, "the hull is drawn: {} pixels", lit(&hull));
    let mut frames = 0;
    while pieces(&mut app).is_empty() && frames < 120 {
        app.update();
        frames += 1;
    }
    assert!(!pieces(&mut app).is_empty(), "the explosion threw pieces");
    // The unit sync takes the unit away in the game; here by hand.
    app.world_mut().entity_mut(root).despawn();
    for _ in 0..TICK_HZ {
        app.update();
    }
    let after = shoot(&mut app, "after");
    let away = hull.iter().zip(&after).filter(|&(&h, &a)| a && !h).count();
    eprintln!("hull {} pixels; after {} pixels, {away} of them away from the hull's place", lit(&hull), lit(&after));
    assert!(away > 50, "pieces are drawn away from the unit's place: {away} pixels");
}
