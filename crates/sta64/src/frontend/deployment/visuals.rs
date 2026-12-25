//! The deployment cinematic: what the player sees while a deployment holds the tick loop
//! (see [`super`]).
//!
//! It draws on its own render layer (`LOADING_LAYER`), behind the briefing camera, and
//! never touches simulation entities apart from the arrival flashes parented to them:
//!
//! - [`spawn`] builds the scene once: star field, travel streaks and the departing
//!   fleet's models with their engine glows.
//! - [`pose`] moves the camera and ships along the shot each frame, and
//!   [`animate_engines`] pulses the glows.
//! - [`arrival`] puts a fading flash on each ship's real unit as it arrives
//!   (`ARRIVAL_SECONDS`).
//! - [`clean`] removes all of it once the deployment ends.
//!
//! All of it is presentation: it reads the deployment and the unit entities, writes no
//! simulation state, and runs on real time (`Time<Real>`), not on ticks.
use std::sync::Arc;

use bevy::camera::visibility::RenderLayers;
use bevy::image::CompressedImageFormats;
use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;
use sta_assets::model::Model;

use super::{ARRIVAL_SECONDS, Deployment, Effect, Phase};
use crate::frontend::loading::{BriefingCamera, LOADING_LAYER, LoadingSky};
use crate::shared::camera::LoadingCamera;
use crate::frontend::scene::{Director, Frame, star_mesh};
use crate::render::model_scene::{self, PartCache, SpawnCtx};
use crate::render::sprites::SpriteTables;
use crate::render::textures::{Loader, TextureCache};
use crate::render::units::{UnitModels, to_bevy};
use crate::sim_link::SimEntities;
use crate::shared::{mounted::Mounted, team_colours::TeamColours};

pub(super) fn register(app: &mut App) {
    app.add_systems(
        Update,
        ((spawn, pose, animate_engines).chain().run_if(any_with_component::<BriefingCamera>), arrival, clean)
            .chain()
            .in_set(crate::app::GameSet::Ui)
            .after(super::refresh_controls),
    );
}

#[derive(Component)]
struct SceneVisual;

#[derive(Component)]
struct ShipVisual {
    index: usize,
    uses_warp: bool,
}

#[derive(Component)]
struct Stars;

#[derive(Component)]
struct Travel;

#[derive(Component)]
struct EngineGlow(f32);

#[derive(Component)]
struct DepartureFlash {
    index: usize,
    radius: f32,
    began: Option<f32>,
}

#[derive(Component)]
struct ArrivalFlash;

#[derive(Resource)]
struct Shot {
    director: Director,
    since: f64,
    flash_seconds: f32,
}

#[derive(bevy::ecs::system::SystemParam)]
struct AssetsForScene<'w> {
    mounted: Res<'w, Mounted>,
    colours: Res<'w, TeamColours>,
    tables: Res<'w, SpriteTables>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    images: ResMut<'w, Assets<Image>>,
    textures: ResMut<'w, TextureCache>,
    parts: ResMut<'w, PartCache>,
    models: ResMut<'w, UnitModels>,
    device: Option<Res<'w, RenderDevice>>,
}

fn cinematic_layer() -> RenderLayers {
    RenderLayers::layer(LOADING_LAYER)
}

fn engine_points(model: &Model, scale: f32) -> Vec<Vec3> {
    model
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            let name = node.name.trim_start_matches('_').to_ascii_lowercase();
            let name = name
                .strip_prefix("hp_")
                .or_else(|| name.strip_prefix("hp"))
                .unwrap_or_default();
            let engine = ["engine", "eng", "impulse", "warp", "exhaust"]
                .iter()
                .any(|prefix| {
                    name.strip_prefix(prefix)
                        .is_some_and(|tail| tail.bytes().all(|c| c.is_ascii_digit() || c == b'_'))
                });
            engine
                .then(|| model_scene::to_bevy(&model.model_transform(index)).translation * scale)
                .filter(|point| point.is_finite())
        })
        .collect()
}

fn flare_assets(
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> (Handle<Mesh>, Handle<StandardMaterial>) {
    let mesh = meshes.add(Sphere::new(1.0).mesh().ico(2).expect("valid flare sphere"));
    let material = materials.add(StandardMaterial {
        base_color: Color::srgba(0.22, 0.56, 0.95, 0.65),
        emissive: LinearRgba::new(0.3, 1.2, 2.6, 1.0),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        ..default()
    });
    (mesh, material)
}

fn spawn(
    mut commands: Commands,
    deployment: Option<Res<Deployment>>,
    time: Option<Res<Time<Real>>>,
    shot: Option<Res<Shot>>,
    resources: Option<AssetsForScene>,
) {
    let (Some(d), Some(mut assets), Some(time)) = (deployment, resources, time) else {
        return;
    };
    if shot.is_some() || !d.show_scene() {
        return;
    }
    let mut scene = d.scene.clone();
    let team = d
        .local
        .and_then(|id| assets.colours.owner_colour(id))
        .unwrap_or(Color::WHITE);
    let formats = assets
        .device
        .as_ref()
        .map_or(CompressedImageFormats::BC, |d| {
            CompressedImageFormats::from_features(d.features())
        });
    let mut ships: Vec<_> = d
        .fleet
        .iter()
        .filter_map(|ship| {
            let def = d.content.unit(ship.key)?;
            let (path, model) = assets
                .models
                .for_deployment(&assets.mounted.0, &def.model)?;
            let scale = if def.scale > sta_sim::Fixed::ZERO {
                def.scale.to_f32()
            } else {
                1.0
            };
            let radius = model.bounds().map_or(16.0, |(lo, hi)| {
                (Vec3::from(hi) - Vec3::from(lo)).length() * scale * 0.5
            });
            Some((ship, def, path, model, scale, radius))
        })
        .collect();
    ships.sort_by(|a, b| b.5.total_cmp(&a.5));
    let radius = ships.first().map_or(10.0, |entry| entry.5).max(10.0);
    let spacing = radius * 2.2 + 10.0;
    let rows = ships.len().div_ceil(2).max(1);
    let has_warp = ships.iter().any(|entry| entry.0.warp) && d.effects.departure == Effect::Warp;

    // Keep the authored view direction and distance. Pull back as the formation
    // grows so differently sized mod hulls retain room around them.
    let look_scale = (spacing * rows as f32 / 135.0).max(1.0);
    for view in &mut scene.views {
        view.eye = view.target + (view.eye - view.target) * look_scale;
    }
    if d.effects.travel != Effect::Warp {
        scene.warp.widen = 0.0;
    }
    let (flare_mesh, flare_material) = flare_assets(&mut assets.meshes, &mut assets.materials);
    for (index, (ship, def, path, model, scale, size)) in ships.into_iter().enumerate() {
        let row = index.div_ceil(2) as f32;
        let side = if index % 2 == 1 { -1.0 } else { 1.0 };
        let at = Vec3::new(
            side * row * spacing,
            -row * 6.0,
            (rows as f32 * 0.4 - row) * spacing,
        );
        let uses_warp = ship.warp && d.effects.departure == Effect::Warp;
        scene.deployment_ship(def.odf.clone(), at, uses_warp);
        let root = commands
            .spawn((
                SceneVisual,
                ShipVisual { index, uses_warp },
                bevy::app::Propagate(cinematic_layer()),
                Name::new(format!("Deployment {}", def.odf)),
                Transform::IDENTITY,
                Visibility::default(),
            ))
            .id();
        let mut ctx = SpawnCtx {
            commands: &mut commands,
            meshes: &mut assets.meshes,
            materials: &mut assets.materials,
            textures: Loader {
                vfs: &assets.mounted.0,
                cache: &mut assets.textures,
                images: &mut assets.images,
                formats,
            },
            team,
            borg: false,
            sprites: &assets.tables.0,
            damage: crate::render::model_scene::DamageNodes::Whole,
            normal_maps: true,
            parts: Some(&mut assets.parts),
            model_key: path,
            unlit: false,
            scale,
            diffuse_tint: false,
        };
        model_scene::spawn_with_odf(&mut ctx, &model, root, &def.raw);
        for engine in engine_points(&model, scale).into_iter().take(16) {
            commands.spawn((
                EngineGlow((size * 0.055).clamp(1.0, 16.0)),
                Mesh3d(flare_mesh.clone()),
                MeshMaterial3d(flare_material.clone()),
                Transform::from_translation(engine).with_scale(Vec3::ZERO),
                ChildOf(root),
            ));
        }
        if uses_warp {
            commands.spawn((
                SceneVisual,
                DepartureFlash {
                    index,
                    radius: size.clamp(4.0, 100.0),
                    began: None,
                },
                cinematic_layer(),
                Mesh3d(flare_mesh.clone()),
                MeshMaterial3d(flare_material.clone()),
                Transform::IDENTITY,
                Visibility::Hidden,
            ));
        }
    }

    if scene.stars != 0 {
        let mesh = star_mesh(
            scene.stars.min(5_000),
            scene.star_size.max(0.0004),
            scene.star_seed,
            4300.0,
        );
        let material = assets.materials.add(StandardMaterial {
            base_color: Color::srgb(0.62, 0.73, 0.91),
            unlit: true,
            cull_mode: None,
            ..default()
        });
        commands.spawn((
            SceneVisual,
            Stars,
            cinematic_layer(),
            Mesh3d(assets.meshes.add(mesh)),
            MeshMaterial3d(material),
            Transform::IDENTITY,
        ));
    }
    if has_warp && d.effects.travel == Effect::Warp {
        spawn_travel(&mut commands, &mut assets.meshes, &mut assets.materials);
    }
    for (axis, colour, lux) in [
        (scene.key_axis, scene.key_colour, 6500.0),
        (scene.fill_axis, scene.fill_colour, 2700.0),
    ] {
        let dir = to_bevy(axis.to_array()).normalize_or(Vec3::NEG_Z);
        commands.spawn((
            SceneVisual,
            cinematic_layer(),
            DirectionalLight {
                illuminance: lux,
                color: Color::linear_rgb(colour.x, colour.y, colour.z),
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::IDENTITY.looking_to(dir, Vec3::Y),
        ));
    }
    let flash_seconds = scene.warp.flash_time;
    let mut director = Director::new(Arc::new(scene), "deployment");
    if has_warp {
        director.frame(0.0);
        director.depart(0.28);
    }
    commands.insert_resource(Shot {
        director,
        since: time.elapsed_secs_f64(),
        flash_seconds,
    });
}

fn spawn_travel(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::PrimitiveTopology;

    let mut points = Vec::new();
    for i in 0..146 {
        // The golden angle spreads the streaks without using the gameplay RNG.
        let angle = i as f32 * 2.399_963_1;
        let (sin, cos) = angle.sin_cos();
        let r = 20.0 + ((i * 83) % 139) as f32;
        let start = Vec3::new(cos * r, sin * r, -250.0 - ((i * 17) % 257) as f32);
        let end = start + Vec3::new(cos * 64.0, sin * 64.0, 60.0);
        let edge = Vec3::new(-sin, cos, 0.0) * (0.4 + (i % 7) as f32 * 0.09);
        points.extend(
            [
                start + edge,
                start - edge,
                end,
                start + edge,
                end,
                end + edge,
            ]
            .map(|p| p.to_array()),
        );
    }
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points);
    let material = materials.add(StandardMaterial {
        base_color: Color::srgba(0.40, 0.64, 0.93, 0.34),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        SceneVisual,
        Travel,
        cinematic_layer(),
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(material),
        Transform::IDENTITY,
        Visibility::Hidden,
    ));
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn pose(
    deployment: Option<Res<Deployment>>,
    time: Option<Res<Time<Real>>>,
    shot: Option<ResMut<Shot>>,
    mut camera: Query<(&mut Transform, &mut Projection), With<LoadingCamera>>,
    mut ships: Query<
        (&ShipVisual, &mut Transform, &mut Visibility),
        (
            Without<LoadingCamera>,
            Without<Stars>,
            Without<LoadingSky>,
            Without<Travel>,
            Without<DepartureFlash>,
        ),
    >,
    mut background: Query<
        &mut Transform,
        (
            Or<(With<Stars>, With<LoadingSky>)>,
            Without<LoadingCamera>,
            Without<Travel>,
            Without<DepartureFlash>,
        ),
    >,
    mut travel: Query<
        (&mut Transform, &mut Visibility),
        (
            With<Travel>,
            Without<LoadingCamera>,
            Without<DepartureFlash>,
        ),
    >,
    mut flashes: Query<
        (&mut DepartureFlash, &mut Transform, &mut Visibility),
        Without<LoadingCamera>,
    >,
) {
    let (Some(d), Some(time), Some(mut shot)) = (deployment, time, shot) else {
        return;
    };
    if !d.show_scene() {
        return;
    }
    let seconds = (time.elapsed_secs_f64() - shot.since) as f32;
    let Frame {
        cam,
        ships: poses,
        tunnel,
        ..
    } = shot.director.frame(seconds);
    shot.director.take_marks();
    let eye = to_bevy(cam.eye.to_array());
    let camera_pose =
        Transform::from_translation(eye).looking_at(to_bevy(cam.target.to_array()), Vec3::Y);
    for (mut transform, mut projection) in &mut camera {
        *transform = camera_pose;
        if let Projection::Perspective(perspective) = &mut *projection {
            perspective.fov = cam.fov.to_radians();
            perspective.far = 25_000.0;
        }
    }
    for mut transform in &mut background {
        transform.translation = eye;
    }
    for (ship, mut transform, mut visibility) in &mut ships {
        let p = &poses[ship.index];
        let mut at = p.pos;
        let conventional = !ship.uses_warp && d.effects.departure != Effect::None;
        let elapsed = (seconds - 0.45 - ship.index as f32 * 0.06).max(0.0);
        if conventional {
            at.z += 0.5 * 220.0 * elapsed * elapsed;
        }
        transform.translation = to_bevy(at.to_array());
        let nose = Vec3::new(p.yaw.sin(), 0.0, -p.yaw.cos());
        transform.rotation = Transform::IDENTITY.looking_to(nose, Vec3::Y).rotation
            * Quat::from_euler(EulerRot::XYZ, p.pitch, 0.0, p.roll);
        transform.scale.z = p.stretch;
        *visibility = if p.gone || (conventional && elapsed > 2.1) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    for (mut flash, mut transform, mut visibility) in &mut flashes {
        let pose = &poses[flash.index];
        if !pose.gone {
            continue;
        }
        let began = *flash.began.get_or_insert(seconds);
        let strength = (1.0 - (seconds - began) / shot.flash_seconds).clamp(0.0, 1.0);
        transform.translation = to_bevy(pose.pos.to_array());
        transform.scale = Vec3::new(0.8, 0.8, 2.8) * flash.radius * strength;
        *visibility = if strength > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for (mut transform, mut visibility) in &mut travel {
        if let Some(tunnel) = tunnel {
            *transform = camera_pose;
            transform.translation +=
                camera_pose.rotation * Vec3::Z * (tunnel.time * 120.0).rem_euclid(160.0);
            transform.scale = Vec3::new(
                1.0 + 0.6 * (1.0 - tunnel.k),
                1.0 + 0.6 * (1.0 - tunnel.k),
                1.0,
            );
            *visibility = Visibility::Inherited;
        } else {
            *visibility = Visibility::Hidden;
        }
    }
}

fn animate_engines(
    shot: Option<Res<Shot>>,
    time: Option<Res<Time<Real>>>,
    mut glows: Query<(&EngineGlow, &mut Transform)>,
) {
    let (Some(shot), Some(time)) = (shot, time) else {
        return;
    };
    let elapsed = (time.elapsed_secs_f64() - shot.since) as f32;
    let strength = (elapsed / 0.45).clamp(0.0, 1.0);
    for (glow, mut transform) in &mut glows {
        transform.scale = Vec3::splat(glow.0 * strength);
    }
}

fn arrival(
    mut commands: Commands,
    deployment: Option<Res<Deployment>>,
    time: Option<Res<Time<Real>>>,
    entities: Option<Res<SimEntities>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut flashes: Query<(&mut Transform, &ArrivalFlash)>,
) {
    let (Some(d), Some(time), Some(entities)) = (deployment, time, entities) else {
        return;
    };
    let Phase::Arriving { since, ships } = &d.phase else {
        return;
    };
    let fraction = ((time.elapsed_secs_f64() - since) / ARRIVAL_SECONDS).clamp(0.0, 1.0) as f32;
    if flashes.is_empty() {
        let (Some(mut meshes), Some(mut materials)) = (meshes, materials) else {
            return;
        };
        let (mesh, material) = flare_assets(&mut meshes, &mut materials);
        for id in ships {
            if let Some(&root) = entities.0.get(id) {
                commands.spawn((
                    ArrivalFlash,
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_scale(Vec3::splat(14.0)),
                    ChildOf(root),
                ));
            }
        }
    }
    for (mut transform, _) in &mut flashes {
        let strength = (1.0 - fraction).powi(2);
        transform.scale = Vec3::new(13.0, 13.0, 40.0) * strength;
    }
}

fn clean(
    mut commands: Commands,
    deployment: Option<Res<Deployment>>,
    shot: Option<Res<Shot>>,
    scene: Query<Entity, With<SceneVisual>>,
    flashes: Query<Entity, With<ArrivalFlash>>,
) {
    if deployment.as_ref().is_none_or(|d| !d.show_scene()) && shot.is_some() {
        for entity in &scene {
            commands.entity(entity).despawn();
        }
        commands.remove_resource::<Shot>();
    }
    if !deployment.is_some_and(|d| matches!(d.phase, Phase::Arriving { .. })) {
        for entity in &flashes {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_assets::model::{Node, NodeKind, SourceFormat};

    #[test]
    fn engine_glow_uses_existing_model_space_hardpoints() {
        let mut model = Model {
            format: SourceFormat::Sod,
            version: 1.0,
            materials: Vec::new(),
            nodes: Vec::new(),
            channels: Vec::new(),
            flipbooks: Vec::new(),
            warnings: Vec::new(),
            pbr: None,
        };
        assert!(engine_points(&model, 1.0).is_empty());
        let node = |name: &str, x: f32| {
            let mut transform = sta_assets::a2fmt::Matrix34::IDENTITY;
            transform.m[9] = x;
            Node {
                name: name.to_owned(),
                parent: None,
                children: Vec::new(),
                transform,
                kind: NodeKind::Null,
            }
        };
        model.nodes = vec![node("hp_weapon", 1.0), node("Hp_Engine01", 3.0)];
        assert_eq!(engine_points(&model, 2.0), [Vec3::new(6.0, 0.0, 0.0)]);
    }
}
