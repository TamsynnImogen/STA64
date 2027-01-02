//! Armed commands and placements: from the armed pick to the click on the map or the minimap that gives the order.

use bevy::prelude::*;
use sta_sim::command::{CommandKind, Order, Target};
use sta_sim::view::UnitFlags;
use sta_sim::world::EntityKind;
use sta_sim::{EntityId, Vec3 as SimVec3};

use super::model::{Act, HudFeed, TargetMode};
use super::press::say_armed;
use super::{Armed, HudPointer, HudState, commands, ghost, model, special_hotkeys, stock};
use crate::input::orders::Aim;
use crate::input::hover::Pointed;
use crate::input::select::pickable;
use crate::shared::i18n::tr;
use crate::shared::notices::{Notice, Severity};
use crate::shared::selection::{OrderTargets, PatrolPick};
use crate::sim_link::{CommandQueue, OrderIssued, OrderKind, OrderRefused, SelectionChanged};

/// Whether the armed pick takes patrol waypoints: an armed Patrol where the game sends a laid path with the armed
/// command ([`armed_patrol_takes_a_path`]). While the waypoint key (the `enter_waypoint` action, Tab unless the
/// player chose another) is held the command button lays points; letting it go orders a loop through exactly
/// those points, not the craft's position; a click of the other button is the ordinary pick. Not modelled: points
/// laid before Patrol is armed, and a path under any other armed command (the sim queues moves only).
pub(crate) fn patrol_waypoints(feed: &HudFeed, mode: Option<TargetMode>) -> bool {
    mode == Some(TargetMode::Patrol) && feed.content.as_deref().is_some_and(|d| armed_patrol_takes_a_path(d.profile()))
}

/// Whether a path laid with the waypoint key while Patrol is armed becomes the patrol's loop.
fn armed_patrol_takes_a_path(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        // Measured on the original: the loop runs through exactly the points laid.
        Profile::Sta1Classic => true,
        // The path goes out with the armed command when the key is let go, and a patrol's path loops from its first
        // point (read from the executable, static; the hooks leave the routine alone).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Ours, not chosen.
        Profile::Native => false,
    }
}

/// Whether the waypoint key is held: the player's `enter_waypoint` keys, and Tab where no bindings are loaded (a
/// headless render).
fn waypoint_key_held(bindings: Option<&crate::shared::keys::KeyBindings>, keys: &ButtonInput<KeyCode>) -> bool {
    bindings.map_or_else(|| keys.pressed(KeyCode::Tab), |b| b.pressed(crate::shared::keys::Action::EnterWaypoint, keys))
}

/// An armed command given at a point with nothing under the pointer leaves an order ring there, like the plain
/// move of the command button (`input::where_point`; read from the Armada I and Armada II executables, static).
fn leave_order_ring(
    rings: Option<&mut crate::input::where_point::OrderRings>,
    feed: &HudFeed,
    aim: crate::input::select::AimState,
    target: Option<EntityId>,
    where_point: Option<&crate::input::where_point::WherePoint>,
) {
    if target.is_none()
        && let Some(rings) = rings
        && let Some(at) = order_point(feed, aim, where_point)
    {
        rings.add(Vec3::from(at.to_f32()));
    }
}

pub(super) fn hand_patrol_pick(hud: Res<HudState>, feed: Res<HudFeed>, mut pick: ResMut<PatrolPick>) {
    pick.set_if_neq(PatrolPick(patrol_waypoints(&feed, hud.targeting)));
}

/// The selected craft a Patrol pick orders.
fn patrol_movers(feed: &HudFeed) -> Vec<EntityId> {
    feed.selected_units().into_iter()
        .filter(|unit| target_user(feed, TargetMode::Patrol, unit))
        .map(|unit| unit.id)
        .collect()
}

/// A new selection drops the armed command.
pub(super) fn drop_on_new_selection(mut changed: MessageReader<SelectionChanged>, feed: Res<HudFeed>, mut state: ResMut<HudState>) {
    if changed.read().count() > 0 && state.targeting.is_some()
        && feed.content.as_deref().is_some_and(|db| new_selection_disarms(db.profile()))
    {
        state.targeting = None;
        state.key_pick = false;
    }
}

/// Whether a new selection drops an armed command it could take as well.
fn new_selection_disarms(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        // Any new selection sets the ordinary pointer again (read from the executables, static).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Not read.
        Profile::Sta1Classic => false,
        // Ours: the command stays while the selection can take it.
        Profile::Native => false,
    }
}

/// The click that places an armed build at the order point.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn place_on_click(
    mut state: ResMut<HudState>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    aim: Res<Aim>,
    pointer: Res<HudPointer>,
    feed: Res<HudFeed>,
    mut queue: ResMut<CommandQueue>,
    mut issued: MessageWriter<OrderIssued>,
    pointed: Pointed,
    local: Option<Res<crate::shared::local_player::LocalPlayer>>,
    mut targets: ResMut<OrderTargets>,
    bounds: Res<ghost::PlacementBounds>,
    placement: ghost::PlacementInputs,
    mut notices: MessageWriter<Notice>,
    (profile, strings, minimap, stock, where_point, refused, bindings, mut rings): (
        Option<Res<crate::shared::ui_profile::UiProfile>>,
        Option<Res<crate::shared::i18n::Strings>>,
        Query<&bevy::ui::RelativeCursorPosition, With<crate::ui::radar::RadarSquare>>,
        Option<Res<stock::StockState>>,
        Option<Res<crate::input::where_point::WherePoint>>,
        Option<ResMut<Messages<OrderRefused>>>,
        Option<Res<crate::shared::keys::KeyBindings>>,
        Option<ResMut<crate::input::where_point::OrderRings>>,
    ),
) {
    let where_point = where_point.as_deref();
    // A right press on the minimap's square is the command button there (it aims the armed command
    // when released, `armed_from_minimap`), not STA64's cancel of the main view. Only where the aiming applies
    // (`minimap_aims`): on other content the press cancels as before and the click gives the ordinary minimap move.
    let on_minimap = minimap_aims(&feed) && minimap.iter().any(|r| r.cursor_over);
    if state.targeting != Some(TargetMode::Patrol) {
        state.waypoints.clear();
    }
    let laying = patrol_waypoints(&feed, state.targeting) && keys.as_ref().is_some_and(|k| waypoint_key_held(bindings.as_deref(), k));
    // The command button disarms. Esc does not: it opens the in-game menu, and the command stays armed.
    if buttons
        .as_ref()
        .is_some_and(|b| b.just_pressed(MouseButton::Right) && !on_minimap && !laying)
    {
        state.placing = None;
        state.targeting = None;
        state.key_pick = false;
        return;
    }
    state.hold_aimed_weapon(&feed);
    if let Some(mode) = state.targeting {
        let feed = stock::action_feed(stock.as_deref(), &feed, &Act::Target(mode));
        if !target_mode_available(&feed, mode) {
            state.targeting = None;
            state.key_pick = false;
            return;
        }
        let target = aim.0.and_then(|a| pointed_target(&feed, a, &pointed, local.as_deref().and_then(|l| l.0)));
        let warp = armed_move_warps(&feed, keys.as_deref());
        // Armada II: a command key gives its order at once when the object under the cursor (or empty space) is
        // one the command's `dest` takes, else the command waits for a click (read from the executable, static).
        if std::mem::take(&mut state.key_pick) {
            if let Some(a) = aim.0.filter(|_| !pointer.0)
                && stock::key_executes_at_once(stock.as_deref(), &feed, &Act::Target(mode), target)
                && let Some((orders, ids)) = order_at_aim(&feed, mode, a, target, where_point, warp)
            {
                leave_order_ring(rings.as_deref_mut(), &feed, a, target, where_point);
                issue_armed(&mut state, &mut queue, &mut issued, &mut targets, orders, ids);
                return;
            }
            say_armed(&mut notices, mode);
        }
        // The waypoint key let go: the patrol loops the points laid.
        if !laying && !state.waypoints.is_empty() {
            let ids = patrol_movers(&feed);
            let points = std::mem::take(&mut state.waypoints);
            let order = Order::Patrol { units: ids.clone(), points };
            issue_armed(&mut state, &mut queue, &mut issued, &mut targets, vec![order], ids);
            return;
        }
        let Some(buttons) = buttons.as_ref() else {
            return;
        };
        if laying && buttons.just_pressed(MouseButton::Right) && !pointer.0 {
            if let Some(at) = aim.0.and_then(|a| order_point(&feed, a, where_point)) {
                state.waypoints.push(at);
            }
            return;
        }
        if !buttons.just_pressed(MouseButton::Left) || pointer.0 {
            return;
        }
        let Some(a) = aim.0 else { return };
        if let Some((orders, ids)) = order_at_aim(&feed, mode, a, target, where_point, warp) {
            leave_order_ring(rings.as_deref_mut(), &feed, a, target, where_point);
            issue_armed(&mut state, &mut queue, &mut issued, &mut targets, orders, ids);
        } else if drops_pick(&feed, mode, target) {
            state.targeting = None;
        } else if mode == TargetMode::Transport
            && let Some(mut refused) = refused
            && target.is_some()
        {
            refused.write(OrderRefused(OrderKind::Transport));
        }
        return;
    }
    let Some(armed) = state.placing.clone() else {
        return;
    };
    if !commands::shared(&feed).build || model::builder(&feed).is_none_or(|u| u.id != armed.builder)
    {
        state.placing = None;
        return;
    }
    let Some(buttons) = buttons else { return };
    if !buttons.just_pressed(MouseButton::Left) || pointer.0 {
        return;
    }
    let Some(at) = aim.0.and_then(|a| placement.point(&feed, &armed, a)) else { return };
    place_build(&mut state, &feed, &armed, at, &bounds, &placement, &mut queue, &mut issued, &mut targets, &mut notices, profile.as_deref(), strings.as_deref());
}

/// Send the orders of an armed pick, forget the old destination lines and disarm (the one path of the main
/// view's click and the minimap's).
fn issue_armed(state: &mut HudState, queue: &mut CommandQueue, issued: &mut MessageWriter<OrderIssued>, targets: &mut OrderTargets, orders: Vec<Order>, ids: Vec<EntityId>) {
    if let Some(kind) = orders.first().and_then(OrderKind::of) {
        issued.write(OrderIssued { units: ids.clone(), kind, to: orders.first().and_then(OrderKind::destination) });
    }
    // A new order replaces the old destination line (a move sets its own).
    clear_order_targets(targets, &ids);
    for order in orders {
        record_move_target(targets, &order);
        queue.0.push(CommandKind::Order(order));
    }
    state.targeting = None;
}

/// The armed build placed at `at` (the order point): refused with a notice when it
/// is not affordable or the site is refused (the placement stays armed), else sent. The one path of the main view's
/// click and the minimap's.
#[allow(clippy::too_many_arguments)]
fn place_build(
    state: &mut HudState,
    feed: &HudFeed,
    armed: &Armed,
    at: SimVec3,
    bounds: &ghost::PlacementBounds,
    placement: &ghost::PlacementInputs,
    queue: &mut CommandQueue,
    issued: &mut MessageWriter<OrderIssued>,
    targets: &mut OrderTargets,
    notices: &mut MessageWriter<Notice>,
    profile: Option<&crate::shared::ui_profile::UiProfile>,
    strings: Option<&crate::shared::i18n::Strings>,
) {
    if !ghost::affordable(feed, armed) {
        let text = stock::a1::costs::refusal(feed, profile, strings, armed.what)
            .unwrap_or_else(|| tr("Cannot build: not enough resources"));
        notices.write(Notice::new(Severity::Warn, text));
        return;
    }
    // The sim's own rule, as the ghost shows it: a refused site keeps the
    // placement armed so the click can be tried again elsewhere.
    let (site_at, order) = match placement.order(feed, bounds.0.as_ref(), armed, at) {
        Ok(r) => r,
        Err(e) => {
            notices.write(Notice::new(Severity::Warn, tr(ghost::refusal(e))));
            return;
        }
    };
    // The new order's target replaces the destination line of the last one: the site the ghost shows.
    targets.0.insert(armed.builder, site_at);
    queue.0.push(CommandKind::Order(order));
    issued.write(OrderIssued {
        units: vec![armed.builder],
        kind: OrderKind::Build,
        to: None,
    });
    state.placing = None;
}

/// What an armed pick gives when the click is on the minimap at the map point `at` (x, z): the same decision as the
/// main view's click on open ground, with no object (a click over a unit's blip gives the point, never the unit:
/// read from the executable, static). So a command that needs an object (mine, colonize, transport, capture,
/// trade, an entity-aimed special weapon) is refused; a move is a warp move unless `plain` (Alt held, Armada I
/// content: `input::orders::minimap_plain`); an attack is an attack at the point (#1151), and a rally, a repair or
/// decommission "anywhere", a point-aimed special weapon use the ground decision. Patrol uses the map point; Guard needs a ward in the main view.
/// The point's height is `y` ([`crate::input::where_point::WhereRule::minimap_height`]).
pub(crate) fn minimap_target_order(feed: &HudFeed, mode: TargetMode, at: Vec2, y: f32, plain: bool) -> Option<(Vec<Order>, Vec<EntityId>)> {
    let point = SimVec3::from_f32([at.x, y, at.y]);
    let (orders, ids) = target_order(feed, mode, None, Some(point))?;
    if mode != TargetMode::Move || plain {
        return Some((orders, ids));
    }
    Some((warped(orders), ids))
}

/// `orders` with every plain move as a warp move.
fn warped(orders: Vec<Order>) -> Vec<Order> {
    orders
        .into_iter()
        .map(|o| match o {
            Order::Move { units, to, queue, .. } => Order::MoveWarp { units, to, queue, mode: None },
            other => other,
        })
        .collect()
}

/// Whether the armed Move command gives a warp move: Alt is held, by the rule of the plain right-click
/// ([`crate::input::orders::world_warp`]; the engine turns every move into a warp move there, read from the
/// executable, static), and some selected craft can warp.
fn armed_move_warps(feed: &HudFeed, keys: Option<&ButtonInput<KeyCode>>) -> bool {
    let db = feed.content.as_deref();
    keys.is_some_and(|k| crate::input::orders::world_warp(k, db))
        && crate::sim_link::warp_allowed(&feed.view, db)
        && crate::input::orders::movers_can_warp(db, &feed.view, &feed.own_selection())
}

/// Whether a click on the minimap aims an armed command: in the Armada II family, whose Fleet Operations hooks leave the
/// minimap's input alone, but not in Armada I (read from the executables, static). There, and in STA64's own content,
/// the right press cancels the armed command as in the main view and the click gives the ordinary minimap move.
fn minimap_aims(feed: &HudFeed) -> bool {
    use sta_content::Profile;
    feed.content.as_deref().is_some_and(|db| match db.profile() {
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic | Profile::Native => false,
    })
}

/// Whether a move aimed at the minimap is a plain one ([`crate::input::orders::minimap_plain`]), warp being off included.
fn minimap_move_is_plain(feed: &HudFeed, keys: Option<&ButtonInput<KeyCode>>) -> bool {
    let db = feed.content.as_deref();
    keys.is_some_and(|k| crate::input::orders::minimap_plain(k, db)) || !crate::sim_link::warp_allowed(&feed.view, db)
}

/// [`minimap_target_order`] at the height the minimap's point has.
fn minimap_order(feed: &HudFeed, mode: TargetMode, at: Vec2, where_point: Option<&crate::input::where_point::WherePoint>, plain: bool) -> Option<(Vec<Order>, Vec<EntityId>)> {
    let rule = crate::input::where_point::WhereRule::of(feed.content.as_deref(), feed.view.attrs.map_depth);
    let y = rule.minimap_height(where_point.map_or(0.0, |w| w.y), mode == TargetMode::Move && !plain);
    minimap_target_order(feed, mode, at, y, plain)
}

/// The minimap as [`armed_cursor`] reads it.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Minimap<'w, 's> {
    square: Query<'w, 's, &'static bevy::ui::RelativeCursorPosition, With<crate::ui::radar::RadarSquare>>,
    state: Option<Res<'w, crate::ui::radar::RadarState>>,
}

impl Minimap<'_, '_> {
    /// What a right-click would give the minimap under the pointer.
    fn pointed(&self) -> Option<crate::ui::radar::RadarClick> {
        let over = self.square.iter().find(|r| r.cursor_over)?.normalized?;
        let state = self.state.as_deref()?;
        Some(crate::ui::radar::click_at(state, state.map?, over, bevy::picking::pointer::PointerButton::Secondary))
    }
}

/// A right-click on the minimap's map (the command button there) with an armed pick or placement: the armed
/// command is aimed at the map point through [`minimap_target_order`] (or, for a build, the placement rule at the
/// point at the minimap's height: ground only, read from the executable, static). A refused click
/// keeps the command armed and does nothing: STA64's own rule, taken from the main view (what the original does
/// with an invalid action from the minimap is not in the evidence). Only where [`minimap_aims`] says so.
#[allow(clippy::too_many_arguments)]
pub(super) fn armed_from_minimap(
    mut clicks: MessageReader<crate::ui::radar::RadarClick>,
    mut state: ResMut<HudState>,
    feed: Res<HudFeed>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut queue: ResMut<CommandQueue>,
    mut issued: MessageWriter<OrderIssued>,
    mut targets: ResMut<OrderTargets>,
    bounds: Res<ghost::PlacementBounds>,
    placement: ghost::PlacementInputs,
    mut notices: MessageWriter<Notice>,
    profile: Option<Res<crate::shared::ui_profile::UiProfile>>,
    strings: Option<Res<crate::shared::i18n::Strings>>,
    stock: Option<Res<stock::StockState>>,
    where_point: Option<Res<crate::input::where_point::WherePoint>>,
) {
    let points: Vec<Vec2> = clicks
        .read()
        .filter(|c| c.button == bevy::picking::pointer::PointerButton::Secondary && c.inside_map)
        .map(|c| c.at)
        .collect();
    if points.is_empty() || !minimap_aims(&feed) {
        return;
    }
    let plain = minimap_move_is_plain(&feed, keys.as_deref());
    state.hold_aimed_weapon(&feed);
    for at in points {
        if let Some(mode) = state.targeting {
            let feed = stock::action_feed(stock.as_deref(), &feed, &Act::Target(mode));
            if !target_mode_available(&feed, mode) {
                state.targeting = None;
                return;
            }
            if let Some((orders, ids)) = minimap_order(&feed, mode, at, where_point.as_deref(), plain) {
                issue_armed(&mut state, &mut queue, &mut issued, &mut targets, orders, ids);
            }
        } else if let Some(armed) = state.placing.clone() {
            if !commands::shared(&feed).build || model::builder(&feed).is_none_or(|u| u.id != armed.builder) {
                state.placing = None;
                return;
            }
            place_build(&mut state, &feed, &armed, minimap_site(&feed, at), &bounds, &placement, &mut queue, &mut issued, &mut targets, &mut notices, profile.as_deref(), strings.as_deref());
        }
    }
}

/// Whether a refused click on `target` also drops the armed pick: an Armada I transport pick
/// on a transport target that no carrier is in range of (measured on the original).
fn drops_pick(feed: &HudFeed, mode: TargetMode, target: Option<EntityId>) -> bool {
    mode == TargetMode::Transport
        && target.is_some_and(|target| {
            let carriers = commands::transporters(feed, &feed.own_selection(), false);
            transport_target(feed, target) && !carriers.is_empty() && !carriers.contains(&target)
                && commands::in_transport_range(feed, carriers, target).is_empty()
        })
}

/// The object an armed pick is aimed at, for its click and its cursor: the one a click selects.
fn pointed_target(feed: &HudFeed, aim: crate::input::select::AimState, pointed: &Pointed, local: Option<sta_sim::PlayerId>) -> Option<EntityId> {
    pointed.unit(feed.content.as_deref(), aim, |t| pickable(&feed.view, local, t))
}

/// What a left click gives, and so what its cursor shows. With `warp` a move to a place is a warp move; one into a
/// transwarp gate is not.
fn order_at_aim(
    feed: &HudFeed,
    mode: TargetMode,
    aim: crate::input::select::AimState,
    target: Option<EntityId>,
    where_point: Option<&crate::input::where_point::WherePoint>,
    warp: bool,
) -> Option<(Vec<Order>, Vec<EntityId>)> {
    let (orders, ids) = target_order(feed, mode, target, order_point(feed, aim, where_point))?;
    let warp = warp && mode == TargetMode::Move && target.and_then(|t| armed_move_gate(feed, t)).is_none();
    Some((if warp { warped(orders) } else { orders }, ids))
}

/// Where the armed Move command over `target` goes when that is a sensor array with an open transwarp gate.
fn armed_move_gate(feed: &HudFeed, target: EntityId) -> Option<SimVec3> {
    let db = feed.content.as_deref().filter(|db| sta_sim::context::armed_move_takes_transwarp_gate(db.profile()))?;
    sta_sim::context::transwarp_entry(db, &feed.view, target).map(|gate| gate.pos)
}

/// The point an armed pick on open ground is aimed at: the main view's order point with its height
/// (`input::where_point`), or, where the input plugin does not run (a headless render), the point on the plane at
/// the selection's mean height.
fn order_point(feed: &HudFeed, aim: crate::input::select::AimState, where_point: Option<&crate::input::where_point::WherePoint>) -> Option<SimVec3> {
    if let Some(w) = where_point {
        return w.point.map(|p| SimVec3::from_f32(p.to_array()));
    }
    let heights: Vec<f32> = feed.own_selection().iter().filter_map(|id| feed.view.unit(*id).map(|u| u.pos.y.to_f32())).collect();
    let y = if heights.is_empty() { 0.0 } else { heights.iter().sum::<f32>() / heights.len() as f32 };
    ground_point(aim.ray, y)
}

/// The cursor of an armed pick, `valid` when a click would give an order (the table of
/// `input::context::decide`). Armed Attack over open space or an own unit is an attack at that point or on that
/// unit and shows the attack cursor (measured, #1151). `a2_table`: [`crate::ui::cursor::has_a2_table`].
pub(crate) fn armed_cursor_name(a2_table: bool, mode: TargetMode, valid: bool) -> &'static str {
    use crate::ui::cursor::{CursorAction as A, action_cursor};
    // The action table's rows (Armada II: read from the executable, static); the invalid column when refused.
    let row = match mode {
        TargetMode::Move => Some(A::Go),
        TargetMode::Attack => Some(A::Attack),
        TargetMode::Patrol => Some(A::Patrol),
        TargetMode::Guard => Some(A::Guard),
        TargetMode::Mine => Some(A::Mine),
        TargetMode::Colonize => Some(A::Colonize),
        TargetMode::Transport | TargetMode::HeroTransport => Some(A::Transport),
        TargetMode::TransportAttack => Some(A::TransportAttack),
        TargetMode::Repair | TargetMode::RepairOther => Some(A::RepairOther),
        TargetMode::TradeSource => Some(A::StartTrade),
        TargetMode::TradeDestination => Some(A::EndTrade),
        TargetMode::Rally => Some(A::SetRallyPoint),
        TargetMode::Decommission => Some(A::Decommission),
        TargetMode::Special(_) | TargetMode::WeaponPick(_) | TargetMode::RailSpecial(_) if a2_table => Some(A::SpecialAttack),
        TargetMode::Special(_) | TargetMode::WeaponPick(_) | TargetMode::RailSpecial(_) => None,
    };
    match (mode, row, valid) {
        // The Armada II table has no refused name for these two rows and draws the first row's cursor. INTERIM: other
        // content shows the move refusal.
        (TargetMode::Rally | TargetMode::Decommission, _, false) if !a2_table => "c_nomove",
        (_, Some(row), valid) => action_cursor(row, !valid),
        // A special weapon's armed cursor without that table's own pair is the attack cursor: Armada I's special
        // abilities share the attack mode (read from the executable, static).
        (_, None, true) => "c_attack",
        (_, None, false) => "c_noattack",
    }
}

/// Armed picks take precedence over the context cursor, which ran in GameSet::Input. Over the minimap, where a click aims
/// them ([`minimap_aims`]), the cursor is the one of the same command on open ground (read from the executable, static).
#[allow(clippy::too_many_arguments)]
pub(super) fn armed_cursor(
    state: Res<HudState>,
    aim: Res<Aim>,
    pointer: Res<HudPointer>,
    feed: Res<HudFeed>,
    pointed: Pointed,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    local: Option<Res<crate::shared::local_player::LocalPlayer>>,
    bounds: Res<ghost::PlacementBounds>,
    placement: ghost::PlacementInputs,
    mut wanted: ResMut<crate::ui::cursor::WantedCursor>,
    stock: Option<Res<stock::StockState>>,
    where_point: Option<Res<crate::input::where_point::WherePoint>>,
    minimap: Minimap,
) {
    if state.targeting.is_none() && state.placing.is_none() { return; }
    if let Some(click) = minimap.pointed().filter(|_| minimap_aims(&feed)) {
        wanted.0 = if !click.inside_map {
            crate::ui::cursor::DEFAULT
        } else if let Some(mode) = state.targeting {
            let feed = stock::action_feed(stock.as_deref(), &feed, &Act::Target(mode));
            let db = feed.content.as_deref();
            let plain = minimap_move_is_plain(&feed, keys.as_deref()) || !crate::input::orders::movers_can_warp(db, &feed.view, &feed.own_selection());
            match minimap_order(&feed, mode, click.at, where_point.as_deref(), plain) {
                Some((orders, _)) if matches!(orders[..], [Order::MoveWarp { .. }]) => "c_warp",
                given => armed_cursor_name(crate::ui::cursor::has_a2_table(db), mode, given.is_some()),
            }
        } else if let Some(armed) = state.placing.as_ref() {
            placement_cursor(&feed, armed, &bounds, &placement, Some(minimap_site(&feed, click.at)))
        } else {
            return;
        };
        return;
    }
    if pointer.0 { wanted.0 = crate::ui::cursor::DEFAULT; return; }
    let Some(a) = aim.0 else { wanted.0 = crate::ui::cursor::DEFAULT; return };
    if let Some(mode) = state.targeting {
        let feed = stock::action_feed(stock.as_deref(), &feed, &Act::Target(mode));
        let target = pointed_target(&feed, a, &pointed, local.as_deref().and_then(|l| l.0));
        let given = order_at_aim(&feed, mode, a, target, where_point.as_deref(), armed_move_warps(&feed, keys.as_deref()));
        wanted.0 = match &given {
            Some((orders, _)) if matches!(orders[..], [Order::MoveWarp { .. }]) => "c_warp",
            Some(_) if mode == TargetMode::Move && target.is_some_and(|t| armed_move_gate(&feed, t).is_some()) => "c_wormin",
            _ => armed_cursor_name(crate::ui::cursor::has_a2_table(feed.content.as_deref()), mode, given.is_some()),
        };
    } else if let Some(armed) = state.placing.as_ref() {
        wanted.0 = placement_cursor(&feed, armed, &bounds, &placement, placement.point(&feed, armed, a));
    }
}

/// The cursor of an armed build whose order point is `at`.
fn placement_cursor(feed: &HudFeed, armed: &Armed, bounds: &ghost::PlacementBounds, placement: &ghost::PlacementInputs, at: Option<SimVec3>) -> &'static str {
    let valid = at.is_some_and(|at| ghost::affordable(feed, armed) && placement.order(feed, bounds.0.as_ref(), armed, at).is_ok());
    if valid { "c_build" } else { "c_nobuild" }
}

/// The order point of an armed build aimed at the minimap's point `at`.
fn minimap_site(feed: &HudFeed, at: Vec2) -> SimVec3 {
    let rule = crate::input::where_point::WhereRule::of(feed.content.as_deref(), feed.view.attrs.map_depth);
    SimVec3::from_f32([at.x, rule.minimap_height(0.0, false), at.y])
}

pub(super) fn target_user(feed: &HudFeed, mode: TargetMode, unit: &sta_sim::UnitView) -> bool {
    unit.owner == feed.player && model::finished(unit) && unit.hull[0] > sta_sim::Fixed::ZERO
        && !unit.flags.contains(UnitFlags::DYING) && feed.def(unit).is_some_and(|def| match mode {
            TargetMode::Guard | TargetMode::Patrol => commands::can_move(def, unit),
            TargetMode::RepairOther => def.class.0 == "repairship",
            _ => false,
        })
}

/// Whether a special of `kind` is aimed by a map pick and one of `members` (unit and slot) may be ordered to fire it.
fn aimed_ready(feed: &HudFeed, kind: sta_sim::specials::SpecialKind, members: &[(EntityId, u8)]) -> bool {
    // Armada II family: a pick starts with any giver, ready or not ([`commands::special_givers`]).
    let usable = members.iter().any(|&(id, slot)| commands::special_usable(feed, kind, id, slot));
    matches!(kind, sta_sim::specials::SpecialKind::A1(sta_content::A1SpecialKind::Gemini | sta_content::A1SpecialKind::EngineeringTeam | sta_content::A1SpecialKind::Stasis))
        && usable
        || matches!(kind, sta_sim::specials::SpecialKind::A2(sta_content::A2Target::Entity | sta_content::A2Target::Point))
            && usable
        || (kind == sta_sim::specials::SpecialKind::Replace && model::special_targeted(feed, members) == Some(true))
}

pub(super) fn target_mode_available(feed: &HudFeed, mode: TargetMode) -> bool {
    if matches!(mode, TargetMode::Guard | TargetMode::Patrol | TargetMode::RepairOther) {
        return feed.selected_units().into_iter().any(|unit| target_user(feed, mode, unit));
    }
    let c = commands::shared(feed);
    match mode {
        TargetMode::Move => c.move_order,
        TargetMode::Guard | TargetMode::Patrol | TargetMode::RepairOther => unreachable!("handled above"),
        TargetMode::Attack => c.attack,
        TargetMode::Mine => c.mine,
        TargetMode::Rally => c.rally,
        TargetMode::Colonize => c.colonize,
        TargetMode::Transport => commands::transport_can_aim(feed, &c),
        TargetMode::HeroTransport => commands::rules::TransportCommand::is_rail(feed)
            && feed.selected_units().into_iter().any(|u| u.owner == feed.player && u.hull[0] > sta_core::Fixed::ZERO
                && !u.flags.contains(UnitFlags::DYING) && feed.view.a1_hero_flags.can_arm(u.id)),
        TargetMode::TransportAttack => c.transport_attack_ready,
        TargetMode::Repair => c.repair,
        TargetMode::Decommission => c.decommission,
        TargetMode::RailSpecial(position) => stock::a1::speed::special_can_aim(feed, position),
        TargetMode::Special(key) => c.specials.iter().any(|&(s, kind)| s == key && aimed_ready(feed, kind, &commands::special_members(feed, key))),
        TargetMode::WeaponPick(weapon) => special_hotkeys::weapon_special(feed, weapon)
            .is_some_and(|special| aimed_ready(feed, special.kind, &special.members)),
        TargetMode::TradeSource | TargetMode::TradeDestination => feed.own_selection().iter().any(|id| {
            feed.view.unit(*id).is_some_and(|u| feed.cargo_ship(u))
        }),
    }
}

/// For the headless mission run: the Armada I rail's transport button for `feed`'s selection (its look,
/// `None` without the button) and the orders its pick sends on a click at `target`.
pub fn a1_rail_transport(feed: &HudFeed, target: EntityId) -> (Option<model::Look>, Option<Vec<Order>>) {
    let look = stock::a1::speed::buttons(feed, None).into_iter()
        .find(|b| b.act == Act::Target(TargetMode::Transport)).map(|b| b.look);
    (look, target_order(feed, TargetMode::Transport, Some(target), None).map(|(orders, _)| orders))
}

/// Whether the player may pick `id` to guard: a live craft or station, an enemy's only where the sim takes
/// it ([`sta_sim::orders::takes_any_ward`]). Empty space is no ward: the pick stays armed (measured).
fn guard_ward(feed: &HudFeed, id: EntityId) -> bool {
    let (Some(u), Some(db)) = (feed.view.unit(id), feed.content.as_deref()) else { return false };
    let Some(def) = db.unit(u.def) else { return false };
    sta_sim::orders::can_guard(Some(db), EntityKind::of_def(def), u.def)
        && model::finished(u) && u.hull[0] > sta_sim::Fixed::ZERO
        && !u.flags.contains(UnitFlags::DYING)
        && (sta_sim::orders::takes_any_ward(db.profile()) || !enemy_target(feed, u.owner))
}

/// Resolve a grid target against the current view, after capability and ownership checks.
pub(super) fn target_order(
    feed: &HudFeed,
    mode: TargetMode,
    target: Option<EntityId>,
    point: Option<SimVec3>,
) -> Option<(Vec<Order>, Vec<EntityId>)> {
    if !target_mode_available(feed, mode) { return None; }
    let mut ids = feed.own_selection();
    if matches!(mode, TargetMode::Guard | TargetMode::Patrol | TargetMode::RepairOther) {
        ids.retain(|&id| feed.view.unit(id).is_some_and(|u| target_user(feed, mode, u)));
    }
    let orders = match mode {
        TargetMode::Move => {
            // One order for the whole selection: the sim's group record places the craft (the client sends no offsets).
            let picked: Vec<EntityId> = ids.iter().copied().filter(|id| feed.view.unit(*id).is_some()).collect();
            if picked.is_empty() { return None; }
            let gate = target.and_then(|t| armed_move_gate(feed, t));
            vec![Order::Move { units: picked, to: gate.or(point)?, queue: false, mode: None }]
        }
        TargetMode::Attack => match target.filter(|&id| !(ids.len() == 1 && ids[0] == id)
            && !feed.content.as_deref().is_some_and(|db| sta_sim::context::armed_attack_takes_the_place(db, &feed.view, &ids, id))) {
            Some(id) => {
                let u = feed.view.unit(id)?;
                if u.flags.contains(UnitFlags::DYING) || u.hull[1] <= sta_sim::Fixed::ZERO || sta_sim::context::under_construction(u) { return None; }
                let any_owner = feed.content.as_deref().filter(|db| sta_sim::context::armed_attack_takes_any_owner(db.profile()));
                let refused = match any_owner {
                    Some(db) => sta_sim::context::attack_refuses_planet(db, &feed.view, &ids, id),
                    // An own unit is attacked as an enemy is. INTERIM, not established: an ally's or a neutral's stays refused.
                    None => u.owner != feed.player && !enemy_target(feed, u.owner),
                };
                if refused { return None; }
                vec![Order::Attack { units: ids.clone(), target: id }]
            }
            // Open space, or the one selected unit itself: an attack at the point under the pointer (Armada II:
            // the unit's own action over a point in attack mode is an attack at that point, and a unit gives no
            // action over itself, so the point under it is taken; read from the executable, static; a latinum
            // field in Roots the same, [`sta_sim::context::attack_takes_the_place`]; the
            // cursor over open space is measured).
            None => vec![Order::AttackPoint { units: ids.clone(), at: point? }],
        },
        TargetMode::Mine => {
            let id = target?;
            let u = feed.view.unit(id)?;
            let db = feed.content.as_deref()?;
            let def = db.unit(u.def)?;
            if def.fleet_policy.ignore_interface { return None; }
            let miners = if !EntityKind::mineable_def(def) {
                // A freighter with a weapon for ships mines an enemy craft by attacking it.
                ids.iter().copied().filter(|&m| sta_sim::context::mines_ships(db, &feed.view, m, id)).collect()
            } else if u.flags.contains(UnitFlags::DYING) {
                return None;
            } else {
                commands::miners(feed, &ids, def)
            };
            if miners.is_empty() { return None; }
            // Only the miners take part: they are the units the order is reported for and whose targets are cleared.
            ids = miners.clone();
            vec![Order::Mine { units: miners, node: id }]
        }
        TargetMode::Colonize => {
            let planet = target?;
            if !colonizable_by(feed, planet) { return None; }
            let db = feed.content.as_deref()?;
            let mut ships = commands::colony_ships(feed, &ids);
            ships.retain(|&ship| sta_sim::context::may_colonize(db, &feed.view, ship, planet));
            if ships.is_empty() { return None; }
            // Only the colony ships take part, as with Mine.
            ids = ships.clone();
            vec![Order::Colonize { units: ships, planet }]
        }
        TargetMode::Transport | TargetMode::TransportAttack => {
            let id = target?;
            if !transport_target(feed, id) { return None; }
            let attack = mode == TargetMode::TransportAttack;
            // A transport attack takes an enemy only, as the sim does (read from the executable, static).
            if attack && !feed.view.unit(id).is_some_and(|t| enemy_target(feed, t.owner)) { return None; }
            // The target is never its own carrier (the sim drops it too); nothing left, nothing to send.
            let carriers: Vec<EntityId> = commands::transporters(feed, &ids, attack)
                .into_iter().filter(|c| *c != id).collect();
            let carriers = commands::in_transport_range(feed, carriers, id);
            if carriers.is_empty() { return None; }
            // The sim checks range and shields for both commands.
            ids = carriers.clone();
            vec![Order::Transport { units: carriers, target: id, attack }]
        }
        TargetMode::HeroTransport => {
            let destination = target?;
            let db = feed.content.as_deref()?;
            let source = ids.iter().copied().find(|&source|
                sta_sim::a1_hero_flags::valid_target(&feed.view, db, feed.player, source, destination))?;
            ids = vec![source];
            vec![Order::TransportHero { source, destination }]
        }
        TargetMode::TradeSource | TargetMode::TradeDestination => {
            let id = target?;
            let station = feed.view.unit(id)?;
            let db = feed.content.as_deref()?;
            let station_def = db.unit(station.def)?;
            if !station.owner.is_player() || station.hull[0] <= sta_core::Fixed::ZERO
                || station.flags.contains(UnitFlags::DYING) || !model::finished(station)
                || !feed.can_trade(station) || station_def.trade_station.is_none()
                || !sta_sim::context::offers_trade_with(db, &feed.view, feed.player, station.owner)
            {
                return None;
            }
            let ships: Vec<EntityId> = ids.iter().copied().filter(|ship| feed.view.unit(*ship).is_some_and(|u| feed.cargo_ship(u))).collect();
            if ships.is_empty() { return None; }
            ids = ships.clone();
            let action = if mode == TargetMode::TradeSource {
                sta_sim::command::TradeAction::Source(id)
            } else {
                sta_sim::command::TradeAction::Destination(id)
            };
            vec![Order::Trade { units: ships, action }]
        }
        TargetMode::Repair => {
            // SIM-41: repair ships aimed at a ship that is not a yard repair it with their beam.
            if let (Some(t), Some(db)) = (target, feed.content.as_deref())
                && !repair_yard(feed, t)
            {
                let rships: Vec<EntityId> = ids.iter().copied().filter(|&id| id != t && feed.view.unit(id).and_then(|u| db.unit(u.def)).is_some_and(|d| d.class.0.eq_ignore_ascii_case("repairship"))).collect();
                if !rships.is_empty() {
                    ids = rships.clone();
                    return Some((vec![Order::Repair { units: rships, yard: Some(t) }], ids));
                }
            }
            let ships = commands::repairers(feed, &ids);
            if ships.is_empty() { return None; }
            // A yard under the cursor is the one asked for; anywhere else the sim picks the best (SIM-40).
            // Whether the ship needs repair and the yard repairs is the sim's to judge.
            let yard = target.filter(|&id| repair_yard(feed, id));
            if target.is_some() && yard.is_none() && point.is_none() { return None; }
            ids = ships.clone();
            vec![Order::Repair { units: ships, yard }]
        }
        TargetMode::RepairOther => {
            let target = target?;
            let unit = feed.view.unit(target)?;
            if !sta_sim::context::is_friend(&feed.view, feed.player, unit.owner)
                || !feed.content.as_deref().is_some_and(|db| sta_sim::context::repair_ship_target(db, &feed.view, target))
            {
                return None;
            }
            ids.retain(|&id| id != target);
            if ids.is_empty() { return None; }
            vec![Order::Repair { units: ids.clone(), yard: Some(target) }]
        }
        TargetMode::Decommission => {
            // A yard under the cursor is the one asked for; anywhere else the sim picks, or recycles in place.
            let own: Vec<EntityId> = ids.iter().copied().filter(|&id| feed.view.unit(id).is_some_and(|u| u.owner == feed.player)).collect();
            if own.is_empty() { return None; }
            let yard = target.filter(|&id| decommission_yard(feed, id));
            if target.is_some() && yard.is_none() && point.is_none() { return None; }
            ids = own.clone();
            vec![Order::Decommission { units: own, yard }]
        }
        TargetMode::Patrol => {
            // One order a craft: its loop runs between where it is now and the point clicked
            // (measured on the original). Any point on the ground, also over a unit.
            let to = point?;
            let orders: Vec<Order> = ids.iter().filter_map(|&id| feed.view.unit(id))
                .filter(|u| u.pos != to)
                .map(|u| Order::Patrol { units: vec![u.id], points: vec![u.pos, to] })
                .collect();
            if orders.is_empty() { return None; }
            orders
        }
        TargetMode::Guard => {
            let ward = target?;
            if !guard_ward(feed, ward) { return None; }
            let guards: Vec<EntityId> = ids.iter().copied().filter(|&id| id != ward).collect();
            if guards.is_empty() { return None; }
            ids = guards.clone();
            vec![Order::Guard { units: guards, ward }]
        }
        TargetMode::Rally => {
            let at = match target.and_then(|id| feed.view.unit(id).filter(|u| !u.flags.contains(UnitFlags::DYING)).map(|_| id)) {
                Some(id) => Target::Entity(id),
                None => Target::Point(point?),
            };
            vec![Order::Rally { builders: ids.clone(), at }]
        }
        TargetMode::Special(key) => {
            let special = commands::palette_specials(feed).into_iter().find(|s| s.key == key)?;
            return special_target_orders(feed, &special, target, point);
        }
        TargetMode::WeaponPick(weapon) => return special_target_orders(feed, &special_hotkeys::weapon_special(feed, weapon)?, target, point),
        TargetMode::RailSpecial(position) => return stock::a1::speed::special_orders(feed, position, target, point),
    };
    Some((orders, ids))
}

/// The orders a pick of `target` (an object) or `point` gives for the aimed special `special`: its givers,
/// each at its own slot.
pub(super) fn special_target_orders(
    feed: &HudFeed,
    special: &commands::PaletteSpecial,
    target: Option<EntityId>,
    point: Option<SimVec3>,
) -> Option<(Vec<Order>, Vec<EntityId>)> {
    let kind = special.kind;
    let mut members = commands::special_givers(feed, special, commands::SpecialPress::Aimed);
    let at = match kind {
        sta_sim::specials::SpecialKind::A1(sta_content::A1SpecialKind::Stasis) => Target::Point(point?),
        sta_sim::specials::SpecialKind::A2(sta_content::A2Target::Point) => {
            if let Some(target) = target && feed.content.as_deref().is_some_and(|db| {
                members.iter().all(|&(id, slot)| sta_sim::specials::a2_special_can_snap_to_entity(&feed.view, db, id, slot))
            }) {
                Target::Entity(target)
            } else {
                Target::Point(point?)
            }
        }
        sta_sim::specials::SpecialKind::A1(sta_content::A1SpecialKind::Gemini | sta_content::A1SpecialKind::EngineeringTeam) => {
            let id = target?;
            let u = feed.view.unit(id)?;
            if u.flags.contains(UnitFlags::DYING) { return None; }
            Target::Entity(id)
        }
        sta_sim::specials::SpecialKind::A2(sta_content::A2Target::Entity) => {
            let id = target?;
            let u = feed.view.unit(id)?;
            if u.flags.contains(UnitFlags::DYING) { return None; }
            Target::Entity(id)
        }
        _ => match target.and_then(|id| feed.view.unit(id).filter(|u| !u.flags.contains(UnitFlags::DYING)).map(|_| id)) {
            Some(id) => Target::Entity(id),
            None => Target::Point(point?),
        },
    };
    // Armada II family: with two or more units selected, a selected unit that is the pick's target does not fire
    // at itself; the others do (read from the executables and the hooks, static).
    if let Target::Entity(picked) = at
        && commands::rules::MergedLists::of_feed(feed).is_some()
        && feed.own_selection().len() >= 2
    {
        members.retain(|&(id, _)| id != picked);
    }
    if members.is_empty() { return None; }
    if matches!(kind, sta_sim::specials::SpecialKind::A1(_))
        && !members.iter().any(|&(id, slot)| feed.content.as_deref().is_some_and(|db|
            sta_sim::specials::a1_special_target_ok(&feed.view, db, id, slot, at))) {
        return None;
    }
    if matches!(kind, sta_sim::specials::SpecialKind::A2(_))
        && !members.iter().any(|&(id, slot)| feed.content.as_deref().is_some_and(|db|
            sta_sim::specials::a2_special_target_ok(&feed.view, db, id, slot, at))) {
        return None;
    }
    Some((model::aimed_special_orders(feed, &members, at), members.iter().map(|&(id, _)| id).collect()))
}

/// A yard the HUD may name in `Order::Decommission`: a live, finished station of the player's own that
/// takes decommissioned ships (`decommissionFacility` as the loader resolves it per profile; the sim's gate, SIM-45, read from the view).
fn decommission_yard(feed: &HudFeed, id: EntityId) -> bool {
    let (Some(db), Some(y)) = (feed.content.as_deref(), feed.view.unit(id)) else { return false };
    !y.flags.contains(UnitFlags::DYING)
        && y.hull[0] > sta_sim::Fixed::ZERO
        && y.progress.is_none_or(|p| p >= sta_sim::Fixed::ONE)
        && y.owner == feed.player
        && db.unit(y.def).is_some_and(|d| EntityKind::of_def(d) == EntityKind::Station && d.repair.decommission_facility == Some(true))
}

/// A live, finished repair yard the selected ships may use.
fn repair_yard(feed: &HudFeed, id: EntityId) -> bool {
    feed.content.as_deref().is_some_and(|db| sta_sim::context::repair_yard_for(db, &feed.view, feed.player, id))
}

/// A live, crew-capable ship or station. Armada I also excludes Gemini copies.
fn transport_target(feed: &HudFeed, target: EntityId) -> bool {
    let (Some(db), Some(t)) = (feed.content.as_deref(), feed.view.unit(target)) else { return false };
    let Some(def) = db.unit(t.def) else { return false };
    !t.flags.contains(UnitFlags::DYING)
        && t.hull[0] > sta_sim::Fixed::ZERO
        && matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station)
        && def.planet_role.is_none()
        && t.crew.is_some_and(|c| c[1] >= sta_sim::Fixed::ONE)
        && (!commands::rules::TransportCommand::is_rail(feed) || feed.view.a1_specials.copies.binary_search(&target).is_err())
}

/// The sim's `Order::Colonize` gate on the planet, read from the view: a live
/// colonizable Producer planet. Which ship may take it, by the planet's owner and
/// colonizer and the ship's own state, is `sta_sim::context::may_colonize`.
/// Evidence: the sim's gate (SIM-30), unchanged and shared with the HUD; read from the sim's stated rule.
fn colonizable_by(feed: &HudFeed, planet: EntityId) -> bool {
    let (Some(db), Some(p)) = (feed.content.as_deref(), feed.view.unit(planet)) else { return false };
    !p.flags.contains(UnitFlags::DYING)
        && p.hull[0] > sta_sim::Fixed::ZERO
        && db.unit(p.def).is_some_and(|d| sta_sim::colony::is_colonizable_planet(db, d))
}

pub(super) fn enemy_target(feed: &HudFeed, owner: sta_sim::PlayerId) -> bool {
    if owner == feed.player || !owner.is_player() { return false; }
    let mine = feed.view.player(feed.player);
    let theirs = feed.view.player(owner);
    if let (Some(m), Some(t)) = (mine, theirs)
        && m.team == t.team { return false; }
    let relation = mine.and_then(|m| m.relations.iter().find(|(id, _)| *id == owner).map(|(_, relation)| *relation))
        .or_else(|| theirs.and_then(|t| t.relations.iter().find(|(id, _)| *id == feed.player).map(|(_, relation)| *relation)));
    match relation {
        Some(sta_sim::view::Relation::Enemy) | None => true,
        Some(_) => false,
    }
}

fn record_move_target(targets: &mut OrderTargets, order: &Order) {
    if let Order::Move { units, to, .. } = order {
        for id in units { targets.0.insert(*id, *to); }
    }
}

pub(super) fn clear_order_targets(targets: &mut OrderTargets, units: &[EntityId]) {
    for id in units { targets.0.remove(id); }
}

pub(super) fn ground_point(ray: Ray3d, y: f32) -> Option<SimVec3> {
    let dir = *ray.direction;
    if dir.y.abs() < 1e-4 {
        return None;
    }
    let t = (y - ray.origin.y) / dir.y;
    if t <= 0.0 {
        return None;
    }
    let hit = ray.origin + dir * t;
    Some(SimVec3::from_f32([hit.x, y, -hit.z]))
}

#[cfg(test)]
mod target_tests {
    use super::*;
    use crate::sim_link::{Selection, SelectionChanged, SimLink};
    use super::super::model::Page;
    use super::super::panels::GridCell;
    use super::super::press::{press, rotate_placement};
    use super::super::super::theme::ButtonClicked;
    use bevy::ecs::system::RunSystemOnce;
    use sta_sim::view::{PlayerView, Relation, UnitView};
    use sta_sim::{Fixed, PlayerId, TeamId, WorldView};
    use std::sync::Arc;
    use crate::input::select::AimState;
    use crate::render::units::SelectRadius;
    use crate::sim_link::SimEntity;
    use crate::sim_link::CommandQueue;

    fn feed(selected: &[u32]) -> HudFeed {
        let db = sta_content::fake::db();
        let make = |id, odf, owner| UnitView {
            id: EntityId(id), def: db.key(odf).unwrap(), owner: PlayerId(owner),
            pos: SimVec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE, progress: None,
        };
        HudFeed {
            view: Arc::new(WorldView { units: vec![make(1, "fx_cruiser", 1), make(2, "fx_miner", 1), make(3, "fx_yard", 1), make(4, "fx_cruiser", 2), make(5, "fx_moon", 255)], ..Default::default() }),
            player: PlayerId(1), selected: selected.iter().copied().map(EntityId).collect(), content: Some(Arc::new(db)), ..Default::default()
        }
    }

    /// `feed` under Armada I's game family.
    fn a1_feed(selected: &[u32]) -> HudFeed {
        let fake = sta_content::fake::db();
        let profile = sta_content::Profile::Sta1Classic;
        let mut builder = sta_content::ContentDb::builder().profile(profile).features(profile.features());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() { builder = builder.unit(unit.clone()); }
        HudFeed { content: Some(Arc::new(builder.build().unwrap())), ..feed(selected) }
    }

    #[test]
    fn patrol_and_guard_picks_give_their_orders_and_cursors() {
        let at = SimVec3::from_f32([10.0, 0.0, 20.0]);
        let p = Some(at);
        for f in [feed(&[1]), a1_feed(&[1])] {
            assert!(target_mode_available(&f, TargetMode::Patrol) && target_mode_available(&f, TargetMode::Guard));
            // Patrol: each craft loops between where it is and the point clicked.
            let (orders, ids) = target_order(&f, TargetMode::Patrol, Some(EntityId(4)), p).unwrap();
            assert!(matches!(orders.as_slice(), [Order::Patrol { units, points }] if units == &[EntityId(1)] && points == &[SimVec3::ZERO, at]), "{orders:?}");
            assert_eq!(ids, [EntityId(1)]);
            // Guard: an own station or craft; empty space and a moon give nothing (the pick stays armed).
            assert!(matches!(target_order(&f, TargetMode::Guard, Some(EntityId(3)), p).unwrap().0.as_slice(),
                [Order::Guard { units, ward: EntityId(3) }] if units == &[EntityId(1)]));
            assert!(target_order(&f, TargetMode::Guard, Some(EntityId(2)), p).is_some());
            assert!(target_order(&f, TargetMode::Guard, None, p).is_none());
            assert!(target_order(&f, TargetMode::Guard, Some(EntityId(5)), p).is_none());
            assert!(target_order(&f, TargetMode::Guard, Some(EntityId(1)), p).is_none(), "not its own ward");
        }
        // An enemy craft is a ward in the originals, not in STA64's own content, as in the sim.
        for f in [a1_feed(&[1]), a2_feed(&[1])] {
            assert!(target_order(&f, TargetMode::Guard, Some(EntityId(4)), p).is_some());
        }
        assert!(target_order(&feed(&[1]), TargetMode::Guard, Some(EntityId(4)), p).is_none());
        // Stations get neither.
        assert!(!target_mode_available(&a1_feed(&[3]), TargetMode::Patrol));
        assert!(!target_mode_available(&a1_feed(&[3]), TargetMode::Guard));
        assert_eq!(armed_cursor_name(false, TargetMode::Patrol, true), "c_patrol");
        assert_eq!(armed_cursor_name(false, TargetMode::Guard, true), "c_guard");
        assert_eq!(armed_cursor_name(false, TargetMode::Guard, false), crate::ui::cursor::FIRST_ROW);
    }

    fn trade_feed() -> HudFeed {
        let fake = sta_content::fake::db();
        let mut builder = sta_content::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_cruiser" {
                unit.raw = Arc::new(sta_odf::resolve("fx_cruiser", &mut |_| Some("cargo_ship = 1".into())).unwrap());
                unit.trade_cargo_capacity = Some(Fixed::from_int(150));
            }
            if unit.odf == "fx_yard" {
                unit.trade_station = Some(sta_content::TradeStationDef {
                    transfer_rate: Fixed::ONE, profit_share: Fixed::ZERO, goods: Vec::new(),
                });
            }
            builder = builder.unit(unit);
        }
        let db = Arc::new(builder.build().unwrap());
        let make = |id, odf| UnitView {
            id: EntityId(id), def: db.key(odf).unwrap(), owner: PlayerId(if id == 1 { 1 } else { 2 }),
            pos: SimVec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE, progress: None,
        };
        HudFeed {
            view: Arc::new(WorldView { units: vec![make(1, "fx_cruiser"), make(3, "fx_yard")], ..Default::default() }),
            player: PlayerId(1), selected: vec![EntityId(1)], content: Some(db), ..Default::default()
        }
    }

    #[test]
    fn authored_start_trade_target_dispatches_in_ecs_to_a_finished_station() {
        use crate::ui::hud::stock::commands::{NativeCommand, NativeCommands};

        let feed = trade_feed();
        let mut native = NativeCommands::default();
        native.groups.push("trade".into());
        native.commands.insert("strade".into(), NativeCommand {
            odf: "strade.odf".into(), command: "START_TRADE".into(), button: "strade".into(),
            preferred: Some([0, 0]), menu: Some("trade".into()), source: vec!["cargo_ship".into()], param: None,
            ..Default::default()
        });
        let authored = stock::buttons(&feed, Page::Native(0), &native);
        assert!(authored.iter().any(|button| button.act == Act::Target(TargetMode::TradeSource)));

        let mut app = click_app(feed, HudState { targeting: Some(TargetMode::TradeSource), ..Default::default() }, 0.0);
        app.world_mut().spawn((SimEntity(EntityId(3)), SelectRadius(10.0), GlobalTransform::default()));
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(),
            [CommandKind::Order(Order::Trade { units, action: sta_sim::command::TradeAction::Source(EntityId(3)) })]
                if units == &[EntityId(1)]));

        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::TradeDestination);
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().reset(MouseButton::Left);
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(),
            [CommandKind::Order(Order::Trade { units, action: sta_sim::command::TradeAction::Destination(EntityId(3)) })]
                if units == &[EntityId(1)]));
    }

    fn player(id: u8, team: u8, relation: Option<Relation>) -> PlayerView {
        PlayerView { crew: None, id: PlayerId(id), team: TeamId(team), resources: Vec::new(), officers: [Fixed::ZERO; 2], eliminated: false,
            relations: relation.map(|r| vec![(PlayerId(if id == 1 { 2 } else { 1 }), r)]).unwrap_or_default() }
    }

    fn mine_available(f: &HudFeed) -> bool { target_mode_available(f, TargetMode::Mine) }

    #[test]
    fn roots_transport_attack_uses_only_ready_carriers_with_assault_or_zero_weld() {
        let fake = sta_content::fake::db();
        let mut builder = sta_content::ContentDb::builder()
            .profile(sta_content::Profile::Fo4)
            .features(sta_content::Profile::Fo4.features());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            // The capture command stays with the Roots craft that had it (interim, `boarding::attack_offered`).
            if unit.odf == "fx_cruiser" { unit.transport.welding_anim_speed = Some(Fixed::ZERO); }
            builder = builder.unit(unit);
        }
        let mut f = feed(&[1, 2]);
        f.content = Some(Arc::new(builder.build().unwrap()));
        let view = Arc::make_mut(&mut f.view);
        view.units[0].crew = Some([Fixed::from_int(40), Fixed::from_int(50)]);
        view.units[1].crew = Some([Fixed::from_int(40), Fixed::from_int(50)]);
        view.units[3].crew = Some([Fixed::from_int(30), Fixed::from_int(50)]);
        view.units[3].shields = [[Fixed::from_int(50), Fixed::from_int(50)]; 4];
        view.players = vec![player(1, 1, None), player(2, 2, None)];
        assert_eq!(armed_cursor_name(false, TargetMode::TransportAttack, true), "c_capture");
        assert_eq!(armed_cursor_name(false, TargetMode::TransportAttack, false), "c_nocapture");
        assert!(matches!(target_order(&f, TargetMode::TransportAttack, Some(EntityId(4)), None),
            Some((orders, ids)) if ids == vec![EntityId(1)]
                && matches!(orders.as_slice(), [Order::Transport { units, target: EntityId(4), attack: true }] if units == &[EntityId(1)])));
        assert!(matches!(target_order(&f, TargetMode::Transport, Some(EntityId(4)), None),
            Some((orders, _)) if matches!(orders.as_slice(), [Order::Transport { attack: false, .. }])));
        f.selected = vec![EntityId(2)];
        assert!(!target_mode_available(&f, TargetMode::TransportAttack));
        assert!(target_order(&f, TargetMode::TransportAttack, Some(EntityId(4)), None).is_none());
        f.selected = vec![EntityId(1)];
        assert!(target_order(&f, TargetMode::TransportAttack, Some(EntityId(1)), None).is_none());
        // An own ship short of crew takes a transport and no transport attack.
        Arc::make_mut(&mut f.view).units[1].crew = Some([Fixed::from_int(10), Fixed::from_int(50)]);
        assert!(target_order(&f, TargetMode::Transport, Some(EntityId(2)), None).is_some());
        assert!(target_order(&f, TargetMode::TransportAttack, Some(EntityId(2)), None).is_none());
    }

    #[test]
    fn repair_targets_a_repair_yard_or_lets_the_sim_choose() {
        let fake = sta_content::fake::db();
        let mut builder = sta_content::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_yard" { unit.repair.repair_facility = Some(true); }
            builder = builder.unit(unit);
        }
        let mut f = feed(&[1, 3]);
        f.content = Some(Arc::new(builder.build().unwrap()));
        let p = Some(SimVec3::from_f32([10.0, 0.0, 20.0]));
        assert!(target_mode_available(&f, TargetMode::Repair), "a craft that can move is selected");
        // The yard under the cursor is named; only the craft of the mixed selection go.
        assert!(matches!(target_order(&f, TargetMode::Repair, Some(EntityId(3)), p), Some((orders, ids))
            if ids == vec![EntityId(1)] && matches!(orders.as_slice(), [Order::Repair { units, yard: Some(EntityId(3)) }] if units == &[EntityId(1)])));
        // Open space: the sim picks the best yard.
        assert!(matches!(target_order(&f, TargetMode::Repair, None, p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Repair { yard: None, .. }])));
        // An enemy ship is no yard: the sim picks instead.
        assert!(matches!(target_order(&f, TargetMode::Repair, Some(EntityId(4)), p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Repair { yard: None, .. }])));
        // A station alone cannot go to a yard.
        assert!(!target_mode_available(&feed(&[3]), TargetMode::Repair));
        assert_eq!(armed_cursor_name(false, TargetMode::Repair, true), "c_repair");
    }

    #[test]
    fn stock_a2_repair_and_priority_repair_both_dispatch_directly() {
        use crate::shared::keys::KeyBindings;
        let mut feed = feed(&[1]);
        let fake = feed.content.take().unwrap();
        let mut builder = sta_content::ContentDb::builder().profile(sta_content::Profile::Sta2Classic);
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() { builder = builder.unit(unit.clone()); }
        feed.content = Some(Arc::new(builder.build().unwrap()));
        let mut app = click_app(feed, HudState::default(), 0.0);
        app.add_message::<ButtonClicked>()
            .add_message::<SelectionChanged>()
            .init_resource::<KeyBindings>()
            .init_resource::<Selection>();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyR);
        app.world_mut().run_system_once(press).unwrap();
        assert_eq!(app.world().resource::<HudState>().targeting, None);
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(),
            [CommandKind::Order(Order::Repair { yard: None, .. })]));

        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ShiftLeft);
        app.world_mut().run_system_once(press).unwrap();
        assert_eq!(app.world().resource::<HudState>().targeting, None);
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(),
            [CommandKind::Order(Order::PriorityRepair { yard: None, .. })]));
    }

    /// SIM-45: DECOMMISSION names a decommission yard under the cursor, else lets the sim choose.
    #[test]
    fn decommission_targets_a_yard_or_lets_the_sim_choose() {
        let fake = sta_content::fake::db();
        let mut builder = sta_content::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_yard" { unit.repair.decommission_facility = Some(true); }
            builder = builder.unit(unit);
        }
        let mut f = feed(&[1]);
        f.content = Some(Arc::new(builder.build().unwrap()));
        let p = Some(SimVec3::from_f32([10.0, 0.0, 20.0]));
        assert!(target_mode_available(&f, TargetMode::Decommission));
        assert!(matches!(target_order(&f, TargetMode::Decommission, Some(EntityId(3)), p), Some((orders, ids))
            if ids == vec![EntityId(1)] && matches!(orders.as_slice(), [Order::Decommission { units, yard: Some(EntityId(3)) }] if units == &[EntityId(1)])));
        assert!(matches!(target_order(&f, TargetMode::Decommission, None, p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Decommission { yard: None, .. }])));
        // An enemy's ship is no yard: the sim picks.
        assert!(matches!(target_order(&f, TargetMode::Decommission, Some(EntityId(4)), p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Decommission { yard: None, .. }])));
        assert_eq!(armed_cursor_name(false, TargetMode::Decommission, true), "c_decommission");
    }

    /// SIM-41: a repair ship aimed at a ship that is not a yard is sent to repair it; aimed at a yard it
    /// goes there itself.
    #[test]
    fn repair_ships_aimed_at_a_ship_repair_it() {
        let fake = sta_content::fake::db();
        let mut builder = sta_content::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_yard" { unit.repair.repair_facility = Some(true); }
            if unit.odf == "fx_cruiser" { unit.class = sta_content::ClassLabel::new("repairship"); }
            builder = builder.unit(unit);
        }
        let mut f = feed(&[1]);
        f.content = Some(Arc::new(builder.build().unwrap()));
        let p = Some(SimVec3::from_f32([10.0, 0.0, 20.0]));
        assert!(matches!(target_order(&f, TargetMode::Repair, Some(EntityId(4)), p), Some((orders, ids))
            if ids == vec![EntityId(1)] && matches!(orders.as_slice(), [Order::Repair { units, yard: Some(EntityId(4)) }] if units == &[EntityId(1)])));
        // At a yard it is a yard repair as before.
        assert!(matches!(target_order(&f, TargetMode::Repair, Some(EntityId(3)), p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Repair { yard: Some(EntityId(3)), .. }])));
    }


    /// The Armada II family's repair ships repair stations too.
    #[test]
    fn repair_other_takes_a_station_where_repair_ships_repair_them() {
        use sta_content::Profile;
        for profile in Profile::ALL {
            let fake = sta_content::fake::db();
            let mut builder = sta_content::ContentDb::builder().profile(profile).features(profile.features());
            for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
            for mut unit in fake.units().cloned() {
                if unit.odf == "fx_cruiser" { unit.class = sta_content::ClassLabel::new("repairship"); }
                builder = builder.unit(unit);
            }
            let f = HudFeed { content: Some(Arc::new(builder.build().unwrap())), ..feed(&[1]) };
            let taken = |target| target_order(&f, TargetMode::RepairOther, Some(EntityId(target)), Some(SimVec3::ZERO)).is_some();
            assert!(taken(2), "{profile:?}: a craft");
            assert_eq!(taken(3), profile.is_armada2(), "{profile:?}: a station");
            assert!(!taken(5), "{profile:?}: a moon");
        }
    }

    #[test]
    fn target_actions_make_supported_orders() {
        let p = Some(SimVec3::from_f32([10.0, 0.0, 20.0]));
        let f = feed(&[1]);
        assert!(matches!(target_order(&f, TargetMode::Move, None, p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Move { units, to, .. }] if units == &[EntityId(1)] && Some(*to) == p)));
        assert!(matches!(target_order(&f, TargetMode::Attack, Some(EntityId(4)), p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Attack { target: EntityId(4), .. }])));
        assert!(target_order(&f, TargetMode::Attack, Some(EntityId(99)), p).is_none());
        // #1151: open space, and the one selected unit itself, are an attack at the point.
        for target in [None, Some(EntityId(1))] {
            assert!(matches!(target_order(&f, TargetMode::Attack, target, p), Some((orders, ids))
                if ids == [EntityId(1)] && matches!(orders.as_slice(), [Order::AttackPoint { units, at }] if units == &[EntityId(1)] && Some(*at) == p)));
        }
        assert!(target_order(&f, TargetMode::Attack, None, None).is_none(), "no point under the pointer");
        // An own unit other than the one selected is attacked (#1151, measured).
        assert!(matches!(target_order(&f, TargetMode::Attack, Some(EntityId(2)), p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Attack { target: EntityId(2), .. }])));
        let f = feed(&[2]);
        assert!(matches!(target_order(&f, TargetMode::Mine, Some(EntityId(5)), p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Mine { node: EntityId(5), .. }])));
        assert!(target_order(&f, TargetMode::Mine, Some(EntityId(4)), p).is_none());
        // A mixed selection: Mine is offered and only the miner receives the order.
        let f = feed(&[1, 2]);
        assert!(mine_available(&f));
        assert!(matches!(target_order(&f, TargetMode::Mine, Some(EntityId(5)), p), Some((orders, ids)) if ids == [EntityId(2)] && matches!(orders.as_slice(), [Order::Mine { units, node: EntityId(5) }] if units == &[EntityId(2)])));
        // No miner among the selection: no order.
        assert!(target_order(&feed(&[1]), TargetMode::Mine, Some(EntityId(5)), p).is_none());
        let f = feed(&[3]);
        assert!(matches!(target_order(&f, TargetMode::Rally, None, p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Rally { builders, at: Target::Point(_) }] if builders == &[EntityId(3)])));
        assert!(matches!(target_order(&f, TargetMode::Rally, Some(EntityId(4)), p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Rally { at: Target::Entity(EntityId(4)), .. }])));
    }

    #[test]
    fn armed_mining_orders_only_the_mobile_freighters_that_can_handle_the_resource() {
        let mut f = feed(&[2, 6]);
        let fake = f.content.take().unwrap();
        let profile = sta_content::Profile::Sta2Classic;
        let mut builder = sta_content::ContentDb::builder().profile(profile).features(profile.features());
        for weapon in fake.weapons() {
            builder = builder.weapon(weapon.clone());
        }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_miner" {
                let mut other = unit.clone();
                other.odf = "fx_other_miner".into();
                builder = builder.unit(other);
                unit.mining_resources = Some([false, true, false, false]);
            }
            builder = builder.unit(unit);
        }
        let db = Arc::new(builder.build().unwrap());
        let mut other = f.view.unit(EntityId(2)).unwrap().clone();
        other.id = EntityId(6);
        other.def = db.key("fx_other_miner").unwrap();
        other.flags = other.flags.with(UnitFlags::BUILDING, true);
        Arc::make_mut(&mut f.view).units.push(other);
        f.content = Some(db);
        assert!(mine_available(&f));
        assert!(target_order(&f, TargetMode::Mine, Some(EntityId(5)), None).is_none());

        let other = Arc::make_mut(&mut f.view).units.last_mut().unwrap();
        other.flags = other.flags.with(UnitFlags::BUILDING, false);
        let (orders, ids) = target_order(&f, TargetMode::Mine, Some(EntityId(5)), None).unwrap();
        assert_eq!(ids, [EntityId(6)]);
        assert_eq!(orders, [Order::Mine { units: vec![EntityId(6)], node: EntityId(5) }]);
    }

    #[test]
    fn a_move_of_several_is_one_order_and_updates_and_clears_waypoint_cache() {
        let mut f = feed(&[1, 2]);
        Arc::make_mut(&mut f.view).units[1].pos = SimVec3::from_f32([100.0, 0.0, 0.0]);
        let to = SimVec3::from_f32([1000.0, 0.0, 0.0]);
        let (orders, ids) = target_order(&f, TargetMode::Move, None, Some(to)).unwrap();
        assert_eq!(ids, [EntityId(1), EntityId(2)]);
        assert_eq!(orders, [Order::Move { units: vec![EntityId(1), EntityId(2)], to, queue: false, mode: None }]);
        let mut cache = crate::shared::selection::OrderTargets::default();
        for order in &orders { record_move_target(&mut cache, order); }
        assert_eq!(cache.0.get(&EntityId(1)), Some(&to));
        assert_eq!(cache.0.get(&EntityId(2)), Some(&to));
        clear_order_targets(&mut cache, &ids);
        assert!(cache.0.is_empty());
    }

    #[test]
    fn attack_rejects_known_allies_and_neutral_relations() {
        let mut f = feed(&[1]);
        let p = Some(SimVec3::ZERO);
        Arc::make_mut(&mut f.view).players = vec![player(1, 1, None), player(2, 1, None)];
        assert!(target_order(&f, TargetMode::Attack, Some(EntityId(4)), p).is_none(), "same team");
        Arc::make_mut(&mut f.view).players = vec![player(1, 1, Some(Relation::Ally)), player(2, 2, None)];
        assert!(target_order(&f, TargetMode::Attack, Some(EntityId(4)), p).is_none(), "ally relation");
        Arc::make_mut(&mut f.view).players = vec![player(1, 1, Some(Relation::Neutral)), player(2, 2, None)];
        assert!(target_order(&f, TargetMode::Attack, Some(EntityId(4)), p).is_none(), "neutral relation");
        Arc::make_mut(&mut f.view).players = vec![player(1, 1, Some(Relation::Enemy)), player(2, 2, None)];
        assert!(target_order(&f, TargetMode::Attack, Some(EntityId(4)), p).is_some());
        Arc::make_mut(&mut f.view).units.iter_mut().find(|u| u.id == EntityId(4)).unwrap().owner = sta_sim::PlayerId(253);
        assert!(target_order(&f, TargetMode::Attack, Some(EntityId(4)), p).is_none(), "nonplayer neutral");
    }

    /// The Armada II family's armed Attack takes a unit of any owner, so its cursor gives no disguise
    /// away; a planet only with a craft that may attack planets.
    #[test]
    fn armed_attack_takes_every_owner_in_the_armada_two_family() {
        use sta_content::Profile;
        let p = Some(SimVec3::ZERO);
        let fake = sta_content::fake::db();
        for profile in Profile::ALL {
            for bombards in [false, true] {
                let mut builder = sta_content::ContentDb::builder().profile(profile).features(profile.features());
                for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
                for unit in fake.units() {
                    let mut unit = unit.clone();
                    unit.stats.can_attack_planets = Some(bombards);
                    if unit.odf == "fx_moon" { unit.class.0 = "planet".into(); }
                    builder = builder.unit(unit);
                }
                let mut f = HudFeed { content: Some(Arc::new(builder.build().unwrap())), ..feed(&[1]) };
                let takes = |f: &HudFeed, id| target_order(f, TargetMode::Attack, Some(EntityId(id)), p).is_some();
                for relation in [Relation::Ally, Relation::Neutral, Relation::Enemy] {
                    Arc::make_mut(&mut f.view).players = vec![player(1, 1, Some(relation)), player(2, 2, None)];
                    assert_eq!(takes(&f, 4), profile.is_armada2() || relation == Relation::Enemy, "{profile:?} {relation:?}");
                }
                assert_eq!(takes(&f, 5), profile.is_armada2() && bombards, "{profile:?}: a planet, bombards {bombards}");
            }
        }
    }

    #[test]
    fn stale_and_disabled_selection_cannot_emit_target_orders() {
        let p = Some(SimVec3::ZERO);
        let mut f = feed(&[1]);
        Arc::make_mut(&mut f.view).units[0].flags = UnitFlags::SELECTABLE.with(UnitFlags::ENGINES_OFF, true);
        assert!(target_order(&f, TargetMode::Move, None, p).is_none());
        f.selected = vec![EntityId(99)];
        assert!(target_order(&f, TargetMode::Attack, Some(EntityId(4)), p).is_none());
        f.selected = vec![EntityId(3)];
        Arc::make_mut(&mut f.view).units[2].owner = PlayerId(2);
        assert!(target_order(&f, TargetMode::Rally, None, p).is_none());
    }

    #[test]
    fn armed_cursor_uses_the_click_order_and_respects_capture() {
        let mut world = World::new();
        world.insert_resource(feed(&[1]));
        world.insert_resource(HudState { targeting: Some(TargetMode::Attack), ..Default::default() });
        world.insert_resource(HudPointer(false));
        world.insert_resource(ghost::PlacementBounds::default());
        world.insert_resource(crate::ui::cursor::WantedCursor::default());
        let aim = AimState {
            cursor: Vec2::ZERO,
            ray: Ray3d::new(Vec3::new(0.0, 100.0, 0.0), Dir3::NEG_Y),
            clip_from_world: Mat4::IDENTITY,
            size: Vec2::new(800.0, 600.0),
        };
        world.insert_resource(Aim(Some(aim)));
        world.spawn((SimEntity(EntityId(4)), SelectRadius(10.0), GlobalTransform::default()));

        let check = |world: &mut World, expected| {
            world.resource_mut::<crate::ui::cursor::WantedCursor>().0 = "c_wormin";
            world.run_system_once(armed_cursor).unwrap();
            assert_eq!(world.resource::<crate::ui::cursor::WantedCursor>().0, expected);
        };
        check(&mut world, "c_attack");
        // A dying unit is not under the pointer: the click is an attack at the point there (#1151), as the cursor says.
        Arc::make_mut(&mut world.resource_mut::<HudFeed>().view).units[3].flags = UnitFlags::DYING;
        check(&mut world, "c_attack");
        // With no own selection nothing is offered.
        world.resource_mut::<HudFeed>().selected.clear();
        check(&mut world, "c_noattack");
        // HUD capture and missing aim force the normal pointer, even if Input ran with stale capture.
        world.resource_mut::<HudPointer>().0 = true;
        check(&mut world, crate::ui::cursor::DEFAULT);
        world.resource_mut::<HudPointer>().0 = false;
        world.resource_mut::<Aim>().0 = None;
        check(&mut world, crate::ui::cursor::DEFAULT);
    }

    #[test]
    fn armed_cursor_names_track_the_order_gate() {
        let p = Some(SimVec3::from_f32([10.0, 0.0, 20.0]));
        for (feed, mode, target, valid, refused) in [
            (feed(&[1]), TargetMode::Move, None, "c_move", "c_nomove"),
            (feed(&[1]), TargetMode::Attack, Some(EntityId(4)), "c_attack", "c_noattack"),
            (feed(&[2]), TargetMode::Mine, Some(EntityId(5)), "c_mining", "c_nomining"),
            (feed(&[3]), TargetMode::Rally, None, "c_rally", "c_nomove"),
        ] {
            assert_eq!(armed_cursor_name(false, mode, target_order(&feed, mode, target, p).is_some()), valid);
            assert_eq!(armed_cursor_name(false, mode, target_order(&feed, mode, Some(EntityId(99)), None).is_some()), refused);
        }
        let stale = feed(&[99]);
        assert_eq!(armed_cursor_name(false, TargetMode::Attack, target_order(&stale, TargetMode::Attack, Some(EntityId(4)), p).is_some()), "c_noattack");
    }

    /// The armed picks' cursors are the action table's rows, valid or refused. With the Armada II table that is all of
    /// them; other content has its own refusal for rally and decommission and the attack pair for a special weapon.
    #[test]
    fn armed_cursors_are_the_action_tables_rows() {
        use crate::ui::cursor::{CursorAction as A, FIRST_ROW, action_cursor};
        let names = |a2, mode| (armed_cursor_name(a2, mode, true), armed_cursor_name(a2, mode, false));
        let row = |row| (action_cursor(row, false), action_cursor(row, true));
        for a2 in [false, true] {
            for (mode, action) in [
                (TargetMode::Move, A::Go), (TargetMode::Attack, A::Attack), (TargetMode::Mine, A::Mine), (TargetMode::Colonize, A::Colonize),
                (TargetMode::Transport, A::Transport), (TargetMode::TransportAttack, A::TransportAttack), (TargetMode::Repair, A::RepairOther),
                (TargetMode::TradeSource, A::StartTrade), (TargetMode::TradeDestination, A::EndTrade),
            ] {
                assert_eq!(names(a2, mode), row(action), "{mode:?}");
            }
        }
        for (mode, action) in [(TargetMode::Rally, A::SetRallyPoint), (TargetMode::Decommission, A::Decommission)] {
            assert_eq!(names(true, mode), (action_cursor(action, false), FIRST_ROW), "{mode:?}");
            assert_eq!(names(false, mode), (action_cursor(action, false), "c_nomove"), "{mode:?}");
        }
        assert_eq!(names(true, TargetMode::Special(0)), row(A::SpecialAttack));
        assert_eq!(names(false, TargetMode::Special(0)), row(A::Attack));
    }

    /// The armed Move command with Alt held: a warp move and its cursor in the Armada II family.
    #[test]
    fn armed_move_with_alt_is_a_warp_move_in_the_armada_two_family() {
        for (mut f, warps) in [(a2_feed(&[1]), true), (a1_feed(&[1]), false)] {
            let db = f.content.take().unwrap();
            let mut builder = sta_content::ContentDb::builder().profile(db.profile()).features(db.features().clone());
            for weapon in db.weapons() { builder = builder.weapon(weapon.clone()); }
            for unit in db.units() {
                let mut unit = unit.clone();
                unit.movement.warp_speed = Fixed::from_int(300);
                builder = builder.unit(unit);
            }
            f.content = Some(Arc::new(builder.build().unwrap()));
            let mut app = click_app(f, HudState { targeting: Some(TargetMode::Move), ..Default::default() }, 500.0);
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::AltLeft);
            app.world_mut().run_system_once(armed_cursor).unwrap();
            assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, if warps { "c_warp" } else { "c_move" });
            app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
            app.world_mut().run_system_once(place_on_click).unwrap();
            let sent = &app.world().resource::<CommandQueue>().0;
            assert!(matches!(sent.as_slice(), [CommandKind::Order(Order::MoveWarp { .. })]) == warps && sent.len() == 1, "{sent:?}");
        }
    }

    /// The armed Move command over a sensor array that holds a transwarp gate open goes into the gate, with its cursor.
    #[test]
    fn armed_move_over_a_transwarp_array_goes_into_its_gate() {
        for (mut f, into) in [(a2_feed(&[1]), true), (a1_feed(&[1]), false)] {
            let db = f.content.take().unwrap();
            let mut builder = sta_content::ContentDb::builder().profile(db.profile()).features(db.features().clone());
            for weapon in db.weapons() { builder = builder.weapon(weapon.clone()); }
            for unit in db.units() { builder = builder.unit(unit.clone()); }
            let mut array = sta_content::UnitDef::new("tw_array", "sensor");
            array.is_transwarp_gate = true;
            let db = Arc::new(builder.unit(array).build().unwrap());
            f.content = Some(db.clone());
            let gate_at = SimVec3::from_f32([700.0, 0.0, 0.0]);
            let view = Arc::make_mut(&mut f.view);
            view.units[2].def = db.key("tw_array").unwrap();
            view.units[4].pos = gate_at;
            view.a1_specials.transwarp_entries = vec![(EntityId(3), EntityId(5))];
            let mut app = click_app(f, HudState { targeting: Some(TargetMode::Move), ..Default::default() }, 0.0);
            app.world_mut().spawn((SimEntity(EntityId(3)), SelectRadius(10.0), GlobalTransform::default()));
            app.world_mut().run_system_once(armed_cursor).unwrap();
            assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, if into { "c_wormin" } else { "c_move" });
            app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
            app.world_mut().run_system_once(place_on_click).unwrap();
            let sent = &app.world().resource::<CommandQueue>().0;
            let [CommandKind::Order(Order::Move { to, .. })] = sent.as_slice() else { panic!("{sent:?}") };
            assert_eq!(*to == gate_at, into);
        }
    }

    /// A new selection drops the armed command in the Armada II family, also one it could take as well.
    #[test]
    fn a_new_selection_drops_an_armed_command_in_the_armada_two_family() {
        for (f, dropped) in [(a2_feed(&[3]), true), (a1_feed(&[3]), false), (feed(&[3]), false)] {
            let mut app = click_app(f, HudState { targeting: Some(TargetMode::Rally), ..Default::default() }, 0.0);
            app.add_message::<SelectionChanged>().add_systems(Update, drop_on_new_selection);
            app.update();
            assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::Rally));
            app.world_mut().write_message(SelectionChanged);
            app.update();
            assert_eq!(app.world().resource::<HudState>().targeting.is_none(), dropped);
        }
    }

    #[test]
    fn multi_yard_clicks_dispatch_one_order_each_through_the_build_palette() {
        let mut feed = feed(&[3, 2, 1]);
        let db = feed.content.as_deref().unwrap().clone();
        let yard = db.key("fx_yard").unwrap();
        for unit in &mut Arc::make_mut(&mut feed.view).units[..3] {
            unit.def = yard;
        }
        let rules = db.rules().clone().with_a2fo_yard_routing(true);
        let what = db.key("fx_cruiser").unwrap();
        feed.content = Some(Arc::new(db.with_rules(rules)));
        let mut app = click_app(feed, HudState::default(), 0.0);
        app.add_message::<ButtonClicked>()
            .add_message::<SelectionChanged>()
            .init_resource::<Selection>();
        let world = app.world_mut();
        let build = world.spawn(GridCell(Act::Build {
            builder: EntityId(3), what, odf: "fx_cruiser".into(), site: false,
        })).id();
        let cancel = world.spawn(GridCell(Act::Cancel(EntityId(3)))).id();
        for _ in 0..5 {
            world.write_message(ButtonClicked(build));
        }
        world.write_message(ButtonClicked(cancel));
        world.run_system_once(press).unwrap();
        let sent = &world.resource::<CommandQueue>().0;
        assert_eq!(sent.len(), 6);
        for (order, id) in sent.iter().zip([3, 2, 1, 3, 2]) {
            assert_eq!(*order, CommandKind::Order(Order::Build { builder: EntityId(id), what, at: None }));
        }
        assert_eq!(sent[5], CommandKind::Order(Order::Stop { units: vec![EntityId(3)] }));
    }

    fn click_app(feed: HudFeed, state: HudState, x: f32) -> App {
        let mut app = App::new();
        app.add_message::<OrderIssued>()
            .add_message::<OrderRefused>()
            .add_message::<Notice>()
            .insert_resource(feed)
            .insert_resource(state)
            .insert_resource(Aim(Some(AimState {
                cursor: Vec2::ZERO,
                ray: Ray3d::new(Vec3::new(x, 100.0, 0.0), Dir3::NEG_Y),
                clip_from_world: Mat4::IDENTITY,
                size: Vec2::new(800.0, 600.0),
            })))
            .insert_resource(HudPointer(false))
            .init_resource::<ghost::PlacementBounds>()
            .init_resource::<crate::ui::cursor::WantedCursor>()
            .init_resource::<CommandQueue>()
            .init_resource::<OrderTargets>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>();
        app
    }

    #[test]
    fn armed_attack_cursor_and_click_agree_on_valid_and_refused_targets() {
        let mut app = click_app(feed(&[1]), HudState { targeting: Some(TargetMode::Attack), ..Default::default() }, 0.0);
        app.world_mut().spawn((SimEntity(EntityId(4)), SelectRadius(10.0), GlobalTransform::default()));
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_attack");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::Attack { target: EntityId(4), .. })]));
        assert!(app.world().resource::<HudState>().targeting.is_none());

        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Attack);
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        // A dying unit is not under the pointer: cursor and click agree on an attack at the point (#1151).
        Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).units[3].flags = UnitFlags::DYING;
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_attack");
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::AttackPoint { .. })]));
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Attack);

        Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).units[3].flags = UnitFlags::SELECTABLE;
        Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).visibility = vec![(PlayerId(1), vec![EntityId(1)])];
        app.insert_resource(crate::shared::local_player::LocalPlayer(Some(PlayerId(1))));
        // An enemy the player does not see is not under the pointer: the click is on open space, an attack at the
        // point (#1151), and the cursor says so.
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_attack");
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::AttackPoint { units, .. })] if units == &[EntityId(1)]));
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Attack);

        // A stale selection is cleared by the existing click path before presentation.
        app.world_mut().resource_mut::<HudFeed>().selected = vec![EntityId(99)];
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<HudState>().targeting.is_none());
        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Attack);
        app.world_mut().resource_mut::<HudFeed>().selected = vec![EntityId(1)];
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().reset_all();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::Attack), "Esc is the menu's key");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Right);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<HudState>().targeting.is_none());
    }

    /// Esc disarms nothing, so the command button must, in every profile, for a command and for a placement.
    #[test]
    fn a_right_click_disarms_a_command_and_a_placement_in_every_profile() {
        use sta_content::Profile;
        for profile in [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let mut feed = feed(&[1]);
            let fake = feed.content.take().unwrap();
            let mut builder = sta_content::ContentDb::builder().profile(profile).features(profile.features());
            for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
            for unit in fake.units() { builder = builder.unit(unit.clone()); }
            feed.content = Some(Arc::new(builder.build().unwrap()));
            let what = feed.content.as_ref().unwrap().key("fx_station").unwrap();
            let placing = || Some(Armed { turns: 0, builder: EntityId(1), what, odf: "fx_station".into() });
            for state in [
                HudState { targeting: Some(TargetMode::Attack), ..Default::default() },
                HudState { targeting: Some(TargetMode::Move), ..Default::default() },
                HudState { placing: placing(), ..Default::default() },
            ] {
                let mut app = click_app(feed.clone(), state, 500.0);
                app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Right);
                app.world_mut().run_system_once(place_on_click).unwrap();
                let state = app.world().resource::<HudState>();
                assert!(state.targeting.is_none() && state.placing.is_none(), "{profile:?}");
                assert!(app.world().resource::<CommandQueue>().0.is_empty(), "{profile:?}: the cancel gives no order");
            }
        }
    }

    #[test]
    fn armada_one_patrol_waypoints_are_laid_with_tab_held_and_looped_on_release() {
        let aim = |app: &mut App, x: f32| app.world_mut().resource_mut::<Aim>().0.as_mut().unwrap().ray = Ray3d::new(Vec3::new(x, 100.0, 0.0), Dir3::NEG_Y);
        let right = |app: &mut App| {
            app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Right);
            app.world_mut().run_system_once(place_on_click).unwrap();
            app.world_mut().resource_mut::<ButtonInput<MouseButton>>().reset_all();
        };
        let armed = || HudState { targeting: Some(TargetMode::Patrol), ..Default::default() };
        // The Armada II family sends a laid path with the armed command too.
        for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
            let mut app = click_app(feed_as(&[1], profile), armed(), 300.0);
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Tab);
            right(&mut app);
            aim(&mut app, 500.0);
            right(&mut app);
            assert!(app.world().resource::<CommandQueue>().0.is_empty(), "{profile:?}: nothing is ordered while the key is held");
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::Tab);
            app.world_mut().run_system_once(place_on_click).unwrap();
            assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(),
                [CommandKind::Order(Order::Patrol { units, points })] if units == &[EntityId(1)] && points.len() == 2),
                "{profile:?}: {:?}", app.world().resource::<CommandQueue>().0);
        }
        let mut app = click_app(a1_feed(&[1]), armed(), 300.0);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Tab);
        right(&mut app);
        aim(&mut app, 500.0);
        right(&mut app);
        assert!(app.world().resource::<CommandQueue>().0.is_empty(), "nothing is ordered while the key is held");
        assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::Patrol));
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::Tab);
        app.world_mut().run_system_once(place_on_click).unwrap();
        let laid = [SimVec3::from_f32([300.0, 0.0, 0.0]), SimVec3::from_f32([500.0, 0.0, 0.0])];
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(),
            [CommandKind::Order(Order::Patrol { units, points })] if units == &[EntityId(1)] && points[..] == laid),
            "{:?}", app.world().resource::<CommandQueue>().0);
        assert!(app.world().resource::<HudState>().targeting.is_none());

        // Without the key, and on STA64's own content with it, the command button cancels as before.
        for (feed, tab) in [(a1_feed(&[1]), false), (feed(&[1]), true)] {
            let mut app = click_app(feed, armed(), 300.0);
            if tab {
                app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Tab);
            }
            right(&mut app);
            assert!(app.world().resource::<HudState>().targeting.is_none() && app.world().resource::<CommandQueue>().0.is_empty());
        }
    }

    /// The waypoint key is the player's: with the action on another key, that key lays the patrol's points and Tab
    /// lays none (the command button cancels, as without the key).
    #[test]
    fn the_patrol_waypoint_key_follows_the_players_binding() {
        use crate::shared::keys::{Action, KeyBindings};
        for (key, lays) in [(KeyCode::KeyX, true), (KeyCode::Tab, false)] {
            let state = HudState { targeting: Some(TargetMode::Patrol), ..Default::default() };
            let mut app = click_app(a1_feed(&[1]), state, 300.0);
            let mut bindings = KeyBindings::default();
            bindings.rebind(Action::EnterWaypoint, KeyCode::KeyX);
            app.insert_resource(bindings);
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
            app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Right);
            app.world_mut().run_system_once(place_on_click).unwrap();
            let state = app.world().resource::<HudState>();
            assert_eq!((state.waypoints.len(), state.targeting.is_some()), (usize::from(lays), lays), "{key:?}");
        }
    }

    /// An armed command given at open ground leaves an order ring at its point; a click that gives no order
    /// leaves none.
    #[test]
    fn an_armed_command_at_open_ground_leaves_an_order_ring() {
        use crate::input::where_point::OrderRings;
        let rings = |app: &App| app.world().resource::<OrderRings>().0.iter().map(|ring| ring.at).collect::<Vec<Vec3>>();
        let mut app = click_app(feed(&[1]), HudState { targeting: Some(TargetMode::Move), ..Default::default() }, 1000.0);
        app.init_resource::<OrderRings>();
        // No click: no order, no ring.
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(rings(&app).is_empty() && app.world().resource::<CommandQueue>().0.is_empty());
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::Move { .. } | Order::MoveWarp { .. })]),
            "{:?}", app.world().resource::<CommandQueue>().0);
        assert_eq!(rings(&app), [Vec3::new(1000.0, 0.0, 0.0)]);
    }

    /// The rally point is set only through the armed Rally command: the rally cursor shows, one left
    /// click on the map queues the rally and disarms, and a right-click cancels without an order. INTERIM, not established: what cancels the armed command in the original, and whether a
    /// click on a unit sets the rally on that unit (STA64 does, as today). Armada I and the Fleet
    /// Operations family follow this rule until shown otherwise.
    #[test]
    fn armed_rally_shows_its_cursor_and_one_left_click_sets_the_point_and_disarms() {
        let mut app = click_app(feed(&[3]), HudState { targeting: Some(TargetMode::Rally), ..Default::default() }, 500.0);
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_rally");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(
            app.world().resource::<CommandQueue>().0.as_slice(),
            [CommandKind::Order(Order::Rally { builders, at: Target::Point(_) })] if builders == &[EntityId(3)]
        ));
        assert!(app.world().resource::<HudState>().targeting.is_none());

        // Disarmed: the next click gives nothing more.
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().clear();
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<CommandQueue>().0.is_empty());

        // A right-click cancels without an order.
        let mut app = click_app(feed(&[3]), HudState { targeting: Some(TargetMode::Rally), ..Default::default() }, 500.0);
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Right);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<HudState>().targeting.is_none());
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
    }

    /// The feed of `feed()` under Armada II's profile.
    fn a2_feed(selected: &[u32]) -> HudFeed {
        feed_as(selected, sta_content::Profile::Sta2Classic)
    }

    fn feed_as(selected: &[u32], profile: sta_content::Profile) -> HudFeed {
        let mut f = feed(selected);
        let fake = f.content.as_ref().unwrap().clone();
        let mut builder = sta_content::ContentDb::builder().profile(profile).features(profile.features());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() { builder = builder.unit(unit.clone()); }
        f.content = Some(Arc::new(builder.build().unwrap()));
        f
    }

    fn minimap_app(feed: HudFeed, state: HudState) -> App {
        let mut app = click_app(feed, state, 0.0);
        app.add_message::<crate::ui::radar::RadarClick>()
            .init_resource::<crate::shared::keys::KeyBindings>()
            .add_systems(Update, armed_from_minimap);
        app
    }

    fn minimap_click(app: &mut App, button: bevy::picking::pointer::PointerButton, inside_map: bool) {
        app.world_mut().write_message(crate::ui::radar::RadarClick { at: Vec2::new(300.0, 400.0), button, inside_map });
        app.update();
    }

    /// Each armed command through the minimap: the ground decision of the main view with no object (read from the
    /// executable, static). A move is a warp move, an attack is an attack at the point, a rally and the point-aimed
    /// commands are the ground decision's; every command that needs an object is refused and stays armed.
    #[test]
    fn armed_commands_from_the_minimap_follow_the_ground_decision_and_object_commands_stay_refused() {
        let at = Vec2::new(300.0, 400.0);
        let f = a2_feed(&[1]);
        let (orders, _) = minimap_target_order(&f, TargetMode::Move, at, 0.0, false).unwrap();
        assert!(matches!(orders.as_slice(), [Order::MoveWarp { units, to, queue: false, mode: None }] if units == &[EntityId(1)] && *to == SimVec3::from_f32([300.0, 0.0, 400.0])), "{orders:?}");
        let (orders, _) = minimap_target_order(&f, TargetMode::Move, at, 0.0, true).unwrap();
        assert!(matches!(orders.as_slice(), [Order::Move { .. }]), "a plain move when Alt is held: {orders:?}");
        let y = a2_feed(&[3]);
        assert!(matches!(minimap_target_order(&y, TargetMode::Rally, at, 0.0, false), Some((orders, _)) if matches!(orders.as_slice(), [Order::Rally { at: Target::Point(_), .. }])));
        assert!(matches!(minimap_target_order(&f, TargetMode::Attack, at, 0.0, false), Some((orders, _))
            if matches!(orders.as_slice(), [Order::AttackPoint { units, at }] if units == &[EntityId(1)] && *at == SimVec3::from_f32([300.0, 0.0, 400.0]))));
        // Object commands: no click on the minimap names an object.
        for (selected, mode) in [(&[2][..], TargetMode::Mine), (&[1], TargetMode::Transport), (&[1], TargetMode::TransportAttack), (&[1], TargetMode::Colonize), (&[1], TargetMode::TradeSource), (&[1], TargetMode::TradeDestination)] {
            assert!(minimap_target_order(&a2_feed(selected), mode, at, 0.0, false).is_none(), "{mode:?} needs an object");
        }
    }

    /// Warp off (the mission switch the view carries): the armed move aimed from the minimap is the plain
    /// move, not a warp move (#1102); with warp on it is the warp move, as above.
    #[test]
    fn an_armed_move_from_the_minimap_is_plain_when_warp_is_off() {
        use bevy::picking::pointer::PointerButton::Secondary;
        for (warp, want_warp) in [(true, true), (false, false)] {
            let mut feed = a2_feed(&[1]);
            Arc::make_mut(&mut feed.view).attrs.mission_switches.allow_warp = warp;
            let mut app = minimap_app(feed, HudState { targeting: Some(TargetMode::Move), ..Default::default() });
            minimap_click(&mut app, Secondary, true);
            let queue = app.world().resource::<CommandQueue>().0.clone();
            match queue.as_slice() {
                [CommandKind::Order(Order::MoveWarp { .. })] => assert!(want_warp, "warp {warp}"),
                [CommandKind::Order(Order::Move { .. })] => assert!(!want_warp, "warp {warp}"),
                other => panic!("warp {warp}: {other:?}"),
            }
        }
    }

    #[test]
    fn a_right_click_on_the_minimap_aims_the_armed_command_and_a_refused_one_stays_armed() {
        use bevy::picking::pointer::PointerButton::{Primary, Secondary};
        let mut app = minimap_app(a2_feed(&[1]), HudState { targeting: Some(TargetMode::Move), ..Default::default() });
        // Not the command button, or a point in a strip beside the map: nothing.
        minimap_click(&mut app, Primary, true);
        minimap_click(&mut app, Secondary, false);
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
        assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::Move));
        minimap_click(&mut app, Secondary, true);
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::MoveWarp { units, .. })] if units == &[EntityId(1)]));
        assert!(app.world().resource::<HudState>().targeting.is_none(), "the command is spent");
        // Alt held: the plain move.
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Move);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::AltLeft);
        minimap_click(&mut app, Secondary, true);
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::Move { .. })]));
        // An armed mine: the point names no object, so it is refused and stays armed.
        let mut app = minimap_app(a2_feed(&[2]), HudState { targeting: Some(TargetMode::Mine), ..Default::default() });
        minimap_click(&mut app, Secondary, true);
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
        assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::Mine));
        // A rally from a producer.
        let mut app = minimap_app(a2_feed(&[3]), HudState { targeting: Some(TargetMode::Rally), ..Default::default() });
        minimap_click(&mut app, Secondary, true);
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::Rally { builders, at: Target::Point(_) })] if builders == &[EntityId(3)]));
        // The rest of the family alike; Armada I and STA64's own content aim nothing from the minimap.
        use sta_content::Profile::*;
        for (profile, aims) in [(Fo3, true), (FleetOps4, true), (Fo4, true), (Sta1Classic, false), (Native, false)] {
            let mut app = minimap_app(feed_as(&[1], profile), HudState { targeting: Some(TargetMode::Move), ..Default::default() });
            minimap_click(&mut app, Secondary, true);
            assert_eq!(app.world().resource::<CommandQueue>().0.len(), usize::from(aims), "{profile:?}");
            assert_eq!(app.world().resource::<HudState>().targeting.is_none(), aims, "{profile:?}");
        }
    }

    /// Over the minimap the cursor is the armed command's own on open ground: refused for one that needs an object, the
    /// arrow beside the map; content that aims nothing there keeps the panel's arrow.
    #[test]
    fn the_cursor_over_the_minimap_is_the_armed_commands() {
        use crate::ui::cursor::{CursorAction as A, DEFAULT, WantedCursor, action_cursor};
        use sta_content::Profile::{Sta1Classic, Sta2Classic};
        let middle = Vec2::ZERO;
        for (profile, unit, mode, at, want) in [
            (Sta2Classic, 1, TargetMode::Attack, middle, action_cursor(A::Attack, false)),
            (Sta2Classic, 3, TargetMode::Rally, middle, action_cursor(A::SetRallyPoint, false)),
            (Sta2Classic, 2, TargetMode::Mine, middle, action_cursor(A::Mine, true)),
            (Sta2Classic, 1, TargetMode::Attack, Vec2::new(0.0, 0.45), DEFAULT),
            (Sta1Classic, 1, TargetMode::Attack, middle, DEFAULT),
        ] {
            let mut app = click_app(feed_as(&[unit], profile), HudState { targeting: Some(mode), ..Default::default() }, 0.0);
            // A map half as deep as it is wide.
            let bounds = (Vec2::ZERO, Vec2::new(1000.0, 500.0));
            let map = crate::ui::radar::RadarMap::of_bounds(bounds.0, bounds.1);
            app.insert_resource(crate::ui::radar::RadarState { map: Some(map), bounds: Some(bounds), ..Default::default() });
            app.insert_resource(HudPointer(true));
            app.world_mut().spawn((crate::ui::radar::RadarSquare, bevy::ui::RelativeCursorPosition { cursor_over: true, normalized: Some(at) }));
            app.world_mut().run_system_once(armed_cursor).unwrap();
            assert_eq!(app.world().resource::<WantedCursor>().0, want, "{profile:?} {mode:?} {at}");
        }
    }

    /// A right press over the minimap's square does not cancel the armed command on Armada II content (it is the
    /// command button there); anywhere else it still does, and on content that aims nothing from the minimap it
    /// cancels (the click then gives the ordinary minimap move).
    #[test]
    fn a_right_press_over_the_minimap_keeps_the_armed_command() {
        for (a2, over, armed_after) in [(true, true, true), (true, false, false), (false, true, false), (false, false, false)] {
            let feed = if a2 { a2_feed(&[1]) } else { feed(&[1]) };
            let mut app = click_app(feed, HudState { targeting: Some(TargetMode::Move), ..Default::default() }, 0.0);
            app.world_mut().spawn((crate::ui::radar::RadarSquare, bevy::ui::RelativeCursorPosition { cursor_over: over, ..Default::default() }));
            app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Right);
            app.world_mut().run_system_once(place_on_click).unwrap();
            assert_eq!(app.world().resource::<HudState>().targeting.is_some(), armed_after, "pointer over the minimap: {over}");
        }
    }

    /// The minimap's own order system (`GameSet::Input`) and the armed-command system (`GameSet::Ui`) in the real
    /// set order: a build placed from the minimap is not followed by a move that replaces it. The click is read by
    /// the first system while the placement is still armed, so that one gives nothing; the second places the build.
    #[test]
    fn a_build_placed_from_the_minimap_is_not_followed_by_a_move_in_the_real_schedule() {
        use crate::app::{GameSet, configure_sets};
        use sta_sim::{MoveStats, Sim};
        let mut sim = Sim::new(1);
        let id = sim.spawn(0, SimVec3::ZERO, (Fixed::ZERO, Fixed::ONE), MoveStats::from_f32(140.0, 100.0, 1.0, 1.0, 1.0));
        assert_eq!(id, EntityId(1), "the first unit of the sim is the builder of the feed");
        let mut f = feed(&[1]);
        let fake = f.content.as_ref().unwrap().clone();
        let mut builder = sta_content::ContentDb::builder().profile(sta_content::Profile::Sta2Classic).features(sta_content::Profile::Sta2Classic.features());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_cruiser" { unit.build.list = vec![sta_content::DefRef::new("fx_station")]; }
            builder = builder.unit(unit);
        }
        let db = builder.build().unwrap();
        let what = db.key("fx_station").unwrap();
        f.content = Some(Arc::new(db));
        f.player = PlayerId(0);
        let view = Arc::make_mut(&mut f.view);
        view.units[0].owner = PlayerId(0);
        view.players = vec![player(0, 0, None)];
        view.players[0].resources = vec![Fixed::from_int(3000)];
        let armed = Armed { turns: 0, builder: id, what, odf: "fx_station".into() };
        let mut app = click_app(f, HudState { placing: Some(armed), ..Default::default() }, 0.0);
        configure_sets(&mut app);
        app.add_message::<crate::ui::radar::RadarClick>()
            .init_resource::<crate::shared::keys::KeyBindings>()
            .init_resource::<crate::input::where_point::WherePoint>()
            .init_resource::<crate::shared::run::CineractiveState>()
            .insert_resource(Selection(vec![id]))
            .insert_resource(SimLink::new(Box::new(sim), Box::new(sta_sim::command::LocalRouter::new()), PlayerId(0)))
            .add_systems(Update, (crate::input::orders::radar_order.in_set(GameSet::Input), armed_from_minimap.in_set(GameSet::Ui)));
        app.world_mut().write_message(crate::ui::radar::RadarClick { at: Vec2::new(300.0, 400.0), button: bevy::picking::pointer::PointerButton::Secondary, inside_map: true });
        for _ in 0..3 {
            app.update();
        }
        let queue = &app.world().resource::<CommandQueue>().0;
        assert!(matches!(queue.as_slice(), [CommandKind::Order(Order::Build { builder: EntityId(1), .. })]), "only the build, no move after it: {queue:?}");
        assert!(app.world().resource::<HudState>().placing.is_none());
    }

    #[test]
    fn armed_attack_reaches_seen_target_behind_unseen_resource_and_refuses_seen_resource() {
        let mut f = feed(&[1]);
        Arc::make_mut(&mut f.view).visibility = vec![(PlayerId(1), vec![EntityId(1), EntityId(4)])];
        let mut app = click_app(f, HudState { targeting: Some(TargetMode::Attack), ..Default::default() }, 0.0);
        app.insert_resource(crate::shared::local_player::LocalPlayer(Some(PlayerId(1))));
        app.world_mut().spawn((SimEntity(EntityId(4)), SelectRadius(10.0), GlobalTransform::default()));
        app.world_mut().spawn((SimEntity(EntityId(5)), SelectRadius(10.0), GlobalTransform::from(Transform::from_xyz(0.0, 50.0, 0.0))));
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_attack");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::Attack { target: EntityId(4), .. })]));

        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Attack);
        Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).visibility[0].1.push(EntityId(5));
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_noattack");
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
    }

    #[test]
    fn placement_rotates_once_per_key_press_and_commits_its_facing() {
        let mut feed = feed(&[1]);
        let db = feed.content.as_ref().unwrap();
        feed.content = Some(Arc::new((**db).clone().with_rules(db.rules().clone().with_a2fo_station_rotation(true))));
        let what = feed.content.as_ref().unwrap().key("fx_station").unwrap();
        let mut state = HudState {
            placing: Some(Armed { turns: 0, builder: EntityId(1), what, odf: "fx_station".into() }),
            ..Default::default()
        };
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::KeyR);
        assert!(rotate_placement(&feed, &mut state, &keys));
        assert_eq!(state.placing.as_ref().unwrap().turns, 1);
        keys.clear_just_pressed(KeyCode::KeyR);
        assert!(!rotate_placement(&feed, &mut state, &keys));
        assert_eq!(state.placing.as_ref().unwrap().turns, 1);

        keys.release(KeyCode::KeyR);
        keys.press(KeyCode::ShiftLeft);
        keys.press(KeyCode::KeyR);
        assert!(rotate_placement(&feed, &mut state, &keys));
        assert_eq!(state.placing.as_ref().unwrap().turns, 0);
        keys.release(KeyCode::KeyR);
        keys.press(KeyCode::KeyR);
        assert!(rotate_placement(&feed, &mut state, &keys));
        let at = SimVec3::from_f32([1_000.0, 0.0, 2_000.0]);
        let (_, order) = ghost::build_order(&feed, None, state.placing.as_ref().unwrap(), at).unwrap();
        assert!(matches!(order, Order::BuildFacing { builder: EntityId(1), what: def, at: pos, turns: 3 } if def == what && pos == at));
        assert!(!rotate_placement(&a1_feed(&[1]), &mut state, &keys));
    }

    #[test]
    fn armed_build_cursor_and_click_agree_on_site_and_cost() {
        let mut f = feed(&[1]);
        let fake = f.content.as_ref().unwrap();
        let mut builder = sta_content::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_cruiser" { unit.build.list = vec![sta_content::DefRef::new("fx_station")]; }
            builder = builder.unit(unit);
        }
        let db = builder.build().unwrap();
        assert_eq!(f.view.unit(EntityId(1)).unwrap().def, db.key("fx_cruiser").unwrap());
        f.content = Some(Arc::new(db));
        Arc::make_mut(&mut f.view).players = vec![player(1, 1, None)];
        Arc::make_mut(&mut f.view).players[0].resources = vec![Fixed::from_int(3000)];
        let what = f.content.as_ref().unwrap().key("fx_station").unwrap();
        let armed = Armed { turns: 0, builder: EntityId(1), what, odf: "fx_station".into() };
        let mut app = click_app(f, HudState { placing: Some(armed.clone()), ..Default::default() }, 1000.0);
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_build");

        app.world_mut().resource_mut::<Aim>().0.as_mut().unwrap().ray = Ray3d::new(Vec3::new(0.0, 100.0, 0.0), Dir3::NEG_Y);
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_nobuild");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
        assert!(app.world().resource::<HudState>().placing.is_some());

        app.world_mut().resource_mut::<Aim>().0.as_mut().unwrap().ray = Ray3d::new(Vec3::new(1000.0, 100.0, 0.0), Dir3::NEG_Y);
        let lo = SimVec3::from_f32([-500.0, -500.0, -500.0]);
        let hi = SimVec3::from_f32([500.0, 500.0, 500.0]);
        app.world_mut().resource_mut::<ghost::PlacementBounds>().0 = Some((lo, hi));
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_nobuild");
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
        app.world_mut().resource_mut::<ghost::PlacementBounds>().0 = None;
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_build");
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::Build { builder: EntityId(1), what: w, .. })] if *w == what));
        assert!(app.world().resource::<HudState>().placing.is_none());

        app.world_mut().resource_mut::<HudState>().placing = Some(armed);
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).players[0].resources[0] = Fixed::ZERO;
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_nobuild");
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
        assert!(app.world().resource::<HudState>().placing.is_some());
    }

    #[test]
    fn armed_cursor_update_obeys_input_capture_guards() {
        let mut app = click_app(feed(&[1]), HudState { targeting: Some(TargetMode::Move), ..Default::default() }, 1000.0);
        app.add_systems(Update, armed_cursor
            .run_if(not(crate::shared::run::cutscene_running))
            .run_if(crate::shared::run::menu_closed)
            .run_if(crate::shared::text_entry::game_input_free));
        let name = |app: &App| app.world().resource::<crate::ui::cursor::WantedCursor>().0;
        app.update();
        assert_eq!(name(&app), "c_move");
        let menu = crate::shared::run::InGameMenu { open: true, ..Default::default() };
        app.insert_resource(menu);
        app.world_mut().resource_mut::<crate::ui::cursor::WantedCursor>().0 = crate::ui::cursor::DEFAULT;
        app.update();
        assert_eq!(name(&app), crate::ui::cursor::DEFAULT);
        app.world_mut().resource_mut::<crate::shared::run::InGameMenu>().open = false;
        app.insert_resource(crate::shared::text_entry::CheatInput { open: true, ..default() });
        app.update();
        assert_eq!(name(&app), crate::ui::cursor::DEFAULT);
        app.world_mut().resource_mut::<crate::shared::text_entry::CheatInput>().open = false;
        let cine = crate::shared::run::CineractiveState { on: true, ..Default::default() };
        app.insert_resource(cine);
        app.update();
        assert_eq!(name(&app), crate::ui::cursor::DEFAULT);
        app.world_mut().resource_mut::<crate::shared::run::CineractiveState>().on = false;
        app.update();
        assert_eq!(name(&app), "c_move");
    }

    #[test]
    fn transport_cursor_and_click_share_the_ready_carrier_and_target_gates() {
        let fake = sta_content::fake::db();
        let mut builder = sta_content::ContentDb::builder()
            .profile(sta_content::Profile::Sta2Classic)
            .features(sta_content::Profile::Sta2Classic.features());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() { builder = builder.unit(unit.clone()); }
        let db = Arc::new(builder.build().unwrap());
        let mut f = feed(&[1]);
        f.content = Some(db);
        let view = Arc::make_mut(&mut f.view);
        view.units[0].crew = Some([Fixed::from_int(40), Fixed::from_int(50)]);
        view.units[3].crew = Some([Fixed::from_int(30), Fixed::from_int(50)]);
        view.players = vec![player(1, 1, None), player(2, 2, None)];
        let mut app = click_app(f, HudState { targeting: Some(TargetMode::Transport), ..Default::default() }, 0.0);
        app.world_mut().spawn((SimEntity(EntityId(4)), SelectRadius(10.0), GlobalTransform::default()));
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_transport");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::Transport { target: EntityId(4), .. })]));
        assert!(app.world().resource::<Messages<OrderRefused>>().is_empty());

        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Transport);
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).units[3].crew = None;
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_notransport");
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
        // The computer answers for the target that refuses it.
        let refused: Vec<_> = app.world_mut().resource_mut::<Messages<OrderRefused>>().drain().collect();
        assert_eq!(refused, [OrderRefused(OrderKind::Transport)]);
    }

    #[test]
    fn colonize_cursor_and_click_share_the_planet_gate() {
        use sta_content::{ColonizePodDef, ContentDb, DefRef, Hardpoint, PlanetRole, PopulationRules, Rules, UnitDef, WeaponDef, WeaponKind};
        let mut pod = WeaponDef::new("ui_pod", "colonizerpod", WeaponKind::Projectile);
        pod.colonize = Some(ColonizePodDef { party_size: Fixed::from_int(100), orbit_range: Fixed::from_int(150) });
        let mut ship = UnitDef::new("ui_colony", "colony");
        ship.movement.max_speed = Fixed::ONE;
        ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("ui_pod"), node: "hp01".into(), arc: None }];
        ship.raw = Arc::new(sta_odf::resolve("s", &mut |_| Some("colony_ship = 1".into())).unwrap());
        let mut planet = UnitDef::new("ui_planet", "planet");
        planet.planet_role = Some(PlanetRole::Producer);
        planet.planet_colonizable = true;
        planet.planet_max_population = 1;
        let rules = Rules::default().with_population(PopulationRules {
            levels: [Fixed::from_int(1000), Fixed::from_int(2000), Fixed::from_int(3000), Fixed::from_int(5000)],
            civilian_rate_modifier: Fixed::from_f64(0.2),
        });
        let db = Arc::new(ContentDb::builder().weapon(pod).unit(ship).unit(planet).build().unwrap().with_rules(rules));
        let unit = |id, odf, owner| UnitView {
            id: EntityId(id), def: db.key(odf).unwrap(), owner, pos: SimVec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO, hull: [Fixed::ONE; 2],
            shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE, progress: None,
        };
        let f = HudFeed {
            view: Arc::new(WorldView { units: vec![unit(1, "ui_colony", PlayerId(1)), unit(2, "ui_planet", sta_sim::world::NEUTRAL)], ..Default::default() }),
            player: PlayerId(1), selected: vec![EntityId(1)], content: Some(db), ..Default::default()
        };
        let mut app = click_app(f, HudState { targeting: Some(TargetMode::Colonize), ..Default::default() }, 0.0);
        app.world_mut().spawn((SimEntity(EntityId(2)), SelectRadius(10.0), GlobalTransform::default()));
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_colonize");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::Colonize { planet: EntityId(2), .. })]));

        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Colonize);
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).units[1].owner = PlayerId(2);
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_nocolonize");
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
    }
}
