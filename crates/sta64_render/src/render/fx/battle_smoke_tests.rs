//! The battle smoke test (#1352, D-18): one scripted battle under the Stock look that makes the stock battle effects run
//! with authored content only (no game files), and sends every mesh and image the scene made for the renderer alone through
//! the engine's own extraction step before the systems run again.
//!
//! Why it exists: two crashes of one day (a render pipeline validation error from effect meshes that lacked an
//! attribute, #1418; a panic from reading the vertex data of meshes the renderer had taken, #1426) were invisible to
//! the tests because nothing ever put a mesh in the state the renderer leaves it in, and nothing drew a whole battle at
//! once. Each effect's own tests cover its rules; this one covers that they all run together, on meshes in the renderer's
//! state, without a panic and with the mesh guard (`safe_mode::register_mesh_guard`) silent.
//!
//! What it does: a scripted source (units on rails, events, and views patched with shields, a held beam, flown
//! torpedoes, the dying flag and warp rows) drives the client's own plugins for weapons, impacts, explosions, hull hits,
//! shield hits, shields down, the special effects and the warp look. The hulls of the dying and the warping craft are
//! built by the client's model builder from an authored model, so their meshes come from production code with production usage. The files the effects load from an install (shield cap model, bands,
//! explosion cluster, textures) are replaced by authored assets in the resources the effects would have loaded
//! (`ShieldCapAssets`, `ShieldsDownAssets`, `ExplosionAssets` and the texture cache). After every frame, every mesh
//! whose usage is the render world alone is taken with `Mesh::take_gpu_data`, the call the engine's extraction makes
//! for exactly those meshes (`bevy_render` `extract_render_asset`), and the pixel data of render-only images is moved out as
//! the engine does: so the systems run on them from then on.
//!
//! Not in the scene (listed in the PR): the unit drawing of `render/units.rs`, construction stages, damage visibility, the
//! selection bubble, sprite and glow nodes, mining and orbital beams, the shared effect materials' pipelines, the first
//! game's effects, a mod's own effect models.
//!
//! What it cannot show: the engine's headless render app has no extraction without a device (`RenderPlugin` with no
//! backends builds no render sub-app), so the extraction here is the data-side effect of it only, and a real validation
//! error of a pipeline needs a real device (`STA64_GPU_TESTS=1`, the opt-in tests that draw through the real pipelines).
use super::impacts::ImpactFxPlugin;
use super::stock_explosions::{ExplosionAssets, StockExplosion, StockRing};
use super::stock_flares::{Flare, FlareKind};
use super::stock_shield_hits::{CapLoadState, CapMesh, ShieldCap, ShieldCapAssets, cap_geometry};
use super::stock_shields_down::{BandPart, ShieldsDown, band_geometry, build_assets};
use super::stock_shots::{ShotPath, StockShot, StockShotMaterial};
use super::warp_flash::WarpHull;
use crate::app::configure_sets;
use crate::render::model_scene::{PartCache, SpawnCtx, spawn};
use crate::render::textures::{Loader, TextureCache};
use crate::shared::mounted::Mounted;
use crate::render::profile::RenderProfile;
use crate::render::sprites::SpriteTables;
use crate::sim_link::{ContentRes, SimEntities, SimEntity, SimLink, SimLinkPlugin};
use bevy::asset::RenderAssetUsages;
use bevy::ecs::world::CommandQueue;
use bevy::image::CompressedImageFormats;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use sta_assets::a2fmt::Matrix34;
use sta_assets::a2fmt::spr::SpriteTable;
use sta_assets::model::{Group, LightingMaterial, Maps, Mesh as ModelMesh, Model, Node, NodeKind, SourceFormat};
use sta_content::{ChunkCfg, ContentBuilder, ContentDb, ExplosionDef, ExplosionTable, Features, Fixed, ShockwaveDef, ShotFlare, ShotLook, UnitDef, WeaponDef, WeaponKind};
use sta_sim::command::LocalRouter;
use sta_sim::fake::ScriptedSource;
use sta_sim::view::{BeamRow, ShotRow, UnitFlags, WarpPhase, WarpRow};
use sta_sim::{ContentKey, EntityId, PlayerId, TickOutput, WorldSource, WorldView};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

fn fx(v: f64) -> Fixed {
    Fixed::from_f64(v)
}

// ---------------------------------------------------------------------------------------------
// The authored content
// ---------------------------------------------------------------------------------------------

/// The authored textures' names: the sprites of the table below name them, and each is seeded in the texture cache.
const TEXTURES: [&str; 6] = ["tex_beam", "tex_pulse", "tex_torp", "tex_flare", "tex_boom", "tex_warp"];

/// One sprite for every effect the battle draws, the spark family and the impact flare included.
fn sprite_table() -> SpriteTable {
    let mut text = String::from("sprite_table\n@referenceWidth=128\n@referenceHeight=128\n@tmaterial=additive\n");
    text += "beamspr tex_beam 0 0 32 32\npulsespr tex_pulse 0 32 32 32\ntorpspr tex_torp 0 64 32 32 @anim=flip4\nflarespr tex_flare 0 96 32 32\n";
    text += &format!("{} tex_flare 0 96 32 32 @anim=flip4\n", super::stock_flares::IMPACT_SPRITE);
    for name in super::stock_flares::SPARK_FAMILY {
        text += &format!("{name} tex_flare 0 96 32 32 @anim=flip4\n");
    }
    text += "boomspr tex_boom 0 0 32 32 @anim=flip4\nwarp_sprite tex_warp 0 0 32 32\n";
    text += "@animation flip4\noffset 4 1.0 step\n@auto=row\n@keyframes\n";
    SpriteTable::parse(text.as_bytes())
}

fn weapon(odf: &str, class: &str, kind: WeaponKind, look: ShotLook) -> WeaponDef {
    let mut w = WeaponDef::new(odf, class, kind);
    w.look = look;
    w.range = Fixed::from_int(1000);
    if kind == WeaponKind::Projectile {
        w.shot_speed = Fixed::from_int(300);
    }
    w
}

fn look(sprite: &str) -> ShotLook {
    ShotLook { sprite: Some(sprite.into()), radius: Some(4.0), ..Default::default() }
}

fn explosion_def() -> ExplosionDef {
    ExplosionDef { name: "boom".into(), class: "fireballexplode".into(), sound: None, model: Some("cluster".into()), length: Some(fx(2.0)), shockwave: Some("ring".into()), shockwave_delay: Some(fx(0.2)), shockwave_minimum: Some(fx(10.0)), rumble: None }
}

fn shockwave_def() -> ShockwaveDef {
    ShockwaveDef { name: "ring".into(), class: "shockwavexplode".into(), rays: Some(6), color: Some([fx(1.0), fx(0.5), fx(0.25)]), texture: Some("ring_tex".into()), radius_factor: Some(fx(4.0)), fade_factor: Some(fx(0.5)), rate: Some(fx(10.0)), sound: None, ..ShockwaveDef::default() }
}

/// The weapons (a beam, a pulse and a torpedo that flies) and the four kinds of craft of the battle.
fn content() -> ContentDb {
    let flare = ShotFlare { sprite: "flarespr".into(), radius_multiplier: 2.0 };
    let beam = weapon("w_beam", "phaser", WeaponKind::Beam, ShotLook { life_span: Some(1.0), travel_time_fraction: Some(0.2), flare: Some(flare), ..look("beamspr") });
    let pulse = weapon("w_pulse", "pphaser", WeaponKind::Projectile, ShotLook { length: Some(30.0), ..look("pulsespr") });
    let mut torpedo = weapon("w_torp", "photontorpedo", WeaponKind::Projectile, look("torpspr"));
    // A flown torpedo needs a life of its own (`ordnance_flight`).
    torpedo.base.life_span = Some(Fixed::from_int(4));
    let ship = UnitDef::new("t_ship", "cruiser");
    let mut target = UnitDef::new("t_target", "cruiser");
    // Every hit rolls engines, whose aim list names the node(s) a beam ends at.
    target.stats.system_target_hardpoints[0] = vec!["hull_a".into()];
    target.casualty.system_hit_percent[0] = Fixed::from_int(100);
    target.system_hit_points[0] = Fixed::from_int(100);
    target.radius = Fixed::from_int(40);
    let mut dier = UnitDef::new("t_dier", "cruiser");
    dier.fx.explosion = Some("boom".into());
    dier.radius = Fixed::from_int(40);
    let mut warper = UnitDef::new("t_warper", "cruiser");
    warper.radius = Fixed::from_int(20);
    warper.movement.max_speed = Fixed::from_int(100);
    warper.movement.warp_speed = Fixed::from_int(400);
    let mut features = Features::default();
    features.ordnance_flight = true;
    features.shield_zero_hold = true;
    ContentBuilder::default()
        .features(features)
        .weapon(beam)
        .weapon(pulse)
        .weapon(torpedo)
        .unit(ship)
        .unit(target)
        .unit(dier)
        .unit(warper)
        .build()
        .unwrap()
        .with_explosions(ExplosionTable::from_parts([explosion_def()], [shockwave_def()], ChunkCfg::default()))
}

fn node(name: &str, kind: NodeKind) -> Node {
    Node { name: name.into(), parent: None, children: vec![], transform: Matrix34::IDENTITY, kind }
}

/// A flat square in the node's own plane, textured with the authored sheet.
fn square(half: f32) -> ModelMesh {
    ModelMesh {
        positions: vec![[-half, -half, 0.0], [half, -half, 0.0], [half, half, 0.0], [-half, half, 0.0]],
        uvs: vec![[0.0, 0.5], [0.5, 0.5], [0.5, 0.0], [0.0, 0.0]],
        groups: vec![Group { material: "m".into(), blend: "additive".into(), maps: Maps { diffuse: Some("tex_flare".into()), ..Default::default() }, faces: vec![[(0, 0), (1, 1), (2, 2)], [(0, 0), (2, 2), (3, 3)]] }],
        two_sided: true,
        flags: 0,
    }
}

/// A model of one square: the shield cap and the shields-down band of the battle are both built from it.
fn authored_model() -> Model {
    Model {
        format: SourceFormat::Sod,
        version: 1.7,
        materials: vec![LightingMaterial { name: "m".into(), ambient: [1.0; 3], diffuse: [1.0; 3], specular: [0.0; 3], power: 1.0, model: 0, self_illuminating: false }],
        nodes: vec![node("band", NodeKind::Mesh(square(10.0)))],
        channels: Vec::new(),
        flipbooks: Vec::new(),
        warnings: Vec::new(),
        pbr: None,
    }
}

/// A model of a hull of one mesh, a grid of 20 by 20 squares (800 triangles, so far more vertices than a sample keeps):
/// built into hull parts by the client's own model builder, which makes their meshes for the renderer alone.
fn hull_model() -> Model {
    let n = 20u32;
    let positions: Vec<[f32; 3]> = (0..=n).flat_map(|z| (0..=n).map(move |x| [x as f32 * 5.0 - 50.0, (x % 3) as f32, z as f32 * 5.0 - 50.0])).collect();
    let uvs: Vec<[f32; 2]> = (0..=n).flat_map(|z| (0..=n).map(move |x| [x as f32 / n as f32, z as f32 / n as f32])).collect();
    let at = |x: u32, z: u32| z * (n + 1) + x;
    let faces: Vec<[(u32, u32); 3]> = (0..n)
        .flat_map(|z| {
            (0..n).flat_map(move |x| {
                [
                    [(at(x, z), at(x, z)), (at(x + 1, z), at(x + 1, z)), (at(x, z + 1), at(x, z + 1))],
                    [(at(x + 1, z), at(x + 1, z)), (at(x + 1, z + 1), at(x + 1, z + 1)), (at(x, z + 1), at(x, z + 1))],
                ]
            })
        })
        .collect();
    let mesh = ModelMesh { positions, uvs, groups: vec![Group { material: "m".into(), blend: "default".into(), maps: Maps::default(), faces }], two_sided: false, flags: 0 };
    Model {
        format: SourceFormat::Sod,
        version: 1.7,
        materials: vec![LightingMaterial { name: "m".into(), ambient: [1.0; 3], diffuse: [1.0; 3], specular: [0.0; 3], power: 1.0, model: 0, self_illuminating: false }],
        nodes: vec![node("hull", NodeKind::Mesh(mesh))],
        channels: Vec::new(),
        flipbooks: Vec::new(),
        warnings: Vec::new(),
        pbr: None,
    }
}

/// Spawn `model` under `root` through the client's model builder (the part cache shared, so a second copy is a cache hit).
fn build_model(app: &mut App, model: &Model, root: Entity) {
    let world = app.world_mut();
    let mut parts = world.remove_resource::<PartCache>().unwrap();
    let mut meshes = world.remove_resource::<Assets<Mesh>>().unwrap();
    let mut materials = world.remove_resource::<Assets<StandardMaterial>>().unwrap();
    let mut images = world.remove_resource::<Assets<Image>>().unwrap();
    let mut cache = world.remove_resource::<TextureCache>().unwrap();
    let mounted = world.remove_resource::<Mounted>().unwrap();
    let table = SpriteTable::default();
    let mut queue = CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        let mut ctx = SpawnCtx {
            commands: &mut commands,
            meshes: &mut meshes,
            materials: &mut materials,
            textures: Loader { vfs: &mounted.0, cache: &mut cache, images: &mut images, formats: CompressedImageFormats::NONE },
            team: Color::WHITE,
            borg: false,
            sprites: &table,
            damage: crate::render::model_scene::DamageNodes::LeftOut,
            normal_maps: true,
            parts: Some(&mut parts),
            model_key: "battle_hull".into(),
            unlit: false,
            scale: 1.0,
            diffuse_tint: false,
        };
        spawn(&mut ctx, model, root);
    }
    queue.apply(world);
    world.insert_resource(meshes);
    world.insert_resource(materials);
    world.insert_resource(images);
    world.insert_resource(cache);
    world.insert_resource(mounted);
    world.insert_resource(parts);
}

// ---------------------------------------------------------------------------------------------
// The battle
// ---------------------------------------------------------------------------------------------

/// The ticks of the script. Unit 1 shoots at unit 2 (shielded), unit 3 dies, unit 4 goes to warp and back.
mod at {
    /// A beam, a pulse and a torpedo that flies and hits are fired at unit 2; a second torpedo is fired later and expires.
    pub(super) const FIRE: u64 = 5;
    pub(super) const BEAM_HIT: u64 = 12;
    pub(super) const PULSE_HIT: u64 = 14;
    /// The first torpedo is in flight from `FIRE` until it hits.
    pub(super) const TORPEDO_HIT: u64 = 25;
    /// A beam at the craft that has no shield: it ends in an impact flare, not a shield cap.
    pub(super) const SECOND_BEAM: u64 = 50;
    pub(super) const SECOND_TORPEDO: u64 = 40;
    pub(super) const SECOND_TORPEDO_ENDS: u64 = 60;
    /// Unit 2's shield pool is empty from `SHIELDS_DOWN` for the hold.
    pub(super) const SHIELDS_DOWN: u64 = 70;
    pub(super) const SHIELDS_UP: u64 = 110;
    /// Unit 3 starts to die, and is gone (destroyed) later.
    pub(super) const DYING: u64 = 100;
    pub(super) const DESTROYED: u64 = 160;
    /// Unit 4's warp: the entry ramp, then at warp, then the exit ramp.
    pub(super) const WARP_ENTER: u64 = 20;
    pub(super) const WARP_AT: u64 = 40;
    pub(super) const WARP_LEAVE: u64 = 90;
    pub(super) const WARP_END: u64 = 110;
    pub(super) const FRAMES: u32 = 280;
}

/// The scripted source with its views patched: the things the scripted source does not carry.
struct Battle {
    inner: ScriptedSource,
    beam: ContentKey,
    torpedo: ContentKey,
}

impl Battle {
    fn patch(&self, view: Arc<WorldView>) -> Arc<WorldView> {
        let mut v = (*view).clone();
        let tick = v.tick;
        // Unit 2's shield pool: full, empty over the hold, full again.
        let pool = if (at::SHIELDS_DOWN..at::SHIELDS_UP).contains(&tick) { [0, 100] } else { [60, 100] };
        for u in v.units.iter_mut().filter(|u| u.id.0 == 2) {
            u.shields = [pool.map(Fixed::from_int); 4];
        }
        // The beam is held by the sim from the shot to its end.
        if (at::FIRE..at::FIRE + 30).contains(&tick) {
            v.beam_rows = vec![BeamRow { shooter: EntityId(1), weapon: self.beam, target: EntityId(2), ends: at::FIRE + 30, attachment: None }];
        }
        // Two torpedoes in flight: the first up to its hit, the second until it expires.
        let mut rows = Vec::new();
        for (id, from, until) in [(1u32, at::FIRE, at::TORPEDO_HIT), (2, at::SECOND_TORPEDO, at::SECOND_TORPEDO_ENDS)] {
            if (from..until).contains(&tick) {
                let z = (tick - from) as f64 * 25.0;
                rows.push(ShotRow { id, shooter: EntityId(1), weapon: self.torpedo, target: EntityId(2), pos: sta_sim::Vec3 { x: fx(0.0), y: Fixed::ZERO, z: fx(z) }, heading: (Fixed::ZERO, Fixed::ONE), heading_y: Fixed::ZERO });
            }
        }
        v.shot_rows = rows;
        // Unit 3 dies: the dying flag from `DYING`.
        if tick >= at::DYING {
            for u in v.units.iter_mut().filter(|u| u.id.0 == 3) {
                u.flags = u.flags.with(UnitFlags::DYING, true);
            }
        }
        // Unit 4 at warp: the stored ramp of its row.
        let warp = |phase, ramp_start| WarpRow { id: EntityId(4), phase, ramp_start, ramp_len: 20, stretch: Fixed::from_int(3) };
        v.warp_rows = match tick {
            t if (at::WARP_ENTER..at::WARP_AT).contains(&t) => vec![warp(WarpPhase::Entering, at::WARP_ENTER)],
            t if (at::WARP_AT..at::WARP_LEAVE).contains(&t) => vec![warp(WarpPhase::AtWarp, at::WARP_ENTER)],
            t if (at::WARP_LEAVE..at::WARP_END).contains(&t) => vec![warp(WarpPhase::Leaving, at::WARP_LEAVE)],
            _ => Vec::new(),
        };
        Arc::new(v)
    }
}

impl WorldSource for Battle {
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

fn timeline(db: &ContentDb) -> String {
    let key = |name: &str| db.key(name).unwrap().0;
    let (beam, pulse, torp) = (key("w_beam"), key("w_pulse"), key("w_torp"));
    let fire = |weapon: u32, at: u64| format!("{{ at: {at}, event: {{ Fired: {{ shooter: 1, weapon: {weapon}, hardpoint: 0, target: {{ Entity: 2 }} }} }} }},");
    let hit = |weapon: u32, at: u64, shield: i32, hull: i32| format!("{{ at: {at}, event: {{ Hit: {{ target: 2, by: 1, weapon: {weapon}, facing: 0, shield: {shield}, hull: {hull}, at: {{ x: 0, y: 0, z: 590 }} }} }} }},");
    let events = [
        fire(beam, at::FIRE),
        fire(pulse, at::FIRE),
        fire(torp, at::FIRE),
        format!("{{ at: {}, event: {{ Fired: {{ shooter: 1, weapon: {beam}, hardpoint: 0, target: {{ Entity: 3 }} }} }} }},", at::SECOND_BEAM),
        hit(beam, at::BEAM_HIT, 20, 0),
        hit(pulse, at::PULSE_HIT, 10, 0),
        // The torpedo that flies lands on the hull: the shield has nothing left to take it.
        hit(torp, at::TORPEDO_HIT, 0, 40),
        // The second torpedo is never answered by a hit.
        fire(torp, at::SECOND_TORPEDO),
        format!("{{ at: {}, event: {{ ShieldsDown: {{ id: 2, facing: 0 }} }} }},", at::SHIELDS_DOWN),
        format!("{{ at: {}, event: {{ Dying: {{ id: 3, by: 1 }} }} }},", at::DYING),
        // The removal by weapons: the scripted source's own removal names no killer, this event does (the hull pieces).
        format!("{{ at: {}, event: {{ Destroyed: {{ id: 3, by: 1, cause: \"Exploded\" }} }} }},", at::DESTROYED),
    ]
    .concat();
    format!(
        "{{ units: [
            {{ id: 1, def: \"t_ship\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
            {{ id: 2, def: \"t_target\", owner: 1, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 600 }} }}] }},
            {{ id: 3, def: \"t_dier\", owner: 1, hull: 800, rails: [{{ at: 0, pos: {{ x: 500, y: 0, z: 600 }} }}], until: {} }},
            {{ id: 4, def: \"t_warper\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: -500, y: 0, z: 0 }} }}, {{ at: 150, pos: {{ x: -500, y: 0, z: 1500 }} }}] }},
        ], events: [{events}] }}",
        at::DESTROYED
    )
}

/// Every mesh the scene made for the renderer alone, as the engine's extraction leaves it: the vertex data is gone from
/// the main world. Returns how many it took this time.
fn extract_render_only_meshes(app: &mut App) -> usize {
    let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
    let ids: Vec<_> = meshes.iter().filter(|(_, m)| m.asset_usage == RenderAssetUsages::RENDER_WORLD && m.try_attribute_option(Mesh::ATTRIBUTE_POSITION.id).is_ok()).map(|(id, _)| id).collect();
    let mut taken = 0;
    for id in ids {
        if let Some(mut m) = meshes.get_mut(id)
            && m.take_gpu_data().is_ok()
        {
            taken += 1;
        }
    }
    taken
}

/// The pixel data of every image made for the renderer alone, taken as the engine's extraction takes it (`gpu_image.rs`
/// `take_gpu_data`: the data is moved out of the main world's asset). Returns how many it took this time.
fn extract_render_only_images(app: &mut App) -> usize {
    let mut images = app.world_mut().resource_mut::<Assets<Image>>();
    let ids: Vec<_> = images.iter().filter(|(_, i)| i.asset_usage == RenderAssetUsages::RENDER_WORLD && i.data.is_some()).map(|(id, _)| id).collect();
    let mut taken = 0;
    for id in ids {
        if let Some(mut i) = images.get_mut(id) {
            i.data = None;
            taken += 1;
        }
    }
    taken
}

/// What the battle drew: for each effect path the most entities of its kind at once (or in all), counted every frame.
#[derive(Default, Debug)]
struct Seen {
    beams: usize,
    pulses: usize,
    /// The fire ticks of the torpedoes drawn.
    torpedoes: BTreeSet<u64>,
    hull_hit_flares: usize,
    muzzle_flares: usize,
    impact_flares: usize,
    /// Meshes and images taken by the extraction in all.
    images_taken: usize,
    shield_caps: usize,
    shield_cap_meshes: usize,
    shields_down: usize,
    band_meshes: usize,
    dying_flares: usize,
    fireballs: usize,
    fireball_sprites: usize,
    rings: usize,
    hull_pieces: usize,
    ring_meshes: usize,
    warp_flashes: usize,
    stretch_max: f32,
    stretch_end: f32,
    /// Meshes taken by the extraction in all.
    taken: usize,
}

fn tally(app: &mut App, seen: &mut Seen) {
    let w = app.world_mut();
    let count = |n: usize, m: &mut usize| *m = (*m).max(n);
    let shots: Vec<(ShotPath, u64)> = w.query::<&StockShot>().iter(w).map(|s| (s.path, s.fired)).collect();
    count(shots.iter().filter(|s| s.0 == ShotPath::Ribbon).count(), &mut seen.beams);
    count(shots.iter().filter(|s| s.0 == ShotPath::Streak).count(), &mut seen.pulses);
    seen.torpedoes.extend(shots.iter().filter(|s| s.0 == ShotPath::Sprite).map(|s| s.1));
    let flares = |w: &mut World, kind| w.query::<&Flare>().iter(w).filter(|f| f.kind == kind).count();
    let (hull_hits, deaths) = (flares(w, FlareKind::HullHit), flares(w, FlareKind::DeathSpark));
    count(hull_hits, &mut seen.hull_hit_flares);
    let (muzzle, impact) = (flares(w, FlareKind::Muzzle), flares(w, FlareKind::Impact));
    count(muzzle, &mut seen.muzzle_flares);
    count(impact, &mut seen.impact_flares);
    count(deaths, &mut seen.dying_flares);
    let n = w.query::<&ShieldCap>().iter(w).count();
    count(n, &mut seen.shield_caps);
    let n = w.query::<&CapMesh>().iter(w).count();
    count(n, &mut seen.shield_cap_meshes);
    let n = w.query::<&ShieldsDown>().iter(w).count();
    count(n, &mut seen.shields_down);
    let n = w.query::<&BandPart>().iter(w).count();
    count(n, &mut seen.band_meshes);
    let n = w.query::<&StockExplosion>().iter(w).count();
    count(n, &mut seen.fireballs);
    let n = w.query::<&super::stock_explosions::ExplosionSprite>().iter(w).count();
    count(n, &mut seen.fireball_sprites);
    let n = w.query::<&super::stock_chunks::HullPiece>().iter(w).count();
    count(n, &mut seen.hull_pieces);
    let n = w.query::<&StockRing>().iter(w).count();
    count(n, &mut seen.rings);
    let n = w.query::<(&StockRing, &Mesh3d)>().iter(w).count();
    count(n, &mut seen.ring_meshes);
    let n = w.query::<&super::warp_flash::WarpFlash>().iter(w).count();
    count(n, &mut seen.warp_flashes);
    if let Some(s) = w.query::<(&WarpHull, &Transform)>().iter(w).map(|(_, t)| t.scale.z).next() {
        seen.stretch_max = seen.stretch_max.max(s);
        seen.stretch_end = s;
    }
}

/// The scene: the client's own effect plugins, the stock look, authored assets in place of the install's, and the
/// models of the units the effects look for (a hull part for the dying craft, its node for the hit craft, a hull for the warper).
fn battle_app() -> App {
    let db = content();
    let text = timeline(&db);
    let inner = ScriptedSource::from_json5(&text, &db).unwrap();
    let source = Battle { inner, beam: db.key("w_beam").unwrap(), torpedo: db.key("w_torp").unwrap() };
    let tables = Arc::new(sprite_table());
    let sprites = super::stock_shots::ShotSprites::build(&tables, &db);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<StandardMaterial>()
        .init_asset::<StockShotMaterial>()
        .init_asset::<crate::render::fx::quad::FxQuadMaterial>()
        .init_asset::<crate::render::fx::shield::ShieldMaterial>()
        .init_asset::<crate::render::fx::fire::FireMaterial>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / sta_sim::TICK_HZ as f64)))
        .add_plugins(SimLinkPlugin)
        .insert_resource(ContentRes(Arc::new(db)))
        .insert_resource(SpriteTables(tables))
        .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)))
        .insert_resource(RenderProfile::Stock)
        .insert_resource(crate::shared::mounted::Mounted(sta_vfs::Vfs::default()))
        .init_resource::<crate::render::textures::TextureCache>()
        .init_resource::<PartCache>();
    app.add_plugins((bevy::transform::TransformPlugin, super::weapons::WeaponFxPlugin, ImpactFxPlugin, super::specials::SpecialsFxPlugin, super::persistent_shields::PersistentShieldsPlugin));
    // The shared effect materials' warm-up specks (that plugin itself adds render pipelines, which a windowless app has no use for).
    app.add_systems(Startup, super::warm_up).add_systems(Update, super::end_warm_up);
    app.insert_resource(sprites);
    configure_sets(&mut app);

    // The textures the effects would load from an install: one authored image under every name the content uses.
    let image = app.world_mut().resource_mut::<Assets<Image>>().add(Image::new_fill(bevy::render::render_resource::Extent3d::default(), bevy::render::render_resource::TextureDimension::D2, &[255; 4], bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD));
    {
        let mut cache = app.world_mut().resource_mut::<crate::render::textures::TextureCache>();
        for name in TEXTURES {
            cache.map.insert(format!("c:0:{name}"), Some(image.clone()));
        }
    }
    app.world_mut().spawn((Camera3d::default(), Transform::from_xyz(0.0, 400.0, -800.0).looking_at(Vec3::new(0.0, 0.0, 600.0), Vec3::Y)));

    // Unit 2's hull node (the hull-hit spark's place); unit 3's drawn hull (the death sparks' vertices); unit 4's hull (the warp stretch).
    let root = |app: &mut App, id: u32, at: Vec3| {
        let e = app.world_mut().spawn((SimEntity(EntityId(id)), Transform::from_translation(at), InheritedVisibility::VISIBLE)).id();
        app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(id), e);
        e
    };
    let two = root(&mut app, 2, Vec3::new(0.0, 0.0, 600.0));
    app.world_mut().spawn((Name::new("hull_a"), Transform::from_xyz(0.0, 0.0, -10.0), ChildOf(two)));
    let model = hull_model();
    let three = root(&mut app, 3, Vec3::new(500.0, 0.0, 600.0));
    build_model(&mut app, &model, three);
    // The warper's hull is the same model (a part-cache hit), under the pivot the stretch scales.
    let four = root(&mut app, 4, Vec3::new(-500.0, 0.0, 0.0));
    let pivot = app.world_mut().spawn((WarpHull { pivot_z: 0.0 }, Transform::IDENTITY, ChildOf(four))).id();
    build_model(&mut app, &model, pivot);
    // A new mount drops the models the effects loaded for the old one (`reset_on_remount`): the mount is settled by a
    // first frame before the authored models go in.
    app.update();
    // The models the effects would load: the shield cap, the shields-down bands and the explosion's cluster.
    let model = authored_model();
    let cap = cap_geometry(&model).expect("the authored cap");
    let (mesh, texture) = (cap.mesh, image.clone());
    let cap_mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
    app.insert_resource(ShieldCapAssets { extras: default(), mesh: cap_mesh, texture, flipbook: cap.flipbook, r_db: cap.r_db, smooth_ripple: cap.smooth_ripple });
    // As a successful load leaves it: the first frame's try on the empty mount found no cap (#1471 then falls back
    // to the procedural ripple), the authored one stands in for the mount's.
    app.insert_resource(CapLoadState { tried: true, loaded: true });
    let bands = band_geometry(&model).expect("the authored bands");
    let down = app
        .world_mut()
        .resource_scope(|w, mut meshes: Mut<Assets<Mesh>>| w.resource_scope(|_, mut mats: Mut<Assets<StockShotMaterial>>| build_assets(sta_content::Profile::Fo4, bands, &mut |_| Some(image.clone()), &mut meshes, &mut mats)))
        .expect("the authored bands' assets");
    app.insert_resource(down);
    app.insert_resource(ExplosionAssets::authored("cluster", "boomspr", "ring_tex", image));

    app
}

/// A whole battle under the Stock look, with every mesh the scene made for the renderer alone taken after each frame.
#[test]
fn battle_smoke_the_stock_battle_effects_run_on_meshes_the_renderer_has_taken() {
    let mut app = battle_app();
    let mut seen = Seen::default();
    for _ in 0..at::FRAMES {
        app.update();
        seen.taken += extract_render_only_meshes(&mut app);
        seen.images_taken += extract_render_only_images(&mut app);
        tally(&mut app, &mut seen);
    }
    // Several more frames, with everything the battle left behind in the state the renderer leaves it in.
    for _ in 0..8 {
        app.update();
        seen.taken += extract_render_only_meshes(&mut app);
        seen.images_taken += extract_render_only_images(&mut app);
    }
    eprintln!("battle smoke: {seen:?}");

    // The extraction was real: the meshes of the scene made for the renderer alone were taken, and a taken mesh cannot be read.
    assert!(seen.taken >= 6, "meshes were taken: {}", seen.taken);
    let meshes = app.world().resource::<Assets<Mesh>>();
    let readable = meshes.iter().filter(|(_, m)| m.asset_usage == RenderAssetUsages::RENDER_WORLD && m.try_attribute_option(Mesh::ATTRIBUTE_POSITION.id).is_ok()).count();
    assert_eq!(readable, 0, "no render-only mesh is left readable");

    // Each effect path ran: at least one entity of its kind was spawned (a test that did nothing cannot pass).
    assert!(seen.beams >= 1, "a beam was drawn");
    assert!(seen.pulses >= 1, "a pulse was drawn");
    assert!(seen.torpedoes.len() >= 2, "both torpedoes were drawn (the one that hits and the one that expires): {:?}", seen.torpedoes);
    assert!(seen.images_taken >= 1, "the pixel data of a render-only image was taken");
    assert!(seen.muzzle_flares >= 1 && seen.impact_flares >= 1, "the beams raised their muzzle and impact flares");
    assert!(seen.hull_hit_flares >= 1, "the torpedo that flew and hit raised a hull-hit spark");
    assert!(seen.shield_caps >= 1 && seen.shield_cap_meshes >= 1, "a shield hit drew its cap");
    assert!(seen.shields_down >= 1 && seen.band_meshes >= 1, "the pool at zero drew the shields-down bands");
    assert!(seen.dying_flares >= 1, "the dying hull raised death sparks");
    assert!(seen.fireballs >= 1 && seen.fireball_sprites >= 1, "the destroyed craft's fireball was drawn");
    assert!(seen.hull_pieces >= 1, "pieces of the dead craft's hull flew off");
    assert!(seen.rings >= 1 && seen.ring_meshes >= 1, "its shockwave ring was drawn");
    assert!(seen.warp_flashes >= 1, "the warp entry's flash was made");
    assert!(seen.stretch_max > 1.5 && (seen.stretch_end - 1.0).abs() < 1e-3, "the hull stretched at warp and came back: {} to {}", seen.stretch_max, seen.stretch_end);
}
