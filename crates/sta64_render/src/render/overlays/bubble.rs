//! The Armada II Stock-look selection bubble (#1046): a disc under the unit and a ring around it,
//! two passes of one translucent ellipsoid.
//!
//! Rules (grades: M measured on the running original, S read from the executable, static, P stated
//! by a player, I interim: STA64's stand-in until the named item lands):
//! - Mesh: the install's `select` model through the VFS, so a mod that supplies another shape changes
//!   the bubble [S, read from data at run time]. It is recentred on the middle of its bounds at load
//!   (a mod's shape may be off-centre; the draw order below relies on a centred mesh) [STA64's rule].
//!   Without the model an authored ellipsoid is drawn [I].
//! - Size: the unit's shield ellipsoid semi-axes, each at least [`MIN_AXIS`], times
//!   [`FIT`] over the mesh's bounding radius [S]. Its centre and axes come from the same fitted
//!   hull as shield impacts. With no fit, the model box uses [`BOX_TO_SHIELD`] [I]. The minimum
//!   applies after model scale here [I: the original's order is unverified].
//! - Roots (`Profile::Fo4`): a craft's non-zero `shieldScale` multiplies the size again, after the minimum
//!   [S: the engine divides the mesh radius by the key; other games and non-craft objects: unchanged]
//!   ([`shield_scale_factor`]).
//! - Pass 1 (inner, scale 1): selected craft, its relation colour times the damage pulse; selected
//!   non-craft, the team colour times [`DIM`]; hovered only, black. Pass 2 (outer, scale
//!   [`OUTER_SCALE`]): hovered, the full team colour; else a selected craft, the team colour times
//!   [`DIM`]; else none [M for craft and the four states, S for non-craft]. Pass 1 and a dimmed pass 2
//!   take [`PROFILE_FACTOR`]; the full hover colour does not [M].
//! - Additive, flat, unlit. The shell is hidden inside the disc and only the ring shows, and nothing
//!   is added over hull pixels [M: the outcome]. That pass 1 writes depth, even when black, and that
//!   only front faces are culled with a strict depth test are the mechanism inferred from that
//!   outcome, not measured themselves [S for the strict compare].
//! - Only the inner pass pulses; the ring is steady [M]. The pulse runs on real time, also while the
//!   game is paused [S: the display tick].
//! - Follows the unit's rotation (a child of the unit root). Not drawn while a cineractive runs [S].
//!   Drawn by the main camera only: the bubble is on [`OVERLAY_LAYER`] like the other selection
//!   overlays, so the action camera's window has none [S: main view only].
//! - Warp uses the same interim longitudinal stretch as shield impacts. The co-player blink
//!   and team 0's colour in a real game remain open.
//!
//! Active under the Armada II look ([`super::armada2_look`], the one gate shared with the hover
//! readout) only. Armada I and the Fleet Operations games (3.x, 4 and Roots) take the marker ([`super::marker`], which
//! sizes their bracket by the same rule and, in Roots, `shieldScale`); the Remaster look keeps the team annulus.
//!
//! Depth in Bevy: the material draws in the transparent phase, sorted back to front by the mesh
//! centre plus a bias. Both passes share the centre (the mesh is recentred), so the outer pass gets
//! a bias above the inner one, and the inner pipeline sets depth write on. Opaque hulls, drawn
//! before, have written depth. A large bias common to both passes ([`SORT_BIAS`]) draws the bubble
//! after every other transparent item, so a beam or glow passing behind a selected ship is not cut
//! by the inner pass's depth write. That order is STA64's rule; what the original shows there is
//! not measured. Between several bubbles the order stays back to front, and a nearer unit's
//! pixels behind a farther unit's far surface are dropped: not measured either.

use std::collections::{BTreeMap, BTreeSet};

use bevy::camera::visibility::RenderLayers;
use bevy::asset::{AssetPath, RenderAssetUsages, embedded_asset};
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, CompareFunction, Face, PrimitiveTopology, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use sta_sim::EntityId;
use sta_sim::view::Relation;

use super::{ModelBounds, SelectionPalette, armada2_look};
use crate::app::GameSet;
use crate::shared::selection::{HoveredUnit, Standing, standing};
use crate::render::action_camera::OVERLAY_LAYER;
use crate::render::fx::impacts::ShieldHull;
use crate::render::units::{HullShare, MarkColour, SelectRadius, TeamColour};
use crate::sim_link::{Selection, SimEntities, SimLink};
use crate::shared::ui_profile::UiProfile;
use crate::shared::mounted::Mounted;

/// The shield ellipsoid's smallest semi-axis [S].
pub const MIN_AXIS: f32 = 15.0;
/// The bubble's size over the shield ellipsoid [S].
pub const FIT: f32 = 1.2;
/// The outer pass over the inner [S, M: the ratio of the two widths].
pub const OUTER_SCALE: f32 = 1.1;
/// Model box half-extent to shield semi-axis when the fitted hull is unavailable [I].
pub const BOX_TO_SHIELD: f32 = 1.732_050_8;
/// The dim factor of a team colour and the pulse's base level [M].
pub const DIM: f32 = 0.25;
/// The pulse's amplitude per unit of missing hull [M].
pub const PULSE_AMPLITUDE: f32 = 0.2;
/// The profile's brightness factor: the stock default of a graphics-options slider [S: its label is
/// not identified]. Replace when settings carry it.
pub const PROFILE_FACTOR: f32 = 0.625;
/// Relation colours of a selected craft's inner pass [M for enemy and ally, S for neutral].
pub const ENEMY: Vec3 = Vec3::new(0.7, 0.0, 1.0);
pub const NEUTRAL: Vec3 = Vec3::new(0.0, 0.7, 1.0);
pub const ALLY: Vec3 = Vec3::new(0.6, 0.6, 0.6);
/// Sort bias common to both passes: far above any view distance of a scene, so the bubble draws after
/// every other transparent item [STA64's rule; the original's order is not measured].
const SORT_BIAS: f32 = 100_000.0;
/// The outer pass's extra bias, so it draws after the inner one. Both centres coincide (the mesh is
/// recentred), so any positive step works; the f32 spacing at [`SORT_BIAS`] is about 0.008.
const OUTER_STEP: f32 = 1.0;
/// The team colour of a unit without one [STA64's stand-in, interim].
const FALLBACK_TEAM: Vec3 = Vec3::splat(0.9);

/// Which of the two passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pass {
    Inner,
    Outer,
}

/// A bubble pass under unit `unit`'s root.
#[derive(Component, Debug, Clone, Copy)]
pub struct Bubble {
    pub unit: EntityId,
    pub pass: Pass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BubbleKey {
    depth_write: bool,
}

impl From<&BubbleMaterial> for BubbleKey {
    fn from(m: &BubbleMaterial) -> Self {
        BubbleKey { depth_write: m.inner }
    }
}

/// One flat colour, added. The inner pass writes depth; the outer one only tests it.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
#[bind_group_data(BubbleKey)]
pub struct BubbleMaterial {
    /// Linear RGB.
    #[uniform(0)]
    pub colour: Vec4,
    pub inner: bool,
}

impl Material for BubbleMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(AssetPath::parse("embedded://sta64_render/render/overlays/bubble.wesl").into_owned())
    }

    /// Premultiplied with alpha 0 is a pure add.
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }

    fn depth_bias(&self) -> f32 {
        if self.inner { SORT_BIAS } else { SORT_BIAS + OUTER_STEP }
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // The far surface only: front faces culled.
        descriptor.primitive.cull_mode = Some(Face::Front);
        if let Some(depth) = descriptor.depth_stencil.as_mut() {
            depth.depth_write_enabled = Some(key.bind_group_data.depth_write);
            // Reverse-Z: strictly nearer than what is in the buffer passes.
            depth.depth_compare = Some(CompareFunction::Greater);
        }
        Ok(())
    }
}

pub struct BubblePlugin;

impl Plugin for BubblePlugin {
    fn build(&self, app: &mut App) {
        // The windowless logic tests have no renderer and add the asset themselves.
        if app.get_sub_app(bevy::render::RenderApp).is_some() {
            embedded_asset!(app, "bubble.wesl");
            app.add_plugins(MaterialPlugin::<BubbleMaterial>::default());
        }
        app.init_resource::<BubbleArt>().init_resource::<Pulses>().add_systems(
            Update,
            (load_art, sync_bubbles)
                .chain()
                .in_set(GameSet::Render)
                .distributive_run_if(resource_exists::<SimLink>)
                .distributive_run_if(resource_exists::<Assets<BubbleMaterial>>)
                .distributive_run_if(resource_exists::<Assets<Mesh>>),
        );
    }
}

// ---------------------------------------------------------------- rules (pure)

/// Fallback shield semi-axes from the model box [I].
pub fn shield_semi_axes(bounds: ModelBounds) -> Vec3 {
    (((bounds.max - bounds.min) * 0.5).abs() * BOX_TO_SHIELD).max(Vec3::splat(MIN_AXIS))
}

/// The centre and the shield semi-axes, each at least [`MIN_AXIS`], the engine sizes a unit's selection effect by.
pub(super) fn effect_frame(fitted: Option<&ShieldHull>, bounds: Option<&ModelBounds>, radius: Option<&SelectRadius>) -> (Vec3, Vec3) {
    match fitted {
        Some(fitted) => {
            let (centre, axes) = fitted.local_frame();
            (centre, axes.max(Vec3::splat(MIN_AXIS)))
        }
        None => (Vec3::ZERO, shield_semi_axes(bounds.copied().unwrap_or_else(|| ModelBounds::fallback(radius.map_or(super::DEFAULT_RADIUS, |r| r.0))))),
    }
}

/// The factor Roots puts on a craft's selection effect: its `shieldScale` when non-zero (the effect's constructor
/// divides the mesh radius by it, applied after the shield radii's minimum; read from the executable, static). Other
/// profiles and every object that is not a craft: 1 (no other game reads the key).
pub fn shield_scale_factor(profile: sta_content::Profile, def: Option<&sta_content::UnitDef>) -> f32 {
    def.filter(|d| sta_sim::world::EntityKind::of_def(d) == sta_sim::world::EntityKind::Craft)
        .map_or(1.0, |d| crate::render::fx::stock_shield_hits::shield_collision_scale(profile, Some(d)))
}

/// The inner pass's scale for a mesh of bounding radius `radius`.
pub fn inner_scale(axes: Vec3, radius: f32) -> Vec3 {
    axes * FIT / radius.max(1e-3)
}

/// The inner pass's brightness at hull share `h` and pulse phase.
pub fn pulse(h: f32, phase: f32) -> f32 {
    DIM + PULSE_AMPLITUDE * (1.0 - h) * phase.sin()
}

/// How fast the pulse phase advances, radians per second.
pub fn phase_rate(h: f32) -> f32 {
    std::f32::consts::TAU * (2.0 * (1.0 - h) + 0.2 * h)
}

/// The colour a relation gives the inner pass of a selected craft.
pub fn relation_colour(r: Relation) -> Vec3 {
    match r {
        Relation::Ally => ALLY,
        Relation::Enemy => ENEMY,
        _ => NEUTRAL,
    }
}

/// How `owner`'s units stand to `player`, from the radar's rule: own and allied ally.
pub fn relation(view: &sta_sim::WorldView, player: sta_sim::PlayerId, owner: sta_sim::PlayerId) -> Relation {
    match standing(view, player, owner) {
        Standing::Own | Standing::Ally => Relation::Ally,
        Standing::Enemy => Relation::Enemy,
        Standing::Neutral => Relation::Neutral,
    }
}

/// What a unit shows: the display colour (before the linear conversion) of each pass, if it exists.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub inner: Option<Vec3>,
    pub outer: Option<Vec3>,
}

/// The four states [M]; `craft` false takes the non-craft rule [S]. `pulse` is [`pulse`] at the current phase.
pub fn look(selected: bool, hovered: bool, craft: bool, relation: Relation, team: Vec3, pulse: f32) -> Look {
    let inner = if selected {
        Some(if craft { relation_colour(relation) * pulse } else { team * DIM } * PROFILE_FACTOR)
    } else if hovered {
        Some(Vec3::ZERO)
    } else {
        None
    };
    let outer = if hovered {
        Some(team)
    } else if selected && craft {
        Some(team * DIM * PROFILE_FACTOR)
    } else {
        None
    };
    Look { inner, outer }
}

// ---------------------------------------------------------------- mesh

/// The bubble's mesh and its bounding radius (the farthest vertex from the origin).
#[derive(Resource, Default)]
pub struct BubbleArt {
    pub mesh: Option<Handle<Mesh>>,
    pub radius: f32,
    /// True while the authored ellipsoid stands in for the install's model.
    pub interim: bool,
    tried_for_mount: bool,
}

/// The install's bubble model flattened into one triangle list in render space (the legacy Z flip
/// applied), wound outward whatever the file's winding, with its bounding radius.
pub fn mesh_from_model(model: &sta_assets::model::Model) -> Option<(Mesh, f32)> {
    let hidden: BTreeSet<usize> = model.coarse_lods().into_iter().collect();
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    'nodes: for (i, node) in model.nodes.iter().enumerate() {
        let Some(mesh) = node.mesh() else { continue };
        let mut up = Some(i);
        while let Some(n) = up {
            if hidden.contains(&n) {
                continue 'nodes;
            }
            up = model.nodes[n].parent;
        }
        let w = model.model_transform(i);
        let base = positions.len() as u32;
        positions.extend(mesh.positions.iter().map(|p| {
            let q = w.transform_point(*p);
            [q[0], q[1], -q[2]]
        }));
        for g in &mesh.groups {
            for f in &g.faces {
                if f.iter().any(|(p, _)| *p as usize >= mesh.positions.len()) {
                    continue;
                }
                indices.extend(f.iter().map(|(p, _)| base + p));
            }
        }
    }
    if indices.len() < 3 {
        return None;
    }
    // Recentre on the middle of the bounds: the draw order of the two passes needs a centred mesh.
    let (lo, hi) = positions.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), p| (lo.min(Vec3::from(*p)), hi.max(Vec3::from(*p))));
    let middle = (lo + hi) * 0.5;
    for p in &mut positions {
        *p = (Vec3::from(*p) - middle).to_array();
    }
    let radius = positions.iter().map(|p| Vec3::from(*p).length()).fold(0.0, f32::max);
    if !(radius.is_finite() && radius > 0.0) {
        return None;
    }
    // Signed volume: negative means the faces point inward; flip them.
    let volume: f32 = indices
        .chunks_exact(3)
        .map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(positions[i as usize]));
            a.dot(b.cross(c))
        })
        .sum();
    if volume < 0.0 {
        for t in indices.chunks_exact_mut(3) {
            t.swap(1, 2);
        }
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_indices(Indices::U32(indices));
    Some((mesh, radius))
}

/// The authored stand-in [I]: a unit sphere.
fn interim_mesh() -> Mesh {
    Sphere::new(1.0).mesh().uv(32, 18)
}

fn load_art(mut art: ResMut<BubbleArt>, profile: Option<Res<UiProfile>>, mounted: Option<Res<Mounted>>, mut meshes: ResMut<Assets<Mesh>>) {
    if !armada2_look(profile.as_deref()) {
        return;
    }
    if art.mesh.is_none() {
        art.mesh = Some(meshes.add(interim_mesh()));
        art.radius = 1.0;
        art.interim = true;
    }
    let Some(mounted) = mounted else { return };
    if mounted.is_changed() {
        art.tried_for_mount = false;
    }
    if art.tried_for_mount {
        return;
    }
    art.tried_for_mount = true;
    let loaded = sta_assets::find_model(&mounted.0, "select").and_then(|(path, fmt)| match sta_assets::load_model(&mounted.0, &path, fmt) {
        Ok(m) => mesh_from_model(&m),
        Err(err) => {
            warn!("{err}");
            None
        }
    });
    match loaded {
        Some((mesh, radius)) => {
            art.mesh = Some(meshes.add(mesh));
            art.radius = radius;
            art.interim = false;
        }
        None => {
            art.mesh = Some(meshes.add(interim_mesh()));
            art.radius = 1.0;
            art.interim = true;
        }
    }
}

// ---------------------------------------------------------------- systems

/// Damage pulse phases by unit, advanced on real time.
#[derive(Resource, Default)]
pub struct Pulses(pub BTreeMap<EntityId, f32>);

fn linear(display: Vec3) -> Vec4 {
    let c = Color::srgb(display.x, display.y, display.z).to_linear();
    Vec4::new(c.red, c.green, c.blue, 0.0)
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn sync_bubbles(
    mut commands: Commands,
    profile: Option<Res<UiProfile>>,
    selection: Res<Selection>,
    hovered: Option<Res<HoveredUnit>>,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    time: Option<Res<Time<Real>>>,
    art: Res<BubbleArt>,
    ents: Res<SimEntities>,
    link: Res<SimLink>,
    palette: SelectionPalette,
    content: Option<Res<crate::sim_link::ContentRes>>,
    mut pulses: ResMut<Pulses>,
    warp: crate::render::fx::warp_flash::WarpStretch,
    mut mats: ResMut<Assets<BubbleMaterial>>,
    units: Query<(Option<&ModelBounds>, Option<&SelectRadius>, Option<&MarkColour>, Option<&TeamColour>, Option<&HullShare>, Option<&ShieldHull>)>,
    mut existing: Query<(Entity, &Bubble, &MeshMaterial3d<BubbleMaterial>, &mut Mesh3d, &mut Transform)>,
) {
    let mut want: BTreeMap<(EntityId, Pass), (Entity, Transform, Vec3)> = BTreeMap::new();
    if armada2_look(profile.as_deref()) && !crate::shared::run::cutscene_running(cine) && art.mesh.is_some() {
        let dt = time.map_or(0.0, |t| t.delta_secs());
        let hover = hovered.as_ref().and_then(|h| h.0);
        let ids: BTreeSet<EntityId> = selection.0.iter().copied().chain(hover).collect();
        let view = link.curr();
        pulses.0.retain(|id, _| selection.0.contains(id));
        for id in ids {
            let (Some(&root), Some(unit)) = (ents.0.get(&id), view.unit(id)) else { continue };
            let Ok((bounds, radius, mark, team, hull, fitted)) = units.get(root) else { continue };
            let (selected, hovered) = (selection.0.contains(&id), hover == Some(id));
            let h = hull.map_or(1.0, |s| s.0).clamp(0.0, 1.0);
            let phase = pulses.0.entry(id).or_insert(0.0);
            if selected {
                *phase = (*phase + phase_rate(h) * dt) % std::f32::consts::TAU;
            }
            let team = palette.colour(Some(unit.owner), mark, team).map_or(FALLBACK_TEAM, |c| {
                let c = c.to_srgba();
                Vec3::new(c.red, c.green, c.blue)
            });
            let l = look(selected, hovered, true, relation(view, link.player(), unit.owner), team, pulse(h, *phase));
            let (centre, axes) = effect_frame(fitted, bounds, radius);
            let mut scale = inner_scale(axes, art.radius)
                * content.as_ref().map_or(1.0, |c| shield_scale_factor(c.0.profile(), c.0.unit(unit.def)));
            // A craft in warp: the bubble stretches with the hull along its motion (read from the executable, static;
            // INTERIM: the hull's uniform stretch).
            scale.z *= warp.of_stock(id);
            if let Some(c) = l.inner {
                want.insert((id, Pass::Inner), (root, Transform::from_translation(centre).with_scale(scale), c));
            }
            if let Some(c) = l.outer {
                want.insert((id, Pass::Outer), (root, Transform::from_translation(centre).with_scale(scale * OUTER_SCALE), c));
            }
        }
    }
    let mut have: BTreeSet<(EntityId, Pass)> = BTreeSet::new();
    for (e, b, mat, mut mesh, mut tf) in &mut existing {
        let key = (b.unit, b.pass);
        let Some(&(_, transform, colour)) = want.get(&key) else {
            commands.entity(e).try_despawn();
            continue;
        };
        if !have.insert(key) {
            commands.entity(e).try_despawn();
            continue;
        }
        if *tf != transform {
            *tf = transform;
        }
        if let Some(handle) = art.mesh.as_ref()
            && mesh.0 != *handle
        {
            mesh.0 = handle.clone();
        }
        let colour = linear(colour);
        if mats.get(&mat.0).is_some_and(|m| m.colour != colour)
            && let Some(mut m) = mats.get_mut(&mat.0)
        {
            m.colour = colour;
        }
    }
    let Some(handle) = art.mesh.as_ref() else { return };
    for ((id, pass), (root, transform, colour)) in want {
        if have.contains(&(id, pass)) {
            continue;
        }
        commands.spawn((
            Name::new(if pass == Pass::Inner { "selection bubble" } else { "selection bubble ring" }),
            Bubble { unit: id, pass },
            // The main camera's overlay layer only: the action camera's window draws none.
            RenderLayers::layer(OVERLAY_LAYER),
            ChildOf(root),
            Mesh3d(handle.clone()),
            MeshMaterial3d(mats.add(BubbleMaterial { colour: linear(colour), inner: pass == Pass::Inner })),
            transform,
        ));
    }
}

#[cfg(test)]
mod gpu_tests;

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Vec3 = Vec3::splat(0.9);

    #[test]
    fn four_states_give_these_passes() {
        let l = |s, h| look(s, h, true, Relation::Ally, WHITE, DIM);
        assert_eq!(l(false, false), Look { inner: None, outer: None }, "neither: nothing");
        let sel = l(true, false);
        assert_eq!(sel.inner, Some(ALLY * DIM * PROFILE_FACTOR));
        assert_eq!(sel.outer, Some(WHITE * DIM * PROFILE_FACTOR), "selected: a dimmed ring, brighter than the disc");
        assert!(sel.outer.unwrap().x > sel.inner.unwrap().x);
        let hov = l(false, true);
        assert_eq!(hov.inner, Some(Vec3::ZERO), "hovered only: a black inner pass (it still writes depth)");
        assert_eq!(hov.outer, Some(WHITE), "full team colour, no profile factor");
        let both = l(true, true);
        assert_eq!(both.inner, sel.inner);
        assert_eq!(both.outer, Some(WHITE));
    }

    #[test]
    fn relation_colours_and_independent_ring() {
        let enemy = look(true, false, true, Relation::Enemy, Vec3::new(1.0, 0.0, 0.0), DIM);
        assert_eq!(enemy.inner, Some(ENEMY * DIM * PROFILE_FACTOR), "violet disc");
        assert_eq!(enemy.outer, Some(Vec3::new(1.0, 0.0, 0.0) * DIM * PROFILE_FACTOR), "the ring keeps the team colour");
        assert_eq!(look(true, false, true, Relation::Neutral, WHITE, DIM).inner, Some(NEUTRAL * DIM * PROFILE_FACTOR));
    }

    #[test]
    fn a_selected_non_craft_has_a_team_coloured_disc_and_no_dim_ring() {
        let l = look(true, false, false, Relation::Enemy, Vec3::new(0.0, 0.0, 1.0), 0.9);
        assert_eq!(l.inner, Some(Vec3::new(0.0, 0.0, 1.0) * DIM * PROFILE_FACTOR), "no relation colour, no pulse");
        assert_eq!(l.outer, None);
        assert_eq!(look(true, true, false, Relation::Ally, WHITE, 0.0).outer, Some(WHITE));
    }

    #[test]
    fn the_pulse_is_steady_at_full_hull_and_swings_with_damage() {
        assert_eq!(pulse(1.0, 1.2), DIM);
        let h = 0.556;
        let period = std::f32::consts::TAU / phase_rate(h);
        assert!((period - 1.0).abs() < 0.02, "about one second at this hull: {period}");
        let (hi, lo) = (pulse(h, std::f32::consts::FRAC_PI_2), pulse(h, -std::f32::consts::FRAC_PI_2));
        assert!((hi - lo - 2.0 * PULSE_AMPLITUDE * (1.0 - h)).abs() < 1e-6);
        assert!((hi - DIM - 0.0888).abs() < 1e-3);
    }

    #[test]
    fn size_follows_the_model_box_with_a_minimum() {
        let b = ModelBounds { min: Vec3::new(-20.0, -12.0, -10.0), max: Vec3::new(20.0, 12.0, 30.0) };
        let axes = shield_semi_axes(b);
        assert!((axes - Vec3::new(20.0, 12.0, 20.0) * BOX_TO_SHIELD).length() < 1e-4, "half the box times the factor, centred on the unit");
        let small = shield_semi_axes(ModelBounds::fallback(2.0));
        assert_eq!(small, Vec3::splat(MIN_AXIS), "the minimum");
        let s = inner_scale(Vec3::splat(30.0), 2.0);
        assert!((s - Vec3::splat(18.0)).length() < 1e-4, "axis times 1.2 over the mesh radius");
    }

    #[test]
    fn roots_sizes_a_crafts_selection_effect_by_its_shield_scale() {
        use sta_content::{Profile, UnitDef};
        let unit = |class: &str, text: &str| {
            let mut def = UnitDef::new("fixture", class);
            let text = text.to_owned();
            def.raw = std::sync::Arc::new(sta_odf::resolve("fixture", &mut |_| Some(text.clone())).unwrap());
            def.stats.shield_scale = def.raw.f32("shieldScale").map(|s| sta_sim::Fixed::from_f64(f64::from(s)));
            def
        };
        let (craft, station, zero) = (unit("craft", "shieldScale = 1.5"), unit("starbase", "shieldScale = 1.5"), unit("craft", "shieldScale = 0"));
        assert_eq!(shield_scale_factor(Profile::Fo4, Some(&craft)), 1.5);
        assert_eq!(shield_scale_factor(Profile::Fo4, Some(&station)), 1.0, "only a craft");
        assert_eq!(shield_scale_factor(Profile::Fo4, Some(&zero)), 1.0, "0 is the default");
        assert_eq!(shield_scale_factor(Profile::Fo4, None), 1.0);
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Native] {
            assert_eq!(shield_scale_factor(profile, Some(&craft)), 1.0, "{profile:?}");
        }
    }

    #[test]
    fn only_the_armada_two_stock_look_draws_it() {
        assert!(armada2_look(Some(&UiProfile::Armada2)));
        assert!(!armada2_look(Some(&UiProfile::Armada1)));
        assert!(!armada2_look(Some(&UiProfile::FleetOps)));
        assert!(!armada2_look(Some(&UiProfile::Lcars)));
        assert!(!armada2_look(None));
    }

    #[test]
    fn a_closed_model_is_wound_outward_and_measured() {
        // An authored tetrahedron wound inward: the loader flips it.
        let model = sta_assets::model::Model {
            format: sta_assets::model::SourceFormat::Sod,
            version: 1.0,
            materials: vec![],
            nodes: vec![sta_assets::model::Node {
                name: "m".into(),
                parent: None,
                children: vec![],
                transform: sta_assets::a2fmt::Matrix34::IDENTITY,
                kind: sta_assets::model::NodeKind::Mesh(sta_assets::model::Mesh {
                    positions: vec![[2.0, 0.0, 0.0], [-1.0, 1.0, 1.0], [-1.0, -1.0, 1.0], [-1.0, 0.0, -1.0]],
                    uvs: vec![[0.0, 0.0]],
                    groups: vec![sta_assets::model::Group {
                        material: String::new(),
                        blend: String::new(),
                        maps: Default::default(),
                        faces: vec![[(0, 0), (1, 0), (2, 0)], [(0, 0), (2, 0), (3, 0)], [(0, 0), (3, 0), (1, 0)], [(1, 0), (3, 0), (2, 0)]],
                    }],
                    two_sided: false,
                    flags: 0,
                }),
            }],
            channels: vec![],
            flipbooks: vec![],
            warnings: vec![],
            pbr: None,
        };
        let (mesh, radius) = mesh_from_model(&model).expect("a mesh");
        // Recentred on the middle of its bounds (x from -1 to 2 here): radius measured from there.
        assert!((radius - 4.25_f32.sqrt()).abs() < 1e-5, "{radius}");
        let Some(Indices::U32(idx)) = mesh.indices().cloned() else { panic!("indices") };
        let p: Vec<Vec3> = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().iter().map(|v| Vec3::from(*v)).collect();
        let vol: f32 = idx.chunks_exact(3).map(|t| p[t[0] as usize].dot(p[t[1] as usize].cross(p[t[2] as usize]))).sum();
        assert!(vol > 0.0, "outward");
        let (lo, hi) = p.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        assert!(((lo + hi) * 0.5).length() < 1e-5, "the bounds are centred on the origin");
    }

    /// Install-gated (`STA64_TEST_A2_INSTALL`, an Armada II root): the bubble model loads from the
    /// player's files and has a bounding radius.
    #[test]
    fn the_installed_bubble_model_loads() {
        let Some(root) = std::env::var_os("STA64_TEST_A2_INSTALL") else {
            eprintln!("SKIP: set STA64_TEST_A2_INSTALL to an Armada II root");
            return;
        };
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), None).expect("mount");
        let (path, fmt) = sta_assets::find_model(&vfs, "select").expect("the bubble model");
        let model = sta_assets::load_model(&vfs, &path, fmt).expect("loads");
        let (mesh, radius) = mesh_from_model(&model).expect("a mesh");
        assert!(radius > 0.0 && mesh.count_vertices() >= 4);
    }

    // The ECS rig: sync with authored data, time stepped by hand.
    mod ecs {
        use super::*;
        use sta_sim::command::{Command, LocalRouter};
        use sta_sim::{ContentKey, Fixed, PlayerId, TickOutput, UnitView, WorldSource, WorldView};
        use bevy::time::TimeUpdateStrategy;
        use std::sync::Arc;

        struct Frozen(Arc<WorldView>);
        impl WorldSource for Frozen {
            sta_sim::stateless_source!();
            fn view(&self) -> Arc<WorldView> {
                self.0.clone()
            }
            fn step(&mut self, _: &[Command]) -> TickOutput {
                TickOutput { view: self.0.clone(), events: Vec::new() }
            }
        }

        fn unit(id: u32, owner: u8) -> UnitView {
            UnitView {
                id: EntityId(id),
                def: ContentKey::NONE,
                owner: PlayerId(owner),
                pos: sta_sim::Vec3::ZERO,
                heading: (Fixed::ONE, Fixed::ZERO),
                speed: Fixed::ZERO,
                hull: [Fixed::from_int(1), Fixed::from_int(1)],
                shields: [[Fixed::ZERO, Fixed::ZERO]; 4],
                crew: None,
                energy: None,
                autonomy: None,
                flags: Default::default(),
                progress: None,
            }
        }

        fn rig(profile: UiProfile) -> (App, Entity) {
            let view = Arc::new(WorldView { units: vec![unit(1, 1)], ..Default::default() });
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .add_plugins(AssetPlugin::default())
                .init_asset::<Mesh>()
                .init_asset::<BubbleMaterial>()
                .insert_resource(profile)
                .init_resource::<Selection>()
                .init_resource::<SimEntities>()
                .init_resource::<BubbleArt>()
                .init_resource::<Pulses>()
                .insert_resource(SimLink::new(Box::new(Frozen(view)), Box::new(LocalRouter::new()), PlayerId(1)));
            let root = app
                .world_mut()
                .spawn((Transform::default(), TeamColour(Color::srgb(0.9, 0.9, 0.9)), HullShare(1.0), ModelBounds::fallback(20.0)))
                .id();
            app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(1), root);
            app.add_systems(Update, (load_art, sync_bubbles).chain());
            (app, root)
        }

        fn passes(app: &mut App) -> Vec<(Pass, Vec3)> {
            let mut q = app.world_mut().query::<(&Bubble, &Transform)>();
            let mut v: Vec<_> = q.iter(app.world()).map(|(b, t)| (b.pass, t.scale)).collect();
            v.sort_by_key(|(p, _)| *p);
            v
        }

        #[test]
        fn both_passes_use_the_placed_shield_hull_when_it_becomes_available() {
            use crate::render::fx::impacts::ShieldHull;
            use sta_assets::model::{Mesh as ModelMesh, Model, Node, NodeKind, SourceFormat};

            let (mut app, root) = rig(UiProfile::Armada2);
            app.world_mut().resource_mut::<Selection>().0 = vec![EntityId(1)];
            app.update();
            let fallback = passes(&mut app);
            let (lo, hi) = ([-18.0, -3.0, -1.0], [22.0, 7.0, 19.0]);
            let model = Model {
                format: SourceFormat::Sod,
                version: 1.9,
                materials: vec![],
                nodes: vec![Node {
                    name: "hull".into(),
                    parent: None,
                    children: vec![],
                    transform: sta_assets::a2fmt::Matrix34::IDENTITY,
                    kind: NodeKind::Mesh(ModelMesh {
                        positions: vec![
                            [-18.0, 2.0, 9.0], [22.0, 2.0, 9.0], [2.0, -3.0, 9.0],
                            [2.0, 7.0, 9.0], [2.0, 2.0, -1.0], [2.0, 2.0, 19.0],
                        ],
                        uvs: vec![],
                        groups: vec![],
                        two_sided: false,
                        flags: 0,
                    }),
                }],
                channels: vec![],
                flipbooks: vec![],
                warnings: vec![],
                pbr: None,
            };
            let hull = ShieldHull::from_model(&model, (lo, hi)).unwrap().placed(2.0, Some(10.0), true);
            app.world_mut().entity_mut(root).insert(hull);
            app.update();

            // Every vertex lies at an axial extremum, so the placed axes are (50, 12.5, 25).
            let axes = Vec3::new(50.0, MIN_AXIS, 25.0);
            let centre = Vec3::new(4.0, 4.0, -18.0);
            let mut q = app.world_mut().query::<(&Bubble, &Transform)>();
            for (bubble, transform) in q.iter(app.world()) {
                let factor = if bubble.pass == Pass::Inner { FIT } else { FIT * OUTER_SCALE };
                assert!(transform.translation.abs_diff_eq(centre, 1e-5));
                assert!(transform.scale.abs_diff_eq(axes * factor, 1e-5));
            }

            app.world_mut().entity_mut(root).remove::<ShieldHull>();
            app.update();
            assert_eq!(passes(&mut app), fallback);
            assert!(q.iter(app.world()).all(|(_, t)| t.translation == Vec3::ZERO));
        }

        #[test]
        fn a_roots_crafts_bubble_is_drawn_shield_scale_times_larger() {
            let sizes = |profile: sta_content::Profile, key: &str| {
                let mut def = sta_content::UnitDef::new("scaled", "craft");
                let text = key.to_owned();
                def.raw = Arc::new(sta_odf::resolve("scaled", &mut |_| Some(text.clone())).unwrap());
                def.stats.shield_scale = def.raw.f32("shieldScale").map(|s| sta_sim::Fixed::from_f64(f64::from(s)));
                let db = Arc::new(sta_content::ContentDb::builder().profile(profile).unit(def).build().unwrap());
                let mut u = unit(1, 1);
                u.def = db.key("scaled").unwrap();
                let (mut app, _) = rig(UiProfile::Armada2);
                app.insert_resource(SimLink::new(
                    Box::new(Frozen(Arc::new(WorldView { units: vec![u], ..Default::default() }))),
                    Box::new(LocalRouter::new()),
                    PlayerId(1),
                ));
                app.insert_resource(crate::sim_link::ContentRes(db));
                app.world_mut().resource_mut::<Selection>().0 = vec![EntityId(1)];
                app.update();
                passes(&mut app)
            };
            let plain = sizes(sta_content::Profile::Fo4, "maxShields = 10");
            assert_eq!(plain.len(), 2);
            for (profile, key, factor) in [
                (sta_content::Profile::Fo4, "shieldScale = 1.5", 1.5),
                (sta_content::Profile::Fo4, "shieldScale = 0", 1.0),
                (sta_content::Profile::Sta2Classic, "shieldScale = 1.5", 1.0),
            ] {
                let scaled = sizes(profile, key);
                for ((_, a), (_, b)) in scaled.iter().zip(&plain) {
                    assert!(a.abs_diff_eq(*b * factor, 1e-4), "{profile:?} {key}: {a} vs {b}");
                }
            }
        }

        #[test]
        fn the_passes_exist_for_the_four_states_and_only_under_armada_two() {
            let (mut app, _) = rig(UiProfile::Armada2);
            app.update();
            assert!(passes(&mut app).is_empty(), "neither");
            app.world_mut().resource_mut::<Selection>().0 = vec![EntityId(1)];
            app.update();
            let sel = passes(&mut app);
            assert_eq!(sel.iter().map(|p| p.0).collect::<Vec<_>>(), [Pass::Inner, Pass::Outer], "selected: both, the ring dim");
            assert!((sel[1].1 / sel[0].1 - Vec3::splat(OUTER_SCALE)).length() < 1e-5, "the ring is 1.1 times the disc");
            app.world_mut().resource_mut::<Selection>().0.clear();
            app.world_mut().insert_resource(HoveredUnit(Some(EntityId(1))));
            app.update();
            assert_eq!(passes(&mut app).len(), 2, "hovered only: black disc and white ring");
            app.world_mut().insert_resource(HoveredUnit(None));
            app.update();
            assert!(passes(&mut app).is_empty());
            for other in [UiProfile::Armada1, UiProfile::FleetOps, UiProfile::Lcars] {
                let (mut app, _) = rig(other);
                app.world_mut().resource_mut::<Selection>().0 = vec![EntityId(1)];
                app.world_mut().insert_resource(HoveredUnit(Some(EntityId(1))));
                app.update();
                assert!(passes(&mut app).is_empty(), "{other:?} keeps its own markers");
            }
        }

        #[test]
        fn the_outer_ring_uses_the_map_mark_colour_of_its_owner() {
            use crate::shared::team_colours::{MapTeamColours, TeamColours};

            let (mut app, _) = rig(UiProfile::Armada2);
            app.insert_resource(TeamColours(vec![
                ("empty".into(), Color::WHITE),
                ("white".into(), Color::WHITE),
                ("red".into(), Color::srgb(1.0, 0.0, 0.0)),
                ("blue".into(), Color::srgb(0.0, 0.0, 1.0)),
            ]));
            app.insert_resource(MapTeamColours(vec![[0, 0], [1, 1], [3, 2]]));
            app.insert_resource(HoveredUnit(Some(EntityId(1))));
            app.update();
            let mut q = app.world_mut().query::<(&Bubble, &MeshMaterial3d<BubbleMaterial>)>();
            let (_, ring) = q.iter(app.world()).find(|(b, _)| b.pass == Pass::Outer).unwrap();
            assert_eq!(app.world().resource::<Assets<BubbleMaterial>>().get(&ring.0).unwrap().colour, linear(Vec3::X));
        }

        #[test]
        fn the_bubble_is_on_the_overlay_layer_only() {
            use bevy::camera::visibility::RenderLayers;
            let (mut app, _) = rig(UiProfile::Armada2);
            app.world_mut().resource_mut::<Selection>().0 = vec![EntityId(1)];
            app.update();
            let mut q = app.world_mut().query::<(&Bubble, &RenderLayers)>();
            let layers: Vec<_> = q.iter(app.world()).map(|(_, l)| l.clone()).collect();
            assert_eq!(layers.len(), 2);
            for l in layers {
                assert_eq!(l, RenderLayers::layer(OVERLAY_LAYER));
                assert!(!l.intersects(&RenderLayers::layer(0)), "the action camera (layer 0 only) does not draw it");
            }
        }

        #[test]
        fn the_bubble_draws_after_every_ordinary_transparent_item_and_the_outer_after_the_inner() {
            let m = |inner| BubbleMaterial { colour: Vec4::ZERO, inner };
            assert!(m(true).depth_bias() >= SORT_BIAS && m(false).depth_bias() > m(true).depth_bias());
        }

        #[test]
        fn no_bubble_during_a_cineractive() {
            let (mut app, _) = rig(UiProfile::Armada2);
            app.world_mut().resource_mut::<Selection>().0 = vec![EntityId(1)];
            app.world_mut().insert_resource(crate::shared::run::CineractiveState { on: true, skippable: false });
            app.update();
            assert!(passes(&mut app).is_empty());
            app.world_mut().insert_resource(crate::shared::run::CineractiveState::default());
            app.update();
            assert_eq!(passes(&mut app).len(), 2);
        }

        #[test]
        fn the_inner_colour_pulses_on_the_time_stepped_by_hand() {
            let (mut app, root) = rig(UiProfile::Armada2);
            app.world_mut().entity_mut(root).insert(HullShare(0.556));
            app.world_mut().resource_mut::<Selection>().0 = vec![EntityId(1)];
            app.insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::ZERO));
            app.update();
            let inner = |app: &mut App| {
                let mut q = app.world_mut().query::<(&Bubble, &MeshMaterial3d<BubbleMaterial>)>();
                let m = q.iter(app.world()).find(|(b, _)| b.pass == Pass::Inner).map(|(_, m)| m.0.clone()).unwrap();
                app.world().resource::<Assets<BubbleMaterial>>().get(&m).unwrap().colour.x
            };
            // A quarter period in, the pulse is at its crest; three quarters in, at its trough.
            let quarter = std::time::Duration::from_secs_f32(0.25 / (phase_rate(0.556) / std::f32::consts::TAU));
            let at = |app: &mut App, d| {
                app.insert_resource(TimeUpdateStrategy::ManualDuration(d));
                app.update();
                inner(app)
            };
            let crest = at(&mut app, quarter);
            let trough = at(&mut app, quarter * 2);
            assert!(crest > trough, "{crest} {trough}");
            let to_display = |lin: f32| Color::linear_rgb(lin, 0.0, 0.0).to_srgba().red;
            let swing = to_display(crest) - to_display(trough);
            let expected = ALLY.x * 2.0 * PULSE_AMPLITUDE * (1.0 - 0.556) * PROFILE_FACTOR;
            assert!((swing - expected).abs() < 0.01, "{swing} against {expected}");
        }
    }
}
