//! A unit's cloak and build fade ([`UnitFade`]) on its hull-lit parts.
//!
//! Hull materials are shared between every part (and every unit) built from the same
//! `StandardMaterial`, and are drawn opaque or cut out. A unit whose fade is below 1 gets its own
//! copy of each hull material its parts draw, drawn blended ([`HullMaterial::alpha_mode`]); the
//! copy names the unit's slot in one buffer every hull material binds ([`HullView::fade_buffer`]),
//! and the shader multiplies its alpha out by that slot's value. A fade that changes every frame (a
//! cloak's ramp, Armada I's shared ping-pong) rewrites one buffer, not the unit's materials. Back at
//! full opacity the parts return to the shared materials and the slot is freed.
//!
//! Parts are looked at every frame while their unit is faded, so a part that takes the hull look
//! later (a model loaded after the fade was set, a unit first seen already cloaked, a capture that
//! rebinds the part's material) is faded too.
//!
//! The same slot carries the unit's wave lights ([`UnitWaves`], `render/stock/wave_lights.rs`): a unit with a wave
//! light and no fade holds a slot too, its copies drawn opaque (`uv.w` negative names an opaque slot). Each slot is
//! [`SLOT_VEC4S`] lanes of four floats: the opacity, the wave count and the wave clock, then two lanes per wave, then
//! the selection highlight's lane ([`HullHighlight`], carried like a wave light), then the cloak ripple's lane: the
//! cloak's and the construction's opacity and the ripple's phase and rule
//! ([`CloakShimmer`]). The ripple runs over each part's own bounding box, so each part draws its own copy, which holds
//! that box ([`HullParams::bmin`]).

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::BufferUsages;
use bevy::render::storage::ShaderBuffer;

use bevy::camera::primitives::Aabb;

use super::{HullMaterial, HullParams, HullSource, HullView};
use crate::render::fx::specials::UnitFade;
use crate::render::fx::stock_cloak::CloakShimmer;
use crate::render::stock::select_highlight::HullHighlight;
use crate::render::stock::wave_lights::{UnitWaves, MAX_WAVES};

/// Units that can be faded on hull-lit parts at once; a unit beyond them stays opaque (and is logged).
pub(crate) const FADE_SLOTS: usize = 1024;

/// Lanes of four floats per slot: `[opacity, wave count, wave clock, 0]`, then per wave its colour and angular speed,
/// then its direction scaled by the wave number (`hulls.wesl`, `unit_waves`), then the
/// selection highlight's lane, then the cloak ripple's.
pub(crate) const SLOT_VEC4S: usize = 3 + 2 * MAX_WAVES;

/// The selection highlight's lane in a slot: its colour, then 1 while it is on.
const HIGHLIGHT_LANE: usize = SLOT_VEC4S - 2;

/// The cloak ripple's lane in a slot: `[cloak opacity, construction opacity, ripple phase, ripple rule]`.
const RIPPLE_LANE: usize = SLOT_VEC4S - 1;

/// The ripple lane of a unit with `fade` and `shimmer` (none of either: opaque, no ripple).
fn ripple_lane(fade: Option<&UnitFade>, shimmer: Option<&CloakShimmer>) -> [f32; 4] {
    let (cloak, build) = fade.map_or((1.0, 1.0), |f| (f.cloak, f.build));
    let (phase, rule) = shimmer.map_or((0.0, 0.0), |s| (s.phase, s.rule.code()));
    [cloak, build, phase, rule]
}

/// The box `params` holds for a part with bounds `aabb` (none known: w 0).
fn box_params(aabb: Option<&Aabb>) -> (Vec4, Vec4) {
    match aabb {
        Some(b) => (Vec3::from(b.min()).extend(1.0), (Vec3::from(b.half_extents) * 2.0).extend(0.0)),
        None => (Vec4::ZERO, Vec4::ZERO),
    }
}

/// The slot `params` names in the fade buffer, if it is a faded or wave-lit unit's copy.
#[cfg(test)]
pub(crate) fn slot_of(params: &HullParams) -> Option<u32> {
    (params.uv.w.abs() > 0.5).then(|| params.uv.w.abs() as u32 - 1)
}

/// Whether `params` is a faded unit's copy, drawn blended (a positive slot mark).
pub(crate) fn blended(params: &HullParams) -> bool {
    params.uv.w > 0.5
}

/// What `uv.w` holds for `slot`: positive for a faded (blended) copy, negative for an opaque one.
fn mark(slot: u32, blend: bool) -> f32 {
    let m = (slot + 1) as f32;
    if blend { m } else { -m }
}

/// One slot's lanes: the opacity and the waves at clock `t` (seconds); the ripple lane opaque and still.
fn slot_lanes(alpha: f32, waves: &[crate::render::stock::wave_lights::WaveLight], t: f32) -> [[f32; 4]; SLOT_VEC4S] {
    let mut out = [[0.0; 4]; SLOT_VEC4S];
    out[RIPPLE_LANE] = ripple_lane(None, None);
    let n = waves.len().min(MAX_WAVES);
    out[0] = [alpha, n as f32, t, 0.0];
    for (i, w) in waves.iter().take(MAX_WAVES).enumerate() {
        let (a, b) = w.lanes();
        out[1 + 2 * i] = a;
        out[2 + 2 * i] = b;
    }
    out
}

/// The shared fade buffer, every slot at full opacity.
pub(crate) fn new_buffer(buffers: &mut Assets<ShaderBuffer>) -> Handle<ShaderBuffer> {
    let mut buffer = ShaderBuffer::new(vec![slot_lanes(1.0, &[], 0.0); FADE_SLOTS], RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD);
    buffer.label = "hull fades".into();
    buffer.buffer_usage = BufferUsages::STORAGE | BufferUsages::COPY_DST;
    buffers.add(buffer)
}

/// The faded units' slots and their material copies.
#[derive(Resource)]
pub(crate) struct HullFades {
    slots: HashMap<Entity, u32>,
    free: Vec<u32>,
    next: u32,
    /// The buffer's values as last written.
    values: Vec<[[f32; 4]; SLOT_VEC4S]>,
    /// A faded unit's part's copy of the shared hull material it draws, by unit, part and shared material.
    copies: HashMap<(Entity, Entity, AssetId<HullMaterial>), Handle<HullMaterial>>,
}

impl Default for HullFades {
    fn default() -> Self {
        HullFades { slots: HashMap::new(), free: Vec::new(), next: 0, values: vec![slot_lanes(1.0, &[], 0.0); FADE_SLOTS], copies: HashMap::new() }
    }
}

impl HullFades {
    fn slot(&mut self, unit: Entity) -> Option<u32> {
        if let Some(s) = self.slots.get(&unit) {
            return Some(*s);
        }
        let s = match self.free.pop() {
            Some(s) => s,
            None if (self.next as usize) < FADE_SLOTS => {
                self.next += 1;
                self.next - 1
            }
            None => return None,
        };
        self.slots.insert(unit, s);
        Some(s)
    }

    /// Free `unit`'s slot and copies; `true` if it had a slot.
    fn release(&mut self, unit: Entity) -> bool {
        self.copies.retain(|(u, _, _), _| *u != unit);
        match self.slots.remove(&unit) {
            Some(s) => {
                self.values[s as usize] = slot_lanes(1.0, &[], 0.0);
                self.free.push(s);
                true
            }
            None => false,
        }
    }

    /// Whether `unit` holds a slot (tests).
    #[cfg(test)]
    pub(crate) fn has_slot(&self, unit: Entity) -> bool {
        self.slots.contains_key(&unit)
    }
}

/// A part drawing `unit`'s faded copy of `shared`.
#[derive(Component, Debug)]
pub(crate) struct FadedHull {
    unit: Entity,
    shared: Handle<HullMaterial>,
    copy: Handle<HullMaterial>,
}

impl FadedHull {
    /// The shared material the part goes back to at full opacity.
    pub(crate) fn shared(&self) -> &Handle<HullMaterial> {
        &self.shared
    }
}

/// Put a faded part back on its shared material.
fn restore(cmds: &mut Commands, part: Entity, source: &mut HullSource, shown: Option<Mut<MeshMaterial3d<HullMaterial>>>, faded: &FadedHull) {
    if source.hull == faded.copy {
        source.hull = faded.shared.clone();
    }
    if let Some(mut shown) = shown
        && shown.0 == faded.copy
    {
        shown.0 = faded.shared.clone();
    }
    cmds.entity(part).try_remove::<FadedHull>();
}

type Part = (&'static mut HullSource, Option<&'static mut MeshMaterial3d<HullMaterial>>, Option<&'static FadedHull>, Option<&'static Aabb>);

/// A unit whose hull carries a fade, a wave light or a selection highlight.
type Root = (Entity, Option<Ref<'static, UnitFade>>, Option<Ref<'static, UnitWaves>>, Option<&'static CloakShimmer>, Option<&'static HullHighlight>);
/// Units with any of them.
type RootFilter = Or<(With<UnitFade>, With<UnitWaves>, With<HullHighlight>)>;

/// Write each unit's [`UnitFade`], [`UnitWaves`] and [`HullHighlight`] into its hull-lit parts: its own copies of their materials (blended
/// while the fade is below 1) and its slot in the shared fade buffer, the shared materials again at full opacity with
/// no wave light and no highlight.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply(
    mut cmds: Commands,
    view: Option<ResMut<HullView>>,
    fades: Option<ResMut<HullFades>>,
    materials: Option<ResMut<Assets<HullMaterial>>>,
    buffers: Option<ResMut<Assets<ShaderBuffer>>>,
    clock: Option<Res<crate::clock::AnimClock>>,
    roots: Query<Root, RootFilter>,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    faded_parts: Query<(Entity, &FadedHull)>,
    mut parts: Query<Part>,
) {
    let (Some(mut view), Some(mut fades), Some(mut materials)) = (view, fades, materials) else { return };
    let mut buffers = buffers;
    let mut dirty = false;
    if let Some(buffers) = buffers.as_deref_mut()
        && buffers.get(&view.fade_buffer).is_none()
    {
        // Made once (normally by `HullPlugin::finish`); materials made before it take it now.
        view.fade_buffer = new_buffer(buffers);
        for (_, m) in materials.iter_mut() {
            m.fades = view.fade_buffer.clone();
        }
        dirty = true;
    }
    // A faded part no longer under its unit (detached, or the unit gone), or whose unit carries nothing any more, goes
    // back to its shared material, so its copy does not keep a slot another unit may take.
    for (d, faded) in &faded_parts {
        if roots.contains(faded.unit) && parents.iter_ancestors(d).any(|a| a == faded.unit) {
            continue;
        }
        if let Ok((mut source, shown, _, _)) = parts.get_mut(d) {
            restore(&mut cmds, d, &mut source, shown, faded);
        }
    }
    // Units gone: their slots and copies go too.
    let gone: Vec<Entity> = fades.slots.keys().copied().filter(|u| !roots.contains(*u)).collect();
    for u in gone {
        dirty |= fades.release(u);
    }
    // Real time: the waves run on in a pause, whatever the game speed (`wave_lights`).
    let now = clock.as_deref().map_or(0.0, crate::clock::AnimClock::wall) as f32;
    for (root, fade, waves, shimmer, highlight) in &roots {
        let a = fade.as_ref().map_or(1.0, |f| f.alpha());
        let lit: &[_] = waves.as_ref().map_or(&[], |w| w.0.as_slice());
        let changed = fade.as_ref().is_some_and(|f| f.is_changed()) || waves.as_ref().is_some_and(|w| w.is_changed());
        if a >= 1.0 && lit.is_empty() && highlight.is_none() {
            if !fades.slots.contains_key(&root) && !changed {
                continue;
            }
            for d in children.iter_descendants(root) {
                let Ok((mut source, shown, Some(faded), _)) = parts.get_mut(d) else { continue };
                restore(&mut cmds, d, &mut source, shown, faded);
            }
            dirty |= fades.release(root);
            continue;
        }
        let Some(slot) = fades.slot(root) else {
            warn_once!("more than {FADE_SLOTS} units faded at once: the rest draw their hulls opaque");
            continue;
        };
        let blend = a < 1.0;
        // The wave clock runs only while there is a wave: a fade alone rewrites nothing while it holds.
        let mut lanes = slot_lanes(a, lit, if lit.is_empty() { 0.0 } else { now });
        lanes[RIPPLE_LANE] = ripple_lane(fade.as_deref(), shimmer);
        if let Some(h) = highlight {
            lanes[HIGHLIGHT_LANE] = h.0.extend(1.0).to_array();
        }
        if fades.values[slot as usize] != lanes {
            fades.values[slot as usize] = lanes;
            dirty = true;
        }
        for d in children.iter_descendants(root) {
            // A part on Bevy's PBR (hull lighting off) is faded by `specials::apply_fade`.
            let Ok((mut source, Some(mut shown), faded, aabb)) = parts.get_mut(d) else { continue };
            let (bmin, bsize) = box_params(aabb);
            if let Some(faded) = faded
                && shown.0 == faded.copy
                && source.hull == faded.copy
            {
                // A profile switch rebuilds the material from its source, and a fade that starts or ends on a wave-lit
                // unit changes how the copy is drawn: name the slot again. A part's bounds come a frame after its mesh:
                // the box follows them.
                if materials.get(&faded.copy).is_some_and(|m| m.params.uv.w != mark(slot, blend) || m.params.bmin != bmin || m.params.bsize != bsize)
                    && let Some(mut m) = materials.get_mut(&faded.copy)
                {
                    m.params.uv.w = mark(slot, blend);
                    (m.params.bmin, m.params.bsize) = (bmin, bsize);
                }
                continue;
            }
            // A part not faded yet, or one whose material was rebound since (a capture): copy what it draws now.
            let shared = shown.0.clone();
            let key = (root, d, shared.id());
            let copy = match fades.copies.get(&key) {
                Some(c) if materials.contains(c) => c.clone(),
                _ => {
                    let Some(mut m) = materials.get(&shared).cloned() else { continue };
                    m.params.uv.w = mark(slot, blend);
                    (m.params.bmin, m.params.bsize) = (bmin, bsize);
                    let c = materials.add(m);
                    fades.copies.insert(key, c.clone());
                    c
                }
            };
            shown.0 = copy.clone();
            source.hull = copy.clone();
            cmds.entity(d).try_insert(FadedHull { unit: root, shared, copy });
        }
    }
    if dirty
        && let Some(buffers) = buffers.as_deref_mut()
        && let Some(mut buffer) = buffers.get_mut(&view.fade_buffer)
        && let Some(data) = buffer.cast_slice_mut::<[[f32; 4]; SLOT_VEC4S]>()
    {
        data.copy_from_slice(&fades.values);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{HullApply, HullLighting, HullMaterials, HullPart};
    use super::*;
    use crate::render::fx::specials::apply_fade;

    /// The hull swap, the PBR fade and the hull fade in the game's order, without a GPU.
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<HullMaterial>>()
            .init_resource::<Assets<ShaderBuffer>>()
            .init_resource::<HullMaterials>()
            .init_resource::<HullView>()
            .init_resource::<HullLighting>()
            .init_resource::<HullFades>()
            .add_message::<AssetEvent<StandardMaterial>>()
            .add_systems(Update, (super::super::update_view, super::super::apply.in_set(HullApply), apply_fade.after(HullApply), apply).chain());
        app
    }

    fn hull_std(app: &mut App) -> Handle<StandardMaterial> {
        app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default())
    }

    fn unit(app: &mut App, fade: UnitFade) -> Entity {
        app.world_mut().spawn((fade, Transform::default(), Visibility::default())).id()
    }

    fn part(app: &mut App, unit: Entity, mat: &Handle<StandardMaterial>) -> Entity {
        app.world_mut().spawn((HullPart::default(), MeshMaterial3d(mat.clone()), ChildOf(unit))).id()
    }

    /// The hull material `part` draws, if it draws one.
    fn drawn(app: &App, part: Entity) -> Option<HullMaterial> {
        let h = app.world().get::<MeshMaterial3d<HullMaterial>>(part)?;
        app.world().resource::<Assets<HullMaterial>>().get(&h.0).cloned()
    }

    /// The opacity the shader reads for a material: its slot's value in the shared buffer, 1 without one.
    fn opacity(app: &App, m: &HullMaterial) -> f32 {
        let Some(slot) = slot_of(&m.params) else { return 1.0 };
        let view = app.world().resource::<HullView>();
        let buffer = app.world().resource::<Assets<ShaderBuffer>>().get(&view.fade_buffer).expect("the fade buffer is made");
        assert_eq!(m.fades, view.fade_buffer, "the material binds the shared buffer");
        buffer.cast_slice::<[[f32; 4]; SLOT_VEC4S]>().unwrap()[slot as usize][0][0]
    }

    fn set(app: &mut App, unit: Entity, fade: UnitFade) {
        *app.world_mut().get_mut::<UnitFade>(unit).unwrap() = fade;
    }

    const CLOAKED: UnitFade = UnitFade { cloak: 0.2, build: 1.0 };
    const OPAQUE: UnitFade = UnitFade { cloak: 1.0, build: 1.0 };

    #[test]
    fn a_cloaked_units_hull_parts_draw_translucent_under_the_hull_look() {
        let mut app = app();
        let mat = hull_std(&mut app);
        let (cloaker, other) = (unit(&mut app, OPAQUE), unit(&mut app, OPAQUE));
        let (p, q) = (part(&mut app, cloaker, &mat), part(&mut app, other, &mat));
        app.update();
        let shared = app.world().get::<MeshMaterial3d<HullMaterial>>(p).expect("the hull look").0.clone();
        assert_eq!(drawn(&app, p).unwrap().alpha_mode(), AlphaMode::Opaque);

        set(&mut app, cloaker, CLOAKED);
        app.update();
        let m = drawn(&app, p).unwrap();
        assert_eq!(m.alpha_mode(), AlphaMode::Blend, "drawn blended");
        assert!((opacity(&app, &m) - 0.2).abs() < 1e-6);
        assert_eq!(m.params.misc.y, drawn(&app, q).unwrap().params.misc.y, "still the hull look");
        // The other unit and the shared material are untouched.
        assert_eq!(app.world().get::<MeshMaterial3d<HullMaterial>>(q).unwrap().0, shared);
        let s = app.world().resource::<Assets<HullMaterial>>().get(&shared).unwrap().clone();
        assert_eq!((s.alpha_mode(), opacity(&app, &s)), (AlphaMode::Opaque, 1.0));

        // A new value rewrites the shared buffer, not the unit's material.
        let copy = app.world().get::<MeshMaterial3d<HullMaterial>>(p).unwrap().0.clone();
        set(&mut app, cloaker, UnitFade { cloak: 0.45, build: 1.0 });
        app.update();
        assert_eq!(app.world().get::<MeshMaterial3d<HullMaterial>>(p).unwrap().0, copy);
        assert!((opacity(&app, &drawn(&app, p).unwrap()) - 0.45).abs() < 1e-6);

        // Back at full opacity: the shared material again, the slot freed.
        set(&mut app, cloaker, OPAQUE);
        app.update();
        assert_eq!(app.world().get::<MeshMaterial3d<HullMaterial>>(p).unwrap().0, shared);
        assert!(!app.world().resource::<HullFades>().has_slot(cloaker));
        assert!(app.world().get::<FadedHull>(p).is_none());
    }

    #[test]
    fn a_part_that_appears_after_the_fade_was_set_fades_too() {
        // A unit first seen already cloaked, its model loaded a few frames later.
        let mut app = app();
        let mat = hull_std(&mut app);
        let cloaker = unit(&mut app, CLOAKED);
        app.update();
        app.update();
        let p = part(&mut app, cloaker, &mat);
        app.update();
        let m = drawn(&app, p).expect("the late part takes the hull look, not a blended PBR copy");
        assert_eq!(m.alpha_mode(), AlphaMode::Blend);
        assert!((opacity(&app, &m) - 0.2).abs() < 1e-6);
    }

    #[test]
    fn a_captured_part_rebound_while_cloaked_stays_faded() {
        let mut app = app();
        let mat = hull_std(&mut app);
        let cloaker = unit(&mut app, CLOAKED);
        let p = part(&mut app, cloaker, &mat);
        app.update();
        app.update();
        assert_eq!(drawn(&app, p).unwrap().alpha_mode(), AlphaMode::Blend);
        // The capture's rebind (`appearance`): a private material, the hull look given again.
        let private = hull_std(&mut app);
        app.world_mut().entity_mut(p).insert(MeshMaterial3d(private)).remove::<(HullSource, MeshMaterial3d<HullMaterial>)>();
        app.update();
        let m = drawn(&app, p).unwrap();
        assert_eq!(m.alpha_mode(), AlphaMode::Blend);
        assert!((opacity(&app, &m) - 0.2).abs() < 1e-6);
    }

    #[test]
    fn the_construction_fade_reaches_hull_parts() {
        let mut app = app();
        let mat = hull_std(&mut app);
        let building = unit(&mut app, OPAQUE);
        let p = part(&mut app, building, &mat);
        app.update();
        set(&mut app, building, UnitFade { cloak: 1.0, build: 0.5 });
        app.update();
        let m = drawn(&app, p).unwrap();
        assert_eq!(m.alpha_mode(), AlphaMode::Blend);
        assert!((opacity(&app, &m) - 0.5).abs() < 1e-6);
        // Cloak and build multiply.
        set(&mut app, building, UnitFade { cloak: 0.2, build: 0.5 });
        app.update();
        assert!((opacity(&app, &drawn(&app, p).unwrap()) - 0.1).abs() < 1e-6);
    }

    #[test]
    fn a_look_switch_while_cloaked_reaches_the_material_the_part_returns_to() {
        let mut app = app();
        let mat = hull_std(&mut app);
        let cloaker = unit(&mut app, CLOAKED);
        let p = part(&mut app, cloaker, &mat);
        app.update();
        app.update();
        assert_eq!(drawn(&app, p).unwrap().params.mamb.w, 0.0, "Refit's look");
        // The Stock look takes over while the unit is cloaked.
        let mut effects = crate::render::profile::ProfileEffects::default();
        effects.register_stock(crate::render::profile::Effect::Hulls);
        app.insert_resource(effects).insert_resource(crate::render::profile::RenderProfile::Stock);
        app.update();
        let m = drawn(&app, p).unwrap();
        assert!(m.params.mamb.w > 0.5, "the copy is in the Stock look");
        assert_eq!(m.alpha_mode(), AlphaMode::Blend, "and still faded");
        set(&mut app, cloaker, OPAQUE);
        app.update();
        let m = drawn(&app, p).unwrap();
        assert_eq!(m.alpha_mode(), AlphaMode::Opaque);
        assert!(m.params.mamb.w > 0.5, "the shared material it returns to is in the Stock look too");
    }

    #[test]
    fn toggling_hull_lighting_while_cloaked_hands_the_fade_over_both_ways() {
        let mut app = app();
        let mat = hull_std(&mut app);
        let cloaker = unit(&mut app, CLOAKED);
        let p = part(&mut app, cloaker, &mat);
        app.update();
        app.update();
        let copy = app.world().get::<MeshMaterial3d<HullMaterial>>(p).unwrap().0.clone();
        // Off: Bevy's PBR, a blended copy of the standard material at the same opacity; the shared one untouched.
        app.world_mut().resource_mut::<HullLighting>().on = false;
        app.update();
        assert!(app.world().get::<MeshMaterial3d<HullMaterial>>(p).is_none());
        let std = app.world().get::<MeshMaterial3d<StandardMaterial>>(p).unwrap().0.clone();
        assert_ne!(std, mat, "a copy, not the shared standard material");
        let stds = app.world().resource::<Assets<StandardMaterial>>();
        let s = stds.get(&std).unwrap();
        assert_eq!((s.alpha_mode, s.base_color.alpha()), (AlphaMode::Blend, 0.2));
        assert_eq!(stds.get(&mat).unwrap().alpha_mode, AlphaMode::Opaque);
        // On again: back on the unit's hull copy, still faded.
        app.world_mut().resource_mut::<HullLighting>().on = true;
        app.update();
        assert_eq!(app.world().get::<MeshMaterial3d<HullMaterial>>(p).unwrap().0, copy);
        let m = drawn(&app, p).unwrap();
        assert_eq!(m.alpha_mode(), AlphaMode::Blend);
        assert!((opacity(&app, &m) - 0.2).abs() < 1e-6);
        // Decloaked with the lighting off: both go back to the shared materials.
        app.world_mut().resource_mut::<HullLighting>().on = false;
        app.update();
        set(&mut app, cloaker, OPAQUE);
        app.update();
        assert_eq!(app.world().get::<MeshMaterial3d<StandardMaterial>>(p).unwrap().0, mat);
        app.world_mut().resource_mut::<HullLighting>().on = true;
        app.update();
        assert_eq!(drawn(&app, p).unwrap().alpha_mode(), AlphaMode::Opaque);
    }

    /// Under the Stock look an additive part is hull-lit and stays additive while its unit is cloaked; leaving the
    /// look gives it its own material back, and a part still cloaked then takes a faded copy of that.
    #[test]
    fn an_additive_part_is_hull_lit_in_stock_only_and_fades_as_light() {
        use super::super::HullBlend;
        use crate::render::profile::{Effect, ProfileEffects, RenderProfile};
        let mut app = app();
        let mut effects = ProfileEffects::default();
        effects.register_stock(Effect::Hulls);
        app.insert_resource(effects).insert_resource(RenderProfile::Stock);
        let mat = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { alpha_mode: AlphaMode::Add, unlit: true, ..default() });
        let u = unit(&mut app, CLOAKED);
        let p = app.world_mut().spawn((HullPart { blend: HullBlend::Add, ..default() }, MeshMaterial3d(mat.clone()), ChildOf(u))).id();
        app.update();
        app.update();
        let m = drawn(&app, p).expect("the hull look");
        assert_eq!(m.alpha_mode(), AlphaMode::Add);
        assert!((opacity(&app, &m) - 0.2).abs() < 1e-6);

        app.insert_resource(RenderProfile::Refit);
        app.update();
        app.update();
        assert!(drawn(&app, p).is_none(), "Refit keeps the part's own material");
        let std = app.world().get::<MeshMaterial3d<StandardMaterial>>(p).unwrap().0.clone();
        assert_ne!(std, mat, "a faded copy");
        assert!(app.world().get::<FadedHull>(p).is_none());

        // Back to Stock while cloaked: the faded copy is not taken for the part's material.
        app.insert_resource(RenderProfile::Stock);
        app.update();
        assert!(drawn(&app, p).is_none());
        set(&mut app, u, OPAQUE);
        app.update();
        app.update();
        let m = drawn(&app, p).expect("the hull look again");
        assert_eq!((m.alpha_mode(), opacity(&app, &m)), (AlphaMode::Add, 1.0));
    }

    #[test]
    fn a_faded_part_that_leaves_its_unit_returns_to_the_shared_material() {
        let mut app = app();
        let mat = hull_std(&mut app);
        let cloaker = unit(&mut app, CLOAKED);
        let p = part(&mut app, cloaker, &mat);
        app.update();
        app.update();
        assert_eq!(drawn(&app, p).unwrap().alpha_mode(), AlphaMode::Blend);
        app.world_mut().entity_mut(p).remove::<ChildOf>();
        app.update();
        assert_eq!(drawn(&app, p).unwrap().alpha_mode(), AlphaMode::Opaque);
        assert!(app.world().get::<FadedHull>(p).is_none());
    }

    #[test]
    fn a_despawned_faded_unit_frees_its_slot() {
        let mut app = app();
        let mat = hull_std(&mut app);
        let a = unit(&mut app, CLOAKED);
        part(&mut app, a, &mat);
        app.update();
        app.update();
        assert!(app.world().resource::<HullFades>().has_slot(a));
        app.world_mut().entity_mut(a).despawn();
        app.update();
        assert!(!app.world().resource::<HullFades>().has_slot(a));
        assert!(app.world().resource::<HullFades>().copies.is_empty());
    }

    /// The lanes of the slot a material names.
    fn lanes(app: &App, m: &HullMaterial) -> [[f32; 4]; SLOT_VEC4S] {
        let slot = slot_of(&m.params).expect("a slot");
        let view = app.world().resource::<HullView>();
        app.world().resource::<Assets<ShaderBuffer>>().get(&view.fade_buffer).unwrap().cast_slice::<[[f32; 4]; SLOT_VEC4S]>().unwrap()[slot as usize]
    }

    #[test]
    fn a_wave_lit_unit_draws_opaque_copies_that_name_its_waves() {
        use crate::render::stock::wave_lights::{WaveLight, ENHANCER, SCRAMBLER};
        let mut app = app();
        let mat = hull_std(&mut app);
        let u = unit(&mut app, OPAQUE);
        let p = part(&mut app, u, &mat);
        app.update();
        let shared = app.world().get::<MeshMaterial3d<HullMaterial>>(p).unwrap().0.clone();
        // Invented colours.
        let waves = vec![WaveLight { colour: Vec3::new(0.2, 0.4, 0.6), shape: ENHANCER }, WaveLight { colour: Vec3::Y, shape: SCRAMBLER }];
        app.world_mut().entity_mut(u).insert(UnitWaves(waves.clone()));
        app.update();
        let m = drawn(&app, p).unwrap();
        assert_ne!(app.world().get::<MeshMaterial3d<HullMaterial>>(p).unwrap().0, shared, "its own copy");
        assert_eq!(m.alpha_mode(), AlphaMode::Opaque, "a wave light alone does not blend");
        let l = lanes(&app, &m);
        assert_eq!((l[0][0], l[0][1]), (1.0, 2.0), "full opacity, two waves");
        assert_eq!((l[1], l[2]), waves[0].lanes());
        assert_eq!((l[3], l[4]), waves[1].lanes());
        // A cloak on top: the same copy, now blended.
        set(&mut app, u, CLOAKED);
        app.update();
        let m = drawn(&app, p).unwrap();
        assert_eq!(m.alpha_mode(), AlphaMode::Blend);
        assert!((opacity(&app, &m) - 0.2).abs() < 1e-6);
        // Decloaked, the light gone: the shared material again.
        set(&mut app, u, OPAQUE);
        app.world_mut().entity_mut(u).remove::<UnitWaves>();
        app.update();
        assert_eq!(app.world().get::<MeshMaterial3d<HullMaterial>>(p).unwrap().0, shared);
        assert!(!app.world().resource::<HullFades>().has_slot(u));
    }

    #[test]
    fn a_highlighted_unit_draws_opaque_copies_that_name_its_colour_and_returns() {
        let mut app = app();
        let mat = hull_std(&mut app);
        // No fade component, as on a craft that never cloaks.
        let u = app.world_mut().spawn((Transform::default(), Visibility::default())).id();
        let p = part(&mut app, u, &mat);
        app.update();
        let shared = app.world().get::<MeshMaterial3d<HullMaterial>>(p).unwrap().0.clone();
        app.world_mut().entity_mut(u).insert(HullHighlight(Vec3::new(0.3, 0.1, 0.0)));
        app.update();
        let m = drawn(&app, p).unwrap();
        assert_eq!(m.alpha_mode(), AlphaMode::Opaque);
        assert_eq!(lanes(&app, &m)[HIGHLIGHT_LANE], [0.3, 0.1, 0.0, 1.0]);
        assert_eq!(lanes(&app, &m)[RIPPLE_LANE], ripple_lane(None, None), "the ripple's lane is its own");
        // Deselected: the shared material again, so the copy does not name a slot another unit takes.
        app.world_mut().entity_mut(u).remove::<HullHighlight>();
        app.update();
        assert_eq!(app.world().get::<MeshMaterial3d<HullMaterial>>(p).unwrap().0, shared);
        assert!(app.world().get::<FadedHull>(p).is_none() && !app.world().resource::<HullFades>().has_slot(u));
    }

    /// The wave clock is real time: it runs on in a pause and does not follow the game speed.
    #[test]
    fn the_waves_run_on_real_time_through_a_pause() {
        use crate::clock::{AnimClock, ClockMode};
        use crate::render::stock::wave_lights::{WaveLight, SPEED, SPEED_COLOUR};
        let mut app = app();
        let mut clock = AnimClock::new(ClockMode::Wall, 0);
        clock.set_game_speed(4.0);
        app.insert_resource(clock);
        let mat = hull_std(&mut app);
        let u = unit(&mut app, OPAQUE);
        let p = part(&mut app, u, &mat);
        app.world_mut().entity_mut(u).insert(UnitWaves(vec![WaveLight { colour: SPEED_COLOUR, shape: SPEED }]));
        app.update();
        app.update();
        let frame = |app: &mut App, dt: f64| {
            let mut clock = app.world_mut().resource_mut::<AnimClock>();
            for _ in 0..clock.begin_frame(dt) {
                clock.ticked();
            }
            clock.end_frame();
            app.update();
            lanes(app, &drawn(app, p).unwrap())[0][2]
        };
        let start = frame(&mut app, 0.25);
        let playing = frame(&mut app, 0.25);
        assert!((playing - start - 0.25).abs() < 1e-4, "four times the game speed: {start} to {playing}");
        app.world_mut().resource_mut::<AnimClock>().set_paused(true);
        let paused = frame(&mut app, 0.25);
        assert!((paused - playing - 0.25).abs() < 1e-4, "paused: {playing} to {paused}");
    }

    /// The cloak's ripple reaches the shader through the unit's slot (phase and rule), and each part's copy holds that
    /// part's own bounding box, which follows the part's bounds when they come later.
    #[test]
    fn a_rippling_unit_names_its_phase_in_the_slot_and_each_part_its_own_box() {
        use crate::render::fx::stock_cloak::ShimmerRule;
        let mut app = app();
        let mat = hull_std(&mut app);
        let cloaker = unit(&mut app, UnitFade { cloak: 0.5, build: 1.0 });
        let (p, q) = (part(&mut app, cloaker, &mat), part(&mut app, cloaker, &mat));
        app.world_mut().entity_mut(p).insert(Aabb::from_min_max(Vec3::new(-1.0, 0.0, -2.0), Vec3::new(3.0, 1.0, 2.0)));
        app.world_mut().entity_mut(cloaker).insert(CloakShimmer { phase: -1.5, rule: ShimmerRule::Roots });
        app.update();
        app.update();
        let (mp, mq) = (drawn(&app, p).unwrap(), drawn(&app, q).unwrap());
        assert_ne!(app.world().get::<MeshMaterial3d<HullMaterial>>(p).unwrap().0, app.world().get::<MeshMaterial3d<HullMaterial>>(q).unwrap().0, "a copy per part");
        assert_eq!((mp.params.bmin, mp.params.bsize), (Vec4::new(-1.0, 0.0, -2.0, 1.0), Vec4::new(4.0, 1.0, 4.0, 0.0)));
        assert_eq!(mq.params.bmin.w, 0.0, "no bounds yet: no box");
        assert_eq!(slot_of(&mq.params), slot_of(&mp.params), "one slot per unit");
        assert_eq!(lanes(&app, &mp)[RIPPLE_LANE], [0.5, 1.0, -1.5, ShimmerRule::Roots.code()]);
        // The second part's bounds arrive: its copy takes them.
        app.world_mut().entity_mut(q).insert(Aabb::from_min_max(Vec3::ZERO, Vec3::splat(2.0)));
        app.update();
        assert_eq!(drawn(&app, q).unwrap().params.bmin, Vec4::new(0.0, 0.0, 0.0, 1.0));
        // The ripple stops: the slot says so.
        app.world_mut().entity_mut(cloaker).remove::<CloakShimmer>();
        app.update();
        assert_eq!(lanes(&app, &drawn(&app, p).unwrap())[RIPPLE_LANE][3], 0.0);
    }

    #[test]
    fn the_shader_reads_slots_of_the_same_size() {
        let src = include_str!("../hulls.wesl");
        assert!(src.contains(&format!("const SLOT_VEC4S: u32 = {SLOT_VEC4S}u;")), "hulls.wesl's SLOT_VEC4S matches");
        assert!(src.contains(&format!("const MAX_WAVES: i32 = {MAX_WAVES};")), "hulls.wesl's MAX_WAVES matches");
    }
}
