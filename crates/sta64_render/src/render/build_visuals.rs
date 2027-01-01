//! Presentation-only construction at the production site. Preview roots have
//! no simulation identity, selection radius, hull, or collision state.

use std::collections::{BTreeMap, HashSet};

use bevy::prelude::*;
use sta_sim::production::view::{ConstructionSiteView, LaunchPortalView, ProductionJobView, ProductionView};
use sta_sim::view::UnitFlags;
use sta_sim::world::EntityKind;
use sta_sim::{ContentKey, EntityId, PlayerId};

use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::construction::{ConstructionEdges, ConstructionPart, ConstructionPreview};
use crate::render::fx::quad::{self, FxQuadMaterial, Look};
use crate::render::fx::specials::UnitFade;
use crate::render::overlays::ModelBounds;
use crate::engine::presentation::drawn_units;
use crate::render::units::{NeedsModel, TeamColour, cinematic_reveal, to_bevy};
use crate::shared::local_player::LocalPlayer;
use crate::render::unbuild::{self, Leaves};
use crate::sim_link::{ContentRes, SimEntity, SimLink, SimMsg};
use crate::render::ghost::{Ghost, PinnedBlueprint};
use crate::shared::team_colours::TeamColours;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildVisual {
    builder: EntityId,
    builder_def: ContentKey,
    def: ContentKey,
    kind: Kind,
    owner: PlayerId,
}

impl BuildVisual {
    /// What is being built.
    pub(crate) fn def(&self) -> ContentKey {
        self.def
    }

    /// Who builds it: the yard, rig or evolver.
    pub(crate) fn builder(&self) -> EntityId {
        self.builder
    }

    pub(super) fn is_cocoon(&self) -> bool {
        self.kind == Kind::Cocoon
    }

    pub(super) fn is_ship(&self) -> bool {
        self.kind == Kind::Ship
    }

    /// The evolver whose cocoon this is.
    pub(super) fn embryo(&self) -> Option<ContentKey> {
        self.is_cocoon().then_some(self.builder_def)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Blueprint,
    Ship,
    Cocoon,
}

pub(super) const DEFAULT_COCOON: &str = "8472_cocoon";

impl BuildVisual {
    /// A2FOHybridBuild registers the command on the Evolver class. The
    /// product can have a different model and even its own cocoon policy.
    /// Resolve when attaching a mesh, never on the per-frame site pass.
    pub(super) fn model_override(self, db: &sta_content::ContentDb) -> Option<&str> {
        if self.kind != Kind::Cocoon { return None; }
        let custom = db.unit(self.builder_def)
            .filter(|unit| unit.is_evolver() && db.profile().is_armada2())
            .and_then(|unit| unit.raw.str("cocoon"))
            .map(str::trim)
            .filter(|value| !value.is_empty());
        Some(custom.unwrap_or(DEFAULT_COCOON))
    }
}

#[derive(Component)]
pub(super) struct CocoonMesh;

/// How a cocoon's model stands over its build: read from the Armada II executable, static. Over the first third it
/// fades in at the size of the evolver's box, growing to [`COCOON_ROOM`] times it. After that it is opaque and its box
/// goes from the evolver's to the product's, with that room around both. Each axis is fitted by itself and the
/// cocoon's middle lies on the box's.
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct CocoonFit {
    pub(super) cocoon: ModelBounds,
    pub(super) evolver: ModelBounds,
    pub(super) product: ModelBounds,
}

/// How much larger than the hull inside it a cocoon is once it has closed (read from the executable, static).
const COCOON_ROOM: f32 = 1.8;
/// The share of the build over which it closes (read from the executable, static).
const COCOON_CLOSES: f32 = 1.0 / 3.0;

impl CocoonFit {
    /// The cocoon's place against the site, and its opacity, with `progress` of the build done.
    fn at(&self, progress: f32) -> (Transform, f32) {
        let f = progress.clamp(0.0, 1.0);
        let closing = (f / COCOON_CLOSES).min(1.0);
        let room = 1.0 + (COCOON_ROOM - 1.0) * closing;
        let grown = ((f - COCOON_CLOSES).max(0.0) / (1.0 - COCOON_CLOSES) * std::f32::consts::FRAC_PI_2).sin().powi(2);
        let lo = self.evolver.min.lerp(self.product.min, grown);
        let hi = self.evolver.max.lerp(self.product.max, grown);
        let own = (self.cocoon.max - self.cocoon.min).max(Vec3::splat(f32::EPSILON));
        let scale = (hi - lo) / own * room;
        let middle = (self.cocoon.min + self.cocoon.max) * 0.5;
        (Transform { translation: (lo + hi) * 0.5 - scale * middle, rotation: Quat::IDENTITY, scale }, closing)
    }
}

#[derive(Component)]
pub(super) struct EmbryoMesh;

/// A visual aperture only. It has no map-wormhole partner or selection identity.
#[derive(Component)]
struct LaunchPortal {
    yard: EntityId,
    def: ContentKey,
    last_open: u64,
    open: f32,
}

fn active_head(row: &ProductionView) -> Option<(&ProductionJobView, &ConstructionSiteView)> {
    let (job, site) = (row.jobs.first()?, row.site.as_ref()?);
    (job.def == site.def).then_some((job, site))
}

fn classify(kind: EntityKind, paid: bool, started: bool, real_site: bool) -> Option<Kind> {
    match kind {
        EntityKind::Craft => (paid && started && !real_site).then_some(Kind::Ship),
        EntityKind::Station => (!started && !real_site).then_some(Kind::Blueprint),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct Wanted {
    key: BuildVisual,
    pos: Vec3,
    heading: Vec2,
    progress: f32,
    research_axes: Option<[sta_sim::Vec3; 3]>,
}

impl Wanted {
    fn transform(&self) -> Transform {
        let mut transform = pose(self.pos, self.heading);
        if let Some(axes) = self.research_axes {
            transform.rotation = super::units::research_rotation(axes);
        }
        transform
    }
}

/// Register after units' view systems; the caller also registers the module.
pub struct BuildVisualsPlugin;

impl Plugin for BuildVisualsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SimMsg>().add_systems(
            Update,
            (
                (sync_build_visuals, sync_launch_portals),
                (crate::render::unbuild::advance, crate::render::replaced::break_fractions),
                crate::render::unbuild::break_up,
            )
                .chain()
                .after(crate::render::units::sync_units)
                .before(crate::render::units::attach_models)
                .in_set(GameSet::Interpolate)
                .run_if(resource_exists::<SimLink>)
                .run_if(resource_exists::<ContentRes>),
        );
        app.init_resource::<crate::render::anim::PlayOnArrival>();
        app.add_systems(
            Update,
            (crate::render::unbuild::take_away_units, crate::render::replaced::read_replacements)
                .before(crate::render::units::sync_units)
                .in_set(GameSet::Interpolate)
                .run_if(resource_exists::<SimLink>)
                .run_if(resource_exists::<ContentRes>),
        );
        app.add_systems(
            PostUpdate,
            (
                sync_sparks.after(crate::render::construction::sync_reveal),
                (sync_embryo_meshes, unbuild::hide_recycled)
                    .chain()
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            ).run_if(resource_exists::<SimLink>),
        );
    }
}

fn sync_launch_portals(
    mut commands: Commands,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    local: Res<LocalPlayer>,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    mut existing: Query<(Entity, &mut LaunchPortal, &mut Transform)>,
) {
    if existing.is_empty() && !link.production().iter().any(|row| row.portal.is_some()) {
        return;
    }
    let curr = link.curr();
    let visible = drawn_ids(&link, &local, cinematic_reveal(cine.as_deref()));
    let shown = |yard| {
        visible.contains(&yard) && curr.unit(yard).is_some_and(|unit| {
            !unit.flags.contains(UnitFlags::CLOAKED) || local.0 == Some(unit.owner)
        })
    };
    let mut wanted: BTreeMap<_, _> = link.production().iter()
        .filter(|row| shown(row.builder))
        .filter_map(|row| Some((row.builder, row.portal?)))
        .collect();
    let scale = |def: &sta_content::UnitDef, open: f32| {
        let authored = |key, default| def.raw.f32(key).filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(default);
        let closed = authored("ClosedScale", 10.0);
        let fully_open = authored("OpenScale", 50.0);
        Vec3::splat(closed + open.clamp(0.0, 1.0) * (fully_open - closed))
    };
    let transform = |aperture: LaunchPortalView, def| {
        pose(to_bevy(aperture.pos.to_f32()), Vec2::new(aperture.heading.0.to_f32(), aperture.heading.1.to_f32()))
            .with_scale(scale(def, aperture.open.to_f32()))
    };
    for (entity, mut portal, mut current) in &mut existing {
        let Some(def) = content.0.unit(portal.def) else {
            commands.entity(entity).despawn();
            continue;
        };
        if !shown(portal.yard) || curr.tick < portal.last_open || content.is_changed() {
            commands.entity(entity).despawn();
            continue;
        }
        if let Some(aperture) = wanted.get(&portal.yard).copied() {
            if aperture.def != portal.def {
                commands.entity(entity).despawn();
                continue;
            }
            wanted.remove(&portal.yard);
            portal.last_open = curr.tick;
            portal.open = aperture.open.to_f32();
            *current = transform(aperture, def);
        } else {
            // Keep the mouth open long enough for the ship's exit leg, then
            // close using the same duration. Cancellation closes a partial mouth.
            let duration = def.wormhole_open_ticks();
            let since = curr.tick - portal.last_open;
            let held = if portal.open >= 1.0 - 1.0 / duration as f32 {
                portal.open = 1.0;
                duration
            } else {
                0
            };
            let closing = since.saturating_sub(held);
            if closing >= duration {
                commands.entity(entity).despawn();
            } else {
                current.scale = scale(def, portal.open * (1.0 - closing as f32 / duration as f32));
            }
        }
    }
    for (yard, aperture) in wanted {
        let Some(def) = content.0.unit(aperture.def) else { continue };
        commands.spawn((
            Name::new("shipyard launch wormhole"),
            crate::shared::match_markers::MatchEntity,
            LaunchPortal { yard, def: aperture.def, last_open: curr.tick, open: aperture.open.to_f32() },
            NeedsModel(aperture.def),
            TeamColour(Color::WHITE),
            transform(aperture, def),
            Visibility::Inherited,
        ));
    }
}

/// The units drawn now: a cineractive shows builders out of the local player's sight too.
fn drawn_ids(link: &SimLink, local: &LocalPlayer, reveal: bool) -> HashSet<EntityId> {
    drawn_units(link.curr(), local.0, reveal).into_iter().map(|u| u.id).collect()
}

/// Select only a production row's active head, at its resolved site. No queued
/// item can leave a preview behind when the active job changes or is cancelled.
fn wanted(link: &SimLink, content: &ContentRes, local: &LocalPlayer, reveal: bool) -> Vec<Wanted> {
    let curr = link.curr();
    let visible = drawn_ids(link, local, reveal);
    let mut out = Vec::new();
    for row in link.production() {
        let Some((job, site)) = active_head(row) else {
            continue;
        };
        let Some(def) = content.0.unit(job.def) else {
            continue;
        };
        let Some(builder) = curr.unit(row.builder) else { continue };
        let evolves = content.0.unit(builder.def).is_some_and(sta_content::UnitDef::is_evolver);
        let research_axes = row.research.as_ref().and_then(|research| research.active_axes);
        let kind = if evolves && job.started && job.paid {
            Some(Kind::Cocoon)
        } else if research_axes.is_some() {
            Some(Kind::Ship)
        } else {
            classify(EntityKind::of_def(def), job.paid, job.started, site.entity.is_some())
        };
        let Some(kind) = kind else {
            continue;
        };
        if site.entity.is_some() || !visible.contains(&builder.id)
            || if kind == Kind::Blueprint {
                builder.owner != link.player()
            } else {
                builder.flags.contains(UnitFlags::CLOAKED) && local.0 != Some(builder.owner)
            }
        {
            continue;
        }
        out.push(Wanted {
            key: BuildVisual {
                builder: row.builder,
                builder_def: builder.def,
                def: job.def,
                kind,
                owner: builder.owner,
            },
            pos: to_bevy(site.pos.to_f32()),
            heading: Vec2::new(site.heading.0.to_f32(), site.heading.1.to_f32()),
            progress: job.progress.to_f32().clamp(0.0, 1.0),
            research_axes,
        });
    }
    out
}

fn sync_embryo_meshes(
    link: Res<SimLink>,
    cocoons: Query<&BuildVisual, With<CocoonMesh>>,
    units: Query<&SimEntity>,
    mut embryos: Query<(&ChildOf, &mut Visibility), With<EmbryoMesh>>,
) {
    let loaded: HashSet<_> = cocoons.iter().map(|visual| visual.builder).collect();
    // Armada II stops drawing the embryo one third of the way into the build.
    // If the mounted cocoon model could not be loaded, keep drawing the embryo.
    let concealed: HashSet<_> = link.production().iter().filter_map(|row| {
        (loaded.contains(&row.builder)
            && row.jobs.first().is_some_and(|job| job.progress.to_f32() > 1.0 / 3.0))
            .then_some(row.builder)
    }).collect();
    for (parent, mut visibility) in &mut embryos {
        let hidden = units.get(parent.parent()).is_ok_and(|unit| concealed.contains(&unit.0));
        let next = if hidden { Visibility::Hidden } else { Visibility::Inherited };
        if *visibility != next {
            *visibility = next;
        }
    }
}

pub(super) fn pose(pos: Vec3, heading: Vec2) -> Transform {
    Transform::from_translation(pos).looking_to(
        Vec3::new(heading.x, 0.0, -heading.y).normalize_or(Vec3::NEG_Z),
        Vec3::Y,
    )
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_build_visuals(
    mut commands: Commands,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    local: Res<LocalPlayer>,
    teams: Option<Res<TeamColours>>,
    map_teams: Option<Res<crate::shared::team_colours::MapTeamColours>>,
    (mission, cine): (Option<Res<crate::shared::run::MissionRunning>>, Option<Res<crate::shared::run::CineractiveState>>),
    mut msgs: MessageReader<SimMsg>,
    clock: Res<AnimClock>,
    mut existing: Query<(
        Entity,
        &BuildVisual,
        &mut Transform,
        Option<&mut ConstructionPreview>,
        Option<&CocoonFit>,
    )>,
    children: Query<&Children>,
    parts: Query<&ConstructionPart>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut last_world: Local<Option<(sta_sim::Tick, u64)>>,
    mut last_game: Local<u64>,
) {
    let current_world = (link.curr().tick, link.curr().digest);
    let replaced = last_world.is_some_and(|old| {
        current_world.0 < old.0 || (current_world.0 == old.0 && current_world.1 != old.1)
    });
    *last_world = Some(current_world);
    // What a load took away left no trace.
    let same_game = std::mem::replace(&mut *last_game, link.game()) == link.game();
    let desired = wanted(&link, &content, &local, cinematic_reveal(cine.as_deref()));
    let ends = unbuild::Ends::read(&mut msgs);
    let by_builder: BTreeMap<EntityId, Wanted> =
        desired.iter().map(|w| (w.key.builder, *w)).collect();
    let mut retained = HashSet::new();
    for (entity, visual, mut transform, preview, fit) in &mut existing {
        let next = by_builder.get(&visual.builder);
        let same = next.is_some_and(|w| w.key == *visual);
        let rewound = next.is_some_and(|w| preview.as_ref().is_some_and(|p| w.progress < p.0));
        if replaced || content.is_changed() || !same || rewound {
            if same_game && !replaced && !content.is_changed() {
                let share = preview.as_ref().map_or(0.0, |p| p.0);
                match unbuild::leaves(visual, share, &ends, &link, &content.0, clock.now()) {
                    Leaves::RunsBack(unbuild) => {
                        commands.entity(entity).remove::<BuildVisual>().insert(unbuild);
                        continue;
                    }
                    Leaves::BreaksUp => {
                        commands.entity(entity).remove::<BuildVisual>().insert(unbuild::BreaksUp);
                        continue;
                    }
                    Leaves::Gone => {}
                }
            }
            // Bevy removes descendants with the root, but the private partial
            // mesh assets need explicit removal from Assets<Mesh> first.
            for child in children.iter_descendants(entity) {
                if let Ok(part) = parts.get(child) {
                    meshes.remove(part.partial.id());
                }
            }
            commands.entity(entity).despawn();
            continue;
        }
        let Some(next) = next else { continue };
        *transform = next.transform();
        if let Some(fit) = fit {
            let (place, opacity) = fit.at(next.progress);
            *transform = next.transform() * place;
            commands.entity(entity).insert(UnitFade { cloak: 1.0, build: opacity });
        }
        if let Some(mut preview) = preview {
            preview.0 = next.progress;
        }
        retained.insert(visual.builder);
    }
    for next in desired {
        if retained.contains(&next.key.builder) {
            continue;
        }
        // In a scripted mission the construction effect takes the race colour; what is built has its builder's race.
        let colour = crate::render::race_colours::mission_race_hull(mission.is_some(), link.curr(), &content.0, next.key.builder)
            .or_else(|| crate::shared::team_colours::owner_hull_colour(teams.as_deref(), map_teams.as_deref(), next.key.owner))
            .unwrap_or(Color::WHITE);
        let mark = crate::shared::team_colours::owner_mark_colour(teams.as_deref(), map_teams.as_deref(), next.key.owner).unwrap_or(Color::WHITE);
        let mut root = commands.spawn((
            Name::new(match next.key.kind {
                Kind::Ship => "yard construction hull",
                Kind::Blueprint => "station blueprint",
                Kind::Cocoon => "evolution cocoon",
            }),
            next.key,
            crate::shared::match_markers::MatchEntity,
            NeedsModel(next.key.def),
            TeamColour(colour),
            crate::render::units::MarkColour(mark),
            next.transform(),
            Visibility::Inherited,
        ));
        match next.key.kind {
            Kind::Ship => {
                root.insert(ConstructionPreview(next.progress));
            }
            Kind::Blueprint => {
                root.insert((PinnedBlueprint, Ghost::pinned(next.key.def)));
            }
            Kind::Cocoon => {}
        }
    }
}

#[derive(Component)]
struct YardSpark {
    root: Entity,
    slot: usize,
    material: Handle<FxQuadMaterial>,
}

#[derive(Resource)]
struct SparkMesh(Handle<Mesh>);

#[allow(clippy::too_many_arguments)]
fn sync_sparks(
    mut commands: Commands,
    clock: Res<AnimClock>,
    edges: Res<ConstructionEdges>,
    roots: Query<(), With<ConstructionPreview>>,
    mut sparks: Query<(Entity, &YardSpark, &mut Transform, &mut Visibility)>,
    camera: Query<&GlobalTransform, crate::shared::camera::MainCamera>,
    mut mats: Option<ResMut<Assets<FxQuadMaterial>>>,
    mut meshes: ResMut<Assets<Mesh>>,
    shared: Option<Res<SparkMesh>>,
    looks: (Option<Res<crate::render::profile::RenderProfile>>, Option<Res<crate::render::profile::ProfileEffects>>),
) {
    let Some(ref mut mats) = mats else { return };
    // Under the Stock look the build sparks are the stock sprites (`fx/stock_weld_sparks.rs`), not these.
    let stock = crate::render::fx::stock_weld_sparks::stock_build_sparks(looks.0.as_deref(), looks.1.as_deref());
    let mesh = match shared {
        Some(shared) => shared.0.clone(),
        None => {
            let mesh = meshes.add(quad::rectangle());
            commands.insert_resource(SparkMesh(mesh.clone()));
            mesh
        }
    };
    let now = clock.now();
    let eye = camera.single().ok().map(|t| t.translation());
    let mut present = HashSet::new();
    for (entity, spark, mut transform, mut visibility) in &mut sparks {
        let points = edges.previews.get(&spark.root);
        if stock || roots.get(spark.root).is_err() || points.is_none() {
            mats.remove(spark.material.id());
            commands.entity(entity).despawn();
            continue;
        }
        present.insert((spark.root, spark.slot));
        let points = points.unwrap();
        if points.is_empty() {
            *visibility = Visibility::Hidden;
            continue;
        }
        *visibility = Visibility::Inherited;
        let phase = (now * 9.0).floor() as usize;
        let point = points[(phase + spark.slot * 7) % points.len()];
        let jitter = ((now * 17.0 + spark.slot as f64 * 2.1).sin() as f32) * 0.35;
        *transform = quad::billboard(
            eye,
            point + Vec3::Y * jitter,
            Vec2::splat(0.55 + spark.slot as f32 * 0.18),
        );
        let look = Look::new(quad::K_SPARK, Vec3::new(1.0, 0.72, 0.33));
        quad::drive(
            mats,
            &spark.material,
            &look,
            1.4 + jitter.abs(),
            quad::shader_clock(now),
        );
    }
    for (&root, points) in &edges.previews {
        if stock || points.is_empty() || roots.get(root).is_err() {
            continue;
        }
        for slot in 0..3 {
            if present.contains(&(root, slot)) {
                continue;
            }
            let look = Look::new(quad::K_SPARK, Vec3::new(1.0, 0.72, 0.33));
            let material = mats.add(quad::material(&look));
            commands.spawn((
                Name::new("yard weld spark"),
                crate::shared::match_markers::MatchEntity,
                YardSpark {
                    root,
                    slot,
                    material: material.clone(),
                },
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material),
                quad::billboard(eye, points[slot % points.len()], Vec2::splat(0.55)),
                Visibility::Inherited,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_sim::Fixed;

    #[test]
    fn only_active_head_with_matching_site_is_selected() {
        let key = ContentKey(7);
        let other = ContentKey(8);
        let row = ProductionView {
            portal: None,
            research: None,
            officer_upgrades: None,
            builder: EntityId(3),
            jobs: vec![
                ProductionJobView {
                    queue_id: None,
                    def: key,
                    progress: Fixed::ZERO,
                    paid: true,
                    started: true,
                },
                ProductionJobView {
                    queue_id: None,
                    def: other,
                    progress: Fixed::ZERO,
                    paid: true,
                    started: true,
                },
            ],
            site: Some(ConstructionSiteView {
                def: key,
                pos: sta_sim::Vec3::ZERO,
                heading: (Fixed::ZERO, Fixed::ONE),
                entity: None,
            }),
        };
        assert_eq!(active_head(&row).map(|(job, _)| job.def), Some(key));
        let mut wrong_site = row.clone();
        wrong_site.site.as_mut().unwrap().def = other;
        assert!(active_head(&wrong_site).is_none());
        let mut no_jobs = row;
        no_jobs.jobs.clear();
        assert!(active_head(&no_jobs).is_none());
    }

    #[test]
    fn phase_filters_keep_pending_blueprints_and_paid_started_hulls() {
        assert_eq!(
            classify(EntityKind::Craft, true, true, false),
            Some(Kind::Ship)
        );
        assert_eq!(classify(EntityKind::Craft, false, true, false), None);
        assert_eq!(classify(EntityKind::Craft, true, false, false), None);
        assert_eq!(classify(EntityKind::Craft, true, true, true), None);
        assert_eq!(
            classify(EntityKind::Station, false, false, false),
            Some(Kind::Blueprint)
        );
        assert_eq!(
            classify(EntityKind::Station, true, false, false),
            Some(Kind::Blueprint)
        );
        assert_eq!(classify(EntityKind::Station, true, true, true), None);
        assert_eq!(classify(EntityKind::Station, true, false, true), None);
        assert_eq!(classify(EntityKind::Station, true, true, false), None);
        assert_eq!(classify(EntityKind::Prop, true, true, false), None);
    }
}

#[cfg(test)]
#[path = "build_visuals_tests.rs"]
mod integration_tests;
