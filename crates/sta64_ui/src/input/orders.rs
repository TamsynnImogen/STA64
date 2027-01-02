//! Orders: right click moves the selection to the order point ([`super::where_point`]; Tab held lays a path of
//! queued moves, Shift queues only where Shift does not lift the point), or attacks an enemy under the cursor;
//! S (or Space) stops, in Armada I and STA64's own content (the Armada II family's stop is a palette command the HUD
//! gives, `ui::hud::press`); F1..F3 set the formation. Commands go to [`CommandQueue`]; [`OrderIssued`] says what was
//! asked, for voice acks.

use bevy::prelude::*;
use sta_sim::command::{CommandKind, Order};
use sta_sim::{EntityId, Vec3 as SimVec3};

use super::Pointer;
use crate::shared::keys::{Action, KeyBindings};
use super::hover::Pointed;
use super::select::{AimState, own_selection, pickable};
use super::where_point::{WherePoint, WhereRule};
use crate::shared::selection::WaypointPath;
use crate::sim_link::{CommandQueue, ContentRes, OrderIssued, OrderKind, Selection, SimLink};

use crate::shared::selection::OrderTargets;

/// The cursor, its ray and the camera projection this frame, shared by
/// selection and orders. Filled by [`aim`]; tests set it.
#[derive(Resource, Default, Clone, Copy)]
pub struct Aim(pub Option<AimState>);

pub fn aim(pointer: Pointer, mut aim: ResMut<Aim>) {
    aim.0 = pointer.get().and_then(|((cam, gt), cursor, ray)| {
        Some(AimState { cursor, ray, clip_from_world: cam.clip_from_view() * gt.to_matrix().inverse(), size: cam.logical_viewport_size()? })
    });
}

type OrderPointer<'w> = (
    Option<Res<'w, crate::ui::hud::HudPointer>>,
    Option<Res<'w, crate::ui::hud::HudState>>,
    Option<Res<'w, super::right_drag::OverviewDrag>>,
);

/// The order point, the waypoint path, the input map's special-weapon controls, double clicks, the keys that press
/// an item, and the order rings.
type OrderPath<'w> = (
    Res<'w, WherePoint>,
    ResMut<'w, WaypointPath>,
    Option<Res<'w, super::input_map::SpecialControls>>,
    Option<Res<'w, super::input_map::DoubleClicks>>,
    Option<Res<'w, crate::shared::keys::BuildKeys>>,
    Option<ResMut<'w, super::where_point::OrderRings>>,
);

/// Whether the path's "laid" flag falls: the waypoint key went down again, or it is up and was not let go in this
/// frame. The flag has to outlive the frame of the release, in which the strategic icons ask it (they share the
/// key's default, Tab), and no longer: with the waypoint key on another key, a later Tab would else find the flag
/// of an old path and not switch the icons.
fn laid_flag_falls(bindings: &KeyBindings, keys: &ButtonInput<KeyCode>) -> bool {
    let key = Action::EnterWaypoint;
    bindings.just_pressed(key, keys) || (!bindings.pressed(key, keys) && !bindings.held_keys(key).iter().any(|&k| keys.just_released(k)))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn order(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<KeyBindings>,
    aim: Res<Aim>,
    pointed: Pointed,
    selection: Res<Selection>,
    link: Res<SimLink>,
    content: Option<Res<ContentRes>>,
    (pointer, hud, drag): OrderPointer,
    local: Option<Res<crate::shared::local_player::LocalPlayer>>,
    mut queue: ResMut<CommandQueue>,
    mut targets: ResMut<OrderTargets>,
    mut issued: MessageWriter<OrderIssued>,
    (where_point, mut path, special, doubles, build_keys, mut rings): OrderPath,
) {
    if path.laid && laid_flag_falls(&bindings, &keys) {
        path.laid = false;
    }
    // Only own units take orders; an inspected enemy is left alone.
    let own = own_selection(&selection, &link);
    if own.is_empty() {
        path.points.clear();
        return;
    }
    let db = content.as_deref().map(|c| &*c.0);
    let rule = WhereRule::of(db, link.curr().attrs.map_depth);
    let laying = bindings.pressed(Action::EnterWaypoint, &keys);
    let profile = content.as_deref().map_or(sta_content::Profile::Native, |c| c.0.profile());
    let no_doubles = super::input_map::DoubleClicks::default();
    let doubles = doubles.as_deref().unwrap_or(&no_doubles);
    // A key that presses an item of the selected producers gives only that.
    let builds = |a: Action| build_keys.as_deref().is_some_and(|build| build.take(a, &bindings, profile));
    // In the Armada II family the HUD gives the palette's stop command for this key (`ui::hud::press`).
    let hud_stops = hud.is_some() && super::rules::palette_commands(profile);
    // Armada I: on the Orders page a key shared with one of its buttons presses that button (`stock::a1::keys`).
    let page_has_key = hud.as_deref().is_some_and(|hud| hud.page == crate::ui::hud::Page::Orders)
        && crate::ui::hud::stock::a1::keys::orders_page_key(&bindings, profile, &keys);
    if !hud_stops && !page_has_key && !builds(Action::Stop) && bindings.game_just_pressed(Action::Stop, profile, &keys) {
        for id in &own {
            targets.0.remove(id);
        }
        queue.0.push(CommandKind::Order(Order::Stop { units: own.clone() }));
        issued.write(OrderIssued { units: own.clone(), kind: OrderKind::Stop, to: None });
    }
    // The build page owns the function keys: an item's key must not also set a formation.
    let building = hud.as_deref().is_some_and(|hud| hud.page == crate::ui::hud::Page::Build);
    // A key the input map gives a special-weapon control gives only that control (Armada II family).
    let claimed = |a: Action| special.as_deref().is_some_and(|special| bindings.game_keys(a, profile).iter()
        .any(|&key| keys.just_pressed(key) && special.takes_press(key, &keys, &buttons, doubles)));
    let form = Action::ALL.into_iter().filter(|_| !building).find_map(|a| match a {
        Action::Formation(kind) if bindings.game_just_pressed(a, profile, &keys) && !claimed(a) && !builds(a) => Some(kind),
        _ => None,
    });
    if let Some(kind) = form {
        queue.0.push(CommandKind::Order(Order::Formation { units: own.clone(), kind }));
        issued.write(OrderIssued { units: own.clone(), kind: OrderKind::Formation, to: None });
    }
    let ground = Ground {
        content: db,
        view: link.curr(),
        me: link.player(),
        own: &own,
        queue_mod: rule.queue_held(&bindings, &keys),
        mode_flip: bindings.pressed(Action::MoveModeModifier, &keys),
        warp: world_warp(&keys, db) && crate::sim_link::warp_allowed(link.curr(), db),
    };
    // The waypoint key let go: the path goes out, one move per point.
    if !laying && !path.points.is_empty() {
        let points = std::mem::take(&mut path.points);
        let mut acks = Vec::new();
        send_path(&ground, &points, &mut OrderOut { queue: &mut queue, targets: &mut targets, issued: &mut acks });
        issued.write_batch(acks);
    }
    let right_click = drag.map_or_else(|| buttons.just_pressed(MouseButton::Right), |drag| drag.click(&buttons));
    if !right_click || !crate::ui::hud::map_input_free(pointer, hud) {
        return;
    }
    let Some(aim) = aim.0 else { return };
    let me = link.player();
    let view = link.curr();
    // A unit or resource under the pointer may give a contextual order.
    let target = pointed.unit(db, aim, |t| pickable(view, local.as_deref().and_then(|l| l.0), t));
    if target.is_some_and(|t| sta_sim::context::colonize_refused(db, view, &own, t)) {
        return;
    }
    if let Some(order) = target.and_then(|t| super::context::context_order(db, view, me, &own, t)) {
        // The move onto a gate.
        if let Order::Move { units, .. } = &order && sta_sim::context::move_refused(db, view, units) {
            issued.write(OrderIssued { units: units.clone(), kind: OrderKind::Refused, to: None });
            return;
        }
        let kind = OrderKind::of(&order);
        let to = OrderKind::destination(&order);
        // The whole selection gets the order; only those that carry it out
        // lose their destination line and acknowledge it.
        let takers = sta_sim::context::takers(db, view, &order);
        clear_targets(&mut targets, &takers);
        queue.0.push(CommandKind::Order(order));
        if let Some(kind) = kind.filter(|_| !takers.is_empty()) {
            issued.write(OrderIssued { units: takers, kind, to });
        }
        return;
    }
    let Some(to) = where_point.point else { return };
    // The waypoint key held: the point joins the path, with its own height.
    if laying {
        if !super::context::rally_builders(db, view, me, &own) {
            path.points.push((SimVec3::from_f32(to.to_array()), ground.warp));
            path.laid = true;
        }
        return;
    }
    let mut acks = Vec::new();
    ground_order(&ground, to, &mut OrderOut { queue: &mut queue, targets: &mut targets, issued: &mut acks });
    // A point order without a target that was taken leaves its ring at the point.
    if let Some(rings) = rings.as_deref_mut()
        && acks.iter().any(|ack| ack.kind == OrderKind::Move)
    {
        rings.add(to);
    }
    issued.write_batch(acks);
}

/// The moves of a path laid with the waypoint key: one per point, in the order laid, each at its own point and
/// height. The first replaces the selection's orders unless the queue modifier queues it; every later one is
/// queued after the one before (the originals queue the path when the key is let go: read from the Armada II
/// executable, static; that the first leg replaces the current orders is STA64's reading, not measured). One
/// acknowledgement for the path.
pub(crate) fn send_path(g: &Ground, points: &[(SimVec3, bool)], out: &mut OrderOut) {
    let mut acks = Vec::new();
    for (i, &(to, warp)) in points.iter().enumerate() {
        let leg = Ground { queue_mod: g.queue_mod || i > 0, warp, ..*g };
        ground_order(&leg, Vec3::from(to.to_f32()), &mut OrderOut { queue: out.queue, targets: out.targets, issued: &mut acks });
    }
    out.issued.extend(acks.into_iter().next());
}

/// Where a ground order is aimed from the main view: the ray under the pointer.
#[derive(Clone, Copy)]
pub enum GroundAt {
    Ray(Ray3d),
}

impl GroundAt {
    /// The sim-space point where the ray meets the plane at height `y`.
    pub fn on_plane(self, y: f32) -> Option<Vec3> {
        match self {
            GroundAt::Ray(ray) => {
                let dir = *ray.direction;
                if dir.y.abs() < 1e-4 {
                    return None;
                }
                let t = (y - ray.origin.y) / dir.y;
                if t <= 0.0 {
                    return None;
                }
                let hit = ray.origin + dir * t;
                Some(Vec3::new(hit.x, y, -hit.z))
            }
        }
    }
}

/// What a ground order is decided from.
#[derive(Clone, Copy)]
pub(crate) struct Ground<'a> {
    pub content: Option<&'a sta_content::ContentDb>,
    pub view: &'a sta_sim::WorldView,
    pub me: sta_sim::PlayerId,
    /// The own selection.
    pub own: &'a [EntityId],
    /// The queue modifier is held.
    pub queue_mod: bool,
    /// The move-mode modifier is held (flips between formation and group move, ADR 0011 G4).
    pub mode_flip: bool,
    /// A plain move goes out as a warp move (the minimap's rule).
    pub warp: bool,
}

/// Move mode for a ground move order (ADR 0011 G4): `None` for a single unit, otherwise the
/// content's default mode flipped when the move-mode modifier is held.
pub(crate) fn group_move_mode(
    content: Option<&sta_content::ContentDb>,
    unit_count: usize,
    mode_flip: bool,
) -> Option<sta_sim::command::MoveMode> {
    if unit_count <= 1 {
        return None;
    }
    let default_formation = content
        .map_or_else(|| sta_content::GroupRules::defaults(sta_content::Profile::Native), sta_content::ContentDb::group_rules)
        .default_to_formation_move;
    Some(if default_formation ^ mode_flip {
        sta_sim::command::MoveMode::Formation
    } else {
        sta_sim::command::MoveMode::Group
    })
}

/// Whether the order for `units` may be a warp order: at least one craft can warp, its warp speed (the
/// script's override when the view carries one, else the definition's) being above zero. The order is not
/// filtered at the client: one command goes to every selected craft and each decides for itself, so the capable
/// ones warp and the rest take it as a plain move at impulse speed (the sim gates warp per craft; read from the
/// executable, static, stock Armada II, order dispatch identical in Roots; capability read from data; not
/// measured on the bench). A selection with no craft cannot warp nothing: the answer is `true`, so the empty
/// case changes no cursor. A view without content, or a craft the content does not know, counts as able (the
/// same stance as [`crate::sim_link::warp_allowed`]). The cursor and the order read this one answer. Group
/// pacing of a mixed selection is the group record's, not this function's.
pub(crate) fn movers_can_warp(content: Option<&sta_content::ContentDb>, view: &sta_sim::WorldView, units: &[EntityId]) -> bool {
    let Some(db) = content else { return true };
    units.is_empty()
        || units.iter().any(|&id| {
            let Some(u) = view.unit(id) else { return true };
            let speed = view.attrs.warp.binary_search_by_key(&id, |(i, _)| *i).ok().map(|i| view.attrs.warp[i].1);
            speed.or_else(|| db.unit(u.def).map(|d| d.movement.warp_speed)).is_none_or(|v| v > sta_sim::Fixed::ZERO)
        })
}

/// Where a ground order goes.
pub(crate) struct OrderOut<'a> {
    pub queue: &'a mut CommandQueue,
    pub targets: &'a mut OrderTargets,
    /// The acknowledgements, for the caller to write.
    pub issued: &'a mut Vec<OrderIssued>,
}

/// The order a right-click on the ground gives: ONE move order for the whole selection to the point `to` (sim
/// space: the main view's order point with its height, or the minimap's point at its height; a warp
/// move when `warp`), which the sim's group record turns into slots (`sta_sim::group`; the client sends no
/// offsets of its own), and nothing for a selection of stationary builders: a rally point is set only by the
/// armed Rally command, never by a plain right-click (rule stated by a player, not measured;
/// Armada I and the Fleet Operations family follow it until shown otherwise). A move no selected craft can fly is
/// refused where the originals refuse it ([`sta_sim::context::move_refused`]): no order, and the voice is told so.
/// The one path of the main view's click and of the minimap's, so the queue modifier, the formation and the
/// acknowledgement are alike.
pub(crate) fn ground_order(g: &Ground, to: Vec3, out: &mut OrderOut) {
    let Ground { content, view, me, own, queue_mod: shift, mode_flip, warp } = *g;
    if super::context::rally_builders(content, view, me, own) {
        return;
    }
    let units: Vec<EntityId> =
        own.iter().copied().filter(|&id| view.unit(id).is_some_and(|u| !u.flags.contains(sta_sim::view::UnitFlags::BUILDING))).collect();
    if units.is_empty() {
        return;
    }
    if sta_sim::context::move_refused(content, view, &units) {
        out.issued.push(OrderIssued { units, kind: OrderKind::Refused, to: None });
        return;
    }
    let to = SimVec3::from_f32(to.to_array());
    let warp = warp && movers_can_warp(content, view, &units);
    // INTERIM: the waypoint line of each ship ends at the order point; the view does not yet carry the slot the
    // group gave each member.
    if !shift {
        for id in &units {
            out.targets.0.insert(*id, to);
        }
    }
    let mode = group_move_mode(content, units.len(), mode_flip);
    let order = if warp { Order::MoveWarp { units: units.clone(), to, queue: shift, mode: None } } else { Order::Move { units: units.clone(), to, queue: shift, mode } };
    out.queue.0.push(CommandKind::Order(order));
    out.issued.push(OrderIssued { units, kind: OrderKind::Move, to: Some(to) });
}

/// The minimap's right-click gives a plain move, not a warp move: Alt is held (read from the
/// executable, static); or the content is Armada I's (INTERIM: its rule was not read, and its craft
/// that fly warp themselves are not given a warp job by this click). With the queue modifier held it
/// is a warp move with the queue flag: a queued warp move appends its leg, STA64's own rule (#1173:
/// the original's rule for a queued warp move is not established, read from the executable, static;
/// the sim appends it as it does a queued plain move). The minimap cursor reads the same answer. Alt
/// is the keyboard's Alt, not a rebindable action.
pub(crate) fn minimap_plain(keys: &ButtonInput<KeyCode>, content: Option<&sta_content::ContentDb>) -> bool {
    alt_held(keys) || warp_withheld(content)
}

/// Alt, the keyboard's Alt (not a rebindable action): the warp modifier of the originals.
fn alt_held(keys: &ButtonInput<KeyCode>) -> bool {
    keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight])
}

/// The one interim reason the minimap gives no warp move (see [`minimap_plain`]): the content is
/// Armada I's.
fn warp_withheld(content: Option<&sta_content::ContentDb>) -> bool {
    content.is_some_and(|c| c.profile() == sta_content::Profile::Sta1Classic)
}

/// The main view's right-click on open ground (or on an own craft, which gives no order of its
/// own) is a warp move while Alt is held: the same modifier and the same order as the minimap's
/// (read from the executable, static: a move becomes a warp move when Alt is held; the minimap
/// has it the other way round). So in the whole Armada II family, whose executables share the routine;
/// Armada I has no warp move at all, and STA64's own content keeps the plain move. With the queue modifier held the warp move is
/// queued: it appends its leg (STA64's own rule, #1173). This gate belongs to the main view; the
/// minimap's rule is unchanged. Which craft can warp is the sim's existing warp-move rule. The
/// cursor reads the same answer.
pub(crate) fn world_warp(keys: &ButtonInput<KeyCode>, content: Option<&sta_content::ContentDb>) -> bool {
    alt_held(keys) && content.is_some_and(|c| alt_makes_a_warp_move(c.profile()))
}

fn alt_makes_a_warp_move(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        // Read from the executables, static.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // No such order (read from the executable, static).
        Profile::Sta1Classic => false,
        // Ours, not chosen.
        Profile::Native => false,
    }
}

/// A right-click on the minimap (`RadarClick`, Secondary, inside the map's rectangle): the same
/// order a right-click on that ground point would give (no hit-test of a unit's dot: the click
/// gives the point, never a unit), except that a plain move becomes a warp move unless Alt is
/// held. Nothing without an own selection, while a placement or an armed pick waits (the HUD aims
/// those: `hud::pick::armed_from_minimap`), or in a cutscene. Grade: the
/// warp move measured once at normal conditions; the Alt case and a short click read from the
/// executable, static, not measured. What the sim does with the warp move of a craft that cannot
/// warp, or of a short leg, is the sim's existing warp-move rule (interim, unchanged here).
#[allow(clippy::too_many_arguments)]
pub fn radar_order(
    mut clicks: MessageReader<crate::ui::radar::RadarClick>,
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<KeyBindings>,
    selection: Res<Selection>,
    link: Res<SimLink>,
    content: Option<Res<ContentRes>>,
    hud: Option<Res<crate::ui::hud::HudState>>,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    mut queue: ResMut<CommandQueue>,
    mut targets: ResMut<OrderTargets>,
    mut issued: MessageWriter<OrderIssued>,
    where_point: Res<WherePoint>,
) {
    // The clicks are read (and so dropped) even in a cutscene: one made during it is not kept
    // for the first frames after it.
    let clicks: Vec<_> = clicks
        .read()
        .filter(|c| c.button == bevy::picking::pointer::PointerButton::Secondary && c.inside_map)
        .map(|c| c.at)
        .collect();
    if clicks.is_empty() || cine.is_some_and(|c| c.on) || hud.is_some_and(|h| h.placing.is_some() || h.targeting.is_some()) {
        return;
    }
    let own = own_selection(&selection, &link);
    if own.is_empty() {
        return;
    }
    let db = content.as_deref().map(|c| &*c.0);
    let rule = WhereRule::of(db, link.curr().attrs.map_depth);
    let ground = Ground {
        content: db,
        view: link.curr(),
        me: link.player(),
        own: &own,
        queue_mod: rule.queue_held(&bindings, &keys),
        mode_flip: bindings.pressed(Action::MoveModeModifier, &keys),
        warp: !minimap_plain(&keys, db) && crate::sim_link::warp_allowed(link.curr(), db),
    };
    let y = rule.minimap_height(where_point.y, ground.warp);
    let mut acks = Vec::new();
    for at in clicks {
        ground_order(&ground, Vec3::new(at.x, y, at.y), &mut OrderOut { queue: &mut queue, targets: &mut targets, issued: &mut acks });
    }
    issued.write_batch(acks);
}

/// Forget the destination line of `units` (a new, non-move order replaced it).
pub(crate) fn clear_targets(targets: &mut OrderTargets, units: &[EntityId]) {
    for id in units {
        targets.0.remove(id);
    }
}

/// Which ships were seen under way since their target was set.
#[derive(Default)]
pub struct Underway(std::collections::BTreeSet<EntityId>);

/// Drop the targets of ships that arrived, are gone, or came to rest after
/// moving. The smooth movement model stops a ship short of its point (within
/// `tooCloseToTurn`), so "arrived" is "was moving and is now at rest", not
/// only "is exactly on the point"; a rig that deploys stops the same way.
pub fn prune_targets(link: Res<SimLink>, mut targets: ResMut<OrderTargets>, mut underway: Local<Underway>) {
    prune(link.curr(), &mut targets, &mut underway);
}

fn prune(view: &sta_sim::WorldView, targets: &mut OrderTargets, underway: &mut Underway) {
    targets.0.retain(|id, to| {
        let Some(u) = view.unit(*id) else { return false };
        if u.pos == *to {
            return false;
        }
        if u.speed > sta_sim::Fixed::ZERO {
            underway.0.insert(*id);
            return true;
        }
        !underway.0.contains(id)
    });
    underway.0.retain(|id| targets.0.contains_key(id));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::selection::target_seen;
    use sta_sim::command::LocalRouter;
    use crate::render::units::SelectRadius;
    use crate::sim_link::SimEntity;
    use sta_sim::movement::FORM_WEDGE;
    use sta_sim::{Fixed, MoveStats, PlayerId, Sim};

    fn stats() -> MoveStats {
        MoveStats::from_f32(140.0, 100.0, 1.0, 1.0, 1.0)
    }

    /// Own ships a (origin) and b, enemy e, selection = [a]; render-space x
    /// equals sim x, render z is sim -z.
    fn app() -> (App, [EntityId; 3]) {
        let mut sim = Sim::new(1);
        let h = (Fixed::ZERO, Fixed::ONE);
        let a = sim.spawn(0, SimVec3::ZERO, h, stats());
        let b = sim.spawn(0, SimVec3::from_f32([500.0, 0.0, 0.0]), h, stats());
        let e = sim.spawn(1, SimVec3::from_f32([-500.0, 0.0, 0.0]), h, stats());
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<OrderIssued>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<CommandQueue>()
            .init_resource::<OrderTargets>()
            .init_resource::<KeyBindings>()
            .init_resource::<Aim>()
            .init_resource::<WherePoint>()
            .init_resource::<WaypointPath>()
            .insert_resource(Selection(vec![a]))
            .insert_resource(SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0)))
            .add_systems(Update, (super::super::where_point::track, order).chain());
        for (id, x) in [(a, 0.0), (b, 500.0), (e, -500.0)] {
            app.world_mut().spawn((SimEntity(id), SelectRadius(50.0), GlobalTransform::from(Transform::from_xyz(x, 0.0, 0.0))));
        }
        (app, [a, b, e])
    }

    fn aim_at(app: &mut App, x: f32, z: f32) {
        let ray = Ray3d::new(Vec3::new(x, 1000.0, z), Dir3::NEG_Y);
        app.world_mut().resource_mut::<Aim>().0 = Some(AimState { cursor: Vec2::ZERO, ray, clip_from_world: Mat4::IDENTITY, size: Vec2::new(800.0, 600.0) });
    }

    fn click(app: &mut App, shift: bool) -> (Vec<CommandKind>, Vec<OrderIssued>) {
        if shift {
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ShiftLeft);
        }
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Right);
        run(app)
    }

    fn run(app: &mut App) -> (Vec<CommandKind>, Vec<OrderIssued>) {
        app.update();
        let cmds = std::mem::take(&mut app.world_mut().resource_mut::<CommandQueue>().0);
        let msgs = app.world_mut().resource_mut::<Messages<OrderIssued>>().drain().collect();
        (cmds, msgs)
    }

    #[test]
    fn right_click_on_empty_space_moves() {
        let (mut app, [a, ..]) = app();
        aim_at(&mut app, 200.0, -300.0);
        let (cmds, msgs) = click(&mut app, false);
        let to = SimVec3::from_f32([200.0, 0.0, 300.0]);
        assert_eq!(cmds, [CommandKind::Order(Order::Move { units: vec![a], to, queue: false, mode: None })]);
        assert_eq!((msgs.len(), msgs[0].kind, &msgs[0].units), (1, OrderKind::Move, &vec![a]));
    }

    /// "Shift queues orders (legacy)" on: Shift queues the move, as STA64 did before.
    #[test]
    fn shift_right_click_queues_the_move_with_the_legacy_choice() {
        let (mut app, [a, ..]) = app();
        app.world_mut().resource_mut::<KeyBindings>().shift_queues = true;
        aim_at(&mut app, 200.0, -300.0);
        let (cmds, msgs) = click(&mut app, true);
        let to = SimVec3::from_f32([200.0, 0.0, 300.0]);
        assert_eq!(cmds, [CommandKind::Order(Order::Move { units: vec![a], to, queue: true, mode: None })]);
        assert_eq!(msgs[0].kind, OrderKind::Move);
    }

    #[test]
    fn a_new_order_replaces_the_old_destination_line() {
        let (mut app, [a, _, e]) = app();
        app.world_mut().resource_mut::<OrderTargets>().0.insert(a, SimVec3::from_f32([200.0, 0.0, 300.0]));
        aim_at(&mut app, -500.0, 0.0);
        let (cmds, _) = click(&mut app, false);
        assert_eq!(cmds, [CommandKind::Order(Order::Attack { units: vec![a], target: e })]);
        assert!(app.world().resource::<OrderTargets>().0.is_empty());
    }

    #[test]
    fn a_ship_that_came_to_rest_short_of_its_point_loses_its_line() {
        let (app, [a, ..]) = app();
        let view = app.world().resource::<SimLink>().curr().clone();
        let mut targets = OrderTargets::default();
        let mut underway = Underway::default();
        targets.0.insert(a, SimVec3::from_f32([300.0, 0.0, 0.0]));
        // Not yet moving (just ordered): kept.
        prune(&view, &mut targets, &mut underway);
        assert_eq!(targets.0.len(), 1);
        // Seen under way, then at rest short of the point: dropped.
        let mut moving = (*view).clone();
        moving.units.iter_mut().find(|u| u.id == a).unwrap().speed = Fixed::from_int(50);
        prune(&moving, &mut targets, &mut underway);
        assert_eq!(targets.0.len(), 1);
        prune(&view, &mut targets, &mut underway);
        assert!(targets.0.is_empty());
    }

    #[test]
    fn right_click_on_an_enemy_attacks() {
        let (mut app, [a, _, e]) = app();
        aim_at(&mut app, -500.0, 0.0);
        let (cmds, msgs) = click(&mut app, false);
        assert_eq!(cmds, [CommandKind::Order(Order::Attack { units: vec![a], target: e })]);
        assert_eq!((msgs.len(), msgs[0].kind), (1, OrderKind::Attack));
    }

    /// A target the local player does not see (a kept-drawn planet outside every sensor, here the
    /// enemy) takes no context order: the click is a move. Seen, it is attacked.
    #[test]
    fn right_click_on_an_unseen_target_moves_and_on_a_seen_one_gives_its_order() {
        use sta_sim::command::Command;
        use sta_sim::{TickOutput, WorldSource, WorldView};
        struct Frozen(std::sync::Arc<WorldView>);
        impl WorldSource for Frozen {
            sta_sim::stateless_source!();
            fn step(&mut self, _: &[Command]) -> TickOutput {
                TickOutput { view: self.0.clone(), events: vec![] }
            }
            fn view(&self) -> std::sync::Arc<WorldView> {
                self.0.clone()
            }
        }
        for (seen, want_attack) in [(false, false), (true, true)] {
            let (mut app, [a, b, e]) = app();
            app.insert_resource(crate::shared::local_player::LocalPlayer(Some(PlayerId(0))));
            let mut view = (**app.world().resource::<SimLink>().curr()).clone();
            view.visibility = vec![(PlayerId(0), [a, b].into_iter().chain(seen.then_some(e)).collect::<std::collections::BTreeSet<_>>().into_iter().collect())];
            app.insert_resource(SimLink::new(Box::new(Frozen(std::sync::Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
            aim_at(&mut app, -500.0, 0.0);
            let (cmds, _) = click(&mut app, false);
            match &cmds[..] {
                [CommandKind::Order(Order::Attack { target, .. })] => assert!(want_attack && *target == e, "seen={seen}"),
                [CommandKind::Order(Order::Move { .. })] => assert!(!want_attack, "seen={seen}"),
                other => panic!("seen={seen}: {other:?}"),
            }
        }
    }

    #[test]
    fn right_click_uses_visible_target_behind_unseen_sphere_but_keeps_visible_action_gate() {
        use sta_sim::command::Command;
        use sta_sim::{TickOutput, WorldSource, WorldView};
        struct Frozen(std::sync::Arc<WorldView>);
        impl WorldSource for Frozen {
            sta_sim::stateless_source!();
            fn step(&mut self, _: &[Command]) -> TickOutput { TickOutput { view: self.0.clone(), events: vec![] } }
            fn view(&self) -> std::sync::Arc<WorldView> { self.0.clone() }
        }
        for (front_seen, attack) in [(false, true), (true, false)] {
            let (mut app, [a, b, e]) = app();
            app.insert_resource(crate::shared::local_player::LocalPlayer(Some(PlayerId(0))));
            let mut view = (**app.world().resource::<SimLink>().curr()).clone();
            view.visibility = vec![(PlayerId(0), if front_seen { vec![a, b, e] } else { vec![a, e] })];
            app.insert_resource(SimLink::new(Box::new(Frozen(std::sync::Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
            let front = app.world_mut().query::<(Entity, &SimEntity)>().iter(app.world()).find(|(_, id)| id.0 == b).unwrap().0;
            app.world_mut().entity_mut(front).insert(GlobalTransform::from(Transform::from_xyz(-500.0, 100.0, 0.0)));
            aim_at(&mut app, -500.0, 0.0);
            let (cmds, _) = click(&mut app, false);
            match &cmds[..] {
                [CommandKind::Order(Order::Attack { target, .. })] => assert!(attack && *target == e),
                [CommandKind::Order(Order::Move { .. })] => assert!(!attack),
                other => panic!("front_seen={front_seen}: {other:?}"),
            }
        }
    }

    /// A right click on an enemy in its dying phase is what a click on the ground there would be (a
    /// move), not an attack; the same enemy before its phase is attacked, so with the switch off (no unit
    /// is ever dying) nothing changes. INTERIM: the original's rule is not established.
    #[test]
    fn right_click_on_a_dying_enemy_is_a_move_and_on_a_living_one_an_attack() {
        use sta_sim::command::Command;
        use sta_sim::{TickOutput, WorldSource, WorldView};
        struct Frozen(std::sync::Arc<WorldView>);
        impl WorldSource for Frozen {
            sta_sim::stateless_source!();
            fn step(&mut self, _: &[Command]) -> TickOutput {
                TickOutput { view: self.0.clone(), events: vec![] }
            }
            fn view(&self) -> std::sync::Arc<WorldView> {
                self.0.clone()
            }
        }
        for dying in [false, true] {
            let (mut app, [_, _, e]) = app();
            let mut view = (**app.world().resource::<SimLink>().curr()).clone();
            if dying {
                let u = view.units.iter_mut().find(|u| u.id == e).unwrap();
                u.flags = u.flags | sta_sim::view::UnitFlags::DYING;
            }
            app.insert_resource(SimLink::new(Box::new(Frozen(std::sync::Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
            aim_at(&mut app, -500.0, 0.0);
            let (cmds, _) = click(&mut app, false);
            match &cmds[..] {
                [CommandKind::Order(Order::Attack { target, .. })] => assert!(!dying && *target == e),
                [CommandKind::Order(Order::Move { .. })] => assert!(dying),
                other => panic!("dying={dying}: {other:?}"),
            }
        }
    }

    #[test]
    fn target_seen_follows_the_local_players_visible_set() {
        let (app, [a, _, e]) = app();
        let mut view = (**app.world().resource::<SimLink>().curr()).clone();
        let me = Some(PlayerId(0));
        view.visibility = Vec::new();
        assert!(target_seen(&view, me, e), "a view with no visibility data shows everything");
        view.visibility = vec![(PlayerId(0), vec![a])];
        assert!(target_seen(&view, me, a) && !target_seen(&view, me, e));
        assert!(target_seen(&view, None, e), "no local player: everything drawn");
        assert!(!target_seen(&view, Some(PlayerId(3)), a), "a seat the view does not know sees nothing");
    }

    #[test]
    fn right_click_on_an_own_unit_moves_instead() {
        let (mut app, [a, ..]) = app();
        aim_at(&mut app, 500.0, 0.0);
        let (cmds, msgs) = click(&mut app, false);
        let to = SimVec3::from_f32([500.0, 0.0, 0.0]);
        assert_eq!(cmds, [CommandKind::Order(Order::Move { units: vec![a], to, queue: false, mode: None })]);
        assert_eq!(msgs[0].kind, OrderKind::Move);
    }

    #[test]
    fn s_stops_the_selection() {
        let (mut app, [a, ..]) = app();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyS);
        let (cmds, msgs) = run(&mut app);
        assert_eq!(cmds, [CommandKind::Order(Order::Stop { units: vec![a] })]);
        assert_eq!(msgs[0].kind, OrderKind::Stop);
    }

    #[test]
    fn f_keys_set_the_formation() {
        let (mut app, [a, ..]) = app();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::F3);
        let (cmds, msgs) = run(&mut app);
        assert_eq!(cmds, [CommandKind::Order(Order::Formation { units: vec![a], kind: FORM_WEDGE })]);
        assert_eq!(msgs[0].kind, OrderKind::Formation);
    }

    #[test]
    fn an_inspected_enemy_receives_no_order() {
        let (mut app, [_, _, e]) = app();
        app.world_mut().insert_resource(Selection(vec![e]));
        aim_at(&mut app, 200.0, -300.0);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyS);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::F1);
        let (cmds, msgs) = click(&mut app, false);
        assert!(cmds.is_empty() && msgs.is_empty(), "{cmds:?}");
    }

    #[test]
    fn rebinding_stop_moves_the_key() {
        use crate::shared::keys::Action;
        let (mut app, [a, ..]) = app();
        app.world_mut().resource_mut::<KeyBindings>().rebind(Action::Stop, KeyCode::KeyX);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyS);
        assert!(run(&mut app).0.is_empty());
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyX);
        assert_eq!(run(&mut app).0, [CommandKind::Order(Order::Stop { units: vec![a] })]);
    }

    #[test]
    fn a_selection_of_several_gets_one_move_order_and_no_offsets_of_the_clients() {
        let (mut app, [a, b, _]) = app();
        app.insert_resource(Selection(vec![a, b]));
        aim_at(&mut app, 200.0, -300.0);
        let (cmds, msgs) = click(&mut app, false);
        let to = SimVec3::from_f32([200.0, 0.0, 300.0]);
        assert_eq!(cmds, [CommandKind::Order(Order::Move { units: vec![a, b], to, queue: false, mode: Some(sta_sim::command::MoveMode::Formation) })]);
        assert_eq!((msgs.len(), msgs[0].kind, &msgs[0].units), (1, OrderKind::Move, &vec![a, b]));
        // INTERIM: every ship's line ends at the point the player clicked.
        let targets = &app.world().resource::<OrderTargets>().0;
        assert_eq!((targets.get(&a), targets.get(&b)), (Some(&to), Some(&to)));
    }

    #[test]
    fn a_queued_move_of_several_is_one_queued_order_and_leaves_the_lines_alone() {
        let (mut app, [a, b, _]) = app();
        app.world_mut().resource_mut::<KeyBindings>().shift_queues = true;
        app.insert_resource(Selection(vec![a, b]));
        aim_at(&mut app, 200.0, -300.0);
        let (cmds, _) = click(&mut app, true);
        let to = SimVec3::from_f32([200.0, 0.0, 300.0]);
        assert_eq!(cmds, [CommandKind::Order(Order::Move { units: vec![a, b], to, queue: true, mode: Some(sta_sim::command::MoveMode::Formation) })]);
        assert!(app.world().resource::<OrderTargets>().0.is_empty());
    }

    // ---- The minimap's right click (`radar_order`) and the shared ground-order path.

    use crate::ui::radar::{RadarClick, RadarMap, RadarState, click_at};
    use bevy::picking::pointer::PointerButton;

    /// The minimap's tests run with "Shift queues orders (legacy)" on: the queue modifier's rule is
    /// pinned by the main view's tests and `where_point`'s.
    fn radar_app() -> (App, [EntityId; 3]) {
        let (mut app, ids) = app();
        app.world_mut().resource_mut::<KeyBindings>().shift_queues = true;
        // After the order point is placed, as in the input plugin (the minimap's warp move takes its height).
        app.add_message::<RadarClick>()
            .init_resource::<crate::shared::run::CineractiveState>()
            .add_systems(Update, radar_order.after(super::super::where_point::track));
        (app, ids)
    }

    fn radar_click(app: &mut App, at: Vec2, button: PointerButton, inside_map: bool, keys: &[KeyCode]) -> (Vec<CommandKind>, Vec<OrderIssued>) {
        for k in keys {
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(*k);
        }
        app.world_mut().write_message(RadarClick { at, button, inside_map });
        let out = run(app);
        for k in keys {
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(*k);
        }
        out
    }

    const SEC: PointerButton = PointerButton::Secondary;

    /// The height of a minimap order other than a warp move: midway between the content's combat floor and
    /// ceiling (`where_point::WhereRule::minimap_height`).
    fn middle(app: &App) -> f32 {
        WhereRule::of(app.world().get_resource::<ContentRes>().map(|c| &*c.0), app.world().resource::<SimLink>().curr().attrs.map_depth).middle()
    }

    #[test]
    fn a_minimap_right_click_gives_a_warp_move_to_the_map_point() {
        let (mut app, [a, ..]) = radar_app();
        let (cmds, msgs) = radar_click(&mut app, Vec2::new(2000.0, -3000.0), SEC, true, &[]);
        let to = SimVec3::from_f32([2000.0, 0.0, -3000.0]);
        assert_eq!(cmds, [CommandKind::Order(Order::MoveWarp { units: vec![a], to, queue: false, mode: None })]);
        assert_eq!((msgs.len(), msgs[0].kind, &msgs[0].units), (1, OrderKind::Move, &vec![a]));
        assert_eq!(app.world().resource::<OrderTargets>().0.get(&a), Some(&to));
    }

    /// Alt gives the plain move; the queue modifier alone gives a queued warp move (the sim appends it
    /// as it does a queued plain move: STA64's own rule, #1173); both give the plain queued move.
    #[test]
    fn alt_gives_a_plain_move_and_the_queue_modifier_a_queued_warp_move() {
        let (mut app, [a, ..]) = radar_app();
        // The warp move at the order point's height (0 here), the plain move midway between floor and ceiling.
        let to = SimVec3::from_f32([2000.0, 0.0, 700.0]);
        let plain = SimVec3::from_f32([2000.0, middle(&app), 700.0]);
        let (cmds, _) = radar_click(&mut app, Vec2::new(2000.0, 700.0), SEC, true, &[KeyCode::AltRight]);
        assert_eq!(cmds, [CommandKind::Order(Order::Move { units: vec![a], to: plain, queue: false, mode: None })]);
        let (cmds, msgs) = radar_click(&mut app, Vec2::new(2000.0, 700.0), SEC, true, &[KeyCode::ShiftLeft]);
        assert_eq!(cmds, [CommandKind::Order(Order::MoveWarp { units: vec![a], to, queue: true, mode: None })]);
        assert_eq!((msgs.len(), msgs[0].kind), (1, OrderKind::Move));
        let (cmds, _) = radar_click(&mut app, Vec2::new(2000.0, 700.0), SEC, true, &[KeyCode::ShiftLeft, KeyCode::AltLeft]);
        assert_eq!(cmds, [CommandKind::Order(Order::Move { units: vec![a], to: plain, queue: true, mode: None })]);
    }

    /// The world's warp modifier is the minimap's Alt, inverted, and only in the Armada II family:
    /// Armada I and STA64's own content keep the plain move.
    #[test]
    fn world_warp_is_alt_on_armada_two_content_also_with_the_queue_modifier() {
        let db = sta_content::fake::db();
        let with = |p| sta_content::ContentDb::builder().profile(p).features(db.features().clone()).build().unwrap();
        let a2 = with(sta_content::Profile::Sta2Classic);
        let mut keys = ButtonInput::<KeyCode>::default();
        assert!(!world_warp(&keys, Some(&a2)));
        keys.press(KeyCode::AltRight);
        assert!(world_warp(&keys, Some(&a2)));
        for p in sta_content::Profile::ALL {
            assert_eq!(world_warp(&keys, Some(&with(p))), p.is_armada2(), "{p:?}");
        }
        assert!(!world_warp(&keys, None));
        // With the queue modifier too: the warp move is queued, not withheld.
        keys.press(KeyCode::ShiftLeft);
        assert!(world_warp(&keys, Some(&a2)));
    }

    /// Armada I content: no warp job from the minimap (INTERIM: its rule was not read).
    #[test]
    fn armada_one_content_gets_a_plain_move_from_the_minimap() {
        let db = sta_content::fake::db();
        let a1 = sta_content::ContentDb::builder().profile(sta_content::Profile::Sta1Classic).features(db.features().clone()).build().unwrap();
        let keys = ButtonInput::<KeyCode>::default();
        assert!(minimap_plain(&keys, Some(&a1)));
        assert_eq!(minimap_plain(&keys, Some(&db)), db.profile() == sta_content::Profile::Sta1Classic);
        assert!(!minimap_plain(&keys, None));
    }

    /// A selection whose only craft cannot warp (warp speed zero) gets the plain move from the minimap
    /// click and the Alt click alike, and the helper the cursor reads says so; with warp speed above zero it
    /// is the warp move (#1599).
    #[test]
    fn a_craft_that_cannot_warp_is_given_a_plain_move() {
        use sta_sim::command::Command;
        use sta_sim::{Fixed, TickOutput, WorldSource, WorldView};
        struct Frozen(std::sync::Arc<WorldView>);
        impl WorldSource for Frozen {
            sta_sim::stateless_source!();
            fn step(&mut self, _: &[Command]) -> TickOutput {
                TickOutput { view: self.0.clone(), events: vec![] }
            }
            fn view(&self) -> std::sync::Arc<WorldView> {
                self.0.clone()
            }
        }
        for (speed, warps) in [(Fixed::ZERO, false), (Fixed::from_int(300), true)] {
            let (mut app, [a, ..]) = radar_app();
            let mut view = (**app.world().resource::<SimLink>().curr()).clone();
            view.attrs.warp = vec![(a, speed)];
            let db = std::sync::Arc::new(sta_content::fake::db());
            assert_eq!(movers_can_warp(Some(&db), &view, &[a]), warps);
            app.insert_resource(ContentRes(db));
            app.insert_resource(SimLink::new(Box::new(Frozen(std::sync::Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
            let to = SimVec3::from_f32([2000.0, 0.0, 700.0]);
            let (cmds, _) = radar_click(&mut app, Vec2::new(2000.0, 700.0), SEC, true, &[]);
            let want = if warps { Order::MoveWarp { units: vec![a], to, queue: false, mode: None } } else { Order::Move { units: vec![a], to, queue: false, mode: None } };
            assert_eq!(cmds, [CommandKind::Order(want)], "warp speed {speed:?}");
        }
    }

    /// A mixed selection (one craft that can warp, one that cannot) gets the warp order: the sim decides per
    /// craft, so the answer is "can warp" while any one can, and "cannot" only when none can (#1704).
    #[test]
    fn a_mixed_selection_gets_the_warp_order_when_any_craft_can_warp() {
        let (app, [a, b, _]) = radar_app();
        let db = sta_content::fake::db();
        let mut view = (**app.world().resource::<SimLink>().curr()).clone();
        let speeds = |sa: i32, sb: i32| vec![(a, sta_sim::Fixed::from_int(sa)), (b, sta_sim::Fixed::from_int(sb))];
        for (sa, sb, any) in [(0, 300, true), (300, 0, true), (300, 300, true), (0, 0, false)] {
            view.attrs.warp = speeds(sa, sb);
            assert_eq!(movers_can_warp(Some(&db), &view, &[a, b]), any, "{sa} {sb}");
        }
        assert!(movers_can_warp(Some(&db), &view, &[]), "no craft: nothing changes");
    }

    /// Warp off, by the content's own switch or by the mission switch the view carries: no path gives a
    /// warp move. The minimap's click and the main view's Alt click give the plain move; with warp on they
    /// give the warp move as before (#1102).
    #[test]
    fn with_warp_off_no_path_gives_a_warp_move_and_with_it_on_they_do() {
        use sta_sim::command::Command;
        use sta_sim::{TickOutput, WorldSource, WorldView};
        struct Frozen(std::sync::Arc<WorldView>);
        impl WorldSource for Frozen {
            sta_sim::stateless_source!();
            fn step(&mut self, _: &[Command]) -> TickOutput {
                TickOutput { view: self.0.clone(), events: vec![] }
            }
            fn view(&self) -> std::sync::Arc<WorldView> {
                self.0.clone()
            }
        }
        let db = sta_content::fake::db();
        let a2 = |warp: Option<bool>| {
            let c = sta_content::ContentDb::builder().profile(sta_content::Profile::Sta2Classic).features(db.features().clone()).build().unwrap();
            std::sync::Arc::new(c.with_rules(db.rules().clone().with_warp(warp)))
        };
        // (content switch, mission switch, match option off, a warp move is offered)
        for (content, mission, match_off, offered) in [(None, true, false, true), (Some(false), true, false, false), (None, false, false, false), (Some(true), true, false, true), (None, true, true, false)] {
            let (mut app, [a, ..]) = radar_app();
            app.insert_resource(ContentRes(a2(content)));
            let mut view = (**app.world().resource::<SimLink>().curr()).clone();
            view.attrs.mission_switches.allow_warp = mission;
            view.attrs.match_warp_off = match_off;
            app.insert_resource(SimLink::new(Box::new(Frozen(std::sync::Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
            // The minimap's click.
            let to = SimVec3::from_f32([2000.0, 0.0, 700.0]);
            let plain = SimVec3::from_f32([2000.0, middle(&app), 700.0]);
            let (cmds, _) = radar_click(&mut app, Vec2::new(2000.0, 700.0), SEC, true, &[]);
            let want = if offered { Order::MoveWarp { units: vec![a], to, queue: false, mode: None } } else { Order::Move { units: vec![a], to: plain, queue: false, mode: None } };
            assert_eq!(cmds, [CommandKind::Order(want)], "minimap: content {content:?} mission {mission} match option off {match_off}");
            // The main view's Alt click on open ground.
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::AltLeft);
            aim_at(&mut app, 2000.0, 0.0);
            let (cmds, _) = click(&mut app, false);
            assert!(
                matches!(&cmds[..], [CommandKind::Order(Order::MoveWarp { .. })]) == offered && matches!(&cmds[..], [CommandKind::Order(Order::MoveWarp { .. } | Order::Move { .. })]),
                "world: content {content:?} mission {mission} match option off {match_off}: {cmds:?}"
            );
        }
    }

    /// The queued path of the warp move is gated too: with warp off the queue modifier gives a queued PLAIN move on
    /// the minimap and in the main view (with Alt held); with warp on it gives the queued warp move (#1405, #1102).
    #[test]
    fn with_warp_off_the_queue_modifier_gives_a_queued_plain_move() {
        use sta_sim::command::Command;
        use sta_sim::{TickOutput, WorldSource, WorldView};
        struct Frozen(std::sync::Arc<WorldView>);
        impl WorldSource for Frozen {
            sta_sim::stateless_source!();
            fn step(&mut self, _: &[Command]) -> TickOutput {
                TickOutput { view: self.0.clone(), events: vec![] }
            }
            fn view(&self) -> std::sync::Arc<WorldView> {
                self.0.clone()
            }
        }
        for warp_on in [true, false] {
            let (mut app, [a, ..]) = radar_app();
            let mut view = (**app.world().resource::<SimLink>().curr()).clone();
            view.attrs.match_warp_off = !warp_on;
            app.insert_resource(SimLink::new(Box::new(Frozen(std::sync::Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
            let to = SimVec3::from_f32([2000.0, 0.0, 700.0]);
            let plain = SimVec3::from_f32([2000.0, middle(&app), 700.0]);
            let (cmds, _) = radar_click(&mut app, Vec2::new(2000.0, 700.0), SEC, true, &[KeyCode::ShiftLeft]);
            let want = if warp_on { Order::MoveWarp { units: vec![a], to, queue: true, mode: None } } else { Order::Move { units: vec![a], to: plain, queue: true, mode: None } };
            assert_eq!(cmds, [CommandKind::Order(want)], "warp on: {warp_on}");
        }
    }

    /// `db` with warp speed on every unit definition (the fake content authors none, and a craft that cannot
    /// warp gets the plain move, #1599).
    fn able_to_warp(db: &sta_content::ContentDb) -> sta_content::ContentDb {
        let mut builder = sta_content::ContentDb::builder().profile(db.profile()).features(db.features().clone());
        for unit in db.units() {
            let mut unit = unit.clone();
            unit.movement.warp_speed = Fixed::from_int(300);
            builder = builder.unit(unit);
        }
        for weapon in db.weapons() {
            builder = builder.weapon(weapon.clone());
        }
        builder.build().unwrap()
    }

    /// A shift-queued minimap click (a queued warp move) appends its leg: the sim is run, and the ship still visits the
    /// legs it had before, in order, then the new one.
    #[test]
    fn a_queued_minimap_click_keeps_the_earlier_legs_in_the_sim() {
        use sta_content::fake;
        use sta_core::TeamId;
        use sta_sim::command::Command;
        use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
        use sta_sim::WorldSource;
        // Two identical sims of authored content: one the order systems read, one stepped.
        let make = || {
            let db = std::sync::Arc::new(fake::db());
            let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
            let setup = GameSetup {
                seed: 1,
                map: std::sync::Arc::new(fake::two_bases()),
                content: db.clone(),
                players: vec![seat(0, Control::Human), seat(1, Control::Idle)],
                options: GameOptions::default(),
            };
            let mut sim = Sim::from_setup(&setup);
            let id = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(0), SimVec3::from_f32([5000.0, 0.0, 5000.0]), (Fixed::ZERO, Fixed::ONE)).unwrap();
            (sim, db, id)
        };
        let (read, db, a) = make();
        let (mut sim, _, same) = make();
        assert_eq!(a, same);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<OrderIssued>()
            .add_message::<RadarClick>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<CommandQueue>()
            .init_resource::<OrderTargets>()
            .init_resource::<KeyBindings>()
            .init_resource::<crate::shared::run::CineractiveState>()
            .init_resource::<WherePoint>()
            .insert_resource(ContentRes(std::sync::Arc::new(able_to_warp(&db))))
            .insert_resource(Selection(vec![a]))
            .insert_resource(SimLink::new(Box::new(read), Box::new(LocalRouter::new()), PlayerId(0)))
            .add_systems(Update, radar_order);
        // "Shift queues orders (legacy)": the queue modifier queues the minimap's warp moves.
        app.world_mut().resource_mut::<KeyBindings>().shift_queues = true;
        let at = |x: f32, z: f32| Vec2::new(5000.0 + x, 5000.0 + z);
        // The first leg by a plain click (Alt), then two queued minimap clicks.
        let mut cmds = Vec::new();
        cmds.extend(radar_click(&mut app, at(300.0, 0.0), SEC, true, &[KeyCode::AltLeft]).0);
        cmds.extend(radar_click(&mut app, at(300.0, 400.0), SEC, true, &[KeyCode::ShiftLeft]).0);
        cmds.extend(radar_click(&mut app, at(700.0, 400.0), SEC, true, &[KeyCode::ShiftLeft]).0);
        assert_eq!(cmds.len(), 3);
        assert!(matches!(&cmds[0], CommandKind::Order(Order::Move { queue: false, .. })), "{cmds:?}");
        assert!(cmds[1..].iter().all(|c| matches!(c, CommandKind::Order(Order::MoveWarp { queue: true, .. }))), "{cmds:?}");
        // One tick each, as the player's clicks come.
        for (i, kind) in cmds.into_iter().enumerate() {
            WorldSource::step(&mut sim, &[Command { player: PlayerId(0), seq: i as u32, kind }]);
        }
        let dist = |sim: &Sim, p: Vec2| {
            let u = sim.view().unit(a).unwrap().pos.to_f32();
            Vec2::new(u[0], u[2]).distance(p)
        };
        // The first tick at which the ship is within reach of each point.
        let legs = [at(300.0, 0.0), at(300.0, 400.0), at(700.0, 400.0)];
        let mut first: [Option<u32>; 3] = [None; 3];
        for tick in 0..60_000 {
            WorldSource::step(&mut sim, &[]);
            for (slot, p) in first.iter_mut().zip(legs) {
                if slot.is_none() && dist(&sim, p) < 80.0 {
                    *slot = Some(tick);
                }
            }
            if first[2].is_some() {
                break;
            }
        }
        let [f, s, l] = first.map(|t| t.expect("every leg is visited"));
        assert!(f < s && s < l, "visited in order: {f} {s} {l}");
    }

    #[test]
    fn a_group_move_on_the_minimap_is_one_order_plain_or_warp() {
        let (mut app, [a, b, _]) = radar_app();
        app.insert_resource(Selection(vec![a, b]));
        let to = SimVec3::from_f32([1000.0, 0.0, 1000.0]);
        let (cmds, msgs) = radar_click(&mut app, Vec2::new(1000.0, 1000.0), SEC, true, &[]);
        assert_eq!(cmds, [CommandKind::Order(Order::MoveWarp { units: vec![a, b], to, queue: false, mode: None })]);
        assert_eq!((msgs.len(), &msgs[0].units), (1, &vec![a, b]));
        let (cmds, _) = radar_click(&mut app, Vec2::new(1000.0, 1000.0), SEC, true, &[KeyCode::AltLeft]);
        let plain = SimVec3::from_f32([1000.0, middle(&app), 1000.0]);
        assert_eq!(cmds, [CommandKind::Order(Order::Move { units: vec![a, b], to: plain, queue: false, mode: Some(sta_sim::command::MoveMode::Formation) })]);
        let (cmds, _) = radar_click(&mut app, Vec2::new(1000.0, 1000.0), SEC, true, &[KeyCode::ShiftLeft]);
        assert_eq!(cmds, [CommandKind::Order(Order::MoveWarp { units: vec![a, b], to, queue: true, mode: None })]);
    }

    /// End to end on the fake sim with authored formation files: the one order of a selection forms a group, and the
    /// craft end in distinct slots round the point, not on one spot.
    #[test]
    fn a_selection_move_forms_a_group_and_the_craft_end_in_distinct_slots() {
        use sta_content::fake;
        use sta_core::TeamId;
        use sta_sim::command::Command;
        use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
        use sta_sim::WorldSource;
        let db = std::sync::Arc::new(fake::db_with_formations());
        let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
        let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: std::sync::Arc::new(fake::two_bases()), content: db.clone(), players: vec![seat(0, Control::Human), seat(1, Control::Idle)], options: GameOptions::default() });
        let ids: Vec<EntityId> = (0..4)
            .map(|i| sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(0), SimVec3::from_f32([5000.0 + 80.0 * i as f32, 0.0, 5000.0]), (Fixed::ZERO, Fixed::ONE)).unwrap())
            .collect();
        let view = sim.view();
        let ground = Ground { content: Some(&*db), view: &view, me: PlayerId(0), own: &ids, queue_mod: false, mode_flip: false, warp: false };
        let (mut queue, mut targets, mut acks) = (CommandQueue::default(), OrderTargets::default(), Vec::new());
        ground_order(&ground, Vec3::new(5000.0, 0.0, 7000.0), &mut OrderOut { queue: &mut queue, targets: &mut targets, issued: &mut acks });
        assert_eq!(queue.0.len(), 1, "one order for the selection");
        let cmds: Vec<Command> = queue.0.into_iter().enumerate().map(|(i, kind)| Command { player: PlayerId(0), seq: i as u32, kind }).collect();
        WorldSource::step(&mut sim, &cmds);
        assert_eq!(sim.groups().len(), 1, "the one order formed a group");
        assert!(ids.iter().all(|id| sim.group_of(*id).is_some()));
        for _ in 0..6000 {
            WorldSource::step(&mut sim, &[]);
            if ids.iter().all(|id| sim.unit(*id).is_some_and(|u| u.target.is_none())) {
                break;
            }
        }
        let end: Vec<Vec2> = ids.iter().map(|id| { let p = sim.unit(*id).unwrap().pos.to_f32(); Vec2::new(p[0], p[2]) }).collect();
        for i in 0..end.len() {
            for j in i + 1..end.len() {
                assert!(end[i].distance(end[j]) > 20.0, "craft {i} and {j} ended on one spot: {end:?}");
            }
        }
        let centre = end.iter().sum::<Vec2>() / end.len() as f32;
        assert!(centre.distance(Vec2::new(5000.0, 7000.0)) < 600.0, "the group ended near the point: {centre}");
    }

    #[test]
    fn a_minimap_click_issues_nothing_without_an_own_selection_in_a_strip_or_with_another_button() {
        let (mut app, [_, _, e]) = radar_app();
        let at = Vec2::new(100.0, 100.0);
        // Outside the map's rectangle.
        assert!(radar_click(&mut app, at, SEC, false, &[]).0.is_empty());
        // The left button is the camera's.
        assert!(radar_click(&mut app, at, PointerButton::Primary, true, &[]).0.is_empty());
        // An inspected enemy is not ordered.
        app.insert_resource(Selection(vec![e]));
        let (cmds, msgs) = radar_click(&mut app, at, SEC, true, &[]);
        assert!(cmds.is_empty() && msgs.is_empty());
        app.insert_resource(Selection(vec![]));
        assert!(radar_click(&mut app, at, SEC, true, &[]).0.is_empty());
    }

    #[test]
    fn a_minimap_click_issues_nothing_during_a_cutscene() {
        let (mut app, [a, ..]) = radar_app();
        let at = Vec2::new(2000.0, 700.0);
        app.world_mut().resource_mut::<crate::shared::run::CineractiveState>().on = true;
        let (cmds, msgs) = radar_click(&mut app, at, SEC, true, &[]);
        assert!(cmds.is_empty() && msgs.is_empty(), "{cmds:?}");
        // After it the minimap orders again.
        app.update();
        app.update();
        app.world_mut().resource_mut::<crate::shared::run::CineractiveState>().on = false;
        let (cmds, _) = radar_click(&mut app, at, SEC, true, &[]);
        assert_eq!(cmds.len(), 1, "{a:?} orders again after it");
    }

    /// Stationary builders take no order from a right-click, on the minimap as in the main view: a
    /// rally point is set only by the armed Rally command. The minimap cursor reads the same answer
    /// (`input::context`).
    #[test]
    fn a_minimap_click_with_a_producer_selected_gives_no_order() {
        use sta_content::fake;
        use sta_core::TeamId;
        use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
        let db = std::sync::Arc::new(fake::db());
        let setup = GameSetup {
            seed: 1,
            map: std::sync::Arc::new(fake::two_bases()),
            content: db.clone(),
            players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: sta_sim::setup::Control::Human }, PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle }],
            options: GameOptions::default(),
        };
        let mut sim = Sim::from_setup(&setup);
        let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(0), SimVec3::from_f32([9000.0, 0.0, 0.0]), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<OrderIssued>()
            .add_message::<RadarClick>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<CommandQueue>()
            .init_resource::<OrderTargets>()
            .init_resource::<KeyBindings>()
            .init_resource::<WherePoint>()
            .insert_resource(ContentRes(db))
            .insert_resource(Selection(vec![yard]))
            .insert_resource(SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0)))
            .add_systems(Update, radar_order);
        let (cmds, _) = radar_click(&mut app, Vec2::new(8000.0, 350.0), SEC, true, &[]);
        assert!(cmds.is_empty(), "{cmds:?}");
    }

    /// The shared ground order goes to the point it is given, height included (the main view's order point or
    /// the minimap's), not to the selection's height.
    #[test]
    fn the_ground_order_goes_to_the_point_with_its_height() {
        let (app, [a, ..]) = app();
        let view = app.world().resource::<SimLink>().curr().clone();
        let own = [a];
        let ground = Ground { content: None, view: &view, me: PlayerId(0), own: &own, queue_mod: false, mode_flip: false, warp: false };
        let (mut queue, mut targets, mut acks) = (CommandQueue::default(), OrderTargets::default(), Vec::new());
        ground_order(&ground, Vec3::new(200.0, 25.0, 300.0), &mut OrderOut { queue: &mut queue, targets: &mut targets, issued: &mut acks });
        assert_eq!(acks.len(), 1);
        assert_eq!(queue.0, [CommandKind::Order(Order::Move { units: vec![a], to: SimVec3::from_f32([200.0, 25.0, 300.0]), queue: false, mode: None })]);
    }

    /// Armada II's Shift (and STA64's own content's): held without a button, the order point stays put and its
    /// height follows the pointer; the right-click gives an unqueued move to the lifted point; letting Shift go
    /// keeps the height (where mode 3) until the selection changes.
    #[test]
    fn shift_lifts_the_order_point_and_the_click_moves_there_unqueued() {
        let (mut app, [a, b, _]) = app();
        let cam = app.world_mut().spawn((Camera3d::default(), GlobalTransform::from(Transform::from_xyz(0.0, 100.0, 0.0).looking_to(Vec3::NEG_Z, Vec3::Y)))).id();
        // The point at sim (0, 0, 500): the ray straight down onto it.
        aim_at(&mut app, 0.0, -500.0);
        run(&mut app);
        assert_eq!(app.world().resource::<WherePoint>().point, Some(Vec3::new(0.0, 0.0, 500.0)));
        // Shift held; the pointer now on a ray from the camera that meets the vertical plane z = -500 at y = 40.
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ShiftLeft);
        let ray = Ray3d::new(Vec3::new(30.0, 100.0, 0.0), Dir3::new(Vec3::new(0.0, -60.0, -500.0)).unwrap());
        app.world_mut().resource_mut::<Aim>().0 = Some(AimState { cursor: Vec2::ZERO, ray, clip_from_world: Mat4::IDENTITY, size: Vec2::new(800.0, 600.0) });
        let (cmds, _) = click(&mut app, false);
        let p = app.world().resource::<WherePoint>().point.unwrap();
        assert!((p.y - 40.0).abs() < 1e-3 && p.x == 0.0 && p.z == 500.0, "x and z stay, the height follows: {p:?}");
        let [CommandKind::Order(Order::Move { to, queue: false, .. })] = cmds.as_slice() else { panic!("{cmds:?}") };
        assert!((to.y.to_f32() - 40.0).abs() < 1e-2, "{to:?}");
        // Shift let go: the height is kept; a new selection resets it to the selection's (destination) height.
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::ShiftLeft);
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().release(MouseButton::Right);
        aim_at(&mut app, 0.0, -500.0);
        run(&mut app);
        assert!((app.world().resource::<WherePoint>().y - 40.0).abs() < 1e-3);
        app.world_mut().resource_mut::<OrderTargets>().0.clear();
        app.insert_resource(Selection(vec![b]));
        run(&mut app);
        assert_eq!(app.world().resource::<WherePoint>().y, 0.0);
        let _ = (a, cam);
    }

    /// Tab held: each right-click lays a point with its own height and gives no order; letting Tab go sends one
    /// move per point, the first replacing the orders and the rest queued, and one acknowledgement.
    #[test]
    fn tab_waypoints_queue_one_move_per_point_with_its_height() {
        let (mut app, [a, ..]) = app();
        // The selection is taken in (its kept height reset) before any point is laid.
        run(&mut app);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Tab);
        let lay = |app: &mut App, x: f32, z: f32, y: f32| {
            app.world_mut().resource_mut::<WherePoint>().y = y;
            aim_at(app, x, -z);
            let mut buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            buttons.release(MouseButton::Right);
            buttons.clear();
            let (cmds, _) = click(app, false);
            assert!(cmds.is_empty(), "laying gives no order: {cmds:?}");
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        };
        lay(&mut app, 100.0, 200.0, 15.0);
        lay(&mut app, 300.0, 400.0, -5.0);
        assert!(app.world().resource::<WaypointPath>().laid);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::Tab);
        let mut buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        buttons.release(MouseButton::Right);
        buttons.clear();
        let (cmds, msgs) = run(&mut app);
        let p = |x: f32, y: f32, z: f32| SimVec3::from_f32([x, y, z]);
        assert_eq!(cmds, [
            CommandKind::Order(Order::Move { units: vec![a], to: p(100.0, 15.0, 200.0), queue: false, mode: None }),
            CommandKind::Order(Order::Move { units: vec![a], to: p(300.0, -5.0, 400.0), queue: true, mode: None }),
        ]);
        assert_eq!(msgs.len(), 1);
        assert!(app.world().resource::<WaypointPath>().points.is_empty());
    }

    /// The "laid" flag of a path lives through the frame the waypoint key is let go in, for the icon key that asks
    /// it then, and falls in the next one: also when the waypoint key is not Tab.
    #[test]
    fn the_laid_flag_falls_the_frame_after_the_waypoint_key_is_let_go() {
        let mut bindings = KeyBindings::default();
        bindings.rebind(Action::EnterWaypoint, KeyCode::KeyX);
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::KeyX);
        assert!(laid_flag_falls(&bindings, &keys), "the key goes down: an older path's flag falls");
        keys.clear();
        assert!(!laid_flag_falls(&bindings, &keys), "held");
        keys.release(KeyCode::KeyX);
        assert!(!laid_flag_falls(&bindings, &keys), "the frame of the release");
        keys.clear();
        assert!(laid_flag_falls(&bindings, &keys), "the frame after");
        // Tab is no longer the waypoint key: holding it keeps no flag.
        keys.press(KeyCode::Tab);
        assert!(laid_flag_falls(&bindings, &keys));

        // In the order system: laid with the other key, the flag is gone before Tab is touched.
        let (mut app, _) = app();
        app.insert_resource(bindings);
        run(&mut app);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyX);
        aim_at(&mut app, 100.0, -200.0);
        click(&mut app, false);
        assert!(app.world().resource::<WaypointPath>().laid);
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().reset_all();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::KeyX);
        run(&mut app);
        assert!(app.world().resource::<WaypointPath>().laid, "the frame of the release keeps it");
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        run(&mut app);
        assert!(!app.world().resource::<WaypointPath>().laid, "a later Tab finds no flag");
    }

    /// A move to open ground leaves an order ring at its point; an order on a target leaves none, and neither does a
    /// point laid for a path.
    #[test]
    fn a_move_to_open_ground_leaves_an_order_ring_and_an_order_on_a_target_none() {
        use super::super::where_point::OrderRings;
        let (mut app, _) = app();
        app.init_resource::<OrderRings>();
        aim_at(&mut app, -500.0, 0.0);
        let (cmds, _) = click(&mut app, false);
        assert!(matches!(cmds.as_slice(), [CommandKind::Order(Order::Attack { .. })]), "{cmds:?}");
        assert!(app.world().resource::<OrderRings>().0.is_empty(), "an attack has a target");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().reset_all();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Tab);
        aim_at(&mut app, 100.0, -200.0);
        click(&mut app, false);
        assert!(app.world().resource::<OrderRings>().0.is_empty(), "a laid point is no order yet");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().reset_all();
        app.world_mut().resource_mut::<WaypointPath>().points.clear();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().reset_all();
        aim_at(&mut app, 200.0, -300.0);
        let (cmds, _) = click(&mut app, false);
        assert!(matches!(cmds.as_slice(), [CommandKind::Order(Order::Move { .. })]), "{cmds:?}");
        let at: Vec<Vec3> = app.world().resource::<OrderRings>().0.iter().map(|ring| ring.at).collect();
        assert_eq!(at, [Vec3::new(200.0, 0.0, 300.0)]);
    }

    /// The click's map point comes from the pointer in the square's own coordinates, so it does
    /// not depend on the minimap's pixel size or the window's aspect; a map that is not square
    /// is centred in the square and its strips are outside the map.
    #[test]
    fn the_click_point_is_independent_of_window_aspect_and_minimap_size_and_strips_are_outside() {
        // A 6000 x 3000 map: the square is 6000 wide, the map fills its middle half in z.
        let (lo, hi) = (Vec2::new(-1000.0, 500.0), Vec2::new(5000.0, 3500.0));
        let state = RadarState { map: Some(RadarMap::of_bounds(lo, hi)), map_fixed: true, bounds: Some((lo, hi)), ..default() };
        let map = state.map.unwrap();
        for window in [Vec2::new(1600.0, 1200.0), Vec2::new(1920.0, 1080.0), Vec2::new(3440.0, 1440.0)] {
            for side in [160.0_f32, 300.0, 320.0 * window.y / 1200.0] {
                // The square sits at the bottom left of the window; the pointer is a window pixel.
                let top_left = Vec2::new(10.0, window.y - 10.0 - side);
                let centre = top_left + Vec2::splat(side / 2.0);
                for world in [Vec2::new(0.0, 1000.0), Vec2::new(2000.0, 2000.0), Vec2::new(4900.0, 3400.0)] {
                    let pixel = top_left + map.to_square(world) * side;
                    // What Bevy's `RelativeCursorPosition` gives: the pointer from the node's
                    // centre in units of its size.
                    let normalized = (pixel - centre) / side;
                    let c = click_at(&state, map, normalized, SEC);
                    assert!((c.at - world).length() < 0.01, "{window:?} {side}: {:?} vs {world:?}", c.at);
                    assert!(c.inside_map);
                }
            }
        }
        // The strips above and below the rectangle are not the map.
        for world in [Vec2::new(2000.0, 100.0), Vec2::new(2000.0, 3900.0)] {
            let normalized = map.to_square(world) - Vec2::splat(0.5);
            let c = click_at(&state, map, normalized, SEC);
            assert!(!c.inside_map && (c.at - world).length() < 0.01);
        }
        // Without a rectangle the whole square is the map.
        let whole = RadarState { map: Some(map), ..default() };
        assert!(click_at(&whole, map, Vec2::new(0.0, 0.4), SEC).inside_map);
    }

    #[test]
    fn group_move_mode_follows_content_default_and_flips_while_modifier_is_held() {
        use sta_sim::command::MoveMode;
        for (profile, default_mode, flipped_mode) in [
            (sta_content::Profile::Sta2Classic, MoveMode::Formation, MoveMode::Group),
            (sta_content::Profile::Fo3, MoveMode::Group, MoveMode::Formation),
            (sta_content::Profile::Sta1Classic, MoveMode::Group, MoveMode::Formation),
        ] {
            let (mut app, [a, b, _]) = app();
            let db = sta_content::ContentDb::builder()
                .profile(profile)
                .build()
                .unwrap()
                .with_formations(sta_content::fake::formations());
            // Armada I: every point order on the plane midway between its combat floor and ceiling.
            let y = WhereRule::of(Some(&db), sta_content::MapDepth::Normal).fixed.unwrap_or(0.0);
            app.insert_resource(ContentRes(std::sync::Arc::new(db)));
            app.insert_resource(Selection(vec![a, b]));
            aim_at(&mut app, 200.0, -300.0);
            let to = SimVec3::from_f32([200.0, y, 300.0]);

            let (cmds, _) = click(&mut app, false);
            assert_eq!(cmds, [CommandKind::Order(Order::Move { units: vec![a, b], to, queue: false, mode: Some(default_mode) })], "{profile:?}");

            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ControlLeft);
            let (cmds, _) = click(&mut app, false);
            assert_eq!(cmds, [CommandKind::Order(Order::Move { units: vec![a, b], to, queue: false, mode: Some(flipped_mode) })], "{profile:?} held");
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::ControlLeft);

            app.world_mut().resource_mut::<KeyBindings>().rebind(Action::MoveModeModifier, KeyCode::KeyM);
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyM);
            let (cmds, _) = click(&mut app, false);
            assert_eq!(cmds, [CommandKind::Order(Order::Move { units: vec![a, b], to, queue: false, mode: Some(flipped_mode) })], "{profile:?} rebound");
        }
    }
}
