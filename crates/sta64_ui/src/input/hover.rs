//! The live unit under the map cursor, independent of the current selection, and what a click, an order, an armed
//! pick and the cursor take from it ([`Pointed`]).

use bevy::prelude::*;
use sta_sim::EntityId;

use super::hover_pick::{Candidate, Sticky, canvas_unit, pick};
use super::orders::Aim;
use super::select::{AimState, Targetable, unit_under_where};
use crate::shared::selection::target_seen;
use crate::shared::run::MenuSceneOpen;
use crate::render::overlays::{ModelBounds, project_bounds};
use crate::render::strategic::Strategic;
use crate::render::units::SelectRadius;
use crate::sim_link::{SimEntity, SimLink};
use crate::ui::hud::{HudFeed, HudPointer};

use crate::shared::selection::{HoveredNebula, HoveredUnit};
use crate::render::fog_objects::{OutOfSight, SightGate};
use crate::render::stock::nebula::NebulaPick;

/// What the hover rule reads of an object: its sim id, size, place and (when the model is replaced by a
/// symbol) its icon.
pub type HoverUnits<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimEntity,
        &'static SelectRadius,
        &'static GlobalTransform,
        Option<&'static Strategic>,
        Option<&'static ModelBounds>,
        Option<&'static crate::render::units::DrawnScale>,
    ),
>;

/// The object the pointer is on, for everything that asks: a click, an order, an armed pick and the cursor. The
/// Armada II family has one answer for all of them, the hovered object, so the ringed unit is the one that is
/// clicked (read from the executables, static). Elsewhere it is the pick by ray.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Pointed<'w, 's> {
    hovered: Option<Res<'w, HoveredUnit>>,
    pub units: Targetable<'w, 's>,
}

impl Pointed<'_, '_> {
    pub fn unit(&self, content: Option<&sta_content::ContentDb>, aim: AimState, eligible: impl Fn(EntityId) -> bool) -> Option<EntityId> {
        match &self.hovered {
            // An object that began to die since it was hovered is no longer there to click.
            Some(hovered) if follows_original_pick(content) => hovered.0.filter(|&id| eligible(id)),
            // No hover (a headless run without the HUD): the ray for every content.
            _ => unit_under_where(aim.cursor, aim.ray, &self.units, eligible),
        }
    }
}

/// Whether the content follows the original's hover rule ([`super::hover_pick`]): stock Armada II, the Fleet
/// Operations engines and Roots, which run the same routines (read from the executables, static). Armada I (not
/// read), STA64's own content and a mount with no content keep the pick by ray that was there before.
pub fn follows_original_pick(content: Option<&sta_content::ContentDb>) -> bool {
    content.is_some_and(|c| c.profile().is_armada2())
}

/// The nebulae the pointer can rest on. They are apart from the objects: a nebula has a tooltip and nothing else.
#[derive(bevy::ecs::system::SystemParam)]
#[allow(clippy::type_complexity)]
pub struct Nebulae<'w, 's> {
    hovered: Option<ResMut<'w, HoveredNebula>>,
    clouds: Query<'w, 's, (Entity, &'static NebulaPick, &'static GlobalTransform, Option<&'static SimEntity>, Option<&'static ChildOf>)>,
    gates: Query<'w, 's, (&'static Visibility, Has<OutOfSight>), With<SightGate>>,
}

impl Nebulae<'_, '_> {
    /// The nebula under the pointer: the original's pick among the nebulae the viewer has in sight.
    fn pick(&self, aim: &AimState, link: &SimLink, feed: &HudFeed) -> Option<Entity> {
        let right = aim.clip_from_world.row(0).truncate().normalize_or_zero();
        let mut found = Vec::new();
        let mut entities = Vec::new();
        for (entity, nebula, gt, sim, parent) in &self.clouds {
            // One made in the match is a unit of the sim; one of the map is under the gate that hides it.
            let seen = match sim {
                Some(id) => eligible(link, feed, id.0),
                None => parent.and_then(|p| self.gates.get(p.parent()).ok()).is_none_or(|(v, out)| *v != Visibility::Hidden && !out),
            };
            if !seen {
                continue;
            }
            let at = gt.translation();
            let Some(centre) = aim.project(at) else { continue };
            let radius = (nebula.bounds.max - nebula.bounds.min).length() * 0.5;
            let radius = aim.project(at + right * radius).map_or(0.0, |p| p.distance(centre));
            let rect = project_bounds(nebula.bounds, gt.to_matrix(), aim.clip_from_world, aim.size)
                .map_or_else(|| Rect::from_center_half_size(centre, Vec2::splat(radius)), |(r, _)| r);
            let id = EntityId(entities.len() as u32);
            entities.push(entity);
            found.push(Candidate { id, centre, radius, rect, speed: 0.0, nebula: true });
        }
        pick(&found, aim.cursor, canvas_unit(aim.size)).and_then(|id| entities.get(id.0 as usize).copied())
    }
}

/// Track the current map hover without changing selection or issuing orders. Where the content follows the
/// original's rule the pick is that rule (nearest projected centre, accepted within a radius or inside the
/// speed-scaled box, held for a moment on a fast mover over empty space); elsewhere it is the pick by ray as
/// before.
#[allow(clippy::too_many_arguments)]
pub fn track(
    aim: Option<Res<Aim>>,
    pointer: Option<Res<HudPointer>>,
    link: Option<Res<SimLink>>,
    menu_scene: Option<Res<MenuSceneOpen>>,
    state: Option<Res<State<crate::app::AppState>>>,
    feed: Option<Res<HudFeed>>,
    time: Option<Res<Time<Real>>>,
    units: Targetable,
    rule_units: HoverUnits,
    mut sticky: Local<Sticky>,
    mut nebulae: Nebulae,
    mut hovered: ResMut<HoveredUnit>,
) {
    let aim = aim.and_then(|a| a.0);
    let over_hud = pointer.is_some_and(|p| p.0);
    // Behind the briefing the match is there already, but the pointer is on the loading screen.
    let covered = menu_scene.is_some() || state.is_some_and(|s| *s.get() == crate::app::AppState::Loading);
    let rule = feed.as_deref().is_some_and(|f| follows_original_pick(f.content.as_deref()));
    let next = if rule {
        match (can_track(aim, over_hud, covered, link.as_deref(), feed.as_deref()), aim, link.as_deref(), feed.as_deref()) {
            (true, Some(aim), Some(link), Some(feed)) => {
                let unit_px = canvas_unit(aim.size);
                let picked = pick(&candidates(&aim, link, feed, &rule_units), aim.cursor, unit_px);
                let dt = time.map_or(0.0, |t| t.delta_secs());
                sticky.resolve(dt, picked, |id| eligible(link, feed, id).then(|| link.curr().unit(id).map_or(0.0, |u| u.speed.to_f32())))
            }
            _ => {
                *sticky = Sticky::default();
                None
            }
        }
    } else {
        *sticky = Sticky::default();
        resolve(aim, over_hud, covered, link.as_deref(), feed.as_deref(), &units)
    };
    if hovered.0 != next {
        hovered.0 = next;
    }
    // Only where no object is: a ship in or behind a nebula keeps the pointer.
    let nebula = next.is_none().then(|| {
        let (link, feed) = (link.as_deref()?, feed.as_deref()?);
        let aim = aim.filter(|_| !over_hud && !covered)?;
        let shown = feed.content.as_deref().is_some_and(|c| super::rules::nebula_tooltips(c.profile()));
        shown.then(|| nebulae.pick(&aim, link, feed)).flatten()
    }).flatten();
    if let Some(mut found) = nebulae.hovered.take()
        && found.0 != nebula
    {
        found.0 = nebula;
    }
}

/// Whether `id` may be hovered at all: selectable, not dying, in the view and visible to the viewer
/// (the original's candidate filter: drawn, visible, not being removed, not unpickable).
fn eligible(link: &SimLink, feed: &HudFeed, id: EntityId) -> bool {
    link.curr().unit(id).is_some_and(|live| {
        live.flags.contains(sta_sim::view::UnitFlags::SELECTABLE) && !live.flags.contains(sta_sim::view::UnitFlags::DYING)
    }) && feed.view.unit(id).is_some()
        && target_seen(&feed.view, Some(link.player()), id)
}

/// The radius the original picks an object by: its class radius (read from the executable, static). `None` for an object
/// whose class has no size of its own (a gas field), which keeps the size it is drawn at.
fn class_radius(link: &SimLink, feed: &HudFeed, id: EntityId) -> Option<f32> {
    let def = feed.content.as_deref()?.unit(link.curr().unit(id)?.def)?;
    Some(def.class_radius().to_f32()).filter(|r| *r > 0.0)
}

/// The eligible objects with their projected centre, class radius and container rectangle.
fn candidates(aim: &AimState, link: &SimLink, feed: &HudFeed, units: &HoverUnits) -> Vec<Candidate> {
    // The world direction of screen x, to turn a world radius into pixels at the object's depth.
    let right = aim.clip_from_world.row(0).truncate().normalize_or_zero();
    let mut out = Vec::new();
    for (entity, radius, gt, strategic, bounds, drawn) in units {
        let id = entity.0;
        if !eligible(link, feed, id) {
            continue;
        }
        let speed = link.curr().unit(id).map_or(0.0, |u| u.speed.to_f32());
        // A symbol replaces the model: its icon is what is under the pointer.
        if let Some(s) = strategic.filter(|s| s.symbol) {
            if s.shown > 0.5 {
                let half = Vec2::splat(s.size_px * 0.6);
                out.push(Candidate { id, centre: s.screen, radius: half.x, rect: Rect::from_center_half_size(s.screen, half), speed, nebula: false });
            }
            continue;
        }
        let centre_world = gt.transform_point(strategic.map_or(Vec3::ZERO, |s| s.centre));
        let Some(centre) = aim.project(centre_world) else { continue };
        // The class radius and the model's box follow a strategic-view growth, as the drawn model does
        // (INTERIM: whether the original's pick sees that growth is not traced).
        // The box is in the unit's frame, which carries the growth already.
        let model = bounds.copied().unwrap_or_else(|| ModelBounds::fallback(radius.0));
        let radius = class_radius(link, feed, id).unwrap_or(radius.0) * crate::render::units::drawn_scale(drawn);
        let radius_px = aim.project(centre_world + right * radius).map_or(0.0, |p| p.distance(centre));
        let rect = project_bounds(model, gt.to_matrix(), aim.clip_from_world, aim.size)
            .map_or_else(|| Rect::from_center_half_size(centre, Vec2::splat(radius_px)), |(r, _)| r);
        // A nebula made in the match is no object to click either ([`Nebulae`]).
        let class = link.curr().unit(id).zip(feed.content.as_deref()).and_then(|(u, db)| db.unit(u.def)).map(|d| d.class.0.as_str());
        if class == Some("nebula_obj") {
            continue;
        }
        out.push(Candidate { id, centre, radius: radius_px, rect, speed, nebula: false });
    }
    out
}

fn resolve(
    aim: Option<AimState>,
    over_hud: bool,
    menu_open: bool,
    link: Option<&SimLink>,
    feed: Option<&HudFeed>,
    units: &Targetable<'_, '_>,
) -> Option<EntityId> {
    if !can_track(aim, over_hud, menu_open, link, feed) {
        return None;
    }
    let AimState { cursor, ray, .. } = aim?;
    let link = link?;
    let feed = feed?;
    unit_under_where(cursor, ray, units, |id| {
        link.curr().unit(id).is_some_and(|live| {
            live.flags.contains(sta_sim::view::UnitFlags::SELECTABLE)
                && !live.flags.contains(sta_sim::view::UnitFlags::DYING)
        }) && feed.view.unit(id).is_some() && target_seen(&feed.view, Some(link.player()), id)
    })
}

fn can_track(
    aim: Option<AimState>,
    over_hud: bool,
    menu_open: bool,
    link: Option<&SimLink>,
    feed: Option<&HudFeed>,
) -> bool {
    aim.is_some() && !over_hud && !menu_open && link.is_some() && feed.is_some()
}

#[cfg(test)]
#[path = "hover_rule_tests.rs"]
mod rule_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::strategic::Strategic;
    use crate::render::units::SelectRadius;
    use crate::sim_link::{Selection, SimEntity};
    use sta_sim::command::{Command, LocalRouter};
    use sta_sim::source::WorldSource;
    use sta_sim::view::{UnitFlags, UnitView, WorldView};
    use sta_sim::{ContentKey, Fixed, PlayerId, TickOutput, Vec3 as SimVec3};
    use std::sync::Arc;

    struct Frozen(Arc<WorldView>);

    impl WorldSource for Frozen {
        sta_sim::stateless_source!();
        fn step(&mut self, _: &[Command]) -> TickOutput {
            TickOutput {
                view: self.0.clone(),
                events: Vec::new(),
            }
        }

        fn view(&self) -> Arc<WorldView> {
            self.0.clone()
        }
    }

    fn unit(id: u32, flags: UnitFlags) -> UnitView {
        UnitView {
            id: EntityId(id),
            def: ContentKey::NONE,
            owner: PlayerId(0),
            pos: SimVec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE),
            speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2],
            shields: [[Fixed::ZERO; 2]; 4],
            crew: None,
            energy: None, autonomy: None,
            flags,
            progress: None,
        }
    }

    fn fixture_app(view: WorldView) -> App {
        let view = Arc::new(view);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<HoveredUnit>()
            .init_resource::<Aim>()
            .init_resource::<HudPointer>()
            .insert_resource(Selection(vec![EntityId(99)]))
            .insert_resource(SimLink::new(
                Box::new(Frozen(view.clone())),
                Box::new(LocalRouter::new()),
                PlayerId(0),
            ))
            .insert_resource(HudFeed {
                view,
                player: PlayerId(0),
                selected: vec![EntityId(99)],
                content: None, ..Default::default()
            })
            .add_systems(Update, track);
        app
    }

    fn aim(cursor: Vec2, origin: Vec3, direction: Dir3) -> Aim {
        Aim(Some(AimState {
            cursor,
            ray: Ray3d::new(origin, direction),
            clip_from_world: Mat4::IDENTITY,
            size: Vec2::new(800.0, 600.0),
        }))
    }

    fn root(app: &mut App, id: u32, position: Vec3) {
        app.world_mut().spawn((
            SimEntity(EntityId(id)),
            SelectRadius(12.0),
            GlobalTransform::from(Transform::from_translation(position)),
        ));
    }

    fn visible_world(flags: UnitFlags) -> WorldView {
        WorldView {
            units: vec![unit(1, flags)],
            visibility: vec![(PlayerId(0), vec![EntityId(1)])],
            ..Default::default()
        }
    }

    #[test]
    fn body_pick_tracks_live_actor_without_changing_selection() {
        let mut app = fixture_app(visible_world(UnitFlags::SELECTABLE));
        root(&mut app, 1, Vec3::new(0.0, 0.0, -100.0));
        app.world_mut()
            .insert_resource(aim(Vec2::ZERO, Vec3::ZERO, Dir3::NEG_Z));
        app.update();
        assert_eq!(app.world().resource::<HoveredUnit>().0, Some(EntityId(1)));
        assert_eq!(app.world().resource::<Selection>().0, [EntityId(99)]);
    }

    #[test]
    fn nothing_is_hovered_behind_the_loading_screen() {
        use crate::app::AppState;
        for (state, hovered) in [(AppState::Loading, None), (AppState::InGame, Some(EntityId(1)))] {
            let mut app = fixture_app(visible_world(UnitFlags::SELECTABLE));
            root(&mut app, 1, Vec3::new(0.0, 0.0, -100.0));
            app.insert_resource(State::new(state)).insert_resource(aim(Vec2::ZERO, Vec3::ZERO, Dir3::NEG_Z));
            app.update();
            assert_eq!(app.world().resource::<HoveredUnit>().0, hovered, "{state:?}");
        }
    }

    #[test]
    fn existing_strategic_symbol_picker_tracks_the_icon() {
        let mut app = fixture_app(visible_world(UnitFlags::SELECTABLE));
        let mut symbol =
            Strategic::new(crate::render::strategic::Shape::Circle, Color::WHITE, 20.0);
        symbol.symbol = true;
        symbol.shown = 1.0;
        symbol.screen = Vec2::new(120.0, 80.0);
        symbol.size_px = 24.0;
        app.world_mut().spawn((
            SimEntity(EntityId(1)),
            SelectRadius(1.0),
            GlobalTransform::from(Transform::from_xyz(500.0, 0.0, 500.0)),
            symbol,
        ));
        app.world_mut()
            .insert_resource(aim(Vec2::new(120.0, 80.0), Vec3::ZERO, Dir3::NEG_Z));
        app.update();
        assert_eq!(app.world().resource::<HoveredUnit>().0, Some(EntityId(1)));
    }

    #[test]
    fn hud_and_fog_block_hover_even_when_a_render_target_remains() {
        let mut app = fixture_app(visible_world(UnitFlags::SELECTABLE));
        root(&mut app, 1, Vec3::new(0.0, 0.0, -100.0));
        app.world_mut().resource_mut::<HoveredUnit>().0 = Some(EntityId(1));
        app.world_mut()
            .insert_resource(aim(Vec2::ZERO, Vec3::ZERO, Dir3::NEG_Z));
        app.world_mut().resource_mut::<HudPointer>().0 = true;
        app.update();
        assert_eq!(app.world().resource::<HoveredUnit>().0, None);

        app.world_mut().resource_mut::<HudPointer>().0 = false;
        app.world_mut().resource_mut::<HudFeed>().view = Arc::new(WorldView {
            units: vec![unit(1, UnitFlags::SELECTABLE)],
            visibility: vec![(PlayerId(0), Vec::new())],
            ..Default::default()
        });
        app.world_mut().resource_mut::<HoveredUnit>().0 = Some(EntityId(1));
        app.update();
        assert_eq!(app.world().resource::<HoveredUnit>().0, None);
    }

    #[test]
    fn hover_reaches_visible_selectable_unit_behind_unseen_or_invalid_one() {
        for (front_flags, front_visible) in [(UnitFlags::SELECTABLE, false), (UnitFlags::default(), true)] {
            let mut view = WorldView {
                units: vec![unit(1, front_flags), unit(2, UnitFlags::SELECTABLE)],
                visibility: vec![(PlayerId(0), if front_visible { vec![EntityId(1), EntityId(2)] } else { vec![EntityId(2)] })],
                ..Default::default()
            };
            view.units.sort_by_key(|u| u.id);
            let mut app = fixture_app(view);
            root(&mut app, 1, Vec3::new(0.0, 0.0, -50.0));
            root(&mut app, 2, Vec3::new(0.0, 0.0, -100.0));
            app.insert_resource(aim(Vec2::ZERO, Vec3::ZERO, Dir3::NEG_Z));
            app.update();
            assert_eq!(app.world().resource::<HoveredUnit>().0, Some(EntityId(2)));
        }
    }

    #[test]
    fn cursor_leave_missing_and_invalid_units_clear_hover() {
        let mut app = fixture_app(visible_world(UnitFlags::SELECTABLE));
        root(&mut app, 1, Vec3::new(0.0, 0.0, -100.0));
        app.world_mut().resource_mut::<HoveredUnit>().0 = Some(EntityId(1));
        app.update();
        assert_eq!(app.world().resource::<HoveredUnit>().0, None); // no cursor/ray

        app.world_mut().resource_mut::<HoveredUnit>().0 = Some(EntityId(1));
        app.world_mut()
            .insert_resource(aim(Vec2::ZERO, Vec3::ZERO, Dir3::NEG_Z));
        app.world_mut().remove_resource::<SimLink>();
        app.update();
        assert_eq!(app.world().resource::<HoveredUnit>().0, None);

        let mut stale = fixture_app(WorldView::default());
        root(&mut stale, 1, Vec3::new(0.0, 0.0, -100.0));
        stale.world_mut().resource_mut::<HoveredUnit>().0 = Some(EntityId(1));
        stale
            .world_mut()
            .insert_resource(aim(Vec2::ZERO, Vec3::ZERO, Dir3::NEG_Z));
        stale.update();
        assert_eq!(stale.world().resource::<HoveredUnit>().0, None);

        let mut invalid = fixture_app(visible_world(UnitFlags::DYING));
        root(&mut invalid, 1, Vec3::new(0.0, 0.0, -100.0));
        invalid.world_mut().resource_mut::<HoveredUnit>().0 = Some(EntityId(1));
        invalid
            .world_mut()
            .insert_resource(aim(Vec2::ZERO, Vec3::ZERO, Dir3::NEG_Z));
        invalid.update();
        assert_eq!(invalid.world().resource::<HoveredUnit>().0, None);

        let mut not_selectable = fixture_app(visible_world(UnitFlags::default()));
        root(&mut not_selectable, 1, Vec3::new(0.0, 0.0, -100.0));
        not_selectable.world_mut().resource_mut::<HoveredUnit>().0 = Some(EntityId(1));
        not_selectable
            .world_mut()
            .insert_resource(aim(Vec2::ZERO, Vec3::ZERO, Dir3::NEG_Z));
        not_selectable.update();
        assert_eq!(not_selectable.world().resource::<HoveredUnit>().0, None);
    }

    #[test]
    fn menu_and_missing_link_clear_hover() {
        let mut app = fixture_app(visible_world(UnitFlags::SELECTABLE));
        root(&mut app, 1, Vec3::new(0.0, 0.0, -100.0));
        let ray = aim(Vec2::ZERO, Vec3::ZERO, Dir3::NEG_Z).0;
        let link = app.world().resource::<SimLink>();
        let feed = app.world().resource::<HudFeed>();
        assert!(!can_track(ray, false, true, Some(link), Some(feed)));
        app.world_mut().resource_mut::<HoveredUnit>().0 = Some(EntityId(1));
        app.world_mut().remove_resource::<SimLink>();
        app.world_mut()
            .insert_resource(aim(Vec2::ZERO, Vec3::ZERO, Dir3::NEG_Z));
        app.update();
        assert_eq!(app.world().resource::<HoveredUnit>().0, None);
    }
}
