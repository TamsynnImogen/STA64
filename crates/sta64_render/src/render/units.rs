//! Ships in the map view: placement from the sim's views, and the selection
//! overlay.
//!
//! - The sim link steps the sim (`GameSet::SimLink`); each frame this places
//!   every [`SimEntity`] between the last two views at the animation clock's
//!   alpha (`GameSet::Interpolate`).
//! - [`sync_units`] diffs each new view against [`SimEntities`]: it spawns a
//!   root per new visible id (`SimEntity`, [`TeamColour`], [`HullShare`], [`CrewState`],
//!   [`Cloaked`] while cloaked, [`NeedsModel`] for units made from content),
//!   despawns the roots of ids that went (with all descendants), and
//!   updates the components that change. [`attach_models`] builds the model
//!   under a root once the game's files are mounted; [`show_damage`] shows
//!   the model's state nodes (system nodes by offline systems, `crew` and `lights` by the crew: `state_nodes`).
//! - Selection rings, bars and target lines are `render/overlays.rs`.
//!
//! The sim works in the map's left-handed space; the renderer mirrors Z.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use bevy::image::CompressedImageFormats;
use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;
use sta_assets::model::Model;
use sta_sim::view::UnitFlags;
use sta_sim::{ContentKey, EntityId, PlayerId, WorldView};

use crate::app::GameSet;
use crate::engine::presentation::drawn_units;
use crate::clock::AnimClock;
use crate::render::fx::impacts::ShieldHull;
use crate::render::model_scene::{self, PartCache, SpawnCtx};
use crate::render::sprites::SpriteTables;
use crate::render::textures::{Loader, TextureCache};
use crate::sim_link::{ContentRes, SimEntities};
use crate::sim_link::{SimEntity, SimLink};
use crate::shared::mounted::Mounted;
use crate::shared::team_colours::TeamColours;

use crate::shared::local_player::LocalPlayer;

pub mod assimilated;
mod diagnostics;
pub mod state_nodes;
mod swarm;

pub use state_nodes::{CrewState, StateNode, show_damage};

#[cfg(test)]
#[path = "units/damage_node_tests.rs"]
mod damage_node_tests;
#[cfg(test)]
#[path = "units/state_node_tests.rs"]
mod state_node_tests;
#[cfg(test)]
#[path = "units/defiant_tests.rs"]
mod defiant_tests;

/// Selection radius in world units, on the entity drawn for a sim unit.
#[derive(Component)]
pub struct SelectRadius(pub f32);

/// A unit drawn at a scale of its own beyond its model's (#2304): the scale effects the original keeps on a craft and
/// multiplies together each time it draws it (read from the Armada II executable, static; unchanged in the Fleet
/// Operations builds and hooks, read, static). STA64 draws three of them: the strategic view's growth of a small
/// craft ([`DrawnScale::growth`]), a craft's stretch in a wormhole queue's transit and a colony ship's shrink while it
/// lands ([`DrawnScale::effects`]). An evolver's construction scale is a further one, not drawn yet.
///
/// The growth (read from the Armada II executable, static; the Roots build leaves it as it is, read, static; the other
/// Fleet Operations builds derived): when a craft is created (any class the engine builds on its craft class, which
/// includes the stations), a craft whose model radius is below the header's minimum gets the growth
/// [`sta_content::StrategicViewCfg::growth`] on all three axes. It is applied while the normal camera is on, and
/// not under the tactical camera or a cineractive ([`overview_camera`]); the other effects apply under every camera.
/// The radius is the model's database radius (the largest vertex distance from its bounding box's centre, the size
/// the shield caps measure against) after `scaleSOD` (INTERIM: that the instance radius the engine compares is this
/// one is inferred, not traced).
///
/// [`place`] multiplies the root's scale by all of them, so the model and everything drawn in the unit's frame (the
/// selection ring or bubble, the bars sized by the model's bounds, the strategic icon's size test) follow them;
/// picking multiplies the click radius by the growth only ([`drawn_scale`]; INTERIM for the other effects, which
/// last a few seconds and stretch unevenly); the shield caps, the shields-down drawing and the special bubbles,
/// drawn in the world, multiply by them all, axis by axis ([`shield_drawn_scale`],
/// `stock_shield_hits::shield_draw_scale`). The simulation never sees them.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct DrawnScale {
    /// The growth registered when the model was attached (1 for a unit [`place`] gave the component for its other
    /// effects only).
    pub growth: f32,
    /// Whether the growth applies this frame (the normal camera is on).
    pub active: bool,
    /// The other scale effects this frame, multiplied, per model axis (x across, y up, z along the front): the
    /// wormhole transit's stretch and the colony landing's shrink. [`Vec3::ONE`] when there are none.
    pub effects: Vec3,
}

impl DrawnScale {
    /// The growth a unit of `def` drawn with `model` at `model_scale` (its `scaleSOD`) gets under `db`'s profile and
    /// header, or `None` when it gets none.
    pub fn for_unit(db: &sta_content::ContentDb, def: &sta_content::UnitDef, model: &Model, model_scale: f32) -> Option<DrawnScale> {
        Self::for_class(db.profile(), &db.rules().strategic_view, &def.class, model, model_scale)
    }

    pub fn for_class(profile: sta_content::Profile, cfg: &sta_content::StrategicViewCfg, class: &sta_content::ClassLabel, model: &Model, model_scale: f32) -> Option<DrawnScale> {
        if !(class.is_craft() || class.is_station()) {
            return None;
        }
        let radius = crate::render::fx::stock_shield_hits::database_radius(model)? * model_scale;
        cfg.growth(profile, radius).map(|growth| DrawnScale { growth, active: false, effects: Vec3::ONE })
    }
}

/// The strategic-view growth `unit` is drawn at this frame, or `None` when it is drawn at its own size or only its
/// other effects scale it ([`DrawnScale::effects`]).
pub fn drawn_scale_of(unit: Option<&DrawnScale>) -> Option<f32> {
    unit.filter(|d| d.active && d.growth != 1.0).map(|d| d.growth)
}

/// Every scale effect `unit` is drawn at this frame, multiplied per model axis (the growth when it applies, times the
/// other effects), or `None` when it is drawn at its own size. The engine multiplies a shield drawing's own per-axis
/// scale by this vector component by component (read from the Armada II executable, static), which is what the
/// shield draw does with it.
pub fn shield_drawn_scale(unit: Option<&DrawnScale>) -> Option<Vec3> {
    let d = unit?;
    let total = d.effects * drawn_scale_of(Some(d)).unwrap_or(1.0);
    (total != Vec3::ONE).then_some(total)
}

/// [`drawn_scale_of`], 1 at the unit's own size: the factor on its click radius.
pub fn drawn_scale(unit: Option<&DrawnScale>) -> f32 {
    drawn_scale_of(unit).unwrap_or(1.0)
}

/// Whether the normal (overview) camera is the one drawing the map: not the Armada II tactical camera and no
/// cineractive (the engine's view record is 0 only for its normal camera, 1 for the tactical camera, 2 in a
/// cineractive; read from the executable, static; that STA64's script cineractive stands for the engine's is
/// INTERIM).
pub fn overview_camera(tactical: Option<&crate::shared::camera::TacticalView>, cine: Option<&crate::shared::run::CineractiveState>) -> bool {
    !tactical.is_some_and(|t| t.is_active()) && !cine.is_some_and(|c| c.on)
}

/// While a cineractive runs the sensors do not limit what is drawn, heard and outlined: a scripted
/// shot's subject (an enemy fleet far from the player's sensors) must be in it. Grade: not measured
/// in the original; STA64's rule, taken from the fog rule already in the code (the cinematic view
/// draws no fog or shroud). It lifts sensor range, not a cloak: a cloaked unit the local player could
/// not otherwise see stays hidden (its own and allied cloaked units are in `visible_to` already).
/// Any other reveal (the fog cheat, UI-46) composes with it: with the fog lifted `visible_to` is
/// already every unit.
pub fn cinematic_reveal(cine: Option<&crate::shared::run::CineractiveState>) -> bool {
    cine.is_some_and(|c| c.on)
}

/// The team colour the unit is drawn in, from its owner.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct TeamColour(pub Color);

/// The colour the unit's strategic symbol is drawn in (an Armada I map's own table gives marks their own
/// entry); absent, the symbol follows [`TeamColour`].
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct MarkColour(pub Color);

/// Hull now over hull max, 0..1 (1 when the unit has no hull).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct HullShare(pub f32);

/// Systems of the unit that are offline, as [`systems_off_bits`]: what the model's
/// system nodes follow. A root without it has none offline.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SystemsOff(pub u8);

/// The unit is cloaked. RND-11 styles it; this only marks it.
#[derive(Component, Debug, Clone, Copy)]
pub struct Cloaked;

/// A unit root waiting for [`attach_models`] to build its model.
#[derive(Component, Debug, Clone, Copy)]
pub struct NeedsModel(pub ContentKey);

/// The unit's owner, as the view last said.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitOwner(pub PlayerId);

/// A Holo-Generator's temporary visual. The real unit and its selectable root
/// keep their identity, owner and model while this child is displayed.
#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct ProjectionVisual {
    pub(crate) child: Entity,
    pub(crate) model: ContentKey,
    pub(crate) owner: PlayerId,
}

/// Marks roots made by [`sync_units`], so they are not adopted again.
#[derive(Component)]
pub struct FromView;

/// Bit `i` set: system `i` (view order) is offline: not enabled (held off or disabled,
/// [`sta_sim::appearance::SystemAppearance::enabled`]) or at zero health (destroyed,
/// including a script's damage edit that did not switch it off), or the class gives it no hit points
/// and it is switched off, as it is from the start in the Armada II family
/// ([`sta_sim::appearance::AppearanceView::absent_off`]). A unit the view lists no systems for has none offline.
pub fn systems_off_bits(view: &sta_sim::appearance::AppearanceView, id: EntityId) -> u8 {
    let Some(systems) = view.systems(id) else { return 0 };
    systems.iter().enumerate().fold(view.absent_off(id), |bits, (i, s)| if s.is_some_and(|s| !s.enabled || s.health[0] <= sta_sim::Fixed::ZERO) { bits | (1 << i) } else { bits })
}

/// Whether `def` is a ship or a station, whose model shows what hangs directly under its `damage` node.
pub fn is_craft(def: &sta_content::UnitDef) -> bool {
    use sta_sim::world::EntityKind;
    matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station)
}

/// How a model drawn as `def` treats its `damage` group: of a unit the sim has (`live`), or a picture of one
/// (a map without its sim, a hull in a yard).
pub fn damage_nodes_for(def: &sta_content::UnitDef, live: bool) -> model_scene::DamageNodes {
    match (is_craft(def), live) {
        (false, _) => model_scene::DamageNodes::LeftOut,
        (true, true) => model_scene::DamageNodes::Live,
        (true, false) => model_scene::DamageNodes::Whole,
    }
}

pub struct UnitsRenderPlugin;

impl Plugin for UnitsRenderPlugin {
    fn build(&self, app: &mut App) {
        add_view_systems(app);
        app.add_systems(PostUpdate, swarm::advance.before(TransformSystems::Propagate)
            .run_if(resource_exists::<AnimClock>));
        crate::render::seat_colours::build(app);
        crate::render::sprites::build_pace(app);
        app.add_systems(Update, crate::render::sprites::report_tables.run_if(resource_exists_and_changed::<crate::render::sprites::SpriteTables>));
        app.init_resource::<crate::render::construction::ConstructionEdges>()
            .init_resource::<crate::render::construction::ConstructionWork>()
            .add_systems(
                PostUpdate,
                crate::render::construction::sync_reveal
                    .after(TransformSystems::Propagate)
                    .run_if(resource_exists::<SimLink>),
            );
        app.add_systems(
            PostUpdate,
            super::turrets::track.before(TransformSystems::Propagate).run_if(resource_exists::<SimLink>),
        );
        app.add_systems(Last, diagnostics::trace);
    }
}

/// Spawn, despawn and place the units of the current view (everything but
/// the selection gizmos, which need a renderer).
pub(crate) fn add_view_systems(app: &mut App) {
    app.init_resource::<SimEntities>()
        .init_resource::<LocalPlayer>()
        .init_resource::<UnitModels>()
        .init_resource::<crate::render::moons::MoonVariants>()
        .init_resource::<crate::render::station_copies::StationCopies>()
        .init_resource::<crate::render::shared_team_colour::SharedTeamColour>()
        .add_systems(
            Update,
            (sync_units, crate::render::race_colours::apply, sync_projections.run_if(resource_exists::<ContentRes>), attach_models.run_if(resource_exists::<Mounted>).run_if(resource_exists::<ContentRes>), crate::render::moons::follow_shares.run_if(resource_exists::<ContentRes>), pick_bodies.run_if(resource_exists::<ContentRes>), show_damage, super::particles::update_latinum_sprays)
                .chain()
                .before(place)
                .in_set(GameSet::Interpolate)
                .run_if(resource_exists::<SimLink>),
        )
        .add_systems(Update, place.in_set(GameSet::Interpolate).run_if(resource_exists::<SimLink>))
        .add_systems(Update, crate::render::shared_team_colour::update.after(place).in_set(GameSet::Interpolate).run_if(resource_exists::<SimLink>))
        .add_systems(Update, crate::render::moons::darken_shells.after(crate::render::moons::follow_shares))
        .add_systems(Update, crate::render::station_copies::freeze_copies.after(sync_units))
        .add_systems(Update, hide_projected_sources.after(crate::render::appearance::AppearanceSet).run_if(resource_exists::<SimLink>));
    crate::render::anim::add_systems(app);
}

/// The click radius of a planet or a resource node from its definition, for every sim entity
/// that has none: the entity [`sync_units`] makes when the object comes back into sight is
/// not the one the map view made (which went when the object left it), and
/// [`attach_models`] gives a radius only to what it draws a model for (a planet's body is
/// the map's, a latinum nebula has no model), so without this such an object cannot be picked
/// after it was out of sight once. A model-derived radius, given first, stays. Runs once per new
/// entity (`Added<SimEntity>`): a definition does not change in place, so the radius follows the
/// definition the entity was spawned with, and an entity that gets none is not rescanned.
#[allow(clippy::type_complexity)]
pub fn pick_bodies(mut commands: Commands, link: Res<SimLink>, content: Res<ContentRes>, bare: Query<(Entity, &SimEntity), (Added<SimEntity>, Without<SelectRadius>)>) {
    for (e, id) in &bare {
        let Some(r) = link.curr().unit(id.0).and_then(|u| content.0.unit(u.def)).and_then(crate::shared::map_objects::ghost_pick_radius) else { continue };
        commands.entity(e).insert(SelectRadius(r));
    }
}

/// What `sync_units` last drew: the view, the local player and whether a cineractive revealed the view.
type SeenKey = (Arc<WorldView>, Option<PlayerId>, bool, Option<u32>);

/// The smallest axis of a script's draw scale: a zero or negative axis would make the transform
/// singular or mirror the model, so it is drawn this thin. INTERIM: what the original draws for them
/// is not read.
const MIN_SCRIPT_SCALE: f32 = 1.0 / 64.0;

/// The view-spawned units `sync_units` updates in place.
type LiveUnits = (&'static mut HullShare, &'static mut UnitOwner, Has<Cloaked>, Option<&'static mut SystemsOff>, Option<&'static mut CrewState>, Option<&'static assimilated::Assimilated>);

/// The damage state of a unit the scene placed itself.
type PlacedUnits = (Option<&'static mut HullShare>, Option<&'static mut SystemsOff>, Option<&'static mut CrewState>, Option<&'static assimilated::Assimilated>);

/// Give `e` this state: written only where it differs from what it `has`.
fn follow<T: Component<Mutability = bevy::ecs::component::Mutable> + PartialEq>(commands: &mut Commands, e: Entity, has: Option<Mut<T>>, now: T) {
    match has {
        Some(mut has) => {
            has.set_if_neq(now);
        }
        None => {
            commands.entity(e).insert(now);
        }
    }
}

/// Diff the current view against [`SimEntities`].
#[allow(clippy::too_many_arguments)]
pub fn sync_units(
    mut commands: Commands,
    link: Res<SimLink>,
    local: Res<LocalPlayer>,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    teams: Option<Res<TeamColours>>,
    map_teams: Option<Res<crate::shared::team_colours::MapTeamColours>>,
    mut map: ResMut<SimEntities>,
    existing: Query<(Entity, &SimEntity), Without<FromView>>,
    mut live: Query<LiveUnits, With<FromView>>,
    mut placed: Query<PlacedUnits, Without<FromView>>,
    mut seen: Local<Option<SeenKey>>,
    content: Option<Res<ContentRes>>,
    fog: Option<Res<crate::render::fog::FogState>>,
    pending: crate::render::fog_objects::GridPending,
    (copies, clock): (Option<ResMut<crate::render::station_copies::StationCopies>>, crate::render::sprites::SpriteClock),
) {
    // Entities the map view spawned for its own ships belong to the link too.
    for (e, u) in &existing {
        map.0.entry(u.0).or_insert(e);
    }
    let curr = link.curr();
    // While a cineractive runs the sensors do not limit the view (`drawn_units`); the next frame after
    // it ends the local player's sight applies again and the revealed enemies are despawned below.
    let reveal = cinematic_reveal(cine.as_deref());
    let fog_updates = fog.as_deref().map(|f| f.updates);
    if seen.as_ref().is_some_and(|(v, p, r, f)| Arc::ptr_eq(v, curr) && *p == local.0 && *r == reveal && *f == fog_updates) {
        return;
    }
    *seen = Some((curr.clone(), local.0, reveal, fog_updates));

    let mut want: BTreeMap<EntityId, &sta_sim::UnitView> = drawn_units(curr, local.0, reveal).into_iter().map(|u| (u.id, u)).collect();
    let mut scenery_sight: Vec<(EntityId, bool)> = Vec::new();
    // The fog lifted (match setting, cheat) shows the client every unit (`SimLink::curr`), and the shroud layer no
    // longer hides those on never-explored ground (#1145: the layers are drawn under the scene). Rule (read from
    // the executable, static; not measured; the original's fog off and shroud on): of the units the sim does not
    // show the local player, only those whose footprint touches explored ground are drawn. The grid the client
    // keeps is already the lifted copy, so with the fog lifted explored counts as in sight, and with the shroud
    // lifted too everything does.
    if let (Some(p), Some(fog), false) = (local.0, fog.as_deref(), reveal)
        && !Arc::ptr_eq(curr, link.real_curr())
    {
        let sim_visible: BTreeSet<EntityId> = link.real_curr().visible_to(p).into_iter().map(|u| u.id).collect();
        want.retain(|id, u| {
            let radius = content.as_ref().and_then(|c| Some(fog.grid.edge_radius(&c.0, c.0.unit(u.def)?))).map_or(0.0, sta_sim::Fixed::to_f32);
            sim_visible.contains(id) || fog.grid.in_sight_within(u.pos.x.to_f32(), u.pos.z.to_f32(), radius)
        });
    }
    // A neutral planet or backdrop is scenery and stays drawn outside the sensors. Grade: that the original
    // draws planets regardless of sensors is not measured, inferred from the stock look. Clicks, hover, right-click orders, the order
    // cursor and HUD targeting follow `visible_to` (`input::select::target_seen`), so a kept planet cannot be
    // picked or ordered while unseen.
    if local.0.is_some()
        && let Some(content) = &content
    {
        for u in &curr.units {
            let Some(def) = content.0.unit(u.def).filter(|d| u.owner == sta_sim::world::NEUTRAL && is_scenery_class(&d.class.0)) else { continue };
            // #1146: a planet never seen is not drawn (a backdrop object stays drawn: `render::fog_objects`). Rule and
            // grade: `render::fog_objects`. Out of sight it stays drawn as before.
            // An Armada I planet stands with the backdrop: no sight rule, the layers cover it instead.
            let background = def.class.0.eq_ignore_ascii_case("background_obj")
                || crate::shared::map_objects::planet_under_the_layers(content.0.profile(), &def.class.0);
            let radius = fog.as_deref().map_or(0.0, |f| f.grid.edge_radius(&content.0, def).to_f32());
            let sight = crate::render::fog_objects::sight_now(fog.as_deref(), local.0, reveal, pending.expected(), u.pos.x.to_f32(), u.pos.z.to_f32(), radius);
            if background || sight != crate::render::fog_objects::Sight::Never {
                want.entry(u.id).or_insert(u);
                // Out of sight a planet model is a still copy at the measured fraction of its light (#1146): the
                // marker stops its turn and the tag dims its meshes (`fog_objects::tag_ghost_meshes`).
                if !background {
                    scenery_sight.push((u.id, sight == crate::render::fog_objects::Sight::Remembered));
                }
            }
        }
    }

    // Armada II hides an old upgrade pod during its replacement animation.
    // It still owns the technology and socket until the new pod completes.
    for id in link.production().iter().filter_map(|row| row.research.as_ref()?.replacing) {
        want.remove(&id);
    }
    // A unit whose class sets `hidden` (a helper object a script places) has no drawing at all: without a
    // root it has no model, health bar, hover frame or pick body.
    if let Some(content) = &content {
        want.retain(|_, u| content.0.unit(u.def).is_none_or(|d| !d.hidden));
    }
    // A unit a mission script hid (`Edit::Hidden`) goes the same way until the script shows it again: the
    // original keeps one hidden flag per object, set from the class key and by the script call alike, and
    // its object draw skips a flagged object whole (read from the executable, static).
    want.retain(|id, _| !curr.script_reads.is_hidden(*id));

    // Seat n takes palette entry n + 1 (entry 0 is the neutral one): `TeamColours::owner_colour`.
    // Unowned units (moons, props, derelicts) stay plain white, as they always were here.
    let colour = |owner: PlayerId| {
        if owner == sta_sim::world::NEUTRAL {
            return Color::WHITE;
        }
        // An Armada I map's own team table, where one applies (`MapTeamColours`): seat n is team n + 1.
        crate::shared::team_colours::owner_hull_colour(teams.as_deref(), map_teams.as_deref(), owner).unwrap_or(Color::WHITE)
    };
    let mark = |owner: PlayerId| {
        if owner == sta_sim::world::NEUTRAL {
            return Color::WHITE;
        }
        crate::shared::team_colours::owner_mark_colour(teams.as_deref(), map_teams.as_deref(), owner).unwrap_or(Color::WHITE)
    };

    if let Some(mut copies) = copies {
        keep_station_copies(&mut commands, &link, local.0, reveal, content.as_deref(), fog.as_deref(), &want, &mut map, &mut copies, clock.seconds(), (&colour, &mark));
    }

    // Gone: not in the view, or neither visible to the local player nor neutral scenery.
    let gone: Vec<EntityId> = map.0.keys().filter(|id| !want.contains_key(id)).copied().collect();
    for id in gone {
        if let Some(e) = map.0.remove(&id) {
            commands.entity(e).try_despawn();
        }
    }
    // A unit whose race changed sides since its model was built is drawn anew (`assimilated`), one the map view placed
    // as well: from then on it is drawn from the view, like a unit that comes into sight again.
    if let Some(content) = &content {
        let built = |e: Entity| live.get(e).ok().and_then(|unit| unit.5).or_else(|| placed.get(e).ok().and_then(|unit| unit.3)).copied();
        let changed: Vec<EntityId> = map.0.iter().filter(|(id, e)| assimilated::built_otherwise(built(**e), curr, &content.0, **id)).map(|(id, _)| *id).collect();
        for id in changed {
            if let Some(e) = map.0.remove(&id) {
                commands.entity(e).try_despawn();
            }
        }
    }
    let mut stale: BTreeSet<EntityId> = BTreeSet::new();
    for (id, u) in want {
        let share = hull_share(u);
        let off = SystemsOff(systems_off_bits(&curr.appearance, id));
        let crew = CrewState::of(curr, content.as_ref().map(|c| &*c.0), u);
        let cloaked = u.flags.contains(UnitFlags::CLOAKED);
        if let Some(&e) = map.0.get(&id) {
            if let Ok((mut h, mut o, was_cloaked, was_off, was_crew, _)) = live.get_mut(e) {
                if h.0 != share {
                    h.0 = share;
                }
                follow(&mut commands, e, was_off, off);
                follow(&mut commands, e, was_crew, crew);
                if o.0 != u.owner {
                    o.0 = u.owner;
                    commands.entity(e).insert((TeamColour(colour(u.owner)), MarkColour(mark(u.owner))));
                }
                if cloaked != was_cloaked {
                    if cloaked {
                        commands.entity(e).insert(Cloaked);
                    } else {
                        commands.entity(e).remove::<Cloaked>();
                    }
                }
            } else if let Ok((was_hull, was_off, was_crew, _)) = placed.get_mut(e) {
                // A ship the map view drew for its own object: its damage state follows the
                // view too (it is the same unit), or its system and hull nodes, hull bar and
                // smoke would never change.
                follow(&mut commands, e, was_hull, HullShare(share));
                follow(&mut commands, e, was_off, off);
                follow(&mut commands, e, was_crew, crew);
            } else if commands.get_entity(e).is_err() {
                stale.insert(id);
            }
            continue;
        }
        let pos = to_bevy(u.pos.to_f32());
        let h = Vec2::new(u.heading.0.to_f32(), u.heading.1.to_f32());
        let rot = Transform::IDENTITY.looking_to(Vec3::new(h.x, 0.0, -h.y), Vec3::Y).rotation;
        let mut e = commands.spawn((
            Name::new(format!("unit {}", id.0)),
            FromView,
            SimEntity(id),
            UnitOwner(u.owner),
            TeamColour(colour(u.owner)),
            MarkColour(mark(u.owner)),
            HullShare(share),
            off,
            crew,
            Transform::from_translation(pos).with_rotation(rot),
            Visibility::default(),
        ));
        if cloaked {
            e.insert(Cloaked);
        }
        if u.def != ContentKey::NONE {
            e.insert(NeedsModel(u.def));
        }
        map.0.insert(id, e.id());
    }
    if !stale.is_empty() {
        for id in stale {
            map.0.remove(&id);
        }
        *seen = None;
    }
    for (id, out) in scenery_sight {
        let Some(&e) = map.0.get(&id) else { continue };
        if out {
            commands.entity(e).try_insert((crate::render::fog_objects::OutOfSight, crate::render::fog_objects::GhostLight(crate::render::fog_objects::ghost::planet_linear())));
        } else {
            commands.entity(e).try_remove::<(crate::render::fog_objects::OutOfSight, crate::render::fog_objects::GhostLight)>();
        }
    }
}

/// #2244: step the local side's memory of the stations it has seen (`render::station_copies`, rule and grade there) and
/// turn the drawing of each station that became a copy into a still copy, taken out of the live view before the
/// view's gone units are despawned. `want`: what is drawn this update; `since`: the sprites' time now. A spot is in sight by the sim's own rule on the
/// same view (`fog::circle_in_sight`, #2484); with the fog lifted also on ground the lifted grid counts as in sight. In
/// a cutscene the memory waits and its copies are not drawn; with no local player or in the Native profile there is
/// none.
#[allow(clippy::too_many_arguments)]
fn keep_station_copies(
    commands: &mut Commands,
    link: &SimLink,
    local: Option<PlayerId>,
    reveal: bool,
    content: Option<&ContentRes>,
    fog: Option<&crate::render::fog::FogState>,
    want: &BTreeMap<EntityId, &sta_sim::UnitView>,
    map: &mut SimEntities,
    copies: &mut crate::render::station_copies::StationCopies,
    since: f32,
    (colour, mark): (&dyn Fn(PlayerId) -> Color, &dyn Fn(PlayerId) -> Color),
) {
    use crate::render::construction::ConstructionPreview;
    use crate::render::fog_objects::{OutOfSight, StillSince};
    use crate::render::station_copies::{Spot, StationCopy, StationMemory, copy_light, profile_keeps_copies};
    let keeps = local.is_some() && content.is_some_and(|c| profile_keeps_copies(c.0.profile()));
    if copies.player != local || copies.game != Some(link.game()) || !keeps {
        for (_, e) in std::mem::take(&mut copies.entities) {
            commands.entity(e).try_despawn();
        }
        copies.memory = StationMemory::default();
        copies.player = local;
        copies.game = Some(link.game());
    }
    let (Some(content), Some(player)) = (content.filter(|_| keeps), local) else { return };
    let shown = if reveal { Visibility::Hidden } else { Visibility::Inherited };
    // The copies of a loaded save are drawn afresh: the drawings they were went with the match that made them.
    for c in copies.import.take().unwrap_or_default() {
        if copies.entities.contains_key(&c.id) || !content.0.unit(c.spot.def).is_some_and(|d| d.class.is_station()) {
            continue;
        }
        let mut e = commands.spawn((
            Name::new(format!("station copy {}", c.id.0)),
            (StationCopy(c.id), crate::shared::match_markers::MatchEntity, OutOfSight, copy_light(), StillSince(since)),
            UnitOwner(c.spot.owner),
            TeamColour(colour(c.spot.owner)),
            MarkColour(mark(c.spot.owner)),
            HullShare(c.hull),
            SystemsOff(c.systems),
            c.crew,
            Transform::from_translation(c.translation).with_rotation(c.rotation),
            Visibility::default(),
            NeedsModel(c.spot.def),
        ));
        if let Some(progress) = c.spot.progress {
            e.insert(ConstructionPreview(progress.to_f32().clamp(0.0, 1.0)));
        }
        if let Some(look) = c.assimilated {
            // The race it had when last seen: a captured station's class does not say it.
            e.insert(assimilated::Assimilated(look));
        }
        copies.entities.insert(c.id, e.id());
        copies.memory.keep(c.id, c.spot);
    }
    for &e in copies.entities.values() {
        commands.entity(e).try_insert(shown);
    }
    if reveal {
        return;
    }
    let now: BTreeMap<EntityId, Spot> = want
        .values()
        .filter(|u| content.0.unit(u.def).is_some_and(|d| d.class.is_station()))
        .map(|u| {
            let edge = fog.zip(content.0.unit(u.def)).map_or(sta_sim::Fixed::ZERO, |(f, def)| f.grid.edge_radius(&content.0, def));
            (u.id, Spot { pos: (u.pos.x, u.pos.z), owner: u.owner, edge, def: u.def, progress: u.progress.filter(|p| *p < sta_sim::Fixed::ONE) })
        })
        .collect();
    let real = link.real_curr();
    // The fog lifted: the client is shown every unit (`SimLink::curr` is not the real view) and explored ground counts as
    // in sight, as the lifted grid has it.
    let lifted = (!Arc::ptr_eq(link.curr(), real)).then_some(fog).flatten();
    let in_sight = |(x, z): (sta_sim::Fixed, sta_sim::Fixed), radius: sta_sim::Fixed| {
        crate::render::fog::circle_in_sight(real, player, Some(&content.0), x, z, radius)
            || lifted.is_some_and(|f| f.grid.in_sight_within(x.to_f32(), z.to_f32(), radius.to_f32()))
    };
    let step = copies.memory.step(now, in_sight);
    for id in step.dropped {
        if let Some(e) = copies.entities.remove(&id) {
            commands.entity(e).try_despawn();
        }
    }
    for id in step.made {
        let Some(e) = map.0.remove(&id) else { continue };
        commands
            .entity(e)
            .try_remove::<(SimEntity, FromView)>()
            .try_insert((StationCopy(id), crate::shared::match_markers::MatchEntity, OutOfSight, copy_light(), StillSince(since), Visibility::Inherited));
        if let Some(progress) = copies.memory.copy(id).and_then(|spot| spot.progress) {
            commands.entity(e).try_insert(ConstructionPreview(progress.to_f32().clamp(0.0, 1.0)));
        }
        copies.entities.insert(id, e);
    }
}

/// Holo-Generator only changes the picture of a craft. Put that picture under
/// the existing root, so orders, picking, selection and the real owner's HUD
/// still refer to the same sim entity. This also works for initial map ships:
/// their model was attached by the map loader rather than `attach_models`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_projections(
    mut commands: Commands,
    link: Res<SimLink>,
    map: Res<SimEntities>,
    content: Res<ContentRes>,
    teams: Option<Res<TeamColours>>,
    map_teams: Option<Res<crate::shared::team_colours::MapTeamColours>>,
    shown: Query<(Entity, &SimEntity, &ProjectionVisual, Option<&SystemsOff>, Option<&CrewState>)>,
    mut nodes: Query<(&crate::render::appearance::ModelNode, Option<&StateNode>, &mut Visibility)>,
) {
    let curr = link.curr();
    for (root, id, old, systems, crew) in &shown {
        if curr.appearance.projected_model(id.0) == Some(old.model)
            && curr.appearance.projected_owner(id.0) == Some(old.owner)
        {
            continue;
        }
        commands.entity(old.child).try_despawn();
        commands.entity(root).remove::<ProjectionVisual>();
        for (node, state, mut visibility) in &mut nodes {
            if node.root == root {
                *visibility = if state_nodes::shown(state, systems, crew) { Visibility::Inherited } else { Visibility::Hidden };
            }
        }
    }

    for &(id, model, owner) in &curr.appearance.projections {
        let Some(&root) = map.0.get(&id) else { continue };
        if content.0.unit(model).is_none()
            || shown.get(root).is_ok_and(|(_, _, old, _, _)| old.model == model && old.owner == owner)
        {
            continue;
        }
        let colour = if owner == sta_sim::world::NEUTRAL {
            Color::WHITE
        } else {
            crate::shared::team_colours::owner_hull_colour(teams.as_deref(), map_teams.as_deref(), owner).unwrap_or(Color::WHITE)
        };
        let child = commands.spawn((
            Name::new(format!("projection {}", id.0)),
            NeedsModel(model), TeamColour(colour), crate::render::shared_team_colour::ProjectedModel,
            Transform::IDENTITY, Visibility::Inherited, ChildOf(root),
        )).id();
        commands.entity(root).insert(ProjectionVisual { child, model, owner });
    }
}

/// Appearance and damage systems own the source nodes' ordinary visibility.
/// Apply the projection mask after them, leaving the projected child's nodes
/// (whose `ModelNode.root` is the child) visible.
fn hide_projected_sources(
    projected: Query<(Entity, &ProjectionVisual)>,
    mut nodes: Query<(&crate::render::appearance::ModelNode, &mut Visibility)>,
) {
    if projected.is_empty() { return; }
    // A missing or invalid projection model must leave the genuine ship on
    // screen. `attach_models` removes `NeedsModel` even when loading fails.
    let model_roots: HashSet<Entity> = nodes.iter().map(|(node, _)| node.root).collect();
    let roots: HashSet<Entity> = projected.iter()
        .filter(|(_, visual)| model_roots.contains(&visual.child))
        .map(|(root, _)| root)
        .collect();
    if roots.is_empty() { return; }
    for (node, mut visibility) in &mut nodes {
        if roots.contains(&node.root) && *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
        }
    }
}

/// Classes of neutral things that are the map's scenery: drawn outside the sensors too, never an icon (`ODF classLabel`, read from data).
pub fn is_scenery_class(class: &str) -> bool {
    ["planet_obj", "planet", "background_obj"].iter().any(|c| class.eq_ignore_ascii_case(c))
}

fn hull_share(u: &sta_sim::UnitView) -> f32 {
    let max = u.hull[1].to_f32();
    if max > 0.0 { (u.hull[0].to_f32() / max).clamp(0.0, 1.0) } else { 1.0 }
}

/// Models loaded for the units, by SOD name.
#[derive(Resource, Default)]
pub struct UnitModels {
    models: std::collections::HashMap<String, Option<CachedUnitModel>>,
    appearance: std::collections::HashMap<ContentKey, Arc<crate::render::appearance::policy::AppearancePolicy>>,
}

#[derive(Clone)]
struct CachedUnitModel {
    path: String,
    model: Arc<Model>,
    bounds: Option<([f32; 3], [f32; 3])>,
    shield: Option<ShieldHull>,
}

impl UnitModels {
    pub fn for_deployment(&mut self, vfs: &sta_vfs::Vfs, name: &str) -> Option<(String, Arc<Model>)> {
        let key = name.to_ascii_lowercase();
        let cached = self.get(vfs, key.trim_end_matches(".sod"))?;
        Some((cached.path, cached.model))
    }

    /// Empty transform-only SODs load successfully but cannot cover an embryo.
    /// Look for an actual face before accepting a custom shell instead of the
    /// mounted default. This runs only when attaching a construction model.
    fn cocoon(&mut self, vfs: &sta_vfs::Vfs, key: &str) -> Option<CachedUnitModel> {
        let default = super::build_visuals::DEFAULT_COCOON;
        let mut load = |name: &str| {
            self.get(vfs, name).filter(|entry| {
                entry.bounds.is_some() && entry.model.nodes.iter().filter_map(|node| node.mesh())
                    .any(|mesh| mesh.groups.iter().any(|group| !group.faces.is_empty()))
            })
        };
        match load(key) {
            None if key != default => load(default),
            result => result,
        }
    }

    fn get(&mut self, vfs: &sta_vfs::Vfs, key: &str) -> Option<CachedUnitModel> {
        self.models.entry(key.to_owned()).or_insert_with(|| {
            let (path, format) = sta_assets::find_model(vfs, key)?;
            match sta_assets::load_model(vfs, &path, format) {
                Ok(model) => {
                    let bounds = model.bounds();
                    let shield = bounds.and_then(|bounds| ShieldHull::from_model(&model, bounds));
                    Some(CachedUnitModel { path, model: Arc::new(model), bounds, shield })
                }
                Err(error) => {
                    warn!("{error}");
                    None
                }
            }
        }).clone()
    }
}

/// What a class scales its model by besides `ScaleSOD`: a black hole's `scaleSize` in the Armada II family, default 1,
/// once as it enters the world (read from the executables, static). Drawn only: its pull and horizon have keys of
/// their own. A value of zero or less counts as 1 (STA64's own guard).
pub fn own_model_scale(profile: sta_content::Profile, odf: &sta_odf::Odf) -> f32 {
    use sta_content::Profile;
    if !odf.class_label().is_some_and(|c| c.eq_ignore_ascii_case("blackhole_obj")) {
        return 1.0;
    }
    match profile {
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {
            odf.f32("scaleSize").filter(|s| s.is_finite() && *s > 0.0).unwrap_or(1.0)
        }
        // Armada I: which class reads the key was not traced.
        Profile::Sta1Classic | Profile::Native => 1.0,
    }
}

/// Build the model of every root that [`NeedsModel`], in the owner's team
/// colour. A craft of the sim has its state nodes present (switched by [`show_damage`]).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn attach_models(
    mut commands: Commands,
    pending: Query<(Entity, &NeedsModel, &TeamColour, Option<&UnitOwner>, Option<&SimEntity>, Option<&crate::render::construction::ConstructionPreview>, Option<&crate::render::build_visuals::BuildVisual>, Option<&MarkColour>,
        Has<crate::render::station_copies::StationCopy>,
        Has<crate::render::unbuild::Unbuild>, Option<&crate::render::replaced::FractionModel>,
        Option<&assimilated::Assimilated>, Has<crate::render::ghost::Ghost>,
    )>,
    mut moons: ResMut<crate::render::moons::MoonVariants>,
    mut silhouettes: Option<ResMut<crate::render::strategic::Silhouettes>>,
    vfs: Res<Mounted>,
    content: Res<ContentRes>,
    tables: Res<SpriteTables>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut cache: ResMut<TextureCache>,
    mut parts: ResMut<PartCache>,
    mut models: ResMut<UnitModels>,
    (link, race): (Res<SimLink>, Option<Res<crate::shared::local_player::LocalRace>>),
    device: Option<Res<RenderDevice>>,
) {
    let formats = device.map(|d| CompressedImageFormats::from_features(d.features())).unwrap_or(CompressedImageFormats::BC);
    for (e, need, team, owner, sim, preview, build_visual, mark, station_copy, unbuild, fraction, kept_look, ghost) in &pending {
        commands.entity(e).remove::<(NeedsModel, ShieldHull)>();
        let Some(def) = content.0.unit(need.0) else { continue;
        };
        // A planet's body is the map view's (`map/mod.rs` builds it from the map's object); a sim
        // planet with no map object (a bench scene's) has none, and its SOD sphere would be an
        // untextured dark ball hiding the map's planet drawn at the same place.
        // Scenery never gets a strategic icon (also an A2 `planet` re-created from the view, which has no model here).
        if is_scenery_class(&def.class.0) {
            commands.entity(e).insert(crate::render::strategic::NoIcon);
        }
        if def.class.0.eq_ignore_ascii_case("planet") {
            continue;
        }
        // A resource moon's marker is drawn as the moon the game swaps it for (RND-16).
        let def = moons.moon_for(&vfs.0, &content.0, def, sim.map_or(0, |s| s.0.0 as u64)).unwrap_or(def);
        let cocoon = build_visual.and_then(|visual| visual.model_override(&content.0));
        let override_model = cocoon.or(fraction.map(|f| f.0.as_str()));
        let key = override_model.map_or_else(|| model_key(def), lookup_key);
        let found = if cocoon.is_some() {
            models.cocoon(&vfs.0, &key)
        } else {
            models.get(&vfs.0, &key)
        };
        let Some(CachedUnitModel { path, model, bounds, shield }) = found else {
            warn!("unit model unavailable: id={:?} odf={} model={key}", sim.map(|s| s.0), def.odf);
            continue;
        };
        let scale = if override_model.is_some() { 1.0 } else { def.scale.to_f32() * own_model_scale(content.0.profile(), &def.raw) };
        // What the map view gives the ships it draws itself: a click radius from the
        // model's bounds, and for team-owned things a strategic icon of the right
        // shape (the mod's `<model>_sv` sprite, else a silhouette of the model). Units
        // that come into sight, or are placed at the start, are drawn here.
        let model_scale = if scale > 0.0 { scale } else { 1.0 };
        if let Some((lo, hi)) = bounds {
            commands.entity(e).insert(crate::render::overlays::ModelBounds::from_legacy(lo, hi, model_scale));
        }
        if def.class.0.eq_ignore_ascii_case("nebula_obj") {
            let shape = bounds.map_or_else(
                || crate::render::overlays::ModelBounds::fallback(sta_content::nebula_draw_radius(&def.raw)),
                |(lo, hi)| crate::render::overlays::ModelBounds::from_legacy(lo, hi, model_scale),
            );
            commands.entity(e).insert(crate::render::stock::nebula::NebulaPick::new(def, shape));
        }
        if override_model.is_none() && let Some(drawn) = DrawnScale::for_unit(&content.0, def, &model, model_scale) {
            commands.entity(e).insert(drawn);
        }
        if override_model.is_none() {
            use sta_content::Profile;
            let pad = def.stats.shield_pad.map(sta_sim::Fixed::to_f32);
            let fitted = match content.0.profile() {
                Profile::Native => shield.map(|s| s.placed(model_scale, pad, false)),
                Profile::Sta1Classic => shield.map(|s| s.placed(model_scale, pad, true)),
                Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {
                    def.shield_geometry.map(ShieldHull::from_geometry).or_else(|| {
                        // A render replacement may have no SOD to supply a simulation shape.
                        if model.format == sta_assets::model::SourceFormat::Sod { None }
                        else { shield.map(|s| s.placed(model_scale, pad, true)) }
                    })
                }
            };
            if let Some(hull) = fitted {
                commands.entity(e).insert(hull);
            }
        }
        let radius = bounds.map(|(lo, hi)| (Vec3::from(hi) - Vec3::from(lo)).length() * 0.5).unwrap_or(if def.resource.is_some() { 0.0 } else { 20.0 }) * model_scale;
        let centre = bounds.map(|(lo, hi)| crate::render::strategic::centre_for_bounds(lo, hi, model_scale)).unwrap_or_default();
        let mobile = def.movement.max_speed > sta_sim::Fixed::ZERO;
        let owned = owner.is_some_and(|o| o.0 != sta_sim::world::NEUTRAL);
        // A resource (a moon) is neutral and never moves, but is clicked for its info and
        // as a mining target, so it gets a click radius too: of the moon the marker was swapped for.
        if build_visual.is_none() && !unbuild && fraction.is_none() && (mobile || owned || def.resource.is_some()) {
            let radius = if def.resource.is_some() { crate::shared::map_objects::resource_pick_radius(radius) } else { radius };
            commands.entity(e).insert(SelectRadius(radius.max(5.0)));
        }
        let class = def.class.0.as_str();
        if owned && !matches!(class, "background_obj" | "latinum" | "asteroidfield" | "nebula_obj" | "planet" | "wormhole_obj") {
            let mut icon = crate::render::strategic::Strategic::new(crate::render::strategic::shape_for(class, mobile), mark.map_or(team.0, |m| m.0), radius,
            ).with_centre(centre).with_any_distance(def.display.any_distance);
            let sv = tables.0.sprite(&format!("{}_sv", def.model));
            let tex = sv.and_then(|sprite| {
                let tex = (Loader { vfs: &vfs.0, cache: &mut cache, images: &mut images, formats,
                }).colour(&sprite.texture, false)?;
                Some((tex, sta_assets::spr_anim::sprite_uv(&tables.0, sprite, 0.0)))
            });
            if let Some((tex, uv)) = tex {
                icon = icon.with_image(tex, Some(uv));
            } else if let Some(img) = silhouettes.as_mut().and_then(|s| s.get(&path, &model, &mut images)) {
                icon = icon.with_image(img, None);
            }
            commands.entity(e).insert(icon);
        }
        // A ship in a yard is a craft from the start; a placement ghost, a blueprint, a launch portal or
        // a projection (another class's model on a craft) is not.
        // A station's last-seen copy a load draws shows the damage it had.
        let damage = if override_model.is_none() && (sim.is_some() || preview.is_some() || station_copy) {
            damage_nodes_for(def, sim.is_some() || station_copy)
        } else {
            model_scene::DamageNodes::LeftOut
        };
        // The assimilated look, on the class's own model only (`assimilated`): a unit of the sim by the race it has
        // now, a picture of one by its class's, a last-seen copy a load draws by the look it was saved with. A unit drawn with another model (a disguise, a build visual) is
        // drawn without the look, whatever its race. A planet or a background object never has it (read from the
        // executables, static), so it is never drawn anew for it either.
        let craft = !is_scenery_class(&def.class.0);
        let of_race = craft && sim
            .and_then(|unit| link.curr().unit(unit.0).map(|_| assimilated::unit_is_assimilated(link.curr(), &content.0, unit.0)))
            .or_else(|| kept_look.filter(|_| station_copy).map(|look| look.0))
            .unwrap_or_else(|| {
                let builder = build_visual.map(|visual| assimilated::unit_is_assimilated(link.curr(), &content.0, visual.builder()));
                let placing = race.as_deref().filter(|_| ghost).map(|race| race.name.as_str());
                assimilated::picture_has_look(content.0.profile(), builder, placing, &def.race)
            });
        let borg = override_model.is_none() && of_race;
        if sim.is_some() && craft {
            // What the race said, not what was drawn: a disguised unit must not be drawn anew every frame.
            commands.entity(e).insert(assimilated::Assimilated(of_race));
        }
        if sim.is_none() && override_model.is_none() {
            // A picture of a class (a placement ghost, a hull in its yard, a disguise, a copy a save had): its tracks follow
            // the class. An effect's model (`override_model`) loops.
            commands.entity(e).insert(crate::render::anim::SceneryTracks::of(def));
        }
        parts.set_game(content.0.profile());
        let mut ctx = SpawnCtx {
            commands: &mut commands,
            meshes: &mut meshes,
            materials: &mut materials,
            textures: Loader { vfs: &vfs.0, cache: &mut cache, images: &mut images, formats,
            },
            team: team.0,
            borg,
            sprites: &tables.0,
            damage,
            normal_maps: true,
            parts: Some(&mut parts),
            model_key: path,
            unlit: false,
            scale: if scale > 0.0 { scale } else { 1.0 },
            diffuse_tint: false,
        };
        let progress = preview.map(|p| p.0).or_else(|| sim
            .and_then(|unit| link.curr().unit(unit.0))
            .and_then(|unit| unit.progress)
            .map(|progress| progress.to_f32().clamp(0.0, 1.0)));
        let partial = progress.is_some_and(|progress| progress < 1.0);
        let warp_craft = sim.is_some()
            && override_model.is_none()
            && crate::render::fx::warp_flash::carries_hull_stretch(content.0.profile())
            && sta_sim::world::EntityKind::of_def(def) == sta_sim::world::EntityKind::Craft
            && !def.is_evolver();
        let stats = if warp_craft {
            let visual = ctx.commands.spawn((
                crate::render::fx::warp_flash::WarpHull { pivot_z: centre.z },
                Transform::IDENTITY, Visibility::Inherited, ChildOf(e),
            )).id();
            let construction = partial.then(|| (construction_reveal(def, content.0.profile()), 0.0));
            model_scene::spawn_attached(&mut ctx, &model, e, visual, construction, &def.raw)
        } else if partial {
            model_scene::spawn_construction(&mut ctx, &model, e, construction_reveal(def, content.0.profile()), 0.0, Some(&def.raw))
        } else {
            // A resource rock's or background object's model turns on a pivot below the unit, which `place` leaves alone.
            let under = if sim.is_some() && def.is_evolver() {
                ctx.commands.spawn((
                    crate::render::build_visuals::EmbryoMesh, Transform::IDENTITY, Visibility::Inherited, ChildOf(e),
                )).id()
            } else if let Some(unit) = sim && def.class.0.eq_ignore_ascii_case("nebula_obj") {
                // A nebula a script made: its puffs tumble as a map nebula's (`render::stock::nebula_light`). Only
                // this branch: a script's nebula is never under construction nor drawn with another model.
                crate::render::stock::nebula_light::attach_unit_nebula(ctx.commands, e, unit.0, &def.raw, content.0.profile() != sta_content::Profile::Fo4)
            } else {
                // A unit's drawn rotation is a heading (scenery never pitches), which keeps its up axis vertical: the
                // identity stands in for its frame in a background planet's spin.
                crate::render::spin::scenery_pivot(ctx.commands, e, &def.class.0, &def.raw, sim.map_or(0, |s| s.0.0 as u64), content.0.profile().is_armada2(), Quat::IDENTITY)
            };
            if under != e {
                // The model's root is the pivot, not the unit: its tracks still follow the unit's class.
                ctx.commands.entity(under).insert(crate::render::anim::SceneryTracks::of(def));
            }
            model_scene::spawn_with_odf(&mut ctx, &model, under, &def.raw)
        };
        if damage == model_scene::DamageNodes::Live {
            state_nodes::mark(ctx.commands, content.0.profile(), &model, &stats);
        }
        if override_model.is_some() {
            if stats.triangles > 0 {
                commands.entity(e).insert(crate::render::build_visuals::CocoonMesh);
            }
            // A cocoon grows with its build; without the three boxes it keeps its own size.
            let mut boxed = |def: &sta_content::UnitDef| {
                let (lo, hi) = models.get(&vfs.0, &model_key(def))?.bounds?;
                let scale = def.scale.to_f32();
                Some(crate::render::overlays::ModelBounds::from_legacy(lo, hi, if scale > 0.0 { scale } else { 1.0 }))
            };
            if let Some((lo, hi)) = bounds
                && let Some(evolver) = build_visual.and_then(|v| v.embryo()).and_then(|k| content.0.unit(k)).and_then(&mut boxed)
                && let Some(product) = boxed(def)
            {
                let cocoon = crate::render::overlays::ModelBounds::from_legacy(lo, hi, 1.0);
                commands.entity(e).insert((
                    crate::render::build_visuals::CocoonFit { cocoon, evolver, product },
                    crate::render::fx::specials::UnitFade { cloak: 1.0, build: 0.0 },
                ));
            }
            continue;
        }
        if let Some(unit) = sim && def.latinum_freighter.is_some() {
            super::particles::attach_latinum_spray(ctx.commands, ctx.sprites, unit.0, &def.raw, content.0.profile(), &model.nodes, &stats.nodes);
        }
        if (!partial || sim.is_some()) && let Some(overlay) = def.overlay_model.as_deref()
            && let Some(CachedUnitModel { model, path, .. }) = models.get(&vfs.0, overlay)
        {
            // NeedsModel is consumed once. A station first seen unfinished
            // keeps this tree when its progress clears. Reveal the overlay
            // as a whole with the other decorations, outside the face budget.
            // Yard previews without a sim owner are replaced at launch.
            let parent = if partial {
                ctx.commands.spawn((
                    crate::render::construction::ConstructionDecor { owner: e },
                    Visibility::Hidden, Transform::IDENTITY, ChildOf(e),
                )).id()
            } else {
                e
            };
            model_scene::spawn_overlay(&mut ctx, &model, path, e, parent, &def.raw);
        }
        if crate::shared::map_objects::planet_under_the_layers(content.0.profile(), &def.class.0) {
            ctx.commands.entity(e).insert(crate::shared::match_markers::BackgroundObject);
        }
        if def.class.0.eq_ignore_ascii_case("planet_obj") {
            model_scene::spawn_planet_nimbus(&mut ctx, &def.model, e);
        }
        if let Some(unit) = sim
            && content.0.profile() != sta_content::Profile::Sta1Classic
        {
            swarm::attach(&mut ctx, &mut models, &vfs.0, &def.raw, content.0.profile(), &model, &stats, e, unit.0, partial);
        }
        let policy = models.appearance.entry(need.0).or_insert_with(|| {
            crate::render::appearance::ModelInstance::new(need.0, model.clone(), model_scale, def).policy
        }).clone();
        commands.entity(e).insert(crate::render::appearance::ModelInstance { def: need.0, model: model.clone(), scale: model_scale, policy });
        debug!("unit model attached: id={:?} odf={} model={key} meshes={} triangles={} missing_textures={:?}",
            sim.map(|s| s.0), def.odf, stats.meshes, stats.triangles, stats.missing_textures);
    }
}

fn lookup_key(model: &str) -> String {
    model.to_ascii_lowercase().trim_end_matches(".sod").to_owned()
}

/// The name a definition's model is looked up by.
fn model_key(def: &sta_content::UnitDef) -> String {
    lookup_key(&def.model)
}

/// How a unit under construction is revealed. Every game reveals by face limit; none reads `constructionChunks`
/// (read from the executables, static), so the key is a mod's opt-in to STA64's spatial chunks. The Native profile keeps
/// the chunks as its own default. The face limit starts from the definition's build time; the reveal takes the build's
/// own, scaled duration once the weld or yard row names it (`construction::sync_reveal`).
fn construction_reveal(def: &sta_content::UnitDef, profile: sta_content::Profile) -> crate::render::construction::Reveal {
    use crate::render::construction::Reveal;
    if def.raw.raw("constructionChunks").is_some() || profile == sta_content::Profile::Native {
        return Reveal::Chunks(construction_chunk_count(def));
    }
    Reveal::FaceLimit { build_seconds: def.build.ticks as f32 / sta_sim::TICK_HZ as f32 }
}

fn construction_chunk_count(def: &sta_content::UnitDef) -> u16 {
    const DEFAULT: u16 = 24;
    let Some(raw) = def.raw.raw("constructionChunks") else {
        return DEFAULT;
    };
    match def.raw.i64("constructionChunks") {
        Some(value) if (1..=256).contains(&value) => value as u16,
        Some(value) => {
            warn!(
                "{}: constructionChunks={raw} is outside 1..=256; clamping",
                def.odf
            );
            value.clamp(1, 256) as u16
        }
        None => {
            warn!(
                "{}: constructionChunks={raw} is invalid; using default {DEFAULT}",
                def.odf
            );
            DEFAULT
        }
    }
}

/// An authored `oq` group contains numbered quarters `oq1`, `oq2`, etc.
/// Only those exact numbered descendants follow completed Armada I base upgrades.
pub(super) fn officer_quarter_number(model: &Model, index: usize) -> Option<u32> {
    let node = model.nodes.get(index)?;
    let name = node.name.to_ascii_lowercase();
    let suffix = name.strip_prefix("oq")?;
    if suffix.is_empty() || !suffix.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let number = suffix.parse::<u32>().ok().filter(|number| *number > 0)?;
    let mut parent = node.parent;
    while let Some(index) = parent {
        let ancestor = model.nodes.get(index)?;
        if ancestor.name.eq_ignore_ascii_case("oq") {
            return Some(number);
        }
        parent = ancestor.parent;
    }
    None
}

pub fn to_bevy(p: [f32; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], -p[2])
}

pub(super) fn research_rotation(axes: [sta_sim::Vec3; 3]) -> Quat {
    let [_, y, z] = axes.map(|v| to_bevy(v.to_f32()));
    // The model's local +Z is mirrored as well as the world axes.
    Transform::IDENTITY.looking_to(z, y).rotation
}

/// The model rotation of a craft with a pitch (nose up) and bank (right wing up): the heading's
/// yaw, then the pitch about the craft's own right axis, then the bank about its nose. Composed
/// rotation by rotation so the heading survives a vertical pitch (a look-at with world up loses
/// it there).
pub(crate) fn flight_rotation(heading: [f32; 2], [pitch, bank]: [f32; 2]) -> Quat {
    // The model's front is Bevy's -Z; the yaw turns -Z onto the heading `(x, -z)` after the mirror.
    let yaw = Quat::from_rotation_y((-heading[0]).atan2(heading[1]));
    yaw * Quat::from_rotation_x(pitch) * Quat::from_rotation_z(bank)
}

pub(super) fn interpolated_attitude(link: &SimLink, id: EntityId, alpha: f32) -> Option<[f32; 2]> {
    let old = link.prev().appearance.attitude(id);
    let new = link.curr().appearance.attitude(id);
    if old.is_none() && new.is_none() {
        return None;
    }
    let [p0, b0] = old.unwrap_or_default().map(|angle| angle.to_f32());
    let [p1, b1] = new.unwrap_or_default().map(|angle| angle.to_f32());
    // The short way round: a scripted spin passes half a turn (`sta_sim::kinematics::tumble`).
    let turn = |from: f32, to: f32| from + ((to - from + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI) * alpha;
    Some([turn(p0, p1), turn(b0, b1)])
}

/// Where and how the editor draws units when that differs from the simulation. Inserted and written by `editor`, before
/// [`place`]; empty in play.
#[derive(Resource, Default)]
pub struct EditedPoses {
    /// The unit being dragged, and where to.
    pub position: Option<(EntityId, sta_sim::Vec3)>,
    pub rotation: std::collections::HashMap<EntityId, EditedRotation>,
}

/// The drawn rotation of a unit whose map record has a pitch or a roll. The simulation has a heading only, and in play
/// that is what is drawn.
#[derive(Clone, Copy)]
pub enum EditedRotation {
    /// Added to the heading ([`flight_rotation`]).
    Attitude([f32; 2]),
    /// In place of the heading.
    Whole(Quat),
}

impl EditedPoses {
    fn position(&self, id: EntityId) -> Option<sta_sim::Vec3> {
        self.position.filter(|(unit, _)| *unit == id).map(|(_, at)| at)
    }

    fn rotation(&self, id: EntityId, heading: [f32; 2]) -> Option<Quat> {
        self.rotation.get(&id).map(|r| match *r {
            EditedRotation::Attitude(attitude) => flight_rotation(heading, attitude),
            EditedRotation::Whole(rotation) => rotation,
        })
    }
}

/// Place each unit between its last two ticks.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::type_complexity)]
pub fn place(
    link: Res<SimLink>,
    clock: Res<AnimClock>,
    edited: Option<Res<EditedPoses>>,
    tactical: Option<Res<crate::shared::camera::TacticalView>>,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    mut scaled: Local<HashSet<Entity>>,
    mut cmds: Commands,
    mut q: Query<(Entity, &SimEntity, &mut Transform, Option<&mut DrawnScale>, Option<&crate::render::moons::ResourceShare>)>,
) {
    let alpha = clock.alpha().clamp(0.0, 1.0);
    let overview = overview_camera(tactical.as_deref(), cine.as_deref());
    let pod_axes: std::collections::BTreeMap<_, _> = link.production().iter()
        .filter_map(|row| row.research.as_ref())
        .flat_map(|research| research.pods.iter())
        .map(|pod| (pod.entity, pod.axes))
        .collect();
    for (e, u, mut tf, drawn, share) in &mut q {
        let Some((pos, h)) = link.interpolate(u.0, alpha) else { continue };
        let pose = wormhole_pose(link.prev(), link.curr(), u.0, alpha);
        let landing = landing_scale(link.prev(), link.curr(), u.0, alpha);
        let effects = transit_stretch(link.curr(), pose, u.0) * landing;
        let drawn = match drawn {
            Some(mut d) => {
                if d.active != overview {
                    d.active = overview;
                }
                if d.effects != effects {
                    d.effects = effects;
                }
                drawn_scale(Some(&d))
            }
            None => {
                if effects != Vec3::ONE {
                    cmds.entity(e).try_insert(DrawnScale { growth: 1.0, active: overview, effects });
                }
                1.0
            }
        };
        tf.translation = to_bevy(edited.as_ref().and_then(|e| e.position(u.0)).map_or(pos, |at| at.to_f32()));
        // The model's front (+Z in the files) is Bevy's -Z after the mirror, which
        // is what `looking_to` points along the heading.
        let pitch = pose.map_or(0.0, |p| p.0);
        tf.rotation = pod_axes.get(&u.0).copied().map_or_else(
            || {
                if link.curr().transit(u.0).is_none() && let Some(rotation) = edited.as_ref().and_then(|e| e.rotation(u.0, h)) {
                    return rotation;
                }
                if pose.is_none() && let Some(attitude) = interpolated_attitude(&link, u.0, alpha) {
                    return flight_rotation(h, attitude);
                }
                let level = (1.0 - pitch * pitch).max(0.0).sqrt();
                Transform::IDENTITY.looking_to(Vec3::new(h[0] * level, pitch, -h[1] * level), Vec3::Y).rotation
            },
            research_rotation,
        );
        // The class's own scale: a special's field, or a moon by what is left of it.
        let model_scale = link.curr().appearance.model_scale(u.0).map(|scale| scale.to_f32()).or(share.map(|s| s.scale())).map(Vec3::splat);
        // A script's `entity.scale` (#2028 H1): drawing only, and not on a unit whose class animates its own
        // scale (a gate opening, a special's field, a mined moon), which overwrites it each update (read from the executable,
        // static). Children (the selection marker, the shield-hit shell) scale with the unit.
        let script_scale = (pose.is_none() && model_scale.is_none())
            .then(|| link.curr().appearance.script_scale(u.0))
            .flatten()
            .map(|s| Vec3::from(s.map(|c| c.to_f32())).max(Vec3::splat(MIN_SCRIPT_SCALE)));
        // Reset our overrides after their view rows disappear, even when
        // several simulation ticks have passed between rendered frames.
        // The strategic-view growth multiplies whatever else scales the unit, as the engine multiplies a craft's
        // scale effects together (read from the executable, static; with the script's and a class's own scale
        // INTERIM: not traced).
        // A colony ship's landing shrink multiplies in as well (the transit stretch is the pose's own scale).
        let scale = if pose.is_some() || model_scale.is_some() || script_scale.is_some() || drawn != 1.0 || landing != 1.0 {
            scaled.insert(e);
            Some(pose.map_or(Vec3::ONE, |(_, scale)| scale) * model_scale.or(script_scale).unwrap_or(Vec3::ONE) * drawn * landing)
        } else {
            scaled.remove(&e).then_some(Vec3::ONE)
        };
        if let Some(scale) = scale
            && tf.scale != scale
        {
            tf.scale = scale;
        }
    }
}

/// A colony ship's drawn shrink while it lands, blended between the two views, or 1 (read from the Armada II
/// executable, static: the landing sets it as the craft's scale effect every update; `sta_sim::colony`).
fn landing_scale(prev: &WorldView, curr: &WorldView, id: EntityId, alpha: f32) -> f32 {
    curr.appearance.landing_scale(id).map_or(1.0, |now| {
        let then = prev.appearance.landing_scale(id).unwrap_or(sta_sim::Fixed::ONE).to_f32();
        (then + (now.to_f32() - then) * alpha).max(f32::EPSILON)
    })
}

/// The transit stretch in `pose` ([`wormhole_pose`]) when `id` is a craft in a wormhole queue, else [`Vec3::ONE`]
/// (a gate's own opening scale is the gate's, not a scale effect on a craft). With [`landing_scale`] it makes
/// [`DrawnScale::effects`].
fn transit_stretch(curr: &WorldView, pose: Option<(f32, Vec3)>, id: EntityId) -> Vec3 {
    match pose {
        Some((_, stretch)) if curr.wormhole_gate(id).is_none() => stretch,
        _ => Vec3::ONE,
    }
}

/// The pitch (sine above the plane) and scale of `id` from the stock wormhole rows of the two
/// views around the frame: a gate takes its opening scale, uniformly; a craft in a gate's
/// queue is drawn nose along its spline, `stretch` times longer along its forward axis and
/// `1 / stretch` across it (read from the executable, static, and measured). `None` for anything
/// else. A craft that changed gates since the last view is not blended across the two.
fn wormhole_pose(prev: &WorldView, curr: &WorldView, id: EntityId, alpha: f32) -> Option<(f32, Vec3)> {
    let lerp = |a: sta_sim::Fixed, b: sta_sim::Fixed| a.to_f32() + (b.to_f32() - a.to_f32()) * alpha;
    if let Some(gate) = curr.wormhole_gate(id) {
        let from = prev.wormhole_gate(id).unwrap_or(gate);
        return Some((0.0, Vec3::splat(lerp(from.scale, gate.scale).max(0.0))));
    }
    let row = curr.transit(id)?;
    let from = prev.transit(id).filter(|p| p.gate == row.gate).unwrap_or(row);
    let s = lerp(from.stretch, row.stretch).max(f32::EPSILON);
    // Short of straight up or down, where the look-at has no sideways axis.
    Some((lerp(from.pitch, row.pitch).clamp(-0.999, 0.999), Vec3::new(1.0 / s, 1.0 / s, s)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn officer_quarters_match_only_exact_numbered_descendants_of_oq() {
        use sta_assets::a2fmt::Matrix34;
        use sta_assets::model::{Node, NodeKind, SourceFormat};

        let names = ["root", "oq", "oq1", "oq2", "oq3_extra", "oq0", "oqx", "other", "oq4", "OQ5"];
        let parents = [None, Some(0), Some(1), Some(2), Some(1), Some(1), Some(1), Some(0), Some(7), Some(2)];
        let model = Model {
            format: SourceFormat::Sod,
            version: 1.93,
            materials: vec![],
            nodes: names.iter().zip(parents).map(|(name, parent)| Node {
                name: (*name).into(), parent, children: vec![],
                transform: Matrix34::IDENTITY, kind: NodeKind::Null,
            }).collect(),
            channels: vec![], flipbooks: vec![], warnings: vec![], pbr: None,
        };
        let got: Vec<_> = (0..model.nodes.len()).map(|i| officer_quarter_number(&model, i)).collect();
        assert_eq!(got, [None, None, Some(1), Some(2), None, None, None, None, None, Some(5)]);
    }

    /// Every game reveals by face limit over the definition's build time; `constructionChunks` is a mod's opt-in to the
    /// chunks, and the Native profile keeps them by default.
    #[test]
    fn construction_reveals_by_face_limit_unless_chunks_are_asked_for() {
        use crate::render::construction::Reveal;
        let unit = |text: &str| {
            let mut d = sta_content::UnitDef::new("x", "starbase");
            d.build.ticks = 30 * u64::from(sta_sim::TICK_HZ);
            let text = format!("[GameObjectClass]\n{text}\n");
            d.raw = std::sync::Arc::new(sta_odf::resolve("u", &mut |_| Some(text.clone())).unwrap());
            d
        };
        for profile in [sta_content::Profile::Sta1Classic, sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3,
            sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
            assert_eq!(construction_reveal(&unit(""), profile), Reveal::FaceLimit { build_seconds: 30.0 }, "{profile:?}");
            assert_eq!(construction_reveal(&unit("constructionChunks = 6"), profile), Reveal::Chunks(6), "{profile:?}");
        }
        assert_eq!(construction_reveal(&unit(""), sta_content::Profile::Native), Reveal::Chunks(24));
    }

    #[test]
    fn research_rotation_follows_a_tilted_legacy_socket() {
        let axes = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]]
            .map(sta_sim::Vec3::from_f32);
        let rotation = research_rotation(axes);
        assert!((rotation * Vec3::NEG_Z).abs_diff_eq(Vec3::NEG_Y, 0.0001));
        assert!((rotation * Vec3::Y).abs_diff_eq(Vec3::NEG_Z, 0.0001));
    }
    use crate::app::configure_sets;
    use crate::sim_link::{CommandQueue, SimLinkPlugin};
    use bevy::time::TimeUpdateStrategy;
    use sta_sim::command::{CommandKind, LocalRouter, Order};
    use sta_sim::{EntityId, Fixed, MoveStats, PlayerId, Sim, Vec3 as SimVec3};
    use std::time::Duration;

    /// A ship at the origin facing +Z, ordered to `to` through the command
    /// queue, drawn by `place` from the sim link on the animation clock.
    fn rig(to: [f32; 3]) -> (App, EntityId, Entity) {
        let mut sim = Sim::new(1);
        let stats = MoveStats::from_f32(140.0, 100.0, 1.0, 1.0, 1.0);
        let id = sim.spawn(1, SimVec3::ZERO, (Fixed::ZERO, Fixed::ONE), stats);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0,
            )))
            .add_plugins(SimLinkPlugin)
            .insert_resource(SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId::BENCH,
            ))
            .add_systems(Update, place.in_set(GameSet::Interpolate));
        configure_sets(&mut app);
        app.world_mut().resource_mut::<CommandQueue>().0
            .push(CommandKind::Order(Order::Move {
            units: vec![id],
            to: SimVec3::from_f32(to),
            queue: false,
            mode: None,
        }));
        let e = app.world_mut().spawn((SimEntity(id), Transform::IDENTITY)).id();
        (app, id, e)
    }

    /// A ship cruising in a straight line must move the same distance every
    /// rendered frame (sim at 30 Hz, frames at 60 Hz, interpolated between ticks).
    #[test]
    fn straight_line_motion_is_even_per_frame() {
        let (mut app, _, e) = rig([0.0, 0.0, 100_000.0]);
        let mut zs = Vec::new();
        for _ in 0..180 {
            app.update();
            zs.push(app.world().get::<Transform>(e).unwrap().translation.z);
        }
        // Skip the first second (acceleration), then compare frame steps.
        let steps: Vec<f32> = zs.windows(2).skip(60).map(|w| (w[1] - w[0]).abs()).collect();
        let (lo, hi) = steps.iter().fold((f32::MAX, 0f32), |(l, h), &s| (l.min(s), h.max(s)));
        let expect = 140.0 / 60.0;
        assert!(lo > expect * 0.8 && hi < expect * 1.2, "uneven frame steps: min {lo}, max {hi}, expected ~{expect}");
    }

    /// With uneven frame times the on-screen speed (step / frame time) must stay
    /// steady too.
    #[test]
    fn motion_follows_uneven_frames() {
        let (mut app, _, e) = rig([0.0, 0.0, 100_000.0]);
        let frames = [0.007, 0.023, 0.016, 0.031, 0.011, 0.019, 0.042, 0.009];
        let mut speeds = Vec::new();
        let mut last = 0.0f32;
        for i in 0..400 {
            let dt = frames[i % frames.len()];
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(dt)));
            app.update();
            let z = app.world().get::<Transform>(e).unwrap().translation.z;
            if i > 120 {
                speeds.push((z - last).abs() / dt as f32);
            }
            last = z;
        }
        let (lo, hi) = speeds.iter().fold((f32::MAX, 0f32), |(l, h), &s| (l.min(s), h.max(s)));
        assert!(lo > 140.0 * 0.85 && hi < 140.0 * 1.15, "on-screen speed varies: {lo}..{hi}");
    }

    /// A move order through the command queue is stepped by the sim link and
    /// drawn between the last two views, ending on the target (mirrored in Z).
    #[test]
    fn sim_link_drives_a_unit_to_its_target_with_interpolation() {
        let target = [30.0, 0.0, 200.0];
        let (mut app, id, e) = rig(target);
        let mut between = 0;
        let mut arrived_at = None;
        for frame in 0..600 {
            app.update();
            let link = app.world().resource::<SimLink>();
            let (prev, curr) = (link.prev().unit(id).unwrap().pos.to_f32(), link.curr().unit(id).unwrap().pos.to_f32());
            let alpha = app.world().resource::<AnimClock>().alpha();
            let at = app.world().get::<Transform>(e).unwrap().translation;
            // On the segment between the views, at alpha along it.
            let want = to_bevy(prev).lerp(to_bevy(curr), alpha);
            assert!(at.distance(want) < 1e-3, "frame {frame}: drawn {at}, expected {want}");
            if prev != curr && alpha > 0.1 && alpha < 0.9 {
                between += 1;
                assert!(at.distance(to_bevy(prev)) > 1e-4 && at.distance(to_bevy(curr)) > 1e-4, "frame {frame}: drawn on a view, not between");
            }
            if curr == target && arrived_at.is_none() {
                arrived_at = Some(frame);
            }
            if arrived_at.is_some_and(|f| frame > f + 6) {
                break;
            }
        }
        assert!(arrived_at.is_some(), "never reached the target");
        assert!(between > 10, "only {between} frames drawn between two views");
        assert_eq!(app.world().get::<Transform>(e).unwrap().translation, to_bevy(target));
    }
}

#[cfg(test)]
mod view_tests {
    use super::*;
    use crate::app::configure_sets;
    use crate::sim_link::SimLinkPlugin;
    use bevy::time::TimeUpdateStrategy;
    use sta_sim::command::{Command, LocalRouter};
    use sta_sim::fake::ScriptedSource;
    use sta_sim::view::{TickOutput, UnitView};
    use sta_sim::{Fixed, Vec3 as SimVec3, WorldSource};
    use std::time::Duration;

    fn app_with(source: Box<dyn WorldSource>, local: Option<PlayerId>) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 30.0)))
            .add_plugins(SimLinkPlugin)
            .insert_resource(LocalPlayer(local))
            .insert_resource(TeamColours(vec![
                ("empty".into(), Color::srgb(0.5, 0.5, 0.5)),
                ("blue".into(), Color::srgb(0.0, 0.0, 1.0)),
                ("red".into(), Color::srgb(1.0, 0.0, 0.0)),
            ]))
            .insert_resource(SimLink::new(source, Box::new(LocalRouter::new()), PlayerId(1)));
        configure_sets(&mut app);
        add_view_systems(&mut app);
        app
    }

    fn scripted(text: &str) -> Box<dyn WorldSource> {
        let db = sta_content::ContentDb::builder().build().unwrap();
        Box::new(ScriptedSource::from_json5(text, &db).unwrap())
    }

    fn roots(app: &mut App) -> Vec<(EntityId, Entity)> {
        let mut q = app.world_mut().query::<(Entity, &SimEntity)>();
        q.iter(app.world()).map(|(e, s)| (s.0, e)).collect()
    }

    fn consistent(app: &mut App) {
        let live: BTreeSet<EntityId> = app.world().resource::<SimLink>().curr().units.iter().map(|u| u.id).collect();
        let map: BTreeSet<EntityId> = app.world().resource::<SimEntities>().0.keys().copied().collect();
        let ents: Vec<EntityId> = roots(app).into_iter().map(|r| r.0).collect();
        assert_eq!(map, live);
        assert_eq!(ents.len(), live.len(), "orphan or duplicate SimEntity entities");
        assert_eq!(ents.into_iter().collect::<BTreeSet<_>>(), live);
    }

    /// A map's own team colours reach hulls and marks through `sync_units` while the resource is there, and
    /// a unit drawn after it is gone (the match ended: `clear_match`) takes the palette's colours.
    #[test]
    fn the_map_team_colours_apply_while_present_and_not_after_they_are_removed() {
        use crate::shared::team_colours::MapTeamColours;
        let mut app = app_with(
            scripted(
                "{ units: [
                    { id: 1, owner: 0, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
                    { id: 2, owner: 0, hull: 100, rails: [{ at: 20, pos: { x: 5, y: 0, z: 7 } }] },
                ] }",
            ),
            None,
        );
        // Seat 0 is team 1: hull entry 2 (`red`), mark entry 3 (`blue`); the palette alone gives it `blue`.
        app.insert_resource(MapTeamColours(vec![[0, 0], [2, 3]]));
        for _ in 0..3 {
            app.update();
        }
        let map = app.world().resource::<SimEntities>().0.clone();
        assert_eq!(app.world().get::<TeamColour>(map[&EntityId(1)]).unwrap().0, Color::srgb(1.0, 0.0, 0.0));
        assert_eq!(app.world().get::<MarkColour>(map[&EntityId(1)]).unwrap().0, Color::srgb(0.0, 0.0, 1.0));
        app.world_mut().remove_resource::<MapTeamColours>();
        for _ in 0..40 {
            app.update();
        }
        let map = app.world().resource::<SimEntities>().0.clone();
        let late = map.get(&EntityId(2)).copied().expect("the second unit appeared");
        assert_eq!(app.world().get::<TeamColour>(late).unwrap().0, Color::srgb(0.0, 0.0, 1.0), "the palette's entry for seat 0");
        assert_eq!(app.world().get::<MarkColour>(late).unwrap().0, Color::srgb(0.0, 0.0, 1.0));
    }

    #[test]
    fn scripted_spawn_and_destroy() {
        let mut app = app_with(
            scripted(
                "{ units: [
                    { id: 1, owner: 0, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
                    { id: 2, owner: 1, hull: 100, until: 10, rails: [{ at: 4, pos: { x: 5, y: 0, z: 7 } }] },
                    { id: 3, owner: 253, hull: 100, rails: [{ at: 0, pos: { x: 2, y: 0, z: 2 } }] },
                ] }",
            ),
            None,
        );
        let mut child = None;
        for _ in 0..30 {
            app.update();
            consistent(&mut app);
            let map = app.world().resource::<SimEntities>().0.clone();
            if let Some(&e2) = map.get(&EntityId(2))
                && child.is_none()
            {
                let c = app.world_mut().spawn(ChildOf(e2)).id();
                let g = app.world_mut().spawn(ChildOf(c)).id();
                child = Some((e2, c, g));
                assert_eq!(app.world().get::<TeamColour>(e2).unwrap().0, Color::srgb(1.0, 0.0, 0.0));
                assert_eq!(app.world().get::<TeamColour>(map[&EntityId(1)]).unwrap().0, Color::srgb(0.0, 0.0, 1.0));
                assert_eq!(app.world().get::<TeamColour>(map[&EntityId(3)]).unwrap().0, Color::WHITE, "unowned: plain white, as on main (the palette entry 0 is grey here)");
                // Seat 0 is the first team (entry 1), not the neutral entry 0.
                assert_ne!(app.world().get::<TeamColour>(map[&EntityId(1)]).unwrap().0, Color::srgb(0.5, 0.5, 0.5));
            }
        }
        let (e2, c, g) = child.expect("unit 2 never appeared");
        assert!(app.world().get_entity(e2).is_err() && app.world().get_entity(c).is_err() && app.world().get_entity(g).is_err());
        assert_eq!(app.world().resource::<SimEntities>().0.len(), 2);
    }

    #[test]
    fn churn_over_a_thousand_ticks_leaves_no_orphans() {
        let mut units = String::new();
        for i in 1..=60u32 {
            let at = i * 13 % 400;
            let until = at + 20 + i * 7 % 150;
            units += &format!("{{ id: {i}, owner: {}, hull: 50, until: {until}, rails: [{{ at: {at}, pos: {{ x: 0, y: 0, z: {i} }} }}] }},", i % 3);
        }
        // A second wave so spawns and removals keep happening past tick 600.
        for i in 61..=120u32 {
            let at = 500 + i * 11 % 450;
            units += &format!("{{ id: {i}, owner: 1, hull: 50, until: {}, rails: [{{ at: {at}, pos: {{ x: 1, y: 0, z: 1 }} }}] }},", at + 30);
        }
        let mut app = app_with(scripted(&format!("{{ units: [{units}] }}")), None);
        let mut peak = 0;
        for _ in 0..1100 {
            app.update();
            consistent(&mut app);
            peak = peak.max(app.world().resource::<SimEntities>().0.len());
        }
        assert!(app.world().resource::<SimLink>().curr().tick >= 1000);
        assert!(peak > 10, "no churn happened");
    }

    /// A fixed list of views, one per tick, the last repeating.
    struct Views(Vec<WorldView>, usize);
    impl WorldSource for Views {
        sta_sim::stateless_source!();
        fn step(&mut self, _: &[Command]) -> TickOutput {
            self.1 = (self.1 + 1).min(self.0.len() - 1);
            TickOutput { view: Arc::new(self.0[self.1].clone()), events: Vec::new() }
        }
        fn view(&self) -> Arc<WorldView> {
            Arc::new(self.0[self.1].clone())
        }
    }

    fn unit(id: u32, owner: u8, hull: i32, flags: UnitFlags) -> UnitView {
        UnitView {
            id: EntityId(id),
            def: ContentKey::NONE,
            owner: PlayerId(owner),
            pos: SimVec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE),
            speed: Fixed::ZERO,
            hull: [Fixed::from_int(hull), Fixed::from_int(100)],
            shields: [[Fixed::ZERO; 2]; 4],
            crew: None,
            energy: None, autonomy: None,
            flags,
            progress: None,
        }
    }

    fn view(tick: u64, units: Vec<UnitView>, visibility: Vec<(PlayerId, Vec<EntityId>)>) -> WorldView {
        WorldView { tick, units, visibility, ..WorldView::default() }
    }

    #[test]
    fn a_temporary_model_scale_is_drawn_and_then_cleared() {
        let mut scaled = view(0, vec![unit(1, 0, 100, UnitFlags::default())], Vec::new());
        let id = EntityId(1);
        scaled.appearance.model_scales.push((id, Fixed::from_f64(0.3)));
        let ordinary = view(1, scaled.units.clone(), Vec::new());
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(SimLink::new(Box::new(Views(vec![scaled, ordinary.clone()], 0)), Box::new(LocalRouter::new()), PlayerId::BENCH))
            .insert_resource(AnimClock::new(crate::clock::ClockMode::Bench { step: 0.0 }, 0))
            .add_systems(Update, place);
        let entity = app.world_mut().spawn((SimEntity(id), Transform::IDENTITY)).id();
        app.update();
        assert_eq!(app.world().get::<Transform>(entity).unwrap().scale, Vec3::splat(0.3));
        app.world_mut().resource_mut::<SimLink>().feed(Arc::new(ordinary));
        app.update();
        assert_eq!(app.world().get::<Transform>(entity).unwrap().scale, Vec3::ONE);
    }

    /// #2028 H1: a script's `entity.scale` draws the unit at that scale per axis and is cleared with its
    /// row; a class that animates its own scale (a model scale row) wins.
    /// A model whose two vertices lie `r` from the centre of its box (its database radius is `r`).
    fn model_of_radius(r: f32) -> Model {
        use sta_assets::a2fmt::Matrix34;
        use sta_assets::model::{Mesh as ModelMesh, Node, NodeKind, SourceFormat};
        let mesh = ModelMesh { positions: vec![[-r, 0.0, 0.0], [r, 0.0, 0.0]], uvs: vec![], groups: vec![], two_sided: false, flags: 0 };
        Model {
            format: SourceFormat::Sod, version: 1.93, materials: vec![],
            nodes: vec![Node { name: "hull".into(), parent: None, children: vec![], transform: Matrix34::IDENTITY, kind: NodeKind::Mesh(mesh) }],
            channels: vec![], flipbooks: vec![], warnings: vec![], pbr: None,
        }
    }

    /// #2304: in every Armada II-family profile a craft or station whose model radius (after `scaleSOD`) is below
    /// the header's minimum gets the capped growth; a larger one, any other class, Armada I and STA64's own content
    /// none.
    #[test]
    fn small_craft_and_stations_of_the_armada_ii_family_get_the_strategic_growth() {
        use sta_content::{ClassLabel, Profile, StrategicViewCfg};
        let cfg = StrategicViewCfg { min_object_radius: Some(Fixed::from_int(40)), max_object_scale: Some(Fixed::from_f64(1.5)) };
        let class = |name: &str| ClassLabel(name.into());
        let growth = |profile, class: &ClassLabel, r: f32, scale: f32| DrawnScale::for_class(profile, &cfg, class, &model_of_radius(r), scale).map(|d| d.growth);
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(growth(profile, &class("craft"), 32.0, 1.0), Some(1.25), "{profile:?}");
            assert_eq!(growth(profile, &class("fighter"), 5.0, 1.0), Some(1.5), "capped: {profile:?}");
            assert_eq!(growth(profile, &class("starbase"), 20.0, 1.0), Some(1.5), "a station is a craft to the engine: {profile:?}");
            // The radius is the model's after `scaleSOD`.
            assert_eq!(growth(profile, &class("craft"), 16.0, 2.0), Some(1.25), "{profile:?}");
            assert_eq!(growth(profile, &class("craft"), 40.0, 1.0), None, "at the minimum: {profile:?}");
            for other in ["planet", "asteroid", "nebula_obj", "background_obj", "minefield"] {
                assert_eq!(growth(profile, &class(other), 5.0, 1.0), None, "{other} {profile:?}");
            }
        }
        for profile in [Profile::Sta1Classic, Profile::Native] {
            assert_eq!(growth(profile, &class("craft"), 5.0, 1.0), None, "{profile:?}");
        }
    }

    /// #2304: the growth multiplies the unit's drawn scale while the normal camera is on, and not under the tactical
    /// camera or a cineractive; it multiplies a script's scale; the click radius follows it.
    #[test]
    fn the_strategic_growth_is_drawn_only_under_the_normal_camera() {
        let id = EntityId(1);
        let plain = view(0, vec![unit(1, 0, 100, UnitFlags::default())], Vec::new());
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(SimLink::new(Box::new(Views(vec![plain.clone()], 0)), Box::new(LocalRouter::new()), PlayerId::BENCH))
            .insert_resource(AnimClock::new(crate::clock::ClockMode::Bench { step: 0.0 }, 0))
            .add_systems(Update, place);
        let grown = app.world_mut().spawn((SimEntity(id), Transform::IDENTITY, DrawnScale { growth: 1.5, active: false, effects: Vec3::ONE })).id();
        let other = app.world_mut().spawn((SimEntity(EntityId(2)), Transform::IDENTITY)).id();
        let scale = |app: &App, e| app.world().get::<Transform>(e).unwrap().scale;
        let click = |app: &App| drawn_scale(app.world().get::<DrawnScale>(grown)) * 10.0;
        app.update();
        assert_eq!((scale(&app, grown), scale(&app, other)), (Vec3::splat(1.5), Vec3::ONE));
        assert_eq!(click(&app), 15.0);
        app.insert_resource(crate::shared::camera::TacticalView::active_for_test());
        app.update();
        assert_eq!(scale(&app, grown), Vec3::ONE, "tactical camera");
        assert_eq!(click(&app), 10.0);
        app.insert_resource(crate::shared::camera::TacticalView::default());
        app.insert_resource(crate::shared::run::CineractiveState { on: true, skippable: false });
        app.update();
        assert_eq!(scale(&app, grown), Vec3::ONE, "cineractive");
        app.insert_resource(crate::shared::run::CineractiveState::default());
        app.update();
        assert_eq!(scale(&app, grown), Vec3::splat(1.5), "back to the normal camera");
        let mut scripted = view(1, plain.units.clone(), Vec::new());
        scripted.appearance.script_scales.push((id, [Fixed::from_int(2), Fixed::ONE, Fixed::ONE]));
        app.world_mut().resource_mut::<SimLink>().feed(Arc::new(scripted));
        app.update();
        assert_eq!(scale(&app, grown), Vec3::new(3.0, 1.5, 1.5), "the growth multiplies a script's scale");
    }

    #[test]
    fn a_script_scale_is_drawn_unless_the_class_scales_itself() {
        let id = EntityId(1);
        let mut scaled = view(0, vec![unit(1, 0, 100, UnitFlags::default())], Vec::new());
        let s = [Fixed::from_int(2), Fixed::from_f64(0.5), Fixed::ONE];
        scaled.appearance.script_scales.push((id, s));
        let mut both = view(1, scaled.units.clone(), Vec::new());
        both.appearance.script_scales.push((id, s));
        both.appearance.model_scales.push((id, Fixed::from_f64(0.3)));
        let mut flat = view(2, scaled.units.clone(), Vec::new());
        flat.appearance.script_scales.push((id, [Fixed::ZERO, -Fixed::ONE, Fixed::from_int(3)]));
        let ordinary = view(3, scaled.units.clone(), Vec::new());
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(SimLink::new(Box::new(Views(vec![scaled, both.clone(), flat.clone(), ordinary.clone()], 0)), Box::new(LocalRouter::new()), PlayerId::BENCH))
            .insert_resource(AnimClock::new(crate::clock::ClockMode::Bench { step: 0.0 }, 0))
            .add_systems(Update, place);
        let entity = app.world_mut().spawn((SimEntity(id), Transform::IDENTITY)).id();
        app.update();
        assert_eq!(app.world().get::<Transform>(entity).unwrap().scale, Vec3::new(2.0, 0.5, 1.0));
        app.world_mut().resource_mut::<SimLink>().feed(Arc::new(both));
        app.update();
        assert_eq!(app.world().get::<Transform>(entity).unwrap().scale, Vec3::splat(0.3), "the class's own scale wins");
        app.world_mut().resource_mut::<SimLink>().feed(Arc::new(flat));
        app.update();
        assert_eq!(app.world().get::<Transform>(entity).unwrap().scale, Vec3::new(MIN_SCRIPT_SCALE, MIN_SCRIPT_SCALE, 3.0), "zero and negative axes are drawn thin");
        app.world_mut().resource_mut::<SimLink>().feed(Arc::new(ordinary));
        app.update();
        assert_eq!(app.world().get::<Transform>(entity).unwrap().scale, Vec3::ONE);
    }

    /// #1552: an idle Armada I gate is drawn at its closed scale and grows with its row; a craft
    /// in a gate's queue dives and stretches, is not drawn between the two gates on the tick it
    /// is transported, climbs out, and is level and unscaled afterwards.
    #[test]
    fn wormhole_rows_scale_the_gate_and_pitch_and_stretch_the_craft() {
        use sta_sim::view::{GateRow, GateState, TransitPhase, TransitRow};
        let (gate, craft) = (EntityId(1), EntityId(2));
        let q = |n: i32| Fixed::from_int(n) / Fixed::from_int(4);
        // (gate scale, craft x, transit row: gate, phase, stretch, pitch), in quarters.
        let step = |tick: u64, scale: i32, x: i32, row: Option<(u32, TransitPhase, i32, i32)>| {
            let mut v = view(tick, vec![unit(1, 0, 100, UnitFlags::default()), unit(2, 1, 100, UnitFlags::default())], Vec::new());
            v.units[1].pos.x = Fixed::from_int(x);
            v.wormhole_gates = vec![GateRow { id: gate, state: GateState::Opening, scale: q(scale) }];
            v.transit_rows = row.into_iter().map(|(g, phase, stretch, pitch)| TransitRow { id: craft, gate: EntityId(g), phase, stretch: q(stretch), pitch: q(pitch) }).collect();
            v
        };
        let views = vec![
            step(0, 2, 0, None),
            step(1, 10, 10, Some((1, TransitPhase::Entering, 8, -2))),
            step(2, 10, 5000, Some((3, TransitPhase::Exiting, 8, 2))),
            step(3, 2, 5010, None),
        ];
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(SimLink::new(Box::new(Views(views.clone(), 0)), Box::new(LocalRouter::new()), PlayerId::BENCH))
            .add_systems(Update, place);
        let g = app.world_mut().spawn((SimEntity(gate), Transform::IDENTITY)).id();
        let c = app.world_mut().spawn((SimEntity(craft), Transform::IDENTITY)).id();
        let tf = |app: &App, e| *app.world().get::<Transform>(e).unwrap();
        // Frames at the end of a tick (alpha one), so each frame shows its view as it is.
        let frame = |app: &mut App, i: usize, alpha: f64| {
            let mut clock = AnimClock::new(crate::clock::ClockMode::Bench { step: alpha / 30.0 }, 0);
            clock.begin_frame(0.0);
            clock.end_frame();
            app.insert_resource(clock);
            app.world_mut().resource_mut::<SimLink>().feed(Arc::new(views[i].clone()));
            app.update();
        };
        let show = |app: &mut App, i: usize| frame(app, i, 1.0);
        show(&mut app, 0);
        assert_eq!(tf(&app, g).scale, Vec3::splat(0.5), "closed");
        assert_eq!(tf(&app, c).scale, Vec3::ONE);
        show(&mut app, 1);
        assert_eq!(tf(&app, g).scale, Vec3::splat(2.5), "open");
        assert_eq!(tf(&app, c).scale, Vec3::new(0.5, 0.5, 2.0), "longer along the forward axis, thinner across it");
        // The stretch is a scale effect on the craft (its shield drawings follow it), not the gate's opening.
        let effects = |app: &App, e| shield_drawn_scale(app.world().get::<DrawnScale>(e));
        assert_eq!(effects(&app, c), Some(Vec3::new(0.5, 0.5, 2.0)));
        assert_eq!(effects(&app, g), None);
        assert_eq!(drawn_scale(app.world().get::<DrawnScale>(c)), 1.0, "the click radius keeps the craft's size");
        assert!(((tf(&app, c).rotation * Vec3::NEG_Z).y + 0.5).abs() < 1e-3, "nose down on the way in");
        // Mid-frame after the transport: at the far gate, not half way there.
        frame(&mut app, 2, 0.5);
        assert_eq!(tf(&app, c).translation.x, 5000.0);
        assert!(((tf(&app, c).rotation * Vec3::NEG_Z).y - 0.5).abs() < 1e-3, "nose up on the way out");
        show(&mut app, 3);
        assert_eq!(tf(&app, c).scale, Vec3::ONE, "set back");
        assert_eq!(effects(&app, c), None);
        assert!((tf(&app, c).rotation * Vec3::NEG_Z).y.abs() < 1e-3, "level");
        assert_eq!(tf(&app, g).scale, Vec3::splat(0.5), "closed again");
    }

    /// A colony ship that lands is drawn smaller by its landing scale (blended between the views), under every camera,
    /// on top of its strategic-view growth; its shield drawings take the same factor, and both go when the row does.
    #[test]
    fn a_landing_colony_ship_is_drawn_at_its_landing_scale() {
        let id = EntityId(1);
        let step = |tick: u64, landing: Option<Fixed>| {
            let mut v = view(tick, vec![unit(1, 0, 100, UnitFlags::default())], Vec::new());
            v.appearance.landing_scales = landing.map(|s| (id, s)).into_iter().collect();
            v
        };
        let half = Fixed::ONE / Fixed::from_int(2);
        let views = vec![step(0, None), step(1, Some(Fixed::ONE)), step(2, Some(half)), step(3, None)];
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(SimLink::new(Box::new(Views(views.clone(), 0)), Box::new(LocalRouter::new()), PlayerId::BENCH))
            .add_systems(Update, place);
        let plain = app.world_mut().spawn((SimEntity(id), Transform::IDENTITY)).id();
        let frame = |app: &mut App, i: usize, alpha: f64| {
            let mut clock = AnimClock::new(crate::clock::ClockMode::Bench { step: alpha / 30.0 }, 0);
            clock.begin_frame(0.0);
            clock.end_frame();
            app.insert_resource(clock);
            app.world_mut().resource_mut::<SimLink>().feed(Arc::new(views[i].clone()));
            app.update();
        };
        let again = |app: &mut App| {
            let mut clock = AnimClock::new(crate::clock::ClockMode::Bench { step: 1.0 / 30.0 }, 0);
            clock.begin_frame(0.0);
            clock.end_frame();
            app.insert_resource(clock);
            app.update();
        };
        let scale = |app: &App| app.world().get::<Transform>(plain).unwrap().scale;
        let effects = |app: &App| shield_drawn_scale(app.world().get::<DrawnScale>(plain));
        frame(&mut app, 0, 1.0);
        frame(&mut app, 1, 1.0);
        assert_eq!(scale(&app), Vec3::ONE);
        frame(&mut app, 2, 0.5);
        assert!((scale(&app) - Vec3::splat(0.75)).abs().max_element() < 1e-4, "half way between the two views: {}", scale(&app));
        again(&mut app);
        assert_eq!(scale(&app), Vec3::splat(0.5));
        assert_eq!(effects(&app), Some(Vec3::splat(0.5)), "the shield draw follows it");
        app.insert_resource(crate::shared::camera::TacticalView::active_for_test());
        again(&mut app);
        assert_eq!(scale(&app), Vec3::splat(0.5), "under the tactical camera too");
        app.insert_resource(crate::shared::camera::TacticalView::default());
        app.world_mut().entity_mut(plain).insert(DrawnScale { growth: 1.5, active: false, effects: Vec3::ONE });
        again(&mut app);
        assert_eq!(scale(&app), Vec3::splat(0.75), "times the strategic growth");
        assert_eq!(effects(&app), Some(Vec3::splat(0.75)));
        frame(&mut app, 3, 1.0);
        assert_eq!(scale(&app), Vec3::splat(1.5), "landing over, the growth stays");
        assert_eq!(effects(&app), Some(Vec3::splat(1.5)));
    }

    /// One view of unit 1 at `hull` of 100, with system `off` (view order) offline, if any.
    fn view_with_system(tick: u64, hull: i32, off: Option<usize>) -> WorldView {
        use sta_sim::appearance::SystemAppearance;
        let mut v = view(tick, vec![unit(1, 1, hull, UnitFlags::default())], Vec::new());
        let systems = std::array::from_fn(|i| {
            let on = off != Some(i);
            Some(SystemAppearance { enabled: on, health: [if on { Fixed::from_int(20) } else { Fixed::ZERO }, Fixed::from_int(20)] })
        });
        v.appearance.systems = vec![(EntityId(1), systems)];
        v
    }

    #[test]
    fn system_nodes_follow_the_offline_system_not_the_hull() {
        // Hull 100 with every system online; hull 10 online; hull 100 with engines offline;
        // the same with weapons offline; engines back online (repaired).
        let steps: [(i32, Option<usize>); 5] = [(100, None), (10, None), (100, Some(0)), (100, Some(1)), (100, None)];
        let views = steps.iter().enumerate().map(|(i, &(h, off))| view_with_system(i as u64, h, off)).collect();
        let mut app = app_with(Box::new(Views(views, 0)), None);
        app.update();
        let root = app.world().resource::<SimEntities>().0[&EntityId(1)];
        let names = ["engines", "target", "shields", "life", "sensors"];
        let nodes: Vec<(&str, Entity)> = names
            .into_iter()
            .zip(0..)
            .map(|(n, bit)| (n, app.world_mut().spawn((StateNode::System(bit), Visibility::Hidden, ChildOf(root))).id()))
            .collect();
        let damage = app.world_mut().spawn((Name::new("damage"), Visibility::Inherited, ChildOf(root))).id();
        let mut seen = BTreeSet::new();
        for _ in 0..20 {
            app.update();
            let tick = app.world().resource::<SimLink>().curr().tick as usize;
            let (hull, off) = steps[tick.min(steps.len() - 1)];
            seen.insert(tick);
            assert_eq!(app.world().get::<Visibility>(damage), Some(&Visibility::Inherited), "the damage node at hull {hull}, offline system {off:?}");
            for (name, e) in &nodes {
                let shown = *app.world().get::<Visibility>(*e).unwrap() != Visibility::Hidden;
                let want = match *name {
                    "engines" => off == Some(0),
                    "target" => off == Some(1),
                    _ => false,
                };
                assert_eq!(shown, want, "node {name} at hull {hull}, offline system {off:?}");
            }
        }
        assert!(seen.iter().max().is_some_and(|&t| t >= steps.len() - 1), "the last step was reached: {seen:?}");
    }

    /// A ship the map view drew for its own object (a `SimEntity` root that `sync_units` did not
    /// make) follows its unit's offline systems and hull like any other: a derelict scout placed by a
    /// map showed no venting because only `sync_units`' own roots had the state.
    #[test]
    fn a_ship_the_map_view_drew_shows_its_offline_systems_and_hull_too() {
        let views = vec![view_with_system(0, 100, None), view_with_system(1, 40, Some(0)), view_with_system(2, 40, None)];
        let mut app = app_with(Box::new(Views(views, 0)), None);
        let root = app.world_mut().spawn((SimEntity(EntityId(1)), Visibility::default())).id();
        let engines = app.world_mut().spawn((StateNode::System(0), Visibility::Hidden, ChildOf(root))).id();
        let damage = app.world_mut().spawn((Name::new("damage"), Visibility::Inherited, ChildOf(root))).id();
        let mut seen = BTreeSet::new();
        for _ in 0..20 {
            app.update();
            let tick = app.world().resource::<SimLink>().curr().tick;
            seen.insert(tick);
            assert_eq!(app.world().resource::<SimEntities>().0[&EntityId(1)], root, "the map view's root stays the unit's root");
            let shown = |app: &App, e| *app.world().get::<Visibility>(e).unwrap() != Visibility::Hidden;
            assert_eq!(shown(&app, engines), tick == 1, "engines node at tick {tick}");
            assert!(shown(&app, damage), "damage node at tick {tick}");
            let share = app.world().get::<HullShare>(root).map(|h| h.0);
            assert_eq!(share, Some(if tick == 0 { 1.0 } else { 0.4 }), "hull share at tick {tick}");
        }
        assert!(seen.contains(&2), "the last step was reached: {seen:?}");
    }

    #[test]
    fn a_system_switched_off_or_without_health_is_offline() {
        // Offline is "not enabled" or "zero health": destroyed and switched off (health 0), disabled or
        // held off (health full), and zero health that was never switched off all count; a system
        // the unit lacks and a damaged but working one do not.
        use sta_sim::appearance::{AppearanceView, SystemAppearance};
        let sys = |enabled, hp| Some(SystemAppearance { enabled, health: [Fixed::from_int(hp), Fixed::from_int(20)] });
        let view = AppearanceView { systems: vec![(EntityId(1), [sys(false, 0), sys(false, 20), sys(true, 0), None, sys(true, 7)])], ..AppearanceView::default() };
        assert_eq!(systems_off_bits(&view, EntityId(1)), 0b00111);
        assert_eq!(systems_off_bits(&view, EntityId(2)), 0);
    }

    #[test]
    fn only_what_the_local_player_sees_is_drawn_and_cloaks_are_marked() {
        let all = vec![unit(1, 1, 100, UnitFlags::CLOAKED), unit(2, 2, 100, UnitFlags::default()), unit(3, 2, 100, UnitFlags::default())];
        let v0 = view(0, all, vec![(PlayerId(1), vec![EntityId(1), EntityId(2)]), (PlayerId(2), vec![EntityId(2), EntityId(3)])]);
        let mut v1 = v0.clone();
        v1.tick = 1;
        v1.visibility[0].1 = vec![EntityId(1)];
        let mut app = app_with(Box::new(Views(vec![v0, v1], 0)), Some(PlayerId(1)));
        let ids = |app: &mut App| roots(app).into_iter().map(|r| r.0.0).collect::<BTreeSet<_>>();
        app.update();
        assert_eq!(ids(&mut app), BTreeSet::from([1, 2]));
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(app.world().resource::<SimLink>().curr().tick, 1);
        assert_eq!(ids(&mut app), BTreeSet::from([1]));
        let e = app.world().resource::<SimEntities>().0[&EntityId(1)];
        assert!(app.world().get::<Cloaked>(e).is_some());
    }

    #[test]
    fn a_cineractive_draws_the_enemy_fleet_and_it_is_gone_the_next_frame_after_it_ends() {
        use crate::shared::run::CineractiveState;
        let all = vec![unit(1, 1, 100, UnitFlags::default()), unit(2, 2, 100, UnitFlags::default()), unit(3, 2, 100, UnitFlags::default())];
        // Player 1 sees only its own unit 1; 2 and 3 belong to the enemy and are out of its sensors.
        let v = view(0, all, vec![(PlayerId(1), vec![EntityId(1)]), (PlayerId(2), vec![EntityId(2), EntityId(3)])]);
        let mut app = app_with(Box::new(Views(vec![v], 0)), Some(PlayerId(1)));
        app.insert_resource(CineractiveState::default());
        let ids = |app: &mut App| roots(app).into_iter().map(|r| r.0.0).collect::<BTreeSet<_>>();
        app.update();
        app.update();
        assert_eq!(ids(&mut app), BTreeSet::from([1]), "the enemy is out of sight in play");
        app.world_mut().resource_mut::<CineractiveState>().on = true;
        app.update();
        assert_eq!(ids(&mut app), BTreeSet::from([1, 2, 3]), "a cineractive shows the enemy fleet its shot is about");
        app.world_mut().resource_mut::<CineractiveState>().on = false;
        app.update();
        assert_eq!(ids(&mut app), BTreeSet::from([1]), "and it is gone again the next frame after the cineractive ends");
        consistent_with_visible(&mut app);
    }

    #[test]
    fn a_cineractive_lifts_sensor_range_not_a_cloak() {
        let all = vec![
            unit(1, 1, 100, UnitFlags::CLOAKED),
            unit(2, 2, 100, UnitFlags::default()),
            unit(3, 2, 100, UnitFlags::default()),
            unit(4, 2, 100, UnitFlags::CLOAKED),
            unit(5, 2, 100, UnitFlags::CLOAKED),
        ];
        // Player 1 sees its own cloaked unit 1, the enemy 2 and, by a sensor, the enemy cloaked 5.
        let v = view(0, all, vec![(PlayerId(1), vec![EntityId(1), EntityId(2), EntityId(5)])]);
        let ids = |local: Option<PlayerId>, reveal: bool| drawn_units(&v, local, reveal).into_iter().map(|u| u.id.0).collect::<Vec<_>>();
        assert_eq!(ids(Some(PlayerId(1)), false), [1, 2, 5], "in play: what the sensors list");
        assert_eq!(ids(Some(PlayerId(1)), true), [1, 2, 3, 5], "a cineractive adds the unseen enemy, not the unseen cloaked one (4)");
        assert_eq!(ids(None, true), [1, 2, 3, 4, 5], "with no local player everything is drawn, as before");
    }

    #[test]
    fn a_cineractive_while_the_fog_is_lifted_keeps_the_revealed_units() {
        use crate::shared::run::CineractiveState;
        let all = vec![unit(1, 1, 100, UnitFlags::default()), unit(2, 2, 100, UnitFlags::default()), unit(3, 2, 100, UnitFlags::default())];
        let v = view(0, all, vec![(PlayerId(1), vec![EntityId(1)]), (PlayerId(2), vec![EntityId(2), EntityId(3)])]);
        let mut app = app_with(Box::new(Views(vec![v], 0)), Some(PlayerId(1)));
        app.insert_resource(CineractiveState::default());
        app.world_mut().resource_mut::<SimLink>().set_fog_lifted(true);
        let ids = |app: &mut App| roots(app).into_iter().map(|r| r.0.0).collect::<BTreeSet<_>>();
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(ids(&mut app), BTreeSet::from([1, 2, 3]), "the fog cheat shows every unit");
        app.world_mut().resource_mut::<CineractiveState>().on = true;
        app.update();
        app.update();
        assert_eq!(ids(&mut app), BTreeSet::from([1, 2, 3]));
        app.world_mut().resource_mut::<CineractiveState>().on = false;
        app.update();
        app.update();
        assert_eq!(ids(&mut app), BTreeSet::from([1, 2, 3]), "the cineractive's end does not despawn what the cheat reveals");
    }

    fn consistent_with_visible(app: &mut App) {
        let map: BTreeSet<EntityId> = app.world().resource::<SimEntities>().0.keys().copied().collect();
        let ents: BTreeSet<EntityId> = roots(app).into_iter().map(|r| r.0).collect();
        assert_eq!(map, ents, "no orphan entity outlives its map entry");
    }

    fn defs() -> Arc<sta_content::ContentDb> {
        let mut planet = sta_content::UnitDef::new("pb_test", "planet");
        planet.planet_role = Some(sta_content::PlanetRole::Producer);
        planet.resource = Some(0);
        planet.radius = Fixed::from_int(130);
        let mut nebula = sta_content::UnitDef::new("latinum_test", "latinum");
        nebula.resource = Some(1);
        let mut gate = sta_content::UnitDef::new("gate_test", "wormhole_obj");
        gate.radius = Fixed::from_int(60);
        let mut ship = sta_content::UnitDef::new("ship_test", "frigate");
        ship.radius = Fixed::from_int(20);
        Arc::new(sta_content::ContentDb::builder().unit(planet).unit(nebula).unit(gate).unit(ship).build().unwrap())
    }

    fn on(db: &sta_content::ContentDb, id: u32, def: &str) -> UnitView {
        UnitView { def: db.key(def).unwrap(), ..unit(id, 0, 100, UnitFlags::default()) }
    }

    fn radius(app: &mut App, id: u32) -> Option<(Entity, Option<f32>)> {
        let mut q = app.world_mut().query::<(Entity, &SimEntity, Option<&SelectRadius>)>();
        q.iter(app.world()).find(|(_, s, _)| s.0 == EntityId(id)).map(|(e, _, r)| (e, r.map(|r| r.0)))
    }

    fn run_to(app: &mut App, tick: u64) {
        for _ in 0..200 {
            app.update();
            if app.world().resource::<SimLink>().curr().tick >= tick {
                return;
            }
        }
        panic!("never reached tick {tick}");
    }

    /// The hull is drawn through the whole dying phase, in either look (#1153): the unit's root entity exists and is not
    /// hidden on every tick from the first one it is flagged dying until the last before its removal, and is gone
    /// after it (the explosion and chunks belong to the removal, not to the phase).
    #[test]
    fn a_dying_units_hull_is_drawn_from_its_dying_flag_until_its_removal_in_either_look() {
        for look in [crate::render::profile::RenderProfile::Stock, crate::render::profile::RenderProfile::Refit] {
            let db = defs();
            let ship = |dying: bool| {
                let mut u = on(&db, 3, "ship_test");
                u.owner = PlayerId(1);
                if dying {
                    u.hull[0] = Fixed::ZERO;
                    u.flags = UnitFlags::DYING;
                }
                u
            };
            let seen = || vec![(PlayerId(1), vec![EntityId(3)])];
            let views = vec![
                view(0, vec![ship(false)], seen()),
                view(1, vec![ship(true)], seen()),
                view(2, vec![ship(true)], seen()),
                view(3, vec![ship(true)], seen()),
                view(4, Vec::new(), vec![(PlayerId(1), Vec::new())]),
            ];
            let mut app = app_with(Box::new(Views(views, 0)), Some(PlayerId(1)));
            app.add_plugins(AssetPlugin::default())
                .init_asset::<Mesh>()
                .init_asset::<StandardMaterial>()
                .init_asset::<Image>()
                .init_resource::<TextureCache>()
                .init_resource::<PartCache>()
                .insert_resource(SpriteTables(Arc::new(Default::default())))
                .insert_resource(Mounted(sta_vfs::Vfs::default()))
                .insert_resource(ContentRes(db.clone()))
                .insert_resource(look);
            let drawn = |app: &mut App| {
                radius(app, 3).map(|(e, _)| app.world().get::<Visibility>(e).is_none_or(|v| *v != Visibility::Hidden))
            };
            run_to(&mut app, 0);
            assert_eq!(drawn(&mut app), Some(true), "{look:?}: alive");
            for tick in 1..=3 {
                run_to(&mut app, tick);
                assert!(app.world().resource::<SimLink>().curr().unit(EntityId(3)).is_some_and(|u| u.flags.contains(UnitFlags::DYING)));
                assert_eq!(drawn(&mut app), Some(true), "{look:?}: dying, tick {tick}");
            }
            run_to(&mut app, 4);
            assert_eq!(drawn(&mut app), None, "{look:?}: removed");
        }
    }

    /// An object that leaves the local team's view is despawned, and the entity made when it is
    /// seen again must have its click radius: `attach_models` (which runs here, with a mount
    /// that has no models) gives none to a planet (its body is the map's) or to a node whose
    /// model is missing, and a gate has none from its model on a re-sighting either.
    #[test]
    fn a_planet_or_node_seen_again_can_still_be_picked() {
        let db = defs();
        let all = vec![on(&db, 1, "pb_test"), on(&db, 2, "latinum_test"), on(&db, 3, "ship_test"), on(&db, 4, "gate_test")];
        let seen = |ids: &[u32]| vec![(PlayerId(1), ids.iter().map(|&i| EntityId(i)).collect())];
        let views = vec![view(0, all.clone(), seen(&[1, 2, 3, 4])), view(1, all.clone(), seen(&[3])), view(2, all.clone(), seen(&[1, 2, 3, 4]))];
        let mut app = app_with(Box::new(Views(views, 0)), Some(PlayerId(1)));
        app.add_plugins(AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .init_resource::<TextureCache>()
            .init_resource::<PartCache>()
            .insert_resource(SpriteTables(Arc::new(Default::default())))
            .insert_resource(Mounted(sta_vfs::Vfs::default()))
            .insert_resource(ContentRes(db.clone()));
        let want = [(1, Some(130.0)), (2, Some(crate::shared::map_objects::FIELD_RADIUS)), (3, None), (4, Some(60.0))];
        run_to(&mut app, 0);
        let first: Vec<_> = want.iter().map(|&(id, r)| (radius(&mut app, id).unwrap(), r)).collect();
        for ((_, got), want) in &first {
            // The ship's radius would come from its model; the mount has none.
            assert_eq!(got, want, "first sight");
        }
        run_to(&mut app, 1);
        for id in [1, 2, 4] {
            assert!(radius(&mut app, id).is_none(), "object {id} left the view: despawned");
        }
        run_to(&mut app, 2);
        for (&(id, r), ((old, _), _)) in want.iter().zip(&first) {
            let (now, got) = radius(&mut app, id).unwrap();
            if id != 3 {
                assert_ne!(now, *old, "object {id} is a new entity");
            }
            assert_eq!(got, r, "object {id} seen again");
        }
    }

    #[test]
    fn a_unit_whose_class_is_hidden_gets_no_root() {
        let mut marker = sta_content::UnitDef::new("marker_test", "frigate");
        marker.hidden = true;
        let ship = sta_content::UnitDef::new("ship_test", "frigate");
        let db = Arc::new(sta_content::ContentDb::builder().unit(marker).unit(ship).build().unwrap());
        let all = vec![on(&db, 1, "marker_test"), on(&db, 2, "ship_test")];
        let seen = vec![(PlayerId(1), vec![EntityId(1), EntityId(2)])];
        let mut app = app_with(Box::new(Views(vec![view(0, all, seen)], 0)), Some(PlayerId(1)));
        app.add_plugins(AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .init_resource::<TextureCache>()
            .init_resource::<PartCache>()
            .insert_resource(SpriteTables(Arc::new(Default::default())))
            .insert_resource(Mounted(sta_vfs::Vfs::default()))
            .insert_resource(ContentRes(db.clone()));
        run_to(&mut app, 0);
        assert!(radius(&mut app, 1).is_none(), "the hidden unit has no root");
        assert!(radius(&mut app, 2).is_some());
    }

    /// A unit a mission script hides loses its root (no model, health bar, hover frame or pick body) and
    /// gets it back when the script shows it again; a unit beside it stays drawn throughout.
    #[test]
    fn a_unit_a_script_hides_is_not_drawn_until_it_is_shown_again() {
        let units = vec![unit(1, 1, 100, UnitFlags::default()), unit(2, 1, 100, UnitFlags::default())];
        let seen = vec![(PlayerId(1), vec![EntityId(1), EntityId(2)])];
        let mut hidden = view(1, units.clone(), seen.clone());
        hidden.script_reads.hidden = vec![EntityId(1)];
        let views = vec![view(0, units.clone(), seen.clone()), hidden, view(2, units, seen)];
        let mut app = app_with(Box::new(Views(views, 0)), Some(PlayerId(1)));
        app.update();
        assert!(radius(&mut app, 1).is_some(), "drawn before the script hides it");
        run_to(&mut app, 1);
        assert!(radius(&mut app, 1).is_none(), "the hidden unit has no root");
        assert!(radius(&mut app, 2).is_some(), "the other unit stays drawn");
        run_to(&mut app, 2);
        assert!(radius(&mut app, 1).is_some(), "shown again, it is drawn again");
    }

    /// A radius an entity already has (the model's, given by `attach_models` first) is kept.
    #[test]
    fn a_model_radius_wins_over_the_definitions() {
        let db = defs();
        let views = vec![view(0, vec![on(&db, 1, "pb_test"), on(&db, 2, "latinum_test")], Vec::new())];
        let mut app = app_with(Box::new(Views(views, 0)), None);
        app.insert_resource(ContentRes(db.clone()));
        let (a, b) = (app.world_mut().spawn((SimEntity(EntityId(1)), SelectRadius(7.0))).id(), app.world_mut().spawn((SimEntity(EntityId(2)), SelectRadius(9.0))).id());
        let c = app.world_mut().spawn(SimEntity(EntityId(2))).id();
        app.update();
        assert_eq!(app.world().get::<SelectRadius>(a).map(|r| r.0), Some(7.0));
        assert_eq!(app.world().get::<SelectRadius>(b).map(|r| r.0), Some(9.0));
        assert_eq!(app.world().get::<SelectRadius>(c).map(|r| r.0), Some(crate::shared::map_objects::FIELD_RADIUS), "a bare one gets the definition's");
    }

    /// A neutral planet outside every sensor stays drawn (the original shows its planets wherever the camera
    /// looks); a neutral ship outside them does not.
    #[test]
    fn neutral_scenery_is_drawn_outside_sensor_range_and_a_neutral_ship_is_not() {
        use sta_sim::world::NEUTRAL;
        let db = sta_content::ContentDb::builder()
            .unit(sta_content::UnitDef::new("t_backdrop", "planet_obj"))
            .unit(sta_content::UnitDef::new("t_ship", "wingman"))
            .build()
            .unwrap();
        let mut planet = unit(2, NEUTRAL.0, 100, UnitFlags::default());
        planet.def = db.key("t_backdrop").unwrap();
        let mut ship = unit(3, NEUTRAL.0, 100, UnitFlags::default());
        ship.def = db.key("t_ship").unwrap();
        let v = view(0, vec![unit(1, 1, 100, UnitFlags::default()), planet, ship], vec![(PlayerId(1), vec![EntityId(1)])]);
        let mut app = app_with(Box::new(Views(vec![v], 0)), Some(PlayerId(1)));
        app.insert_resource(ContentRes(Arc::new(db)));
        for _ in 0..3 {
            app.update();
        }
        let ids = roots(&mut app).into_iter().map(|r| r.0.0).collect::<BTreeSet<_>>();
        assert_eq!(ids, BTreeSet::from([1, 2]), "the planet stays, the unseen neutral ship does not");
    }

    /// #1146: with a fog grid, a planet never seen is not drawn, one in sight or seen before is, and a
    /// backdrop object (not decided) stays whatever the grid says.
    /// #1145: with the fog lifted and the shroud not, a unit on never-explored ground is not drawn (the shroud layer
    /// no longer hides it); one on explored ground is; with fog on the sim's own visibility decides; with both
    /// lifted everything is drawn.
    #[test]
    fn a_unit_on_unexplored_ground_is_not_drawn_with_the_fog_on_or_lifted() {
        use crate::render::fog::{FogGrid, FogState};
        let at = |id: u32, x: i32| UnitView { pos: sta_sim::Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO }, ..unit(id, 2, 100, UnitFlags::default()) };
        let own = UnitView { pos: sta_sim::Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::ZERO }, ..unit(1, 1, 100, UnitFlags::default()) };
        // Unit 2 stands on explored ground out of sensor range, 3 on ground never explored; the player sees only unit 1.
        let v = view(0, vec![own, at(2, 1000), at(3, -3000)], vec![(PlayerId(1), vec![EntityId(1)])]);
        let mut grid = FogGrid::new([-4096.0, -4096.0], [4096.0, 4096.0]);
        let c = grid.cell_of(1000.0, 0.0).unwrap();
        grid.set_cell_for_test(c % grid.w, c / grid.w, false, true);
        let ids = |app: &mut App| roots(app).into_iter().map(|r| r.0.0).collect::<BTreeSet<_>>();
        let run = |lifted: bool, shown: FogGrid| {
            let mut app = app_with(Box::new(Views(vec![v.clone()], 0)), Some(PlayerId(1)));
            app.world_mut().resource_mut::<SimLink>().set_fog_lifted(lifted);
            app.insert_resource(FogState { grid: shown, updates: 1 });
            for _ in 0..3 {
                app.update();
            }
            ids(&mut app)
        };
        assert_eq!(run(false, grid.lifted(false, false)), BTreeSet::from([1]), "fog on: only what the sensors show");
        assert_eq!(run(true, grid.lifted(true, false)), BTreeSet::from([1, 2]), "fog lifted, shroud on: explored ground only");
        assert_eq!(run(true, grid.lifted(true, true)), BTreeSet::from([1, 2, 3]), "both lifted: everything");
    }

    /// #2244: an enemy station that leaves sight stays as a still copy (out of the live view, lit as a copy, with its
    /// team), also after it is destroyed, until its spot is in sight; a ship that leaves sight is gone; the Native
    /// profile keeps no copy.
    #[test]
    fn a_station_that_leaves_sight_stays_as_a_copy_until_its_spot_is_seen() {
        use crate::render::fog::{FogGrid, FogState};
        use crate::render::fog_objects::{GhostLight, OutOfSight};
        use crate::render::station_copies::{StationCopies, StationCopy};
        use sta_content::Profile;
        let at = |id: u32, def: &str, db: &sta_content::ContentDb, x: i32| UnitView {
            def: db.key(def).unwrap(),
            pos: sta_sim::Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO },
            ..unit(id, 2, 100, UnitFlags::default())
        };
        for profile in [Profile::Sta2Classic, Profile::Sta1Classic, Profile::Native] {
            let db = sta_content::ContentDb::builder()
                .profile(profile)
                .unit(sta_content::UnitDef::new("t_base", "starbase"))
                .unit(sta_content::UnitDef::new("t_ship", "wingman"))
                .build()
                .unwrap();
            let own = unit(1, 1, 100, UnitFlags::default());
            let (base, ship) = (at(2, "t_base", &db, 1000), at(3, "t_ship", &db, -1000));
            let seen = vec![(PlayerId(1), vec![EntityId(1), EntityId(2), EntityId(3)])];
            let unseen = vec![(PlayerId(1), vec![EntityId(1)])];
            // Ticks 0 to 3 both in sight; 4 both out of sight; 5 the station destroyed while unseen; 6 a sensor of the
            // local side covers its spot (the view's sight discs, the sim's rule; #2484).
            let mut views: Vec<WorldView> = (0..4).map(|t| view(t, vec![own.clone(), base.clone(), ship.clone()], seen.clone())).collect();
            views.push(view(4, vec![own.clone(), base.clone(), ship.clone()], unseen.clone()));
            views.push(view(5, vec![own.clone(), ship.clone()], unseen.clone()));
            let mut covered = view(6, vec![own.clone(), ship.clone()], unseen);
            covered.sight = Some(sta_sim::sensors::SightMap {
                own: vec![(PlayerId(1), vec![sta_sim::sensors::SightDisc { x: Fixed::from_int(900), z: Fixed::ZERO, range: Fixed::from_int(200) }])],
                shares: vec![(PlayerId(1), vec![PlayerId(1)])],
                ..Default::default()
            });
            views.push(covered);
            let mut app = app_with(Box::new(Views(views, 0)), Some(PlayerId(1)));
            app.insert_resource(ContentRes(Arc::new(db)));
            let mut grid = FogGrid::new([-4096.0, -4096.0], [4096.0, 4096.0]);
            let c = grid.cell_of(1000.0, 0.0).unwrap();
            grid.set_cell_for_test(c % grid.w, c / grid.w, false, true);
            app.insert_resource(FogState { grid: grid.clone(), updates: 1 });
            app.update();
            let live_root = app.world().resource::<SimEntities>().0.get(&EntityId(2)).copied();
            assert!(live_root.is_some(), "{profile:?}: in sight, drawn live");
            let live_team = live_root.and_then(|e| app.world().get::<TeamColour>(e)).map(|t| t.0);
            run_to(&mut app, 5);
            // Held at tick 5 until the spot is to come into sight.
            app.insert_resource(crate::sim_link::SimHeld);
            for _ in 0..3 {
                app.update();
            }
            let ids = roots(&mut app).into_iter().map(|r| r.0.0).collect::<BTreeSet<_>>();
            assert_eq!(ids, BTreeSet::from([1]), "{profile:?}: the ship and the live station are out of the view");
            // The grid's cell at the spot in sight does not drop the copy: the sim's rule decides (#2484).
            grid.set_cell_for_test(c % grid.w, c / grid.w, true, true);
            app.insert_resource(FogState { grid: grid.clone(), updates: 2 });
            for _ in 0..3 {
                app.update();
            }
            let mut q = app.world_mut().query::<(Entity, &StationCopy)>();
            let copies: Vec<(Entity, StationCopy)> = q.iter(app.world()).map(|(e, c)| (e, *c)).collect();
            if profile == Profile::Native {
                assert!(copies.is_empty(), "Native keeps no copies");
                continue;
            }
            assert_eq!(copies.len(), 1, "{profile:?}: one copy, of the station only");
            let (copy, StationCopy(id)) = copies[0];
            assert_eq!(id, EntityId(2));
            assert_eq!(Some(copy), live_root, "{profile:?}: the station's own drawing, kept still");
            assert!(app.world().get::<SimEntity>(copy).is_none(), "taken out of the live view");
            assert!(app.world().get::<OutOfSight>(copy).is_some());
            assert!(app.world().get::<GhostLight>(copy).is_some_and(|g| g.wants_material()), "lit by the ghost material");
            assert_eq!(app.world().get::<TeamColour>(copy).map(|t| t.0), live_team, "the team it had");
            assert_eq!(app.world().get::<Transform>(copy).map(|t| t.translation.x), Some(1000.0), "where it was last seen");
            // Destroyed (tick 2) and still unseen: the copy stays.
            assert!(app.world().resource::<StationCopies>().memory.copy(EntityId(2)).is_some());
            // The spot comes into the sim's sight: the copy goes.
            app.world_mut().remove_resource::<crate::sim_link::SimHeld>();
            run_to(&mut app, 6);
            for _ in 0..3 {
                app.update();
            }
            assert!(app.world().get_entity(copy).is_err(), "{profile:?}: spot seen, copy gone");
            assert_eq!(app.world().resource::<StationCopies>().memory.copies().count(), 0);
        }
    }

    /// The copies of a loaded save are drawn again as they were, for a station the sim no longer has too, and are
    /// what the next save writes, before and after the first update.
    #[test]
    fn the_copies_of_a_save_are_drawn_again_and_saved_again() {
        use crate::render::construction::ConstructionPreview;
        use crate::render::station_copies::{CopyRecord, SavedCopies, Spot, StationCopies, StationCopy};
        use bevy::ecs::system::RunSystemOnce;
        let db = sta_content::ContentDb::builder()
            .profile(sta_content::Profile::Sta2Classic)
            .unit(sta_content::UnitDef::new("t_base", "starbase"))
            .unit(sta_content::UnitDef::new("t_ship", "wingman"))
            .build()
            .unwrap();
        let own = unit(1, 1, 100, UnitFlags::default());
        let views = (0..3).map(|t| view(t, vec![own.clone()], vec![(PlayerId(1), vec![EntityId(1)])])).collect();
        let mut app = app_with(Box::new(Views(views, 0)), Some(PlayerId(1)));
        let record = |id: u32, def: &str, progress: Option<Fixed>| CopyRecord {
            id: EntityId(id),
            spot: Spot { pos: (Fixed::from_int(1000), Fixed::ZERO), owner: PlayerId(2), edge: Fixed::from_int(40), def: db.key(def).unwrap(), progress },
            translation: Vec3::new(1000.0, 30.0, 0.0),
            rotation: Quat::from_rotation_y(0.5),
            hull: 0.25,
            systems: 0b101,
            crew: CrewState { share: 0.5, threshold: 0.4, derelict: true },
            assimilated: None,
        };
        // A captured station: the look it had is the save's, not its class's.
        let whole = CopyRecord { assimilated: Some(true), ..record(7, "t_base", None) };
        let half = record(8, "t_base", Some(Fixed::from_f64(0.5)));
        let ship = record(9, "t_ship", None);
        app.insert_resource(ContentRes(Arc::new(db.clone())));
        app.world_mut().resource_mut::<StationCopies>().import = Some(vec![whole, half, ship]);
        let saved = |app: &mut App| app.world_mut().run_system_once(|c: SavedCopies| c.records()).unwrap();
        assert_eq!(saved(&mut app), [whole, half, ship], "a save before the first update keeps what was loaded");
        for _ in 0..3 {
            app.update();
        }
        let mut q = app.world_mut().query::<(&StationCopy, &UnitOwner, &HullShare, Option<&ConstructionPreview>)>();
        let mut drawn: Vec<_> = q.iter(app.world()).map(|(c, o, h, p)| (c.0.0, o.0, h.0, p.map(|p| p.0))).collect();
        drawn.sort_by_key(|d| d.0);
        assert_eq!(drawn, [(7, PlayerId(2), 0.25, None), (8, PlayerId(2), 0.25, Some(0.5))], "stations only");
        let mut looks = app.world_mut().query::<(&StationCopy, Option<&assimilated::Assimilated>)>();
        let mut looks: Vec<_> = looks.iter(app.world()).map(|(c, look)| (c.0.0, look.copied())).collect();
        looks.sort_by_key(|l| l.0);
        assert_eq!(looks, [(7, Some(assimilated::Assimilated(true))), (8, None)], "the look a save had");
        assert_eq!(saved(&mut app), [whole, half]);
    }

    /// #2244 review: the station memory belongs to one game. A second match with the same local seat (a new link)
    /// whose unit 2 is a ship must not inherit the first match's copy of station 2, nor turn the ship into a copy.
    #[test]
    fn a_new_game_starts_with_no_station_memory_even_with_a_reused_id() {
        use crate::render::fog::{FogGrid, FogState};
        use crate::render::station_copies::{StationCopies, StationCopy};
        use sta_content::Profile;
        let db = sta_content::ContentDb::builder()
            .profile(Profile::Sta2Classic)
            .unit(sta_content::UnitDef::new("t_base", "starbase"))
            .unit(sta_content::UnitDef::new("t_ship", "wingman"))
            .build()
            .unwrap();
        let at = |id: u32, def: &str, x: i32| UnitView {
            def: db.key(def).unwrap(),
            pos: sta_sim::Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO },
            ..unit(id, 2, 100, UnitFlags::default())
        };
        let own = unit(1, 1, 100, UnitFlags::default());
        let seen = vec![(PlayerId(1), vec![EntityId(1), EntityId(2)])];
        let unseen = vec![(PlayerId(1), vec![EntityId(1)])];
        let mut first: Vec<WorldView> = (0..4).map(|t| view(t, vec![own.clone(), at(2, "t_base", 1000)], seen.clone())).collect();
        first.push(view(4, vec![own.clone(), at(2, "t_base", 1000)], unseen.clone()));
        let mut app = app_with(Box::new(Views(first, 0)), Some(PlayerId(1)));
        app.insert_resource(ContentRes(Arc::new(db.clone())));
        let mut grid = FogGrid::new([-4096.0, -4096.0], [4096.0, 4096.0]);
        let c = grid.cell_of(1000.0, 0.0).unwrap();
        grid.set_cell_for_test(c % grid.w, c / grid.w, false, true);
        app.insert_resource(FogState { grid: grid.clone(), updates: 1 });
        app.update();
        run_to(&mut app, 4);
        for _ in 0..3 {
            app.update();
        }
        let mut q = app.world_mut().query::<&StationCopy>();
        assert_eq!(q.iter(app.world()).count(), 1, "the first match's copy");
        // The second match: a new link, unit 2 a ship in sight, then out of sight.
        let second = vec![
            view(0, vec![own.clone(), at(2, "t_ship", -1000)], seen.clone()),
            view(1, vec![own.clone(), at(2, "t_ship", -1000)], seen),
        ];
        app.insert_resource(SimLink::new(Box::new(Views(second, 0)), Box::new(LocalRouter::new()), PlayerId(1)));
        for _ in 0..3 {
            app.update();
        }
        let mut q = app.world_mut().query::<&StationCopy>();
        assert_eq!(q.iter(app.world()).count(), 0, "the first match's copy is gone");
        assert!(app.world().resource::<StationCopies>().memory.copies().next().is_none());
        let ship = app.world().resource::<SimEntities>().0.get(&EntityId(2)).copied().expect("the ship is drawn live");
        assert!(app.world().get::<SimEntity>(ship).is_some() && app.world().get::<StationCopy>(ship).is_none());
    }

    #[test]
    fn a_planet_never_seen_is_not_drawn_and_a_backdrop_is() {
        use crate::render::fog::{FogGrid, FogState};
        use sta_sim::world::NEUTRAL;
        let db = sta_content::ContentDb::builder()
            .unit(sta_content::UnitDef::new("t_planet", "planet_obj"))
            .unit(sta_content::UnitDef::new("t_backdrop", "background_obj"))
            .build()
            .unwrap();
        let mut planet = unit(2, NEUTRAL.0, 100, UnitFlags::default());
        planet.def = db.key("t_planet").unwrap();
        let mut back = unit(3, NEUTRAL.0, 100, UnitFlags::default());
        back.def = db.key("t_backdrop").unwrap();
        let v = view(0, vec![unit(1, 1, 100, UnitFlags::default()), planet, back], vec![(PlayerId(1), vec![EntityId(1)])]);
        let mut app = app_with(Box::new(Views(vec![v], 0)), Some(PlayerId(1)));
        app.insert_resource(ContentRes(Arc::new(db)));
        let mut grid = FogGrid::new([-4096.0, -4096.0], [4096.0, 4096.0]);
        let at = unit(2, 0, 100, UnitFlags::default()).pos;
        let (px, pz) = (at.x.to_f32(), at.z.to_f32());
        let ids = |app: &mut App| roots(app).into_iter().map(|r| r.0.0).collect::<BTreeSet<_>>();
        app.insert_resource(FogState { grid: grid.clone(), updates: 1 });
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(ids(&mut app), BTreeSet::from([1, 3]), "the planet was never seen");
        let c = grid.cell_of(px, pz).unwrap();
        grid.set_cell_for_test(c % grid.w, c / grid.w, false, true);
        app.insert_resource(FogState { grid: grid.clone(), updates: 2 });
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(ids(&mut app), BTreeSet::from([1, 2, 3]), "seen before: drawn as it was before this step");
        use crate::render::fog_objects::{GhostLight, OutOfSight};
        let planet_entity = app.world().resource::<SimEntities>().0[&EntityId(2)];
        let backdrop_entity = app.world().resource::<SimEntities>().0[&EntityId(3)];
        assert_eq!(app.world().get::<GhostLight>(planet_entity), Some(&GhostLight(crate::render::fog_objects::ghost::planet_linear())), "out of sight: a still, dimmed copy");
        assert!(app.world().get::<OutOfSight>(planet_entity).is_some());
        assert!(app.world().get::<OutOfSight>(backdrop_entity).is_none(), "a backdrop is always drawn");
        // In sight again: the markers go.
        grid.set_cell_for_test(c % grid.w, c / grid.w, true, true);
        app.insert_resource(FogState { grid: grid.clone(), updates: 3 });
        for _ in 0..3 {
            app.update();
        }
        assert!(app.world().get::<OutOfSight>(planet_entity).is_none() && app.world().get::<GhostLight>(planet_entity).is_none());
    }

    /// #1545: an Armada I planet is drawn with its ground never explored, and is not dimmed into a still copy
    /// once seen; Armada II withholds it (the test above).
    #[test]
    fn an_armada_one_planet_is_drawn_on_ground_never_explored() {
        use crate::render::fog::{FogGrid, FogState};
        use crate::render::fog_objects::OutOfSight;
        use sta_content::Profile;
        use sta_sim::world::NEUTRAL;
        for (profile, drawn) in [(Profile::Sta1Classic, true), (Profile::Sta2Classic, false)] {
            let db = sta_content::ContentDb::builder()
                .profile(profile)
                .unit(sta_content::UnitDef::new("t_planet", "planet_obj"))
                .build()
                .unwrap();
            let mut planet = unit(2, NEUTRAL.0, 100, UnitFlags::default());
            planet.def = db.key("t_planet").unwrap();
            let v = view(0, vec![unit(1, 1, 100, UnitFlags::default()), planet], vec![(PlayerId(1), vec![EntityId(1)])]);
            let mut app = app_with(Box::new(Views(vec![v], 0)), Some(PlayerId(1)));
            app.insert_resource(ContentRes(Arc::new(db)));
            let mut grid = FogGrid::new([-4096.0, -4096.0], [4096.0, 4096.0]);
            app.insert_resource(FogState { grid: grid.clone(), updates: 1 });
            for _ in 0..3 {
                app.update();
            }
            let found = app.world().resource::<SimEntities>().0.get(&EntityId(2)).copied();
            assert_eq!(found.is_some(), drawn, "{profile:?}: never explored");
            // Seen once and out of sight again: Armada I keeps the live model.
            let at = unit(2, 0, 100, UnitFlags::default()).pos;
            let c = grid.cell_of(at.x.to_f32(), at.z.to_f32()).unwrap();
            grid.set_cell_for_test(c % grid.w, c / grid.w, false, true);
            app.insert_resource(FogState { grid, updates: 2 });
            for _ in 0..3 {
                app.update();
            }
            let planet = app.world().resource::<SimEntities>().0[&EntityId(2)];
            assert_eq!(app.world().get::<OutOfSight>(planet).is_none(), drawn, "{profile:?}: explored, out of sight");
        }
    }

    #[test]
    fn only_an_armada_one_planet_goes_under_the_layers() {
        use crate::shared::map_objects::planet_under_the_layers;
        use sta_content::Profile;
        assert!(planet_under_the_layers(Profile::Sta1Classic, "planet_obj"));
        assert!(!planet_under_the_layers(Profile::Sta1Classic, "background_obj"));
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::Fo4, Profile::Native] {
            assert!(!planet_under_the_layers(profile, "planet_obj"), "{profile:?}");
        }
    }

    #[test]
    fn scenery_classes_are_the_planet_and_backdrop_classes() {
        assert!(is_scenery_class("planet_obj") && is_scenery_class("Planet") && is_scenery_class("background_obj"));
        assert!(!is_scenery_class("wingman") && !is_scenery_class("station") && !is_scenery_class("asteroid"));
    }

    /// A view-drawn planet gets no strategic arrow: with the default radius it would turn into a speck and hide
    /// its model from the zoom where its projected size drops under the symbol threshold.
    #[test]
    fn view_drawn_scenery_gets_no_strategic_icon() {
        let mut app = App::new();
        app.add_systems(Update, crate::render::strategic::ensure_icons);
        let ship = app.world_mut().spawn((FromView, SimEntity(EntityId(1)))).id();
        let planet = app.world_mut().spawn((FromView, SimEntity(EntityId(2)), crate::render::strategic::NoIcon)).id();
        app.update();
        assert!(app.world().get::<crate::render::strategic::Strategic>(ship).is_some());
        assert!(app.world().get::<crate::render::strategic::Strategic>(planet).is_none());
    }

    /// The real game's path: the map view's own entity (a `SimEntity` without `FromView`) for a neutral planet outside
    /// every sensor survives `sync_units` and stays the one entity of that id; a neutral ship outside them is despawned.
    #[test]
    fn the_map_views_own_planet_entity_survives_while_unseen() {
        use sta_sim::world::NEUTRAL;
        let db = sta_content::ContentDb::builder()
            .unit(sta_content::UnitDef::new("t_backdrop", "planet_obj"))
            .unit(sta_content::UnitDef::new("t_ship", "wingman"))
            .build()
            .unwrap();
        let mut planet = unit(2, NEUTRAL.0, 100, UnitFlags::default());
        planet.def = db.key("t_backdrop").unwrap();
        let mut ship = unit(3, NEUTRAL.0, 100, UnitFlags::default());
        ship.def = db.key("t_ship").unwrap();
        let v = view(0, vec![unit(1, 1, 100, UnitFlags::default()), planet, ship], vec![(PlayerId(1), vec![EntityId(1)])]);
        let mut app = app_with(Box::new(Views(vec![v], 0)), Some(PlayerId(1)));
        app.insert_resource(ContentRes(Arc::new(db)));
        let map_planet = app.world_mut().spawn(SimEntity(EntityId(2))).id();
        let map_ship = app.world_mut().spawn(SimEntity(EntityId(3))).id();
        for _ in 0..5 {
            app.update();
        }
        assert!(app.world().get_entity(map_planet).is_ok(), "the map's planet entity was despawned");
        assert_eq!(app.world().resource::<SimEntities>().0.get(&EntityId(2)), Some(&map_planet));
        assert_eq!(roots(&mut app).iter().filter(|r| r.0 == EntityId(2)).count(), 1, "a second entity was made for the planet");
        assert!(app.world().get_entity(map_ship).is_err(), "an unseen neutral ship stays drawn");
    }

    /// An app [`attach_models`] runs in: `names` are models of one node each, 3 units along X of their origin.
    fn model_app(db: sta_content::ContentDb, names: &[&str], initial: WorldView) -> App {
        use crate::render::construction::ConstructionEdges;
        use sta_assets::a2fmt::Matrix34;
        use sta_assets::model::{Node, NodeKind, SourceFormat};
        let mut models = UnitModels::default();
        for &name in names {
            let mut transform = Matrix34::IDENTITY;
            transform.m[9] = 3.0;
            let model = Model {
                format: SourceFormat::Sod, version: 1.93, materials: vec![],
                nodes: vec![Node { name: name.into(), parent: None, children: vec![], transform, kind: NodeKind::Null }],
                channels: vec![], flipbooks: vec![], warnings: vec![], pbr: None,
            };
            models.models.insert(name.into(), Some(CachedUnitModel {
                path: name.into(), model: Arc::new(model), bounds: None, shield: None,
            }));
        }
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<Image>>()
            .insert_resource(Mounted(sta_vfs::Vfs::default()))
            .insert_resource(ContentRes(Arc::new(db)))
            .insert_resource(SpriteTables(Arc::new(sta_assets::a2fmt::spr::SpriteTable::default())))
            .init_resource::<crate::render::moons::MoonVariants>()
            .init_resource::<TextureCache>()
            .init_resource::<PartCache>()
            .init_resource::<ConstructionEdges>()
            .insert_resource(models)
            .insert_resource(SimLink::new(Box::new(Views(vec![initial], 0)), Box::new(LocalRouter::new()), PlayerId(1)));
        app
    }

    /// A black hole's model is drawn at `ScaleSOD` times `scaleSize` in the Armada II family, and only a black hole's.
    #[test]
    fn a_black_hole_is_drawn_at_its_scale_size() {
        use bevy::ecs::system::RunSystemOnce;
        use sta_content::Profile;
        let drawn_at = |profile: Profile, class: &str, keys: &str| {
            let mut def = sta_content::UnitDef::new("hole", class);
            def.model = "hole_model".into();
            def.scale = Fixed::from_int(2);
            def.raw = Arc::new(sta_odf::resolve("hole.odf", &mut |_| Some(format!("classLabel = \"{class}\"\n{keys}"))).unwrap());
            let db = sta_content::ContentDb::builder().unit(def).profile(profile).build().unwrap();
            let key = db.key("hole").unwrap();
            let mut app = model_app(db, &["hole_model"], view(0, vec![], vec![]));
            let w = app.world_mut();
            w.spawn((SimEntity(EntityId(1)), NeedsModel(key), TeamColour(Color::WHITE)));
            w.run_system_once(attach_models).unwrap();
            let mut nodes = w.query::<(&Name, &Transform)>();
            let (_, pose) = nodes.iter(w).find(|(name, _)| name.as_str() == "hole_model").unwrap();
            pose.translation.x / 3.0
        };
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(drawn_at(profile, "blackhole_obj", "scaleSize = 1.5\n"), 3.0, "{profile:?}");
        }
        assert_eq!(drawn_at(Profile::Sta1Classic, "blackhole_obj", "scaleSize = 1.5\n"), 2.0, "Armada I: not traced");
        assert_eq!(drawn_at(Profile::Sta2Classic, "blackhole_obj", ""), 2.0, "no key");
        assert_eq!(drawn_at(Profile::Sta2Classic, "blackhole_obj", "scaleSize = 0\n"), 2.0, "no size");
        assert_eq!(drawn_at(Profile::Sta2Classic, "planet_obj", "scaleSize = 1.5\n"), 2.0, "another class");
    }

    /// A station first seen during construction keeps the same root when
    /// finished. Its overlay should then match one seen complete at load.
    #[test]
    fn an_overlay_waits_for_completion_without_reloading_the_hull() {
        use bevy::ecs::system::RunSystemOnce;
        use crate::render::construction::{ConstructionDecor, sync_reveal};

        let mut def = sta_content::UnitDef::new("dock", "station");
        def.model = "base".into();
        def.overlay_model = Some("traffic".into());
        def.scale = Fixed::from_int(2);
        let db = sta_content::ContentDb::builder().unit(def).build().unwrap();
        let key = db.key("dock").unwrap();
        let mut dock = unit(1, 1, 100, UnitFlags::default());
        dock.def = key;
        dock.progress = Some(Fixed::ONE / Fixed::from_int(2));
        let mut initial = view(0, vec![dock], vec![]);
        let mut app = model_app(db, &["base", "traffic"], initial.clone());
        let w = app.world_mut();
        let root = w.spawn((SimEntity(EntityId(1)), NeedsModel(key), TeamColour(Color::WHITE))).id();
        w.run_system_once(attach_models).unwrap();
        w.run_system_once(sync_reveal).unwrap();
        let mut nodes = w.query::<(&Name, &Transform, &ChildOf)>();
        let (_, pose, parent) = nodes.iter(w).find(|(name, _, _)| name.as_str() == "traffic").unwrap();
        assert_eq!(pose.translation, Vec3::X * 6.0);
        let pivot = parent.parent();
        assert_eq!(w.get::<ChildOf>(pivot).unwrap().parent(), root);
        assert_eq!(w.get::<Visibility>(pivot), Some(&Visibility::Hidden));
        initial.units[0].progress = None;
        w.resource_mut::<SimLink>().feed(Arc::new(initial));
        w.run_system_once(sync_reveal).unwrap();
        assert_eq!(w.get::<Visibility>(pivot), Some(&Visibility::Inherited));
        assert!(w.get::<ConstructionDecor>(pivot).is_none());
        w.run_system_once(attach_models).unwrap();
        assert_eq!(nodes.iter(w).filter(|(name, _, _)| name.as_str() == "traffic").count(), 1);
        w.despawn(root);
        assert!(w.get_entity(pivot).is_err());
    }

    /// An A2 `planet` re-created from the view (the map view draws its body, so attach_models skips it) gets `NoIcon`
    /// before that skip, and `ensure_icons` leaves it without an arrow; a ship of the same kind of entity does get one.
    #[test]
    fn a_view_drawn_a2_planet_gets_no_icon_even_though_it_has_no_model() {
        use bevy::ecs::system::RunSystemOnce;
        let db = sta_content::ContentDb::builder().unit(sta_content::UnitDef::new("t_planet", "planet")).build().unwrap();
        let key = db.key("t_planet").unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(bevy::asset::AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .insert_resource(Mounted(sta_vfs::Vfs::default()))
            .insert_resource(ContentRes(Arc::new(db)))
            .insert_resource(SpriteTables(Arc::new(sta_assets::a2fmt::spr::SpriteTable::default())))
            .init_resource::<crate::render::moons::MoonVariants>()
            .init_resource::<TextureCache>()
            .init_resource::<PartCache>()
            .init_resource::<UnitModels>()
            .insert_resource(SimLink::new(Box::new(Views(vec![view(0, Vec::new(), Vec::new())], 0)), Box::new(LocalRouter::new()), PlayerId(1)));
        let planet = app.world_mut().spawn((FromView, SimEntity(EntityId(2)), NeedsModel(key), TeamColour(Color::WHITE))).id();
        app.world_mut().run_system_once(attach_models).unwrap();
        app.world_mut().flush();
        app.world_mut().run_system_once(crate::render::strategic::ensure_icons).unwrap();
        app.world_mut().flush();
        assert!(app.world().get::<crate::render::strategic::NoIcon>(planet).is_some());
        assert!(app.world().get::<crate::render::strategic::Strategic>(planet).is_none());
    }

    #[test]
    fn projection_swaps_only_the_visual_for_map_and_view_owned_craft() {
        use bevy::ecs::system::RunSystemOnce;
        let db = sta_content::ContentDb::builder()
            .unit(sta_content::UnitDef::new("real", "craft"))
            .unit(sta_content::UnitDef::new("hologram", "craft"))
            .build().unwrap();
        let real = db.key("real").unwrap();
        let hologram = db.key("hologram").unwrap();
        let units = || (1..=2).map(|id| UnitView { def: real, ..unit(id, 0, 100, UnitFlags::default()) }).collect();
        let before = view(0, units(), Vec::new());
        let mut active = view(1, units(), Vec::new());
        active.appearance.projections = vec![(EntityId(1), hologram, PlayerId(1)), (EntityId(2), hologram, PlayerId(1))];
        let after = view(2, units(), Vec::new());
        let mut app = app_with(Box::new(Views(vec![before, active, after], 0)), None);
        app.insert_resource(ContentRes(Arc::new(db)));
        // One ship exists in the map scene already. The other is created from
        // the view, so both render paths take part in this same transition.
        let map_root = app.world_mut().spawn((SimEntity(EntityId(1)), Transform::IDENTITY, Visibility::Inherited)).id();
        let source = app.world_mut().spawn((
            crate::render::appearance::ModelNode { root: map_root, index: 0 },
            Name::new("hull"), Visibility::Inherited, Transform::IDENTITY, ChildOf(map_root),
        )).id();
        let crew_part = app.world_mut().spawn((
            crate::render::appearance::ModelNode { root: map_root, index: 1 },
            StateNode::CrewPart(0), Visibility::Hidden, Transform::IDENTITY, ChildOf(map_root),
        )).id();
        run_to(&mut app, 1);
        let roots = app.world().resource::<SimEntities>().0.clone();
        assert_eq!(roots[&EntityId(1)], map_root, "map-owned entity keeps its identity");
        for id in [EntityId(1), EntityId(2)] {
            let root = roots[&id];
            let projected = app.world().get::<ProjectionVisual>(root).expect("projected visual");
            assert_eq!(projected.model, hologram);
            assert_eq!(projected.owner, PlayerId(1));
            assert_eq!(app.world().get::<NeedsModel>(projected.child).unwrap().0, hologram);
            // Not the projected owner's seat colour: both craft are projections, so no object writes the shared colour and
            // they keep what the last pass left, the real ships' colour from before (`render::shared_team_colour`).
            let shared = app.world().resource::<crate::render::shared_team_colour::SharedTeamColour>().0;
            assert_eq!(app.world().get::<TeamColour>(projected.child).unwrap().0, shared);
            assert_ne!(shared, Color::srgb(1.0, 0.0, 0.0));
            assert_eq!(app.world().get::<UnitOwner>(root).map(|o| o.0), if id == EntityId(1) { None } else { Some(PlayerId(0)) });
        }
        // The real ship remains visible until the projected model is loaded.
        assert_eq!(*app.world().get::<Visibility>(source).unwrap(), Visibility::Inherited);
        let visual = app.world().get::<ProjectionVisual>(map_root).unwrap().child;
        app.world_mut().spawn((
            crate::render::appearance::ModelNode { root: visual, index: 0 },
            Name::new("projected hull"), Visibility::Inherited, Transform::IDENTITY, ChildOf(visual),
        ));
        app.world_mut().run_system_once(hide_projected_sources).unwrap();
        assert_eq!(*app.world().get::<Visibility>(source).unwrap(), Visibility::Hidden);
        run_to(&mut app, 2);
        let roots = app.world().resource::<SimEntities>().0.clone();
        assert_eq!(roots[&EntityId(1)], map_root);
        for id in [EntityId(1), EntityId(2)] {
            assert!(app.world().get::<ProjectionVisual>(roots[&id]).is_none());
        }
        assert_eq!(*app.world().get::<Visibility>(source).unwrap(), Visibility::Inherited);
        assert_eq!(*app.world().get::<Visibility>(crew_part).unwrap(), Visibility::Hidden, "the ship has its full crew");
    }
}
