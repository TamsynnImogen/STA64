//! Rocks with recipe surfaces: mesh parts whose texture names a recipe (the
//! asteroids' `Master*`, the dilithium moons' `Mdmoon`) switch to Armada II Refit's
//! rock look (`rock.wesl`) once their surface is baked, under the Refit look only. The Stock look draws
//! every one of them, a dilithium moon included, with the model's own materials (a moon's rock and its
//! `glowdmoon` shell through the stock hull lighting, `stock/hulls.rs`).
//!
//! Settings are Refit's defaults: ambient (0.05, 0.05, 0.07), specular 0.7 with
//! exponent 24 (times the texture's brightness and the recipe's Gloss), rim
//! (0.12, 0.14, 0.20) with exponent 3, the key x1.1; the moons' crack light is stock's
//! nimbus colour (0, 0.5, 1) x MoonCracks 4, its core whitening x1.

use bevy::asset::{embedded_asset, AssetPath};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

use crate::render::profile::{Effect, ProfileEffects, RenderProfile};

const AMBIENT: [f32; 3] = [0.05, 0.05, 0.07];
const SPEC: f32 = 0.7;
const SPEC_POW: f32 = 24.0;
const RIM: [f32; 3] = [0.12, 0.14, 0.20];
const RIM_POW: f32 = 3.0;
const SUN: f32 = 1.1;
const CRACKS: f32 = 4.0;
const CRACK_CORE: f32 = 1.0;
/// How deep the moons' cracks are, in the mesh's radii (Refit's `MoonCrackDepth`), and
/// the exponent of the light's fade up their walls (`MoonCrackFalloff`).
const CRACK_DEPTH: f32 = 0.02;
const CRACK_FALLOFF: f32 = 3.0;
/// Whether a sprite node is a moon's round nimbus (`lights.spr`: the `moonpulse` blue halo behind a
/// dilithium moon, 80 units across; the infinite moons' purple `dmooninf` is drawn under both looks).
pub fn is_moon_nimbus(sprite_node: &str) -> bool {
    sprite_node.eq_ignore_ascii_case("oreglow")
}

/// A moon's round nimbus. The original draws it (an additive billboard in the colour its animation
/// gives; read from data), so the Stock look does; Refit's look does not (`MoonNimbus=0`: the light shows
/// in the cracks instead). [`moon_nimbus`] sets `on`; `sprites::animate` hides the node while it is off.
#[derive(Component, Default)]
pub struct MoonNimbus {
    pub on: bool,
}

/// Whether the nimbus is drawn: under the Stock look only. Apps without the profile resources (the front
/// end's frame app) draw the Refit look.
pub fn nimbus_drawn(profile: Option<&RenderProfile>, effects: Option<&ProfileEffects>) -> bool {
    matches!((profile, effects), (Some(p), Some(e)) if e.implementation(*p, Effect::Scenery) == RenderProfile::Stock)
}

/// Show or hide every moon nimbus by the render profile (a toggle takes effect at once).
fn moon_nimbus(profile: Option<Res<RenderProfile>>, effects: Option<Res<ProfileEffects>>, mut nimbus: Query<&mut MoonNimbus>) {
    let want = nimbus_drawn(profile.as_deref(), effects.as_deref());
    for mut n in &mut nimbus {
        if n.on != want {
            n.on = want;
        }
    }
}

/// The material name of a dilithium moon's glow shell.
pub fn is_moon_shell(material: &str) -> bool {
    material.eq_ignore_ascii_case("glowdmoon")
}

/// The glow shell as Refit draws it by default (`MoonShell=dark`): dark and opaque, so
/// the rock's cut-outs show black where the cracks' light is not. Under the Refit look only; the Stock look
/// draws the shell with the model's lighting material.
pub fn shell_material(two_sided: bool) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::BLACK,
        unlit: true,
        double_sided: two_sided,
        cull_mode: if two_sided { None } else { Some(bevy::render::render_resource::Face::Back) },
        ..default()
    }
}

/// Which part of a dilithium moon a mesh part is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoonKind {
    /// The rock (texture with a cut-out net of fissures).
    Rock,
    /// The `glowdmoon` shell seen through the cut-outs.
    Shell,
}

/// A part of a dilithium moon, with the model's own material, which the Stock look draws and the Refit look
/// replaces (the rock by [`RockMaterial`], the shell by [`shell_material`]).
#[derive(Component)]
pub struct MoonPart {
    pub source: Handle<StandardMaterial>,
    pub kind: MoonKind,
}

/// The shell wears Refit's dark material.
#[derive(Component)]
struct MoonDark;

/// Give moon shells the look the profile says: Refit's dark opaque shell, or (Stock) the model's own
/// material back, which the hull look then lights from the SOD's lighting material. Idempotent each frame,
/// after the hull look has given new parts their material.
fn moon_shell_look(
    mut commands: Commands,
    profile: Option<Res<RenderProfile>>,
    effects: Option<Res<ProfileEffects>>,
    mut standard: ResMut<Assets<StandardMaterial>>,
    mut dark: Local<Option<(bool, Handle<StandardMaterial>)>>,
    parts: Query<(Entity, &MoonPart, Has<MoonDark>)>,
) {
    let stock = nimbus_drawn(profile.as_deref(), effects.as_deref());
    for (e, part, is_dark) in &parts {
        if part.kind != MoonKind::Shell || stock != is_dark {
            continue;
        }
        // The view can queue the removal of this moon and its children in the same update.
        let mut c = commands.entity(e);
        if stock {
            c.try_remove::<(MoonDark, crate::render::hulls::HullSource)>().try_insert(MeshMaterial3d(part.source.clone()));
        } else {
            let two_sided = standard.get(&part.source).is_some_and(|m| m.double_sided);
            let handle = match &*dark {
                Some((t, h)) if *t == two_sided => h.clone(),
                _ => {
                    let h = standard.add(shell_material(two_sided));
                    *dark = Some((two_sided, h.clone()));
                    h
                }
            };
            c.try_insert((MoonDark, MeshMaterial3d(handle)))
                .try_remove::<(MeshMaterial3d<crate::render::hulls::HullMaterial>, crate::render::hulls::HullSource)>();
        }
    }
}

#[derive(Clone, Copy, Default, ShaderType, Debug)]
pub struct RockParams {
    pub amb: Vec4,
    pub shine: Vec4,
    pub rim: Vec4,
    pub ddir0: Vec4,
    pub dcol0: Vec4,
    pub ddir1: Vec4,
    pub dcol1: Vec4,
    pub row0: Vec4,
    pub row1: Vec4,
    pub row2: Vec4,
    pub ctr: Vec4,
    pub glow: Vec4,
    pub misc: Vec4,
    pub ext: Vec4,
    pub core: Vec4,
    pub spill: Vec4,
    /// The game's out-of-sight lighting material (#1146, `light.odf`'s `ghost*` keys; read from data): rgb ambient,
    /// w 1 when all three colours are given (else the mesh tag's factor scales the light).
    pub ghost_a: Vec4,
    pub ghost_d: Vec4,
    pub ghost_s: Vec4,
}

/// `params` with the out-of-sight lighting keys put in; incomplete or no keys clear them (the mesh tag's factor then
/// applies).
pub fn with_ghost_keys(mut p: RockParams, keys: Option<&sta_content::GhostLighting>) -> RockParams {
    (p.ghost_a, p.ghost_d, p.ghost_s) = (Vec4::ZERO, Vec4::ZERO, Vec4::ZERO);
    if let Some(sta_content::GhostLighting { ambient: Some(a), diffuse: Some(d), specular: Some(s), .. }) = keys {
        p.ghost_a = Vec3::from(*a).extend(1.0);
        p.ghost_d = Vec3::from(*d).extend(0.0);
        p.ghost_s = Vec3::from(*s).extend(0.0);
    }
    p
}

/// The out-of-sight lighting keys of the mounted layers, kept in `cache` and read again when the mount changed
/// (another mod or game mounted in the same session must not keep the first one's keys).
fn ghost_keys(cache: &mut Option<Option<sta_content::GhostLighting>>, mount_changed: bool, vfs: &sta_vfs::Vfs) -> Option<sta_content::GhostLighting> {
    if mount_changed {
        *cache = None;
    }
    *cache.get_or_insert_with(|| sta_content::GhostLighting::load(vfs, &sta_content::OdfIndex::build(vfs).0).0)
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct RockMaterial {
    #[uniform(0)]
    pub params: RockParams,
    #[texture(1, dimension = "cube")]
    #[sampler(2)]
    pub albedo: Option<Handle<Image>>,
    #[texture(3, dimension = "cube")]
    #[sampler(4)]
    pub relief: Option<Handle<Image>>,
}

impl Material for RockMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(AssetPath::parse("embedded://sta64_render/render/rock.wesl").into_owned())
    }
}

/// A mesh part that takes a recipe surface once baked: the recipe's name, and the
/// mesh's centre (Bevy local space) and 1 / its extent per axis (local units).
#[derive(Component, Clone)]
pub struct RockPart {
    pub recipe: String,
    pub centre: Vec3,
    pub inv_extent: Vec3,
    /// Part of a dilithium moon (its model has the `glowdmoon` shell): it is also a [`MoonPart`], and takes the
    /// stock hull look under the Stock look like the rest of the model.
    pub moon: bool,
}

/// The part's rock material, shared by every part of the same mesh and recipe (the
/// instance's axes and centre come from its own transform in `rock.wesl`, so a tumbling rock
/// rewrites nothing and the rocks of a mesh draw together).
#[derive(Component)]
struct RockMat;

/// The rock materials made so far, by recipe and the mesh's centre and extents.
#[derive(Resource, Default)]
struct RockMaterials(std::collections::HashMap<MaterialKey, Handle<RockMaterial>>);

type MaterialKey = (String, [u32; 3], [u32; 3]);

/// The shared materials go with the match: once no part uses a rock material, they are dropped
/// (a later map or mod makes its own).
fn forget(mut shared: ResMut<RockMaterials>, parts: Query<(), With<RockMat>>) {
    if !shared.0.is_empty() && parts.is_empty() {
        shared.0.clear();
    }
}

/// What a part's material depends on: parts with the same key share one (the per-instance
/// axes and centre are not part of it, they come from the instance's transform).
fn material_key(part: &RockPart) -> MaterialKey {
    (part.recipe.to_ascii_lowercase(), part.centre.to_array().map(f32::to_bits), part.inv_extent.to_array().map(f32::to_bits))
}

pub struct RockPlugin;

impl Plugin for RockPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "rock.wesl");
        app.add_plugins(MaterialPlugin::<RockMaterial>::default())
            .init_resource::<RockMaterials>()
            .add_systems(Update, (apply.after(crate::render::surfaces::poll), revert_to_stock, forget, moon_nimbus).after_weak(crate::render::profile::ProfileKey))
            .add_systems(Update, moon_shell_look.after(crate::render::hulls::HullApply))
            .add_systems(PostUpdate, update.after(TransformSystems::Propagate));
    }
}

/// A part waiting for its surface: the part and the material it has now.
type WaitingPart = (Entity, &'static RockPart, Option<&'static MeshMaterial3d<StandardMaterial>>, Option<&'static MoonPart>);

/// Swap waiting parts to their rock material when the surface is ready.
#[allow(clippy::too_many_arguments)]
fn apply(
    mut commands: Commands,
    vfs: Res<crate::shared::mounted::Mounted>,
    mut surfaces: ResMut<crate::render::surfaces::Surfaces>,
    parts: Query<WaitingPart, Without<RockMat>>,
    mut materials: ResMut<Assets<RockMaterial>>,
    mut shared: ResMut<RockMaterials>,
    profile: Option<Res<RenderProfile>>,
    effects: Option<Res<ProfileEffects>>,
    mut ghost_keys: Local<Option<Option<sta_content::GhostLighting>>>,
) {
    // A new mount brings its own keys: the cache is dropped and the materials made under the old one are updated.
    if vfs.is_changed() {
        *ghost_keys = None;
        if !shared.0.is_empty() {
            let keys = self::ghost_keys(&mut ghost_keys, true, &vfs.0);
            for h in shared.0.values() {
                if let Some(mut m) = materials.get_mut(h) {
                    m.params = with_ghost_keys(m.params, keys.as_ref());
                }
            }
        }
    }
    let stock = nimbus_drawn(profile.as_deref(), effects.as_deref());
    if stock {
        return;
    }
    for (e, part, old, moon) in &parts {
        // A moon's rock was waiting under the stock hull look: its own material is the way back.
        let old = old.map(|o| o.0.clone()).or(moon.map(|m| m.source.clone()));
        let Some(b) = surfaces.request(&vfs.0, &part.recipe, crate::render::surfaces::ROCK_FACE) else { continue };
        let key = material_key(part);
        if let Some(m) = shared.0.get(&key) {
            to_rock(&mut commands, e, old, m.clone());
            continue;
        }
        let r = &b.recipe;
        let cut = r.cut > 0.0;
        let params = RockParams {
            amb: Vec3::from(AMBIENT).extend(1.0),
            ctr: part.centre.extend(1.0),
            shine: Vec4::new(SPEC, SPEC_POW, RIM_POW, SUN),
            rim: Vec3::from(RIM).extend(0.0),
            glow: Vec4::new(r.glow[0], r.glow[1], r.glow[2], 0.0),
            misc: Vec4::new(r.depth, 0.0, if cut { 1.0 } else { 0.0 }, if r.triplanar { 1.0 } else { 0.0 }),
            ext: part.inv_extent.extend(r.gloss),
            // The moons' cracks lit from inside; the recipe's glow takes the light's hue.
            core: if cut { (Vec3::new(0.0, 0.5, 1.0) * CRACKS).extend(r.cut.max(1e-3)) } else { Vec4::ZERO },
            spill: Vec4::new(1.0, CRACK_CORE, if cut { CRACK_DEPTH } else { 0.0 }, CRACK_FALLOFF),
            ..default()
        };
        // The game's out-of-sight lighting, read once from the mounted layers (#1146).
        let keys = self::ghost_keys(&mut ghost_keys, false, &vfs.0);
        let params = with_ghost_keys(params, keys.as_ref());
        let m = materials.add(RockMaterial {
            params,
            albedo: Some(b.albedo.clone()),
            relief: Some(b.relief.clone()),
        });
        shared.0.insert(key, m.clone());
        to_rock(&mut commands, e, old, m);
    }
}

/// The part's original material, kept while it wears a rock material so the Stock look can give it back.
#[derive(Component)]
struct StockMaterial(Handle<StandardMaterial>);

fn to_rock(commands: &mut Commands, e: Entity, old: Option<Handle<StandardMaterial>>, rock: Handle<RockMaterial>) {
    let mut c = commands.entity(e);
    // A moon's rock may already wear the hull look (it is drawn with it until its surface is baked).
    // `try_`: a unit or a scenery object that goes takes its parts with it in the same frame.
    c.try_insert((RockMat, MeshMaterial3d(rock)))
        .try_remove::<(MeshMaterial3d<StandardMaterial>, MeshMaterial3d<crate::render::hulls::HullMaterial>, crate::render::hulls::HullSource)>();
    if let Some(old) = old {
        c.try_insert(StockMaterial(old));
    }
}

/// After a switch to the Stock look, rocks that took the recipe surface under Refit's get their own material
/// back, the moons' rocks included (the hull look then lights them from their SOD material).
fn revert_to_stock(
    mut commands: Commands,
    profile: Option<Res<RenderProfile>>,
    effects: Option<Res<ProfileEffects>>,
    parts: Query<(Entity, &RockPart, &StockMaterial), With<RockMat>>,
) {
    if !nimbus_drawn(profile.as_deref(), effects.as_deref()) {
        return;
    }
    for (e, _part, stock) in &parts {
        commands.entity(e).try_insert(MeshMaterial3d(stock.0.clone())).try_remove::<(RockMat, MeshMaterial3d<RockMaterial>, StockMaterial)>();
    }
}

/// What the shared materials were last written with: the lights, how many materials.
type LastWrite = Option<(Vec<[f32; 7]>, usize)>;

/// Each frame: the lights, into the shared materials, when they changed (a write re-uploads a
/// material: there are a few dozen, not one per rock). The eye is not written: the shader reads
/// the world position of the view being drawn (#1251), so a camera move touches no material.
fn update(
    lights: Query<(&GlobalTransform, &DirectionalLight)>,
    shared: Res<RockMaterials>,
    mut materials: ResMut<Assets<RockMaterial>>,
    mut last: Local<LastWrite>,
    switches: Option<Res<crate::render::quality::PerfSwitches>>,
) {
    if switches.is_some_and(|s| s.freeze_rock_materials) {
        return;
    }
    let mut ls: Vec<(Vec3, Vec3, f32)> = lights
        .iter()
        .map(|(t, l)| {
            let c = l.color.to_linear();
            (t.forward().as_vec3(), Vec3::new(c.red, c.green, c.blue), l.illuminance)
        })
        .collect();
    ls.sort_by(|a, b| b.2.total_cmp(&a.2));
    let sig: Vec<[f32; 7]> = ls.iter().map(|l| [l.0.x, l.0.y, l.0.z, l.1.x, l.1.y, l.1.z, l.2]).collect();
    let moved = match &*last {
        Some((s, n)) => *s != sig || *n != shared.0.len(),
        None => true,
    };
    if !moved {
        return;
    }
    *last = Some((sig, shared.0.len()));
    let key = ls.first().copied().unwrap_or((Vec3::NEG_Y, Vec3::ONE, 1.0));
    let fill = ls.get(1).map(|f| (f.0, f.1 * (f.2 / key.2.max(1e-3)))).unwrap_or((Vec3::Y, Vec3::ZERO));
    for h in shared.0.values() {
        let Some(mut m) = materials.get_mut(h) else { continue };
        let p = &mut m.params;
        p.ddir0 = key.0.extend(1.0);
        p.dcol0 = key.1.extend(0.0);
        p.ddir1 = fill.0.extend(0.0);
        p.dcol1 = fill.1.extend(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Regression guard (counts, not speed): the rocks of one mesh share one material, so
    /// an asteroid field is a few draws, not one per rock, and a tumbling rock rewrites
    /// nothing. Instances of a mesh differ in transform only, which is not in the key.
    #[test]
    fn rocks_of_one_mesh_share_a_material_and_other_meshes_do_not() {
        let part = |recipe: &str, c: f32| RockPart { recipe: recipe.into(), centre: Vec3::new(c, 0.0, 1.0), inv_extent: Vec3::splat(0.5), moon: false };
        let keys: std::collections::HashSet<_> = (0..600).map(|_| material_key(&part("masterrock", 3.0))).collect();
        assert_eq!(keys.len(), 1, "600 instances of one mesh: one material");
        assert_ne!(material_key(&part("masterrock", 3.0)), material_key(&part("masterrock", 4.0)));
        assert_ne!(material_key(&part("masterrock", 3.0)), material_key(&part("mdmoon", 3.0)));
    }

    fn nimbus_on(profile: Option<RenderProfile>) -> bool {
        let mut app = App::new();
        let mut effects = ProfileEffects::default();
        effects.register_stock(Effect::Scenery);
        if let Some(p) = profile {
            app.insert_resource(p).insert_resource(effects);
        }
        app.add_systems(Update, moon_nimbus);
        let nimbus = app.world_mut().spawn(MoonNimbus::default()).id();
        app.update();
        app.world().get::<MoonNimbus>(nimbus).unwrap().on
    }

    /// The original draws the moon's blue nimbus (`oreglow`, `lights.spr`; read from data); the Stock look
    /// does, Refit's look (and an app without the profile resources) hides it, as Refit's `MoonNimbus=0`.
    #[test]
    fn moon_nimbus_is_shown_under_the_stock_look_only() {
        assert!(nimbus_on(Some(RenderProfile::Stock)));
        assert!(!nimbus_on(Some(RenderProfile::Refit)));
        assert!(!nimbus_on(None));
        assert!(is_moon_nimbus("oreglow") && is_moon_nimbus("OreGlow") && !is_moon_nimbus("dmooninf"));
    }

    /// The Stock look never gives a rock the recipe surface, a dilithium moon's included: the moon is drawn
    /// with the model's own materials (the stock hull look), as the original draws it. Before this the moon
    /// kept Refit's lit-cracks surface and dark shell under Stock.
    #[test]
    fn stock_look_gives_no_rock_the_recipe_surface() {
        use crate::render::surfaces::Surfaces;
        let mut app = App::new();
        let mut effects = ProfileEffects::default();
        effects.register_stock(Effect::Scenery);
        app.insert_resource(effects)
            .insert_resource(RenderProfile::Stock)
            .insert_resource(crate::shared::mounted::Mounted(sta_vfs::Vfs::default()))
            .init_resource::<Surfaces>()
            .init_resource::<RockMaterials>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<RockMaterial>>()
            .init_resource::<Assets<crate::render::planet::PlanetMaterial>>()
            .add_systems(Update, (crate::render::planet::add_surface_systems(), apply).chain());
        // `mdmoon` is a bundled recipe; the same recipe on a non-moon part stands for an asteroid.
        let part = |moon| RockPart { recipe: "mdmoon".into(), centre: Vec3::ZERO, inv_extent: Vec3::ONE, moon };
        let moon = app.world_mut().spawn(part(true)).id();
        let asteroid = app.world_mut().spawn(part(false)).id();
        for _ in 0..60 {
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(app.world().get::<RockMat>(moon).is_none(), "a moon took Refit's surface under Stock");
        assert!(app.world().get::<RockMat>(asteroid).is_none());
        // Refit's look: both take it.
        app.insert_resource(RenderProfile::Refit);
        let mut ready = false;
        for _ in 0..600 {
            app.update();
            if app.world().get::<RockMat>(moon).is_some() && app.world().get::<RockMat>(asteroid).is_some() {
                ready = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(ready, "the recipe surface was never uploaded under the Refit look");
    }

    /// A run-time look switch Stock -> Refit -> Stock: rocks take the recipe surface under Refit and get their
    /// own material back under Stock, the moon's rock too (it may have been waiting under the hull look, with no
    /// `StandardMaterial` on the part, and then gets it back from its `MoonPart`).
    #[test]
    fn a_look_round_trip_gives_every_rock_its_material_back() {
        use crate::render::surfaces::Surfaces;
        let mut app = App::new();
        let mut effects = ProfileEffects::default();
        effects.register_stock(Effect::Scenery);
        app.insert_resource(effects)
            .insert_resource(RenderProfile::Stock)
            .insert_resource(crate::shared::mounted::Mounted(sta_vfs::Vfs::default()))
            .init_resource::<Surfaces>()
            .init_resource::<RockMaterials>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<RockMaterial>>()
            .init_resource::<Assets<crate::render::planet::PlanetMaterial>>()
            .add_systems(Update, (crate::render::planet::add_surface_systems(), apply, revert_to_stock).chain());
        let own = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
        let part = |moon| RockPart { recipe: "mdmoon".into(), centre: Vec3::ZERO, inv_extent: Vec3::ONE, moon };
        let asteroid = app.world_mut().spawn((part(false), MeshMaterial3d(own.clone()))).id();
        // The moon's rock under the hull look: no standard material on the part, the source on its `MoonPart`.
        let moon = app.world_mut().spawn((part(true), MoonPart { source: own.clone(), kind: MoonKind::Rock })).id();
        let run_until = |app: &mut App, done: &dyn Fn(&App) -> bool| {
            for _ in 0..600 {
                app.update();
                if done(app) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            panic!("the surface never arrived");
        };
        app.update();
        assert!(app.world().get::<RockMat>(asteroid).is_none() && app.world().get::<RockMat>(moon).is_none());
        app.insert_resource(RenderProfile::Refit);
        run_until(&mut app, &|a| a.world().get::<RockMat>(asteroid).is_some() && a.world().get::<RockMat>(moon).is_some());
        assert!(app.world().get::<MeshMaterial3d<StandardMaterial>>(asteroid).is_none());
        app.insert_resource(RenderProfile::Stock);
        app.update();
        for e in [asteroid, moon] {
            assert!(app.world().get::<RockMat>(e).is_none());
            assert_eq!(app.world().get::<MeshMaterial3d<StandardMaterial>>(e).map(|m| m.0.id()), Some(own.id()));
            assert!(app.world().get::<MeshMaterial3d<RockMaterial>>(e).is_none());
        }
    }

    /// The moon's glow shell: its own material under Stock (lit from the SOD's lighting material by the hull look),
    /// Refit's dark opaque one under Refit, and back.
    #[test]
    fn the_shell_is_dark_under_refit_only() {
        let mut app = App::new();
        let mut effects = ProfileEffects::default();
        effects.register_stock(Effect::Scenery);
        app.insert_resource(effects).insert_resource(RenderProfile::Stock).init_resource::<Assets<StandardMaterial>>().add_systems(Update, moon_shell_look);
        let own = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::srgb(0.0, 0.5, 1.0), ..default() });
        let shell = app.world_mut().spawn((MoonPart { source: own.clone(), kind: MoonKind::Shell }, MeshMaterial3d(own.clone()))).id();
        let rock = app.world_mut().spawn((MoonPart { source: own.clone(), kind: MoonKind::Rock }, MeshMaterial3d(own.clone()))).id();
        let material = |app: &App, e: Entity| app.world().get::<MeshMaterial3d<StandardMaterial>>(e).unwrap().0.id();
        app.update();
        assert_eq!(material(&app, shell), own.id(), "Stock keeps the model's material");
        app.insert_resource(RenderProfile::Refit);
        app.update();
        let dark = material(&app, shell);
        assert_ne!(dark, own.id());
        assert!(app.world().get::<MoonDark>(shell).is_some());
        let m = app.world().resource::<Assets<StandardMaterial>>().get(dark).unwrap();
        assert!(m.unlit && m.base_color == Color::BLACK);
        assert_eq!(material(&app, rock), own.id(), "only the shell is replaced here");
        app.insert_resource(RenderProfile::Stock);
        app.update();
        assert_eq!(material(&app, shell), own.id());
        assert!(app.world().get::<MoonDark>(shell).is_none());
    }

    #[test]
    fn changing_a_moon_shell_tolerates_removal_of_its_parent_in_the_same_update() {
        #[derive(Component)]
        struct ReplacedMoon;

        fn remove_replaced_moons(mut commands: Commands, moons: Query<Entity, With<ReplacedMoon>>) {
            for moon in &moons {
                commands.entity(moon).despawn();
            }
        }

        let mut app = App::new();
        let mut effects = ProfileEffects::default();
        effects.register_stock(Effect::Scenery);
        app.insert_resource(effects)
            .insert_resource(RenderProfile::Refit)
            .init_resource::<Assets<StandardMaterial>>()
            .add_systems(Update, (remove_replaced_moons, moon_shell_look).chain_ignore_deferred());
        let own = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
        let moon = app.world_mut().spawn(ReplacedMoon).id();
        let removed = app.world_mut().spawn((ChildOf(moon), MoonPart { source: own.clone(), kind: MoonKind::Shell })).id();
        let retained = app.world_mut().spawn(MoonPart { source: own.clone(), kind: MoonKind::Shell }).id();

        app.update();
        assert!(app.world().get_entity(removed).is_err());
        assert!(app.world().get::<MoonDark>(retained).is_some());

        let moon = app.world_mut().spawn(ReplacedMoon).id();
        let removed = app.world_mut().spawn((ChildOf(moon), MoonPart { source: own.clone(), kind: MoonKind::Shell }, MoonDark)).id();
        app.insert_resource(RenderProfile::Stock);
        app.update();
        assert!(app.world().get_entity(removed).is_err());
        assert!(app.world().get::<MoonDark>(retained).is_none());
        assert_eq!(app.world().get::<MeshMaterial3d<StandardMaterial>>(retained).map(|m| m.0.id()), Some(own.id()));
    }

    /// Parts that go in the frame their material changes, to the recipe surface or back, stop nothing.
    #[test]
    fn changing_a_rocks_material_tolerates_its_removal_in_the_same_update() {
        #[derive(Component)]
        struct Going;
        #[derive(Component)]
        struct Waiting(Handle<StandardMaterial>);

        fn take_away(mut commands: Commands, going: Query<Entity, With<Going>>) {
            for e in &going {
                commands.entity(e).despawn();
            }
        }
        fn dress(mut commands: Commands, waiting: Query<(Entity, &Waiting), Without<RockMat>>) {
            for (e, w) in &waiting {
                to_rock(&mut commands, e, Some(w.0.clone()), Handle::default());
            }
        }

        let mut world = World::new();
        let mut effects = ProfileEffects::default();
        effects.register_stock(Effect::Scenery);
        world.insert_resource(effects);
        world.insert_resource(RenderProfile::Stock);
        let own = Assets::<StandardMaterial>::default().add(StandardMaterial::default());
        let part = RockPart { recipe: "r".into(), centre: Vec3::ZERO, inv_extent: Vec3::ONE, moon: false };
        let gone = world.spawn((part.clone(), Waiting(own.clone()), Going)).id();
        let kept = world.spawn((part, Waiting(own.clone()))).id();
        let mut to_surface = Schedule::default();
        to_surface.add_systems((take_away, dress).chain_ignore_deferred());
        to_surface.run(&mut world);
        assert!(world.get_entity(gone).is_err());
        assert!(world.get::<RockMat>(kept).is_some());

        let (gone, kept) = {
            let part = world.get::<RockPart>(kept).unwrap().clone();
            (kept, world.spawn((part, RockMat, StockMaterial(own.clone()))).id())
        };
        world.entity_mut(gone).insert(Going);
        let mut back = Schedule::default();
        back.add_systems((take_away, revert_to_stock).chain_ignore_deferred());
        back.run(&mut world);
        assert!(world.get_entity(gone).is_err());
        assert_eq!(world.get::<MeshMaterial3d<StandardMaterial>>(kept).map(|m| m.0.id()), Some(own.id()));
    }

    #[derive(Resource, Default)]
    struct ModifiedCount(usize);

    fn count_modified(mut events: MessageReader<AssetEvent<RockMaterial>>, mut count: ResMut<ModifiedCount>) {
        count.0 += events.read().filter(|e| matches!(e, AssetEvent::Modified { .. })).count();
    }

    /// Moving the camera rewrites no rock material: the shader reads the eye from the view being drawn
    /// (#1251). The control is a light change, which still rewrites them.
    #[test]
    fn moving_the_camera_changes_no_rock_material() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app.init_asset::<RockMaterial>().init_asset::<Image>().init_resource::<RockMaterials>().init_resource::<ModifiedCount>();
        app.add_systems(PostUpdate, (update.after(TransformSystems::Propagate), count_modified).chain());
        let camera = app.world_mut().spawn((Camera3d::default(), GlobalTransform::default())).id();
        let light = app.world_mut().spawn((DirectionalLight::default(), GlobalTransform::default())).id();
        let handle = app.world_mut().resource_mut::<Assets<RockMaterial>>().add(RockMaterial { params: RockParams::default(), albedo: None, relief: None });
        app.world_mut().resource_mut::<RockMaterials>().0.insert(("rock".into(), [0; 3], [0; 3]), handle);
        for _ in 0..4 {
            app.update();
        }
        app.world_mut().resource_mut::<ModifiedCount>().0 = 0;
        for step in 1..=5 {
            app.world_mut().entity_mut(camera).insert(GlobalTransform::from(Transform::from_xyz(40.0 * step as f32, 7.0, -3.0)));
            app.update();
        }
        app.update();
        assert_eq!(app.world().resource::<ModifiedCount>().0, 0, "a camera move marked a rock material changed");
        app.world_mut().entity_mut(light).insert(GlobalTransform::from(Transform::from_xyz(1.0, 2.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y)));
        app.update();
        app.update();
        assert!(app.world().resource::<ModifiedCount>().0 > 0, "a light change should still rewrite the materials");
    }

    /// #1146: the out-of-sight lighting keys go into the rock material only when all three colours are given;
    /// without them the shader falls back on the mesh tag's factor.
    #[test]
    fn the_ghost_keys_go_into_the_material_only_when_all_three_colours_are_given() {
        use sta_content::GhostLighting;
        let full = GhostLighting { ambient: Some([0.25, 0.5, 0.75]), diffuse: Some([1.0, 2.0, 3.0]), specular: Some([4.0, 5.0, 6.0]), team_factor: Some(0.5) };
        let p = with_ghost_keys(RockParams::default(), Some(&full));
        assert_eq!((p.ghost_a, p.ghost_d.truncate(), p.ghost_s.truncate()), (Vec4::new(0.25, 0.5, 0.75, 1.0), Vec3::new(1.0, 2.0, 3.0), Vec3::new(4.0, 5.0, 6.0)));
        let partial = GhostLighting { specular: None, ..full };
        for keys in [Some(&partial), None] {
            let p = with_ghost_keys(RockParams::default(), keys);
            assert_eq!((p.ghost_a, p.ghost_d, p.ghost_s), (Vec4::ZERO, Vec4::ZERO, Vec4::ZERO), "{keys:?}: the factor of the tag applies");
        }
    }

    /// #1146 (review D1): the keys are read again when the mount changes, so a mod or game mounted later in the same
    /// session does not keep the first one's keys (or their absence); an unchanged mount reads nothing again.
    #[test]
    fn the_ghost_keys_are_read_again_when_the_mount_changes() {
        use sta_content::GhostLighting;
        let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/scratch/ghost-keys-remount");
        let mount = |name: &str, light: Option<&str>| {
            let root = base.join(name);
            let dir = root.join("odf/other");
            std::fs::create_dir_all(&dir).unwrap();
            if let Some(text) = light {
                std::fs::write(dir.join("light.odf"), text).unwrap();
            }
            std::fs::write(dir.join("keep.odf"), "x = 1\n").unwrap();
            let mut vfs = sta_vfs::Vfs::default();
            vfs.push_dir(name.into(), root).unwrap();
            vfs
        };
        let first = mount("first", Some("ghostAmbient = 0.25 0.25 0.25\nghostDiffuse = 0.5 0.5 0.5\nghostSpecular = 0 0 0\n"));
        let second = mount("second", Some("ghostAmbient = 0.75 0.75 0.75\nghostDiffuse = 1 1 1\nghostSpecular = 0 0 0\n"));
        let none = mount("none", None);
        let mut cache: Option<Option<GhostLighting>> = None;
        let a = ghost_keys(&mut cache, true, &first).expect("the first mount's keys");
        assert_eq!(a.ambient, Some([0.25; 3]));
        // The same mount, not changed: the cache answers (a second mount given here is not looked at).
        assert_eq!(ghost_keys(&mut cache, false, &second), Some(a));
        // A new mount: its own keys, and then none at all for a mount without the file.
        assert_eq!(ghost_keys(&mut cache, true, &second).unwrap().ambient, Some([0.75; 3]));
        assert_eq!(ghost_keys(&mut cache, true, &none), None);
        assert_eq!(ghost_keys(&mut cache, false, &first), None, "and that is kept until the mount changes again");
    }

    #[test]
    fn rock_shader_validates() {
        // The mesh transform and the view come from Bevy's own shader library: stubs stand in for them.
        let src = include_str!("rock.wesl")
            .replace("constants::MATERIAL_BIND_GROUP", "3")
            .replace("import bevy_pbr::render::mesh_functions::{get_world_from_local, get_tag};", "fn get_world_from_local(i: u32) -> mat4x4<f32> { return mat4x4<f32>(); }\nfn get_tag(i: u32) -> u32 { return 0u; }")
            .replace("import bevy_pbr::render::mesh_view_bindings::view;", "struct ViewStub { world_position: vec3<f32> }\nvar<private> view: ViewStub;");
        let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{e:?}"));
    }

    #[test]
    fn shader_path_matches_embedded_registration() {
        let registered = bevy::asset::embedded_path!("src", "rock.wesl");
        assert_eq!(registered.to_string_lossy().replace('\\', "/"), "sta64_render/render/rock.wesl");
    }
}
