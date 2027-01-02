//! The building ghost: while a build waits for its site ([`HudState::placing`])
//! a translucent copy of the building's model follows the cursor on the
//! ground at the order point's height, green where the site is clear and red where
//! it is not (stock Armada's blueprint, which the refit notes describe as green
//! when clear and red when blocked).
//!
//! Whether the site is clear is [`sta_sim::production::site::check_site`], the
//! rule the sim applies to the order, fed with the same view, so the ghost and
//! the sim agree; [`site_status`] is the one entry the click uses too
//! (both go through [`crate::ui::hud::placement::ghost_site`]).

use bevy::prelude::*;
use sta_sim::production::site::{self, SiteError};
use sta_sim::Vec3 as SimVec3;

use super::model::HudFeed;
use super::{Armed, HudState, ground_point};
use crate::input::orders::Aim;
use crate::input::where_point::WherePoint;
use crate::render::units::{NeedsModel, TeamColour, to_bevy};

use crate::render::ghost::{BENEFICIAL, PinnedBlueprint, BLOCKED, CLEAR, FootprintGrid, Ghost};
#[cfg(test)]
use crate::render::ghost::tint_ghost;

/// Live placement inputs outside WorldView; no simulation state is copied into
/// the HUD feed or persisted by this presentation adapter.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct PlacementInputs<'w, 's> {
    maps: Query<'w, 's, &'static super::object_footprints::MapFootprintRegions>,
    link: Option<Res<'w, crate::sim_link::SimLink>>,
    where_point: Option<Res<'w, WherePoint>>,
}

impl PlacementInputs<'_, '_> {
    /// The point an armed build is aimed at: the main view's order point with its height, as for every other armed
    /// command (read from the executable, static; `input::where_point`), or, where the input plugin does not run (a
    /// headless render), the point on the plane at the builder's height.
    pub(super) fn point(&self, feed: &HudFeed, armed: &Armed, aim: crate::input::select::AimState) -> Option<SimVec3> {
        let builder = feed.view.unit(armed.builder)?;
        match self.where_point.as_deref() {
            Some(order) => order.point.map(|p| SimVec3::from_f32(p.to_array())),
            None => ground_point(aim.ray, builder.pos.y.to_f32()),
        }
    }

    fn status(
        &self,
        feed: &HudFeed,
        bounds: Option<&(SimVec3, SimVec3)>,
        armed: &Armed,
        at: SimVec3,
    ) -> crate::ui::hud::placement::GhostSite {
        let Some(db) = feed.content.as_deref() else {
            return crate::ui::hud::placement::GhostSite { at, heading: site::cardinal_heading(armed.turns), status: Ok(()), orbit: None, beneficial: false };
        };
        let regions: Vec<_> = self
            .maps
            .iter()
            .flat_map(|map| crate::ui::hud::placement::standing_regions(&feed.view, &map.0.regions))
            .map(|(_, region)| region.clone())
            .collect();
        let production = self.link.as_ref()
            .map_or(&[][..], |link| link.production());
        crate::ui::hud::placement::ghost_site_with_context(
            db,
            bounds,
            &feed.view,
            armed.what,
            armed.builder,
            at,
            armed.turns,
            &regions,
            production,
        )
    }
    pub(super) fn order(
        &self,
        feed: &HudFeed,
        bounds: Option<&(SimVec3, SimVec3)>,
        armed: &Armed,
        at: SimVec3,
    ) -> Result<(SimVec3, sta_sim::command::Order), SiteError> {
        let site = self.status(feed, bounds, armed, at);
        site.status?;
        Ok((site.at, build_command(armed, at)))
    }
}

/// The map's playable volume, for build sites (`None`: unbounded). Set when a
/// map loads, from the same bounds the sim was given.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq)]
pub struct PlacementBounds(pub Option<(SimVec3, SimVec3)>);

/// Existing objects/regions have a neutral overlay; placement legality keeps
/// its green/red colours on the proposed station itself.
pub(super) const OCCUPIED: Color = Color::srgba(0.65, 0.8, 1.0, 0.65);

#[derive(Resource)]
pub(crate) struct FootprintAssets {
    meshes: std::collections::BTreeMap<(u32, u32, u32), Handle<Mesh>>,
    cell_size: f32,
    clear: Handle<StandardMaterial>,
    blocked: Handle<StandardMaterial>,
    beneficial: Handle<StandardMaterial>,
    pub(super) occupied: Handle<StandardMaterial>,
}

impl FootprintAssets {
    pub(super) fn grid(&mut self, meshes: &mut Assets<Mesh>, half: Vec2) -> (Handle<Mesh>, Vec3) {
        let (_, spacing) = footprint_shape(half.max_element(), self.cell_size);
        let key = (half.x.to_bits(), half.y.to_bits(), spacing.to_bits());
        let mesh = self
            .meshes
            .entry(key)
            .or_insert_with(|| meshes.add(super::footprint::sized_mesh(half, spacing)))
            .clone();
        (mesh, Vec3::ONE)
    }
}

/// The height a station is being placed at ([`PlacementInputs::point`]), while an own live builder does so.
pub(super) fn placement_height(state: &HudState, feed: &HudFeed, order: Option<&WherePoint>) -> Option<f32> {
    let armed = state.placing.as_ref()?;
    let db = feed.content.as_deref()?;
    let def = db.unit(armed.what)?;
    if sta_sim::world::EntityKind::of_def(def) != sta_sim::world::EntityKind::Station {
        return None;
    }
    let builder = feed.view.unit(armed.builder)?;
    (builder.owner == feed.player).then(|| order.map_or_else(|| builder.pos.y.to_f32(), |order| order.y))
}

fn footprint_material(color: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: color,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        // Keep this placement overlay ahead of coplanar map surfaces.
        depth_bias: 2.0,
        ..default()
    }
}

/// Display cell spacing: the content's station placement cell (`STATION_PLACEMENT_GRID_SIZE`, mod inheritance
/// included, D11; else the engine's own), the cell a `footprintAligned` site snaps to. A size that is not positive
/// draws the engine's own.
fn footprint_cell_size(cfg: &sta_content::CfgRules) -> f32 {
    Some(cfg.station_grid_size().to_f32())
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(sta_content::def::DEFAULT_STATION_PLACEMENT_GRID_SIZE as f32)
}

fn footprint_shape(radius: f32, cell_size: f32) -> (u32, f32) {
    let cells = (2.0 * radius / cell_size).ceil().max(2.0);
    // Bound geometry for malformed/extreme content without shrinking its area.
    let count = cells.min(128.0) as u32;
    (count, cell_size.max(2.0 * radius / count as f32))
}

/// The station-grid cells under the footprint `around` (round the origin) of a `footprintAligned` class that stands at
/// `at` (render space), again round the origin. `None`: another class, or no map to count from.
fn covered_cells(db: &sta_content::ContentDb, def: sta_sim::ContentKey, map: Option<&PlacementBounds>, at: Vec3, around: site::Bounds) -> Option<site::Bounds> {
    db.unit(def).filter(|unit| unit.footprint_aligned(db.profile()))?;
    let (lo, hi) = map?.0?;
    let grid = site::StationGrid::new(lo, hi, db.rules().cfg.station_grid_size())?;
    let at = SimVec3::from_f32([at.x, 0.0, -at.z]);
    let moved = |b: site::Bounds, x: sta_sim::Fixed, z: sta_sim::Fixed| site::Bounds {
        min: (b.min.0 + x, b.min.1 + z),
        max: (b.max.0 + x, b.max.1 + z),
    };
    Some(moved(grid.covered(moved(around, at.x, at.z)), -at.x, -at.z))
}

/// Give visible ghosts a square placement grid, sharing meshes by cell count.
/// Its extent is the footprint, one rectangle round the ghost. A `footprintAligned`
/// class shows the cells of the station grid its footprint covers instead
/// ([`sta_sim::production::site::StationGrid`], counted from the map's corner; read
/// from the hooks, static).
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_footprints(
    mut commands: Commands,
    state: Res<HudState>,
    feed: Res<HudFeed>,
    ghosts: Query<(Entity, &Ghost, &Transform, &Visibility), Without<FootprintGrid>>,
    children: Query<&Children>,
    grids: Query<
        (
            Entity,
            &MeshMaterial3d<StandardMaterial>,
            &Transform,
            &Mesh3d,
        ),
        With<FootprintGrid>,
    >,
    mut assets: Option<ResMut<FootprintAssets>>,
    mounted: Option<Res<crate::shared::mounted::Mounted>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    (order, map): (Option<Res<WherePoint>>, Option<Res<PlacementBounds>>),
) {
    if placement_height(&state, &feed, order.as_deref()).is_none() {
        for (entity, ..) in &grids {
            commands.entity(entity).despawn();
        }
        return;
    }
    let Some(db) = feed.content.as_deref() else {
        return;
    };
    let Some(mut meshes) = meshes else { return };
    let read_spacing = || footprint_cell_size(&db.rules().cfg);
    if assets.is_none() {
        let Some(mut materials) = materials else {
            return;
        };
        let assets = FootprintAssets {
            meshes: Default::default(),
            cell_size: read_spacing(),
            clear: materials.add(footprint_material(CLEAR)),
            blocked: materials.add(footprint_material(BLOCKED)),
            beneficial: materials.add(footprint_material(BENEFICIAL)),
            occupied: materials.add(footprint_material(OCCUPIED)),
        };
        commands.insert_resource(assets);
        return;
    }
    let assets = assets.as_mut().unwrap();
    if mounted.as_ref().is_some_and(|m| m.is_changed()) {
        assets.cell_size = read_spacing();
    }
    for (root, ghost, pose, visibility) in &ghosts {
        if *visibility == Visibility::Hidden || ghost.status.is_none() {
            continue;
        }
        let heading = pose.forward();
        let cardinal = |axis: f32| sta_sim::Fixed::from_int(axis.round() as i32);
        let heading = (cardinal(heading.x), cardinal(-heading.z));
        let bounds = site::placement_bounds(db, ghost.def, SimVec3::ZERO, heading);
        let bounds = covered_cells(db, ghost.def, map.as_deref(), pose.translation, bounds).unwrap_or(bounds);
        let min = Vec2::new(bounds.min.0.to_f32(), bounds.min.1.to_f32());
        let max = Vec2::new(bounds.max.0.to_f32(), bounds.max.1.to_f32());
        let centre = (min + max) * 0.5;
        let (mesh, scale) = assets.grid(&mut meshes, (max - min) * 0.5);
        let inverse = pose.rotation.inverse();
        let next = Transform {
            translation: inverse * Vec3::new(centre.x, 0.15, -centre.y),
            rotation: inverse,
            scale,
        };
        let material = match ghost.status {
            Some(Ok(())) if ghost.beneficial => &assets.beneficial,
            Some(Ok(())) => &assets.clear,
            _ => &assets.blocked,
        };
        let existing = children
            .iter_descendants(root)
            .find_map(|e| grids.get(e).ok());
        if let Some((entity, current, transform, current_mesh)) = existing {
            if current.0 != *material {
                commands
                    .entity(entity)
                    .insert(MeshMaterial3d(material.clone()));
            }
            if current_mesh.0 != mesh {
                commands.entity(entity).insert(Mesh3d(mesh));
            }
            if *transform != next {
                commands.entity(entity).insert(next);
            }
        } else {
            commands.spawn((
                Name::new("building footprint grid"),
                FootprintGrid,
                ChildOf(root),
                Mesh3d(mesh),
                MeshMaterial3d(material.clone()),
                next,
            ));
        }
    }
}

/// Where `armed` would be built for a cursor at `at`, and whether the site is legal: the same
/// [`crate::ui::hud::placement::ghost_site`] rule the ghost draws, so the click and the ghost agree (an
/// orbital station snaps onto a planet's orbit); the order itself carries the raw cursor point, which the
/// sim snaps the same way. No content loaded: the cursor point, `Ok`.
pub fn site_status(
    feed: &HudFeed,
    bounds: Option<&(SimVec3, SimVec3)>,
    armed: &Armed,
    at: SimVec3,
) -> (SimVec3, Result<(), SiteError>) {
    let Some(db) = feed.content.as_deref() else {
        return (at, Ok(()));
    };
    let site = crate::ui::hud::placement::ghost_site_with_context(db, bounds, &feed.view, armed.what, armed.builder, at, armed.turns, &[], &[]);
    (site.at, site.status)
}

/// The click's result for a cursor at `at`: the site the ghost shows (for the destination line) and the
/// Build order to queue, or why the site is refused. The order carries the raw cursor point: the sim snaps
/// it itself, once (a snapped point snapped again can land on another planet).
pub fn build_order(
    feed: &HudFeed,
    bounds: Option<&(SimVec3, SimVec3)>,
    armed: &Armed,
    at: SimVec3,
) -> Result<(SimVec3, sta_sim::command::Order), SiteError> {
    let (site_at, status) = site_status(feed, bounds, armed, at);
    status?;
    Ok((site_at, build_command(armed, at)))
}

fn build_command(armed: &Armed, at: SimVec3) -> sta_sim::command::Order {
    let Armed { builder, what, turns, .. } = *armed;
    if turns == 0 {
        sta_sim::command::Order::Build { builder, what, at: Some(at) }
    } else {
        sta_sim::command::Order::BuildFacing { builder, what, at, turns }
    }
}

/// Whether the player can pay for `armed` now (the sim refuses a rig's order otherwise).
pub fn affordable(feed: &HudFeed, armed: &Armed) -> bool {
    let (Some(db), Some(p)) = (feed.content.as_deref(), feed.view.player(feed.player)) else {
        return true;
    };
    let Some(def) = db.unit(armed.what) else {
        return true;
    };
    sta_sim::production::afford::resource_short(db, &feed.view, feed.player, def).is_none()
        && !sta_sim::production::afford::crew_short(db, def, feed.view.uses_crew(feed.player), p.crew)
}


/// Keep one ghost while a placement is armed: spawn it, move it to the
/// cursor, set its status, remove it when the placement ends.
#[allow(clippy::too_many_arguments)]
pub(crate) fn update_ghost(
    mut commands: Commands,
    state: Res<HudState>,
    feed: Res<HudFeed>,
    aim: Option<Res<Aim>>,
    bounds: Option<Res<PlacementBounds>>,
    inputs: PlacementInputs,
    mut ghosts: Query<
        (Entity, &mut Ghost, &mut Transform, &mut Visibility),
        Without<PinnedBlueprint>,
    >,
) {
    let armed = state
        .placing
        .as_ref()
        .filter(|a| feed.view.unit(a.builder).is_some());
    let Some(armed) = armed else {
        for (e, ..) in &ghosts {
            commands.entity(e).despawn();
        }
        return;
    };
    let mut have = false;
    for (e, mut g, mut t, mut vis) in &mut ghosts {
        if have || g.def != armed.what {
            commands.entity(e).despawn();
            continue;
        }
        have = true;
        let at = aim
            .as_ref()
            .and_then(|a| a.0)
            .and_then(|a| inputs.point(&feed, armed, a));
        match at {
            Some(at) => {
                // The placement rule the sim applies: an orbital station snaps onto a planet's orbit.
                let site = inputs.status(
                    &feed,
                    bounds.as_deref().and_then(|b| b.0.as_ref()),
                    armed,
                    at,
                );
                t.translation = to_bevy(site.at.to_f32());
                t.look_to(Vec3::new(site.heading.0.to_f32(), 0.0, -site.heading.1.to_f32()), Vec3::Y);
                g.status = Some(site.status);
                g.beneficial = site.beneficial;
                *vis = Visibility::Inherited;
            }
            None => *vis = Visibility::Hidden,
        }
    }
    if !have {
        commands.spawn((
            Name::new("building ghost"),
            Ghost::new(armed.what, None),
            NeedsModel(armed.what),
            TeamColour(Color::WHITE),
            // Faces the way the finished building will (heading +z).
            Transform::IDENTITY.looking_to(Vec3::NEG_Z, Vec3::Y),
            Visibility::Hidden,
        ));
    }
}


/// Why a click on a blocked site is refused, as the notice says it.
pub fn refusal(e: SiteError) -> &'static str {
    match e {
        SiteError::OffMap => "Cannot build here: off the map",
        SiteError::Blocked => "Cannot build here: the site is blocked",
        SiteError::Unsuited => "Cannot build here: too near to or too far from the units this station depends on",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_sim::ContentKey;
    use crate::render::ghost::PINNED;
    use crate::render::hulls::{HullMaterial, HullSource};
    use crate::render::team_colour_option::PlainLook;
    use bevy::ecs::system::RunSystemOnce;

    fn placement_view(db: &sta_content::ContentDb) -> std::sync::Arc<sta_sim::WorldView> {
        use sta_sim::WorldSource;
        sta_sim::fake::ScriptedSource::from_json5(
            r#"{units:[{id:1,def:"fx_cruiser",owner:0,hull:100,rails:[{at:0,pos:{x:0,y:0,z:0}}]}]}"#,
            db,
        ).unwrap().view()
    }

    #[test]
    fn grid_spacing_uses_header_and_extreme_content_keeps_its_extent() {
        let cell = |text: &str| footprint_cell_size(&sta_content::Rules::from_header(text).0.cfg);
        let default = sta_content::def::DEFAULT_STATION_PLACEMENT_GRID_SIZE as f32;
        assert_eq!(cell("float STATION_PLACEMENT_GRID_SIZE = 25.0;\n"), 25.0);
        for value in ["0", "-5", "nan", "inf", "nonsense"] {
            assert_eq!(cell(&format!("float STATION_PLACEMENT_GRID_SIZE = {value};\n")), default, "{value}");
        }
        assert_eq!(cell(""), default);
        assert_eq!(footprint_shape(100.0, 25.0), (8, 25.0));
        let (cells, spacing) = footprint_shape(100_000.0, 25.0);
        assert_eq!(cells, 128);
        assert!(cells as f32 * spacing >= 200_000.0);
    }

    /// A `footprintAligned` class shows whole cells of the station grid from the map's corner, another its own rectangle.
    #[test]
    fn an_aligned_station_shows_the_grid_cells_it_covers() {
        let int = sta_sim::Fixed::from_int;
        let rect = |x0, z0, x1, z1| site::Bounds { min: (int(x0), int(z0)), max: (int(x1), int(z1)) };
        for (aligned, profile) in [(true, sta_content::Profile::FleetOps4), (true, sta_content::Profile::Sta2Classic), (false, sta_content::Profile::Fo4)] {
            let mut unit = sta_content::UnitDef::new("fx_yard", "shipyard");
            let text = format!("classLabel = \"shipyard\"\nfootprintAligned = {}\n", u8::from(aligned));
            unit.raw = std::sync::Arc::new(sta_odf::resolve("fx_yard", &mut |_| Some(text.clone())).unwrap());
            let db = sta_content::ContentDb::builder().profile(profile).unit(unit).build().unwrap();
            let map = PlacementBounds(Some((SimVec3::from_f32([-1010.0, 0.0, -1000.0]), SimVec3::from_f32([1000.0, 0.0, 1000.0]))));
            // Render space: z is turned. The site is at x 25, z 25; its box reaches from 5 to 45 both ways.
            let cells = covered_cells(&db, db.key("fx_yard").unwrap(), Some(&map), Vec3::new(25.0, 0.0, -25.0), rect(-20, -20, 20, 20));
            let shown = aligned && profile != sta_content::Profile::Sta2Classic;
            // Cells of 50 from -1010 and -1000: -10..90 and 0..50.
            assert_eq!(cells, shown.then(|| rect(-35, -25, 65, 25)), "{profile:?}");
        }
    }

    /// An armed build is aimed at the order point, height included; without one at the builder's height.
    #[test]
    fn an_armed_build_takes_the_height_of_the_order_point() {
        let db = sta_content::fake::db();
        let what = db.key("fx_station").unwrap();
        let feed = HudFeed { view: placement_view(&db), content: Some(std::sync::Arc::new(db)), ..Default::default() };
        let armed = Armed { turns: 0, builder: sta_sim::EntityId(1), what, odf: "fx_station".into() };
        let aim = crate::input::select::AimState { cursor: Vec2::ZERO, ray: Ray3d::new(Vec3::new(10.0, 100.0, -20.0), Dir3::NEG_Y), clip_from_world: Mat4::IDENTITY, size: Vec2::ONE };
        let mut world = World::new();
        world.insert_resource(HudState { placing: Some(armed.clone()), ..default() });
        let shown = |world: &mut World| {
            let (feed, armed) = (feed.clone(), armed.clone());
            world.run_system_once(move |inputs: PlacementInputs, state: Res<HudState>| {
                (inputs.point(&feed, &armed, aim), placement_height(&state, &feed, inputs.where_point.as_deref()))
            }).unwrap()
        };
        assert_eq!(shown(&mut world), (Some(SimVec3::from_f32([10.0, 0.0, 20.0])), Some(0.0)));
        let mut order = WherePoint::default();
        (order.y, order.point) = (40.0, Some(Vec3::new(10.0, 40.0, 20.0)));
        world.insert_resource(order);
        assert_eq!(shown(&mut world), (Some(SimVec3::from_f32([10.0, 40.0, 20.0])), Some(40.0)));
    }

    #[test]
    fn footprint_tracks_status_and_is_removed_with_its_ghost() {
        use sta_sim::PlayerId;
        use std::sync::Arc;

        let db = sta_content::fake::db();
        let def = db.key("fx_station").unwrap();
        let radius = site::footprint(&db, def).to_f32();
        let mut world = World::new();
        world.insert_resource(HudFeed {
            view: placement_view(&db),
            player: PlayerId(0),
            selected: Vec::new(),
            content: Some(Arc::new(db)), ..Default::default()
        });
        world.insert_resource(HudState {
            placing: Some(Armed {
                turns: 0,
                builder: sta_sim::EntityId(1),
                what: def,
                odf: "fx_station".into(),
            }),
            ..default()
        });
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        let root = world
            .spawn((
                Ghost::new(def, Some(Ok(()))),
                Transform::from_xyz(42.0, 0.0, 7.0),
                Visibility::Inherited,
            ))
            .id();

        world.run_system_once(sync_footprints).unwrap(); // initialize shared assets
        world.run_system_once(sync_footprints).unwrap();
        let ring = world.get::<Children>(root).unwrap().iter().next().unwrap();
        assert!(world.get::<FootprintGrid>(ring).is_some());
        let local = world.get::<Transform>(ring).unwrap();
        assert_eq!(local.scale, Vec3::ONE);
        let mesh_handle = &world.get::<Mesh3d>(ring).unwrap().0;
        let grid = world.resource::<Assets<Mesh>>().get(mesh_handle).unwrap();
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(points)) = grid.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("positions") };
        assert_eq!(points.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max), radius);
        assert_eq!(points.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min), -radius);
        assert_eq!(local.translation.x, 0.0);
        assert_eq!(local.translation.z, 0.0);
        let clear = world
            .get::<MeshMaterial3d<StandardMaterial>>(ring)
            .unwrap()
            .0
            .clone();
        let mesh = world.get::<Mesh3d>(ring).unwrap().0.clone();
        assert_eq!(
            world
                .resource::<Assets<StandardMaterial>>()
                .get(&clear)
                .unwrap()
                .base_color,
            CLEAR
        );

        world.get_mut::<Ghost>(root).unwrap().status = Some(Err(SiteError::Blocked));
        world.run_system_once(sync_footprints).unwrap();
        let blocked = world
            .get::<MeshMaterial3d<StandardMaterial>>(ring)
            .unwrap()
            .0
            .clone();
        assert_ne!(blocked, clear);
        assert_eq!(
            world
                .resource::<Assets<StandardMaterial>>()
                .get(&blocked)
                .unwrap()
                .base_color,
            BLOCKED
        );
        assert_eq!(world.get::<Children>(root).unwrap().len(), 1);
        assert_eq!(world.get::<Mesh3d>(ring).unwrap().0, mesh);

        world.entity_mut(root).despawn();
        assert!(world.get_entity(ring).is_err());
    }

    #[test]
    fn pinned_blueprint_survives_cursor_disarm_and_is_faint() {
        use sta_sim::PlayerId;
        use std::sync::Arc;

        let db = sta_content::fake::db();
        let def = db.key("fx_station").unwrap();
        let mut world = World::new();
        world.insert_resource(HudFeed {
            view: placement_view(&db),
            player: PlayerId(0),
            selected: Vec::new(),
            content: Some(Arc::new(db)), ..Default::default()
        });
        world.insert_resource(HudState::default());
        let root = world
            .spawn((
                PinnedBlueprint,
                Ghost::pinned(def),
                Transform::default(),
                Visibility::Inherited,
            ))
            .id();
        world.run_system_once(update_ghost).unwrap();
        assert!(world.get::<Ghost>(root).is_some());
        world.resource_mut::<HudState>().placing = Some(Armed {
            turns: 0,
            builder: sta_sim::EntityId(1),
            what: def,
            odf: "fx_station".into(),
        });

        let mut materials = Assets::<StandardMaterial>::default();
        let source = materials.add(StandardMaterial::default());
        world.insert_resource(materials);
        world.insert_resource(Assets::<Mesh>::default());
        let child = world.spawn(MeshMaterial3d(source)).id();
        world.entity_mut(root).add_child(child);
        world.run_system_once(sync_footprints).unwrap();
        world.run_system_once(sync_footprints).unwrap();
        world.run_system_once(tint_ghost).unwrap();
        let ring = world
            .get::<Children>(root)
            .unwrap()
            .iter()
            .find(|&e| world.get::<FootprintGrid>(e).is_some())
            .unwrap();
        let ring_material = &world
            .get::<MeshMaterial3d<StandardMaterial>>(ring)
            .unwrap()
            .0;
        assert_eq!(
            world
                .resource::<Assets<StandardMaterial>>()
                .get(ring_material)
                .unwrap()
                .base_color,
            CLEAR
        );
        let own = &world
            .get::<MeshMaterial3d<StandardMaterial>>(child)
            .unwrap()
            .0;
        assert_eq!(
            world
                .resource::<Assets<StandardMaterial>>()
                .get(own)
                .unwrap()
                .base_color,
            PINNED
        );
        world.resource_mut::<HudState>().placing = None;
        world.run_system_once(sync_footprints).unwrap();
        assert!(world.get::<Ghost>(root).is_some());
        assert!(
            world.get_entity(ring).is_err(),
            "footprints end with placement mode"
        );
    }

    /// With Roots' team colours off, a blocked site's warning stays on the ghost's team groups, whichever of the two
    /// systems sees the part first.
    #[test]
    fn a_blocked_team_group_keeps_its_warning_while_team_colours_are_off() {
        use crate::render::team_colour_option::apply;
        for option_first in [false, true] {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, AssetPlugin::default())).init_asset::<StandardMaterial>().init_asset::<Image>();
            let db = sta_content::ContentDb::builder().profile(sta_content::Profile::Fo4).build().unwrap();
            app.insert_resource(crate::sim_link::ContentRes(std::sync::Arc::new(db)));
            if option_first {
                app.add_systems(Update, (apply, tint_ghost).chain());
            } else {
                app.add_systems(Update, (tint_ghost, apply).chain());
            }
            let source = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
            let part = app.world_mut().spawn((MeshMaterial3d(source), PlainLook { colour: Some(Color::WHITE), ..default() })).id();
            app.world_mut()
                .spawn(Ghost::new(ContentKey::NONE, Some(Err(SiteError::Blocked))))
                .add_child(part);
            for _ in 0..4 {
                app.update();
                let own = &app.world().get::<MeshMaterial3d<StandardMaterial>>(part).unwrap().0;
                let shown = app.world().resource::<Assets<StandardMaterial>>().get(own).unwrap().base_color;
                assert_eq!(shown, BLOCKED, "option first: {option_first}");
            }
        }
    }

    #[test]
    fn blueprint_copy_ignores_dark_transparent_source_and_preserves_original() {
        let source = StandardMaterial {
            base_color: Color::srgba(0.0, 0.0, 0.0, 0.0),
            base_color_texture: Some(Handle::default()),
            normal_map_texture: Some(Handle::default()),
            metallic_roughness_texture: Some(Handle::default()),
            occlusion_texture: Some(Handle::default()),
            emissive_texture: Some(Handle::default()),
            ..default()
        };
        let mut world = World::new();
        let mut materials = Assets::<StandardMaterial>::default();
        let original = materials.add(source);
        world.insert_resource(materials);
        let child = world.spawn(MeshMaterial3d(original.clone())).id();
        let converted = world
            .spawn((
                HullSource::test_source(original.clone()),
                MeshMaterial3d::<HullMaterial>(Handle::default()),
            ))
            .id();
        let root = world
            .spawn(Ghost::new(ContentKey::NONE, Some(Ok(()))))
            .add_children(&[child, converted])
            .id();
        world.run_system_once(tint_ghost).unwrap();
        assert!(world.get::<HullSource>(converted).is_none());
        assert!(
            world
                .get::<MeshMaterial3d<HullMaterial>>(converted)
                .is_none()
        );
        let converted_material = world
            .get::<MeshMaterial3d<StandardMaterial>>(converted)
            .unwrap()
            .0
            .clone();
        assert_ne!(converted_material, original);
        assert_eq!(
            world
                .resource::<Assets<StandardMaterial>>()
                .get(&converted_material)
                .unwrap()
                .base_color,
            CLEAR
        );
        let own = world
            .get::<MeshMaterial3d<StandardMaterial>>(child)
            .unwrap()
            .0
            .clone();
        assert_ne!(own, original);
        assert_eq!(
            world
                .resource::<Assets<StandardMaterial>>()
                .get(&own)
                .unwrap()
                .base_color,
            CLEAR
        );
        world.get_mut::<Ghost>(root).unwrap().status = Some(Err(SiteError::Blocked));
        world.run_system_once(tint_ghost).unwrap();
        assert_eq!(
            world
                .get::<MeshMaterial3d<StandardMaterial>>(child)
                .unwrap()
                .0,
            own
        );

        let materials = world.resource::<Assets<StandardMaterial>>();
        let source = materials.get(&original).unwrap();
        let blocked = materials.get(&own).unwrap();
        assert_eq!(source.base_color, Color::srgba(0.0, 0.0, 0.0, 0.0));
        assert!(source.base_color_texture.is_some());
        assert_eq!(blocked.base_color, BLOCKED);
        assert!(blocked.unlit);
        assert!(matches!(blocked.alpha_mode, AlphaMode::Blend));
        assert!(blocked.base_color_texture.is_none());
        assert!(blocked.normal_map_texture.is_none());
        assert!(blocked.metallic_roughness_texture.is_none());
        assert!(blocked.occlusion_texture.is_none());
        assert!(blocked.emissive_texture.is_none());
        assert_eq!(blocked.emissive, LinearRgba::BLACK);
        assert_ne!(source.base_color, blocked.base_color);
    }

    /// An orbital station's ghost follows the sim's placement rule (it snaps onto the planet's
    /// orbit and is refused in open space), not the ordinary site rule.
    #[test]
    fn an_orbital_ghost_snaps_to_the_planet_and_is_refused_in_open_space() {
        use crate::input::select::AimState;
        use sta_content::{ContentDb, MoveStats, UnitDef};
        use sta_sim::view::UnitFlags;
        use sta_sim::view::UnitView;
        use sta_sim::{EntityId, Fixed, PlayerId, WorldView};
        use std::sync::Arc;

        let fake = sta_content::fake::db();
        let mut rig = UnitDef::new("fx_rig", "constructionrig");
        rig.movement = MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
        let mut orbital = UnitDef::new("fx_orbital", "p_mining");
        orbital.orbit_time = Some(Fixed::from_int(120));
        let mut planet = UnitDef::new("fx_world", "planet");
        planet.radius = Fixed::from_int(200);
        planet.resource = Some(2);
        planet.can_have_orbital_station = true;
        let mut b = ContentDb::builder()
            .profile(fake.profile())
            .features(fake.features().clone())
            .unit(rig)
            .unit(orbital)
            .unit(planet);
        for w in fake.weapons() {
            b = b.weapon(w.clone());
        }
        for u in fake.units() {
            b = b.unit(u.clone());
        }
        let db = b.build().unwrap();
        let unit = |id, odf: &str, x: i32| UnitView {
            id: EntityId(id),
            def: db.key(odf).unwrap(),
            owner: PlayerId(0),
            pos: SimVec3 {
                x: Fixed::from_int(x),
                y: Fixed::ZERO,
                z: Fixed::ZERO,
            },
            heading: (Fixed::ZERO, Fixed::ONE),
            speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2],
            shields: [[Fixed::ZERO; 2]; 4],
            crew: None,
            energy: None,
            autonomy: None,
            flags: UnitFlags::SELECTABLE,
            progress: None,
        };
        let what = db.key("fx_orbital").unwrap();
        let view = WorldView {
            units: vec![unit(1, "fx_world", 1000), unit(2, "fx_rig", 0)],
            ..Default::default()
        };
        let aim_at = |x: f32, z: f32| {
            Aim(Some(AimState {
                cursor: Vec2::ZERO,
                ray: Ray3d::new(Vec3::new(x, 100.0, -z), Dir3::NEG_Y),
                clip_from_world: Mat4::IDENTITY,
                size: Vec2::new(800.0, 600.0),
            }))
        };

        let mut world = World::new();
        world.insert_resource(HudFeed {
            view: Arc::new(view),
            player: PlayerId(0),
            selected: Vec::new(),
            content: Some(Arc::new(db)),
            ..Default::default()
        });
        let state = HudState {
            placing: Some(Armed {
                turns: 0,
                builder: EntityId(2),
                what,
                odf: "fx_orbital".into(),
            }),
            ..Default::default()
        };
        world.insert_resource(state);
        let ghost = world
            .spawn((
                Ghost::new(what, None),
                Transform::default(),
                Visibility::Hidden,
            ))
            .id();

        world.insert_resource(aim_at(1100.0, 0.0));
        world.run_system_once(update_ghost).unwrap();
        assert_eq!(world.get::<Ghost>(ghost).unwrap().status, Some(Ok(())));
        // Radius 200 + 75 from the planet's centre, on the cursor's bearing.
        assert_eq!(world.get::<Transform>(ghost).unwrap().translation.x, 1275.0);

        world.insert_resource(aim_at(3000.0, 3000.0));
        world.run_system_once(update_ghost).unwrap();
        assert_eq!(
            world.get::<Ghost>(ghost).unwrap().status,
            Some(Err(SiteError::Blocked))
        );
        assert_eq!(world.get::<Transform>(ghost).unwrap().translation.x, 3000.0);

        world.insert_resource(Aim(None));
        world.run_system_once(update_ghost).unwrap();
        assert_eq!(world.get::<Visibility>(ghost), Some(&Visibility::Hidden));

        // The click asks the same rule: the site the ghost shows OK is accepted, open space refused.
        let feed = world.resource::<HudFeed>();
        let armed = world.resource::<HudState>().placing.clone().unwrap();
        let sv = |x: i32, z: i32| SimVec3 {
            x: Fixed::from_int(x),
            y: Fixed::ZERO,
            z: Fixed::from_int(z),
        };
        let (snapped, ok) = site_status(feed, None, &armed, sv(1100, 0));
        assert_eq!((ok, snapped), (Ok(()), sv(1275, 0)));
        assert_eq!(
            site_status(feed, None, &armed, sv(3000, 3000)).1,
            Err(SiteError::Blocked)
        );
    }
}

#[cfg(test)]
#[path = "ghost_gpu.rs"]
mod gpu_tests;
