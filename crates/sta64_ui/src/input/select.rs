//! Selection rules, from Refit's `qol/README.md` (QOL-3, 4, 5; stock behaviour
//! where it says nothing). The click rules are the usual RTS ones.
//!
//! - Left click selects the unit under the cursor: the hovered one, or by the ray
//!   (strategic icon first, else the nearest sphere on it), see
//!   [`Pointed`](super::hover::Pointed). Click on empty space clears.
//! - Shift (the `AddModifier` key) click adds an unselected unit, removes a
//!   selected one.
//! - Left drag (over 6 px) box-selects own *ships* (craft, as the content
//!   classes them) whose centre is in the box. Roots also admits producers
//!   with an authored build hardpoint, which its engine classes as ships
//!   (`UnitDef::roots_yard_as_ship`). When a Roots box includes combat craft,
//!   producers are skipped. In the Fleet Operations games a box that caught a unit with `preferredSelect` on keeps
//!   only such units ([`SelectRules::box_prefers`]). Shift keeps the old selection.
//! - Clicks never mix ships and stations (stock: `Select` refuses
//!   anything but own ships once something is selected). A click picks one
//!   station when nothing, or another station, is selected; Shift-click of a
//!   station while ships are selected is refused; Shift-click of a ship over a
//!   selected station replaces it. In Roots a producer with a build hardpoint
//!   counts as a ship for these rules too.
//! - Double click an own unit (same unit, within 0.4 s): all own units of the
//!   same def (class) that are on screen ("everything of that type on screen").
//!   Where the content reads `originalClass` (the Fleet Operations hooks and
//!   Native), a craft also matches through it: see [`same_type`].
//! - `SelectType` (T): all own units of the selected units' classes, anywhere.
//! - `SelectNextShip`, away from Roots: the next own ship by id. In the Armada II family a unit
//!   without a behaviour controller (`aiName`) is passed over; click and box still pick it.
//! - The selection holds at most [`MaxSelection`] units (QOL-3: default 40,
//!   17 to 120); box, double click, select type and recall stop at the cap.
//!   A stored group has no limit of its own.
//! - Control groups 1 to 9 and 0: `N` selects the group (dead units drop out); a
//!   second `N` within 750 ms centres the camera on the group, on the member
//!   nearest the group's mean ("the centre of the bulk"). `Alt+N` selects and
//!   centres at once (stock's Shift+N). In Roots, `Alt+N` recalls only live
//!   stations when the group contains one. `Ctrl+N` replaces the group with the
//!   selection (empty selection empties it). `Shift+N` and `Ctrl+Shift+N` add
//!   the selection and keep what is there (QOL-4); with nothing selected they
//!   do nothing. A unit is in one group at a time: binding takes it out of
//!   every other group.
//! - Only own units are ever box- or group-selected. A single enemy unit may
//!   be selected alone (inspection); it is replaced, never joined, so orders
//!   can use [`own_selection`] and never see it.
//!
//! Not yet: stations in groups (QOL-5: one station class per group, ships and
//! stations never mixed), which needs the sim view to say what a station is.
//!
//! The result goes to [`Selection`]; nothing is marked on the entities. All
//! keys come from [`KeyBindings`]. Tests (and later UI-02's `Aim`) inject the
//! cursor, ray and projection through [`Aim`].

use bevy::camera::primitives::{Frustum, Sphere};
use bevy::shape::ViewFrustum;
use bevy::prelude::*;
use sta_sim::event::SimEvent;
use sta_sim::world::EntityKind;
use sta_sim::{ContentKey, EntityId};

use super::more_picks;
use super::orders::Aim;
use super::rules::SelectRules;
use crate::shared::keys::{Action, KeyBindings};
use crate::render::strategic::Strategic;
use crate::render::units::{DrawnScale, SelectRadius};
use crate::sim_link::{ContentRes, Selection, SelectionChanged, SimEntity, SimLink, SimMsg};

use crate::shared::selection::{ControlGroups, GROUPS, own_unseen, selectable, target_seen};

/// Seconds within which a second click counts as a double click.
pub(crate) const DOUBLE: f64 = 0.4;
/// Seconds within which a second group tap centres the camera (stock: 750 ms).
const GROUP_TAP: f64 = 0.75;
/// Pixels of drag before a click becomes a box.
const DRAG_PX: f32 = 6.0;

/// The drag rectangle shown while box-selecting.
#[derive(Component)]
pub struct SelectBox;

#[derive(Resource, Default)]
pub struct Drag {
    start: Option<Vec2>,
    last_click: Option<(f64, EntityId)>,
}

impl Drag {
    /// A left press on the map started a selection band that is still held.
    pub(crate) fn banding(&self) -> bool {
        self.start.is_some()
    }
}

/// Most units a selection can hold (Refit's `MaxSelection=`: default 40,
/// 17 to 120).
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaxSelection(usize);

impl MaxSelection {
    pub fn new(n: usize) -> Self {
        MaxSelection(n.clamp(17, 120))
    }

    pub fn get(self) -> usize {
        self.0
    }
}

impl Default for MaxSelection {
    fn default() -> Self {
        MaxSelection(40)
    }
}

/// Keep the first `max` units.
fn cap(v: &mut Vec<EntityId>, max: MaxSelection) {
    v.truncate(max.0);
}

/// Ask the camera to centre on this map-space point (a double-tapped group).
/// The camera code reads it; selection does not move the camera.
#[derive(Message, Debug, Clone, Copy)]
pub struct CameraFocus(pub Vec3);

/// The strategy camera centres on the last requested point (a double-tapped
/// group, the HUD's idle button); its height, angle and distance stay.
pub(crate) fn follow_focus(
    mut requests: MessageReader<CameraFocus>,
    mut cams: Query<&mut crate::shared::camera::Orbit>,
    mode: Option<Res<crate::shared::camera::TacticalView>>,
) {
    let Some(CameraFocus(p)) = requests.read().last().copied() else { return };
    if !crate::shared::camera::overview_active(mode) { return; }
    for mut o in &mut cams {
        o.focus = Vec3::new(p.x, o.focus.y, p.z);
    }
}

/// The cursor, its ray and the camera's projection, this frame.
#[derive(Clone, Copy, Debug)]
pub struct AimState {
    pub cursor: Vec2,
    pub ray: Ray3d,
    /// World to clip space, to find where a unit is on screen.
    pub clip_from_world: Mat4,
    /// Viewport size in pixels.
    pub size: Vec2,
}

impl AimState {
    /// Where `p` is on screen, if it is in front of the camera.
    pub fn project(&self, p: Vec3) -> Option<Vec2> {
        let c = self.clip_from_world * p.extend(1.0);
        if c.w <= 0.0 {
            return None;
        }
        let n = c.truncate() / c.w;
        if !(0.0..=1.0).contains(&n.z) {
            return None;
        }
        Some(Vec2::new((n.x + 1.0) * 0.5 * self.size.x, (1.0 - n.y) * 0.5 * self.size.y))
    }

    fn on_screen(&self, p: Vec3) -> bool {
        self.project(p).is_some_and(|s| s.cmpge(Vec2::ZERO).all() && s.cmple(self.size).all())
    }
}

pub fn spawn_select_box(mut commands: Commands) {
    commands.spawn((
        SelectBox,
        Node { position_type: PositionType::Absolute, ..default() },
        BackgroundColor(Color::srgba(0.3, 1.0, 0.4, 0.15)),
        Visibility::Hidden,
    ));
}

/// The selected units this client may give orders to (the selection minus
/// any inspected enemy).
pub fn own_selection(selection: &Selection, link: &SimLink) -> Vec<EntityId> {
    selection.0.iter().copied().filter(|&id| is_own(link, id)).collect()
}

/// Whether `id` is an own unit that can be picked: a unit in its dying phase is not (INTERIM: the
/// original's rule for picking a dying unit is not established; the selection of one ends when its
/// hull reaches zero, measured once).
fn is_own(link: &SimLink, id: EntityId) -> bool {
    link.curr().unit(id).is_some_and(|u| u.owner == link.player() && selectable(u))
}

/// [`is_own`] and seen by the player: what a key may pick.
fn is_own_seen(link: &SimLink, content: Option<&ContentRes>, id: EntityId) -> bool {
    is_own(link, id) && !own_unseen(link.curr(), content.map(|c| &*c.0), link.player(), id)
}

/// Whether `id` is a ship: a craft by its definition's class. Without content
/// (tests that need none) everything counts as a ship.
fn is_ship(link: &SimLink, content: Option<&ContentRes>, id: EntityId) -> bool {
    let (Some(content), Some(u)) = (content, link.curr().unit(id)) else { return true };
    content.0.unit(u.def).is_none_or(|d| EntityKind::of_def(d) == EntityKind::Craft)
}

fn is_station(link: &SimLink, content: &ContentRes, id: EntityId) -> bool {
    link.curr().unit(id)
        .filter(|u| !u.flags.contains(sta_sim::view::UnitFlags::DYING))
        .and_then(|u| content.0.unit(u.def))
        .is_some_and(|d| EntityKind::of_def(d) == EntityKind::Station)
}

/// Roots' selectable yards and starbases: a station whose producer class names a build
/// hardpoint, which the Roots engine classes as a ship (`UnitDef::roots_yard_as_ship`).
/// The hardpoint's presence is the authored key, not a resolved launch point, which can be
/// absent when no model was loaded.
fn roots_box_producer(link: &SimLink, content: &ContentRes, id: EntityId) -> bool {
    link.curr().unit(id)
        .filter(|u| u.hull[0] > sta_sim::Fixed::ZERO && !u.flags.contains(sta_sim::view::UnitFlags::DYING))
        .and_then(|u| content.0.unit(u.def))
        .is_some_and(|d| EntityKind::of_def(d) == EntityKind::Station && d.roots_yard_as_ship(content.0.profile()))
}

/// The class key `preferredSelect`: inherited, and on unless a class sets it to zero.
fn preferred(link: &SimLink, content: &ContentRes, id: EntityId) -> bool {
    link.curr().unit(id).and_then(|u| content.0.unit(u.def)).is_none_or(|d| d.raw.i64("preferredSelect") != Some(0))
}

fn roots_preferred_combat(link: &SimLink, content: &ContentRes, id: EntityId) -> bool {
    link.curr().unit(id)
        .filter(|u| u.hull[0] > sta_sim::Fixed::ZERO && !u.flags.contains(sta_sim::view::UnitFlags::DYING))
        .and_then(|u| content.0.unit(u.def))
        .is_some_and(|d| {
            EntityKind::of_def(d) == EntityKind::Craft
                && d.raw.i64("preferredSelect") != Some(0)
                && sta_sim::combat::weapons::can_attack(&content.0, d)
        })
}

/// Roots: a ship built by a grouped station inherits that station's number.
/// The sim event arrives after input; this runs before the next key recall.
pub fn inherit_built_ship_group(
    mut events: MessageReader<SimMsg>,
    link: Res<SimLink>,
    content: Option<Res<ContentRes>>,
    mut groups: ResMut<ControlGroups>,
) {
    let Some(content) = content.filter(|c| c.0.profile() == sta_content::Profile::Fo4) else { return };
    for SimMsg(event) in events.read() {
        let SimEvent::Built { builder, id } = event else { continue };
        if !is_own(&link, *builder) || !is_station(&link, &content, *builder) {
            continue;
        }
        let own_live_craft = link.curr().unit(*id)
            .filter(|u| u.owner == link.player() && !u.flags.contains(sta_sim::view::UnitFlags::DYING))
            .and_then(|u| content.0.unit(u.def))
            .is_some_and(|d| EntityKind::of_def(d) == EntityKind::Craft);
        if !own_live_craft {
            continue;
        }
        if let Some(group) = groups.groups.iter().position(|group| group.contains(builder)) {
            bind_group(&mut groups, group, vec![*id], true);
        }
    }
}

/// Shift-click `id` into `sel` (the own selection) without ever mixing ships and
/// stations: a ship replaces a selected station, a station is refused while
/// ships are selected and replaces another station; a selected unit toggles off.
fn shift_add(sel: &mut Vec<EntityId>, id: EntityId, ship: impl Fn(EntityId) -> bool) {
    if let Some(i) = sel.iter().position(|&s| s == id) {
        sel.remove(i);
    } else if ship(id) {
        sel.retain(|&s| ship(s));
        sel.push(id);
    } else if sel.iter().any(|&s| ship(s)) {
        // Refused: a station never joins ships.
    } else {
        *sel = vec![id];
    }
}

/// The drag rectangle as UI node values: `(left, top, width, height)`. The
/// cursor is in logical window pixels, and a `Val::Px` is multiplied by
/// [`UiScale`] when the UI is laid out, so divide it out to land on the cursor.
pub fn box_node(start: Vec2, cursor: Vec2, ui_scale: f32) -> (f32, f32, f32, f32) {
    let k = if ui_scale > 0.0 { ui_scale } else { 1.0 };
    let (lo, hi) = (start.min(cursor) / k, start.max(cursor) / k);
    (lo.x, lo.y, hi.x - lo.x, hi.y - lo.y)
}

/// Whether a double click on a unit of def `clicked` takes `candidate` along. The same def
/// always matches. The Fleet Operations hooks' replacement of the on-screen select adds, for a
/// craft or station candidate: the key is the clicked craft's `originalClass`, or its own ODF when
/// it has none (or is no craft); the candidate matches when its ODF or its own `originalClass` is
/// that key. So with an `originalClass` of its own, the clicked unit's ODF is not compared with
/// the candidates' `originalClass` (read from the hooks, static). Content outside those profiles
/// carries no `originalClass`, which leaves the same-def rule.
fn same_type(content: Option<&ContentRes>, clicked: ContentKey, candidate: ContentKey) -> bool {
    if clicked == candidate {
        return true;
    }
    let Some(db) = content.map(|c| &c.0) else { return false };
    let (Some(p), Some(q)) = (db.unit(clicked), db.unit(candidate)) else { return false };
    let craft = |d: &sta_content::UnitDef| matches!(EntityKind::of_def(d), EntityKind::Craft | EntityKind::Station);
    if !craft(q) {
        return false;
    }
    let key = p.original_class.as_deref().filter(|_| craft(p)).unwrap_or(&p.odf);
    q.odf.eq_ignore_ascii_case(key) || q.original_class.as_deref().is_some_and(|own| own.eq_ignore_ascii_case(key))
}

fn def_of(link: &SimLink, id: EntityId) -> Option<ContentKey> {
    link.curr().unit(id).map(|u| u.def)
}

/// What picking reads of an object: its sim id, click radius, place, icon and the scale it is drawn at beyond its
/// model's (the click radius grows with it, [`crate::render::units::drawn_scale`]).
pub type Targetable<'w, 's> = Query<'w, 's, (&'static SimEntity, &'static SelectRadius, &'static GlobalTransform, Option<&'static Strategic>, Option<&'static DrawnScale>)>;

/// [`target_seen`] and selectable: what a click, right click, order cursor, or HUD target may pick. A dying unit cannot be picked, so a right click on a dying enemy is what a click on
/// the ground there would be, not an attack. INTERIM: the original's rule for picking or ordering
/// against a dying unit is not established (the sim ignores such an order, and a hostile unit in its
/// dying phase is not chosen as a target by the original's AI: read from the executable, static).
pub(crate) fn pickable(view: &sta_sim::WorldView, local: Option<sta_sim::PlayerId>, id: EntityId) -> bool {
    target_seen(view, local, id) && view.unit(id).is_none_or(selectable)
}

/// The unit under the cursor: a strategic icon, else the nearest sphere on the ray.
pub fn unit_under(cursor: Vec2, ray: Ray3d, units: &Targetable) -> Option<EntityId> {
    unit_under_where(cursor, ray, units, |_| true)
}

/// Pick among eligible units, before icon priority and sphere/volume ranking.
pub fn unit_under_where(
    cursor: Vec2,
    ray: Ray3d,
    units: &Targetable,
    eligible: impl Fn(EntityId) -> bool,
) -> Option<EntityId> {
    let icon = units
        .iter()
        .filter_map(|(u, _, _, s, _)| {
            if !eligible(u.0) { return None; }
            let s = s.filter(|s| s.shown > 0.5)?;
            let d = s.screen.distance(cursor);
            (d <= s.size_px * 0.6).then_some((d, u.0))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, id)) = icon {
        return Some(id);
    }
    // Every sphere the ray crosses: (distance along the ray, radius, centre, id).
    let mut hits: Vec<(f32, f32, Vec3, EntityId)> = Vec::new();
    for (u, radius, gt, strategic, drawn) in units {
        if !eligible(u.0) { continue; }
        // A symbol replaces this model, so its invisible sphere cannot steal a
        // click (including when the symbol is folded into a fleet leader).
        if strategic.is_some_and(|s| s.symbol) {
            continue;
        }
        let centre = visual_centre(gt, strategic);
        let to = centre - ray.origin;
        let t = to.dot(*ray.direction);
        if t < 0.0 {
            continue;
        }
        let miss = (to - *ray.direction * t).length();
        // A small craft drawn larger by the strategic view is clicked on its drawn size (INTERIM: the
        // original's pick against such a craft is not traced).
        let radius = radius.0 * crate::render::units::drawn_scale(drawn);
        if miss <= radius {
            hits.push((t, radius, centre, u.0));
        }
    }
    let nearest = |it: &mut dyn Iterator<Item = &(f32, f32, Vec3, EntityId)>| it.min_by(|a, b| a.0.total_cmp(&b.0)).copied();
    let first = nearest(&mut hits.iter())?;
    // A volume (a nebula) holds the things inside it: a smaller sphere whose centre lies
    // within the picked one is what the player means, wherever along the ray it sits.
    let inside = nearest(&mut hits.iter().filter(|h| h.3 != first.3 && h.1 < first.1 && h.2.distance(first.2) <= first.1));
    Some(inside.unwrap_or(first).3)
}

/// Model pivots can be outside the visible hull. Match the icon's anchor for
/// model picking and box/type selection without changing simulation positions.
pub fn visual_centre(gt: &GlobalTransform, strategic: Option<&Strategic>) -> Vec3 {
    gt.transform_point(strategic.map_or(Vec3::ZERO, |s| s.centre))
}

fn push_unique(v: &mut Vec<EntityId>, id: EntityId) {
    if !v.contains(&id) {
        v.push(id);
    }
}

/// The most objects Roots' damaged-ship key selects: the engine's plain add stops there (read
/// from the executable, static).
const ROOTS_DAMAGED_CAP: usize = 16;
/// Roots' damaged-ship key: hull fraction at or below this is damaged (read from the executable, static).
const ROOTS_HULL_EDGE: f32 = 0.9;
/// Roots' damaged-ship key: crew fraction at or below this is damaged (read from the executable, static).
const ROOTS_CREW_EDGE: f32 = 0.7;
/// Roots' damaged-ship key: shield fraction at or below this is damaged (read from the executable, static).
const ROOTS_SHIELD_EDGE: f32 = 0.6;
/// Roots' damaged-ship key: a maximum below this counts as none (read from the executable, static).
const ROOTS_NO_MAX: f32 = 0.01;

/// The unit roots as last drawn, for Roots' damaged-ship key.
type DrawnUnits<'w, 's> = Query<'w, 's, (&'static SimEntity, &'static SelectRadius, &'static GlobalTransform, Option<&'static Strategic>, &'static InheritedVisibility)>;

/// UI-32, Roots' damaged-ship key (the patched executable's routine; read from the executable,
/// static): every own, living, selectable object on screen that is neither a miner nor a
/// producer and is damaged or slowed, whether or not it has a behaviour controller. Own stations
/// that produce nothing (turrets, sensors) count too. Newest first (descending id, as the
/// engine's object list runs), at most [`ROOTS_DAMAGED_CAP`]. On screen: the object's origin, not
/// its icon centre, projected into the view rectangle, edges included, with no depth test
/// ([`roots_origin_in_view`]); and the object is drawn ([`roots_drawn`]).
fn damaged_on_screen(link: &SimLink, content: Option<&ContentRes>, aim: Option<&AimState>, units: &DrawnUnits) -> Vec<EntityId> {
    let Some(aim) = aim else { return Vec::new() };
    let frustum = Frustum(ViewFrustum::from_clip_from_world(&aim.clip_from_world));
    let view = link.curr();
    let mut out: Vec<EntityId> = units
        .iter()
        .filter(|&(u, radius, gt, icon, shown)| {
            is_own(link, u.0)
                // The engine stops drawing a craft as a yard starts to take it apart (read from the executable, static).
                && view.recycled_at_yard.binary_search(&u.0).is_err()
                && view.unit(u.0).is_some_and(|v| {
                    content.is_none_or(|c| c.0.unit(v.def).is_none_or(|d| !d.mines() && !roots_select_producer(d)))
                        && (roots_damaged(v) || view.effect_bar_rows.iter().any(|r| r.unit == v.id && r.kind == sta_sim::view::EffectBarKind::Slow))
                })
                && roots_origin_in_view(aim, gt.translation())
                && roots_drawn(&frustum, radius, gt, icon, shown)
        })
        .map(|(u, ..)| u.0)
        .collect();
    out.sort_by(|a, b| b.cmp(a));
    out.truncate(ROOTS_DAMAGED_CAP);
    out
}

/// The classes the engine builds on its producer class, which Roots' damaged-ship key passes
/// over: yards, starbases, construction ships, evolvers, mining and research stations, and the
/// trading station, built on the mining station (read from the executable, static).
fn roots_select_producer(d: &sta_content::UnitDef) -> bool {
    d.is_producer_class() || d.class.0 == "trading_station"
}

/// Whether the unit is drawn, as the Roots key asks (read from the executable, static): the engine
/// clears a mark on every object as a frame's drawing starts and sets it on each it draws, whose
/// bounding sphere (not its origin or its single meshes) reaches the camera's view volume. A hidden
/// object is never marked; an own cloaked one is. Here: the unit has a drawn root (`render::units`
/// drops hidden and unseen ones) that is not switched off, unless its map symbol stands in for it.
/// The sphere is the one STA64 keeps for the model (half its bounds' diagonal, at most a little
/// larger than the engine's). The far plane is left out, as no camera of play comes near it.
fn roots_drawn(frustum: &Frustum, radius: &SelectRadius, gt: &GlobalTransform, icon: Option<&Strategic>, shown: &InheritedVisibility) -> bool {
    let scale = gt.to_scale_rotation_translation().0.abs().max_element();
    let sphere = Sphere { center: visual_centre(gt, icon).into(), radius: icon.map_or(radius.0, |s| s.radius) * scale };
    (shown.get() || icon.is_some_and(Strategic::stands_in)) && frustum.intersects_sphere(&sphere, false)
}

/// Whether `p` projects into the view rectangle, edges included: divided by w with no depth test,
/// so a point behind the camera counts where its mirrored projection falls (read from the
/// executable, static). The rectangle is the whole window: the original takes off only panels
/// that together span a whole screen edge as a match loads, with nothing selected, and the Roots
/// layouts have none (read from the executable, static, and from data).
fn roots_origin_in_view(aim: &AimState, p: Vec3) -> bool {
    let c = aim.clip_from_world * p.extend(1.0);
    let n = c.truncate() / c.w;
    let s = Vec2::new((n.x + 1.0) * 0.5 * aim.size.x, (1.0 - n.y) * 0.5 * aim.size.y);
    s.cmpge(Vec2::ZERO).all() && s.cmple(aim.size).all()
}

/// Roots' "damaged" (read from the executable, static): hull, crew or shield fraction at or below
/// its edge. A hull maximum below [`ROOTS_NO_MAX`] counts as no hull left, so damaged; a crew
/// maximum below it counts as a full crew; the shields (all facings together) count only with a
/// maximum at or above it and some shields left: zero shields are not damage. The gravity-mine
/// slow, the fourth case, is read from the view's effect rows by the caller.
fn roots_damaged(u: &sta_sim::UnitView) -> bool {
    let fraction = |now: f32, max: f32, none: f32| if max < ROOTS_NO_MAX { none } else { now / max };
    let hull = fraction(u.hull[0].to_f32(), u.hull[1].to_f32(), 0.0);
    let crew = u.crew.map_or(1.0, |[n, m]| fraction(n.to_f32(), m.to_f32(), 1.0));
    let (now, max) = u.shields.iter().fold((0.0f32, 0.0f32), |(n, m), s| (n + s[0].to_f32(), m + s[1].to_f32()));
    let shields = if now <= 0.0 { 1.0 } else { fraction(now, max, 1.0) };
    hull <= ROOTS_HULL_EDGE || crew <= ROOTS_CREW_EDGE || shields <= ROOTS_SHIELD_EDGE
}

/// Elsewhere (ours; stock's own behaviour is not established): the own ship after the highest-id
/// selected one, wrapping round. The Armada II family's cycle passes over a unit without a
/// behaviour controller (its list keeps only units that have one; read from the executable,
/// static; `sta_sim::controller`).
fn next_own_ship(link: &SimLink, content: Option<&ContentRes>, current: &[EntityId]) -> Option<EntityId> {
    let controlled = |u: &sta_sim::UnitView| content.is_none_or(|c| c.0.unit(u.def).is_none_or(|d| sta_sim::controller::acts_on_its_own(&c.0, d)));
    let mut ships: Vec<EntityId> = link.curr().units.iter().filter(|u| is_own_seen(link, content, u.id) && is_ship(link, content, u.id) && controlled(u)).map(|u| u.id).collect();
    ships.sort();
    let after = current.iter().copied().max();
    ships.iter().copied().find(|&id| after.is_none_or(|a| id > a)).or_else(|| ships.first().copied())
}

/// Whether a box, or the key for all own units on screen, catches the own unit `id`: a ship, and in Roots a yard it
/// classes as one.
fn boxable(link: &SimLink, content: Option<&ContentRes>, id: EntityId) -> bool {
    is_own(link, id) && (is_ship(link, content, id)
        || content.filter(|c| super::rules::box_takes_producers(c.0.profile())).is_some_and(|c| roots_box_producer(link, c, id)))
}

/// Add what a box caught to `sel` by the game's rules.
fn join_boxed(link: &SimLink, content: Option<&ContentRes>, candidates: Vec<EntityId>, sel: &mut Vec<EntityId>) {
    let roots = content.filter(|c| super::rules::box_takes_producers(c.0.profile()));
    let prefer_combat = roots.is_some_and(|c| candidates.iter().any(|&id| roots_preferred_combat(link, c, id)));
    let prefers = content.filter(|c| SelectRules::of(c.0.profile()).box_prefers);
    for id in candidates {
        if prefer_combat && roots.is_some_and(|c| roots_box_producer(link, c, id)) {
            continue;
        }
        // Once a preferred unit is in, no other joins; the first one to come in sends the others away.
        if let (Some(c), Some(&first)) = (prefers, sel.first()) {
            match (preferred(link, c, first), preferred(link, c, id)) {
                (true, false) => continue,
                (false, true) => sel.clear(),
                _ => {}
            }
        }
        push_unique(sel, id);
    }
}

/// Keys: select-by-type and control groups.
#[allow(clippy::too_many_arguments)]
pub(crate) fn select_keys(
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<KeyBindings>,
    time: Res<Time<Real>>,
    link: Res<SimLink>,
    max: Res<MaxSelection>,
    mut selection: ResMut<Selection>,
    mut groups: ResMut<ControlGroups>,
    mut changed: MessageWriter<SelectionChanged>,
    mut focus: MessageWriter<CameraFocus>,
    aim: Option<Res<Aim>>,
    units: DrawnUnits,
    content: Option<Res<ContentRes>>,
    build_keys: Option<Res<crate::shared::keys::BuildKeys>>,
    // The last unit each next-ship key picked.
    mut picked: Local<Vec<(more_picks::Kind, EntityId)>>,
) {
    let now = time.elapsed_secs_f64();
    let before = selection.0.clone();
    let profile = content.as_deref().map_or(sta_content::Profile::Native, |c| c.0.profile());
    // A key that presses an item of the selected producers gives only that.
    let builds = |a: Action| build_keys.as_deref().is_some_and(|build| build.take(a, &bindings, profile));
    let fires = |a: Action| !builds(a) && bindings.game_just_pressed(a, profile, &keys);
    if !builds(Action::SelectNextShip) && bindings.game_just_pressed(Action::SelectNextShip, profile, &keys) {
        let content = content.as_deref();
        // Only the Roots executable is patched; Fleet Operations 4 runs the stock cycle (read from the executable, static).
        let next = if profile == sta_content::Profile::Fo4 {
            let aim = aim.as_deref().and_then(|a| a.0);
            // Roots clears the selection first, whether or not anything qualifies (read from the executable, static).
            Some(damaged_on_screen(&link, content, aim.as_ref(), &units))
        } else {
            next_own_ship(&link, content, &selection.0).map(|id| vec![id])
        };
        if let Some(next) = next {
            selection.0 = next;
            cap(&mut selection.0, *max);
        }
    }
    if fires(Action::SelectAll) && let Some(aim) = aim.as_deref().and_then(|a| a.0) {
        let content = content.as_deref();
        let on_screen = units.iter()
            .filter(|(u, _, gt, strategic, _)| boxable(&link, content, u.0) && aim.project(visual_centre(gt, *strategic))
                .is_some_and(|p| p.cmpge(Vec2::ZERO).all() && p.cmple(aim.size).all()))
            .map(|(u, ..)| u.0).collect();
        selection.0.clear();
        join_boxed(&link, content, on_screen, &mut selection.0);
        cap(&mut selection.0, *max);
    }
    if let Some((_, kind)) = more_picks::KEYS.into_iter().find(|&(action, _)| fires(action))
        && let Some(db) = content.as_deref()
    {
        let of_kind = |id: EntityId| def_of(&link, id).and_then(|def| db.0.unit(def)).is_some_and(|def| kind.has(def));
        let mut ids: Vec<EntityId> = link.curr().units.iter()
            .filter(|u| is_own_seen(&link, Some(db), u.id) && of_kind(u.id) && (!kind.idle_only() || more_picks::idle(u)))
            .map(|u| u.id).collect();
        ids.sort();
        // From the selected one of that kind, else from the last one this key picked.
        let last = picked.iter().find(|(k, _)| *k == kind).map(|&(_, id)| id);
        let after = selection.0.first().copied().filter(|&id| of_kind(id)).or(last);
        if let Some(id) = more_picks::next(&ids, after) {
            picked.retain(|(k, _)| *k != kind);
            picked.push((kind, id));
            selection.0 = vec![id];
        }
    }
    if fires(Action::LeaveGroups) {
        let selected = own_selection(&selection, &link);
        groups.groups.iter_mut().for_each(|group| group.retain(|id| !selected.contains(id)));
    }
    if !builds(Action::SelectType) && bindings.game_just_pressed(Action::SelectType, profile, &keys) {
        let defs: Vec<ContentKey> = own_selection(&selection, &link).into_iter().filter_map(|id| def_of(&link, id)).collect();
        if !defs.is_empty() {
            selection.0 = link
                .curr()
                .units
                .iter()
                .filter(|u| is_own_seen(&link, content.as_deref(), u.id) && defs.contains(&u.def))
                .map(|u| u.id)
                .collect();
            cap(&mut selection.0, *max);
        }
    }
    if let Some(n) = (0..GROUPS).find(|&n| !builds(Action::Group(n as u8)) && bindings.just_pressed(Action::Group(n as u8), &keys)) {
        let ctrl = bindings.pressed(Action::GroupModifier, &keys);
        let add = bindings.pressed(Action::AddModifier, &keys);
        let alt = bindings.pressed(Action::CentreModifier, &keys);
        if ctrl || (add && !alt) {
            bind_group(&mut groups, n, own_selection(&selection, &link), add);
        } else {
            let alive: Vec<EntityId> = groups.groups[n].iter().copied().filter(|&id| is_own(&link, id)).collect();
            groups.groups[n] = alive.clone();
            let alive: Vec<EntityId> = alive.into_iter().filter(|&id| is_own_seen(&link, content.as_deref(), id)).collect();
            if !alive.is_empty() {
                let stations: Vec<EntityId> = if let Some(c) = content.as_deref().filter(|c| alt && c.0.profile() == sta_content::Profile::Fo4) {
                    alive.iter().copied().filter(|&id| is_station(&link, c, id)).collect()
                } else {
                    Vec::new()
                };
                let recalled = if stations.is_empty() { alive } else { stations };
                let double = groups.last_tap.is_some_and(|(t, g)| g == n && now - t <= GROUP_TAP);
                if double || alt {
                    if let Some(c) = bulk_centre(&link, &recalled) {
                        focus.write(CameraFocus(c));
                    }
                    groups.last_tap = None;
                } else {
                    groups.last_tap = Some((now, n));
                }
                selection.0 = recalled;
                cap(&mut selection.0, *max);
            }
        }
    }
    if selection.0 != before {
        changed.write(SelectionChanged);
    }
}

/// Store `ids` in group `n`: replacing it, or (`add`) joining what it holds.
/// Adding nothing keeps the group. Every id leaves the other groups.
fn bind_group(groups: &mut ControlGroups, n: usize, ids: Vec<EntityId>, add: bool) {
    if add && ids.is_empty() {
        return;
    }
    let mut g = if add { std::mem::take(&mut groups.groups[n]) } else { vec![] };
    for &id in &ids {
        push_unique(&mut g, id);
    }
    for (i, other) in groups.groups.iter_mut().enumerate() {
        if i != n {
            other.retain(|id| !ids.contains(id));
        }
    }
    groups.groups[n] = g;
}

/// Map-space position of the group member nearest the members' mean: the
/// "centre of the bulk" the camera points at.
fn bulk_centre(link: &SimLink, ids: &[EntityId]) -> Option<Vec3> {
    let ps: Vec<Vec3> = ids.iter().filter_map(|&id| link.curr().unit(id)).map(|u| Vec3::from(u.pos.to_f32())).collect();
    if ps.is_empty() {
        return None;
    }
    let mean = ps.iter().copied().sum::<Vec3>() / ps.len() as f32;
    let c = ps.into_iter().min_by(|a, b| a.distance_squared(mean).total_cmp(&b.distance_squared(mean)))?;
    // Sim to map space: z is mirrored.
    Some(Vec3::new(c.x, c.y, -c.z))
}


/// A cutscene starting cancels input under way, it does not freeze it: a box drag in progress
/// (its node hidden, so it is not left over the cinematic) and a double-click in the making end,
/// an armed build placement or target mode is disarmed (its ghost goes) and the points laid with the
/// waypoint key are dropped. The selection goes where the game clears it ([`SelectRules::cutscene_clears`]),
/// without a [`SelectionChanged`], which would play a voice; elsewhere it is kept, inert. Runs on the start
/// edge only.
#[allow(clippy::too_many_arguments)]
pub fn cancel_on_cutscene_start(
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    mut was: Local<bool>,
    mut drag: ResMut<Drag>,
    mut boxes: Query<&mut Visibility, With<SelectBox>>,
    hud: Option<ResMut<crate::ui::hud::HudState>>,
    path: Option<ResMut<crate::shared::selection::WaypointPath>>,
    content: Option<Res<ContentRes>>,
    selection: Option<ResMut<Selection>>,
) {
    let now = crate::shared::run::cutscene_running(cine);
    let started = now && !*was;
    *was = now;
    if !started {
        return;
    }
    drag.start = None;
    drag.last_click = None;
    for mut v in &mut boxes {
        *v = Visibility::Hidden;
    }
    if let Some(mut h) = hud {
        h.placing = None;
        h.targeting = None;
    }
    if let Some(mut path) = path {
        path.points.clear();
    }
    if content.is_some_and(|c| SelectRules::of(c.0.profile()).cutscene_clears)
        && let Some(mut selection) = selection
    {
        selection.0.clear();
    }
}

/// Resolve an opted-in Field Yard only on a direct click. The simulation
/// publishes the actual attachments in slot order, including after a load.
/// Never infer membership from class, proximity or a numbered fleet.
fn yard_complex(link: &SimLink, content: &ContentRes, id: EntityId) -> Option<Vec<EntityId>> {
    let view = link.curr();
    let db = &content.0;
    let def = |id| db.unit(view.unit(id)?.def);
    let clicked = def(id)?;
    let root = if clicked.class.0 == "shipyard" {
        view.producer_rows.iter().find(|r| r.pods.contains(&id))?.id
    } else {
        id
    };
    if !is_own(link, root) || !def(root)?.selects_attached_yards(db.profile()) { return None; }
    let mut group = vec![root];
    if let Some(row) = view.producer(root) {
        for &child in &row.pods {
            if is_own(link, child) && def(child).is_some_and(|u| u.class.0 == "shipyard") {
                push_unique(&mut group, child);
            }
        }
    }
    Some(group)
}

/// The extension has a 30-handle group limit even if STA64 permits a
/// larger ordinary selection. Never truncate a complex to fit.
fn toggle_complex(sel: &mut Vec<EntityId>, group: &[EntityId], add: bool, max: MaxSelection) -> bool {
    if add && group.iter().all(|id| sel.contains(id)) {
        sel.retain(|id| !group.contains(id));
        return true;
    }
    if sel.len() + group.iter().filter(|id| !sel.contains(id)).count() > max.get().min(30) {
        return false;
    }
    for &id in group { push_unique(sel, id); }
    true
}

/// Mouse: click, shift-click, box, double click.
#[allow(clippy::too_many_arguments)]
pub fn select(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<KeyBindings>,
    time: Res<Time<Real>>,
    aim: Res<Aim>,
    link: Res<SimLink>,
    max: Res<MaxSelection>,
    pointed: super::hover::Pointed,
    content: Option<Res<ContentRes>>,
    ui_scale: Option<Res<UiScale>>,
    (hud_pointer, hud_state): (Option<Res<crate::ui::hud::HudPointer>>, Option<Res<crate::ui::hud::HudState>>),
    local: Option<Res<crate::shared::local_player::LocalPlayer>>,
    mut selection: ResMut<Selection>,
    mut changed: MessageWriter<SelectionChanged>,
    mut drag: ResMut<Drag>,
    mut boxes: Query<(&mut Node, &mut Visibility), With<SelectBox>>,
) {
    let Some(aim) = aim.0 else { return };
    let cursor = aim.cursor;
    if buttons.just_pressed(MouseButton::Left) {
        // HUD controls and the minimap own presses that start there. Once the map
        // owns a press, crossing a HUD region must not strand its drag/release.
        drag.start = crate::ui::hud::map_input_free(hud_pointer, hud_state).then_some(cursor);
    }
    let Some(start) = drag.start else { return };
    let dragging = start.distance(cursor) > DRAG_PX;
    if let Ok((mut node, mut vis)) = boxes.single_mut() {
        if dragging && buttons.pressed(MouseButton::Left) {
            let (l, t, w, h) = box_node(start, cursor, ui_scale.map_or(1.0, |s| s.0));
            node.left = Val::Px(l);
            node.top = Val::Px(t);
            node.width = Val::Px(w);
            node.height = Val::Px(h);
            *vis = Visibility::Visible;
        } else {
            *vis = Visibility::Hidden;
        }
    }
    if !buttons.just_released(MouseButton::Left) {
        return;
    }
    drag.start = None;
    let now = time.elapsed_secs_f64();
    let add = bindings.pressed(Action::AddModifier, &keys);
    let before = selection.0.clone();
    // An inspected enemy is never joined by anything.
    let mut sel: Vec<EntityId> = if add { own_selection(&selection, &link) } else { vec![] };
    let content = content.as_deref();
    let ship = |id: EntityId| is_ship(&link, content, id);
    let units = &pointed.units;
    if dragging {
        let roots = content.filter(|c| c.0.profile() == sta_content::Profile::Fo4);
        // Shift keeps existing eligible members; ordinary stations still drop.
        sel.retain(|&s| ship(s) || roots.is_some_and(|c| roots_box_producer(&link, c, s)));
        let (lo, hi) = (start.min(cursor), start.max(cursor));
        let mut candidates = Vec::new();
        for (u, _, gt, strategic, _) in units {
            if boxable(&link, content, u.0)
                && let Some(p) = aim.project(visual_centre(gt, strategic))
                && p.cmpge(lo).all()
                && p.cmple(hi).all()
            {
                candidates.push(u.0);
            }
        }
        join_boxed(&link, content, candidates, &mut sel);
    } else if let Some(id) = pointed.unit(content.map(|c| &*c.0), aim, |id| pickable(link.curr(), local.as_deref().and_then(|l| l.0), id)) {
        // (With a local player only what its team sees is clickable: kept-drawn scenery outside the sensors is no fog leak; without one, everything drawn is.)
        let double = drag.last_click.is_some_and(|(t, last)| last == id && now - t <= DOUBLE);
        drag.last_click = if double { None } else { Some((now, id)) };
        if !is_own(&link, id) {
            // Inspection only: alone, and not with Shift.
            if !add {
                sel = vec![id];
            }
        } else if let Some(group) = content.and_then(|c| yard_complex(&link, c, id)) {
            // Ordinary stations cannot join a ship selection.
            if sel.iter().any(|&other| ship(other)) || !toggle_complex(&mut sel, &group, add, *max) {
                return;
            }
        } else if double {
            // Same def, so all ships or all stations; never mixed with the old selection.
            sel.retain(|&s| ship(s) == ship(id));
            let def = def_of(&link, id);
            let matches = |other: Option<ContentKey>| match (def, other) {
                (Some(def), Some(other)) => same_type(content, def, other),
                _ => def == other,
            };
            for (u, _, gt, strategic, _) in units {
                if is_own(&link, u.0) && matches(def_of(&link, u.0)) && ship(u.0) == ship(id)
                    && aim.on_screen(visual_centre(gt, strategic)) {
                    push_unique(&mut sel, u.0);
                }
            }
            push_unique(&mut sel, id);
        } else if add {
            // Roots classes a producer with a build hardpoint as a ship for adding too.
            let roots = content.filter(|c| c.0.profile() == sta_content::Profile::Fo4);
            shift_add(&mut sel, id, |id| ship(id) || roots.is_some_and(|c| roots_box_producer(&link, c, id)));
        } else {
            sel = vec![id];
        }
    }
    cap(&mut sel, *max);
    selection.0 = sel;
    if selection.0 != before {
        changed.write(SelectionChanged);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn the_camera_centres_on_the_last_focus_request_and_keeps_its_height() {
        let mut app = App::new();
        app.add_message::<CameraFocus>().add_systems(Update, follow_focus);
        let cam = app.world_mut().spawn(crate::shared::camera::Orbit { focus: Vec3::new(0.0, 5.0, 0.0), yaw: 0.0, pitch: 0.7, dist: 400.0, home: (Vec3::ZERO, 1.0) }).id();
        app.world_mut().write_message(CameraFocus(Vec3::new(10.0, 99.0, 20.0)));
        app.world_mut().write_message(CameraFocus(Vec3::new(-30.0, 99.0, 40.0)));
        app.update();
        assert_eq!(app.world().get::<crate::shared::camera::Orbit>(cam).unwrap().focus, Vec3::new(-30.0, 5.0, 40.0));
    }
    use bevy::ecs::system::RunSystemOnce;
    use sta_content::ContentDb;
    use sta_sim::command::LocalRouter;
    use sta_sim::command::Command;
    use sta_sim::view::UnitFlags;
    use sta_sim::{Fixed, PlayerId, TickOutput, UnitView, Vec3 as SimVec3, WorldSource, WorldView};

    struct Frozen(Arc<WorldView>);

    impl WorldSource for Frozen {
        sta_sim::stateless_source!();
        fn step(&mut self, _: &[Command]) -> TickOutput {
            TickOutput { view: self.0.clone(), events: vec![] }
        }
        fn view(&self) -> Arc<WorldView> {
            self.0.clone()
        }
    }

    fn unit(id: u32, def: u32, owner: u8, x: f32, z: f32) -> UnitView {
        UnitView {
            id: EntityId(id),
            def: ContentKey(def),
            owner: PlayerId(owner),
            pos: SimVec3::from_f32([x, 0.0, -z]),
            heading: (Fixed::ZERO, Fixed::ONE),
            speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2],
            shields: [[Fixed::ONE; 2]; 4],
            crew: None,
            energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE,
            progress: None,
        }
    }

    const A: EntityId = EntityId(1);
    const B: EntityId = EntityId(2);
    const C: EntityId = EntityId(3);
    const E: EntityId = EntityId(4);
    const F: EntityId = EntityId(5);
    const D: EntityId = EntityId(6);
    /// Two own stations (class `shipyard`) and an own station of another def.
    const Y1: EntityId = EntityId(7);
    const Y2: EntityId = EntityId(8);

    #[test]
    fn eligibility_precedes_icon_sphere_and_containing_volume_ranking() {
        let ray = Ray3d::new(Vec3::ZERO, Dir3::NEG_Z);
        let cursor = Vec2::ZERO;
        let pick = |app: &mut App, hidden: EntityId| {
            app.world_mut().run_system_once(move |units: Targetable| {
                (
                    unit_under(cursor, ray, &units),
                    unit_under_where(cursor, ray, &units, |id| id != hidden),
                    unit_under_where(cursor, ray, &units, |_| false),
                    unit_under_where(cursor, ray, &units, |_| true),
                )
            }).unwrap()
        };
        let root = |app: &mut App, id, z, radius| {
            app.world_mut().spawn((SimEntity(EntityId(id)), SelectRadius(radius), GlobalTransform::from(Transform::from_xyz(0.0, 0.0, z))));
        };

        let mut spheres = App::new();
        root(&mut spheres, 1, -10.0, 5.0);
        root(&mut spheres, 2, -20.0, 5.0);
        assert_eq!(pick(&mut spheres, EntityId(1)), (Some(EntityId(1)), Some(EntityId(2)), None, Some(EntityId(1))));

        let mut icons = App::new();
        root(&mut icons, 2, -20.0, 5.0);
        let mut icon = Strategic::new(crate::render::strategic::Shape::Arrow, Color::WHITE, 20.0);
        icon.symbol = true;
        icon.shown = 1.0;
        icon.screen = cursor;
        icons.world_mut().spawn((SimEntity(EntityId(1)), SelectRadius(5.0), GlobalTransform::from(Transform::from_xyz(0.0, 0.0, -10.0)), icon));
        assert_eq!(pick(&mut icons, EntityId(1)), (Some(EntityId(1)), Some(EntityId(2)), None, Some(EntityId(1))));

        let mut volume = App::new();
        root(&mut volume, 1, -10.0, 30.0);
        root(&mut volume, 2, -20.0, 2.0);
        assert_eq!(pick(&mut volume, EntityId(2)), (Some(EntityId(2)), Some(EntityId(1)), None, Some(EntityId(2))));
    }

    /// #2304: a small craft drawn larger by the strategic view is clicked on its drawn size while the growth is on,
    /// and on its own size when it is off.
    #[test]
    fn a_grown_small_craft_is_clicked_on_its_drawn_size() {
        use crate::render::units::DrawnScale;
        let pick = |active: bool| {
            let mut app = App::new();
            app.world_mut().spawn((SimEntity(EntityId(1)), SelectRadius(10.0), GlobalTransform::from(Transform::from_xyz(13.0, 0.0, -50.0)), DrawnScale { growth: 1.5, active, effects: Vec3::ONE }));
            app.world_mut().run_system_once(|units: Targetable| unit_under(Vec2::ZERO, Ray3d::new(Vec3::ZERO, Dir3::NEG_Z), &units)).unwrap()
        };
        assert_eq!(pick(true), Some(EntityId(1)));
        assert_eq!(pick(false), None);
    }

    /// Player 0 owns A, B (class 1), C (class 2), F (class 1, off screen) and
    /// D (class 1, on screen, far below); player 1 owns E (class 1). Render
    /// x/z are screen pixels in an 800x600 top-down view.
    fn app() -> App {
        build(false)
    }

    /// The same world driven by the real [`InputPlugin`](super::super::InputPlugin), so a test
    /// fails when a gate is deleted from the wiring. `Aim` is refilled from `TestAim` after the
    /// plugin's own `aim` system, which has no window to read.
    fn real_app() -> App {
        build(true)
    }

    #[derive(Resource, Default)]
    struct TestAim(Option<AimState>);

    fn inject_aim(t: Res<TestAim>, mut aim: ResMut<Aim>) {
        aim.0 = t.0;
    }

    fn build(real: bool) -> App {
        build_with_profile(real, sta_content::Profile::Native)
    }

    fn build_with_profile(real: bool, profile: sta_content::Profile) -> App {
        build_with_defs(real, profile, |_| {})
    }

    fn build_with_defs(real: bool, profile: sta_content::Profile, edit: impl Fn(&mut sta_content::UnitDef)) -> App {
        let mut db = ContentDb::builder().profile(profile);
        for (name, class) in [("cls1", "craft"), ("cls2", "craft"), ("yard", "shipyard")] {
            let mut def = sta_content::UnitDef::new(name, class);
            edit(&mut def);
            db = db.unit(def);
        }
        let db = db.build().unwrap();
        let k = |n: &str| db.key(n).unwrap().0;
        let units = vec![
            unit(1, k("cls1"), 0, 100.0, 100.0),
            unit(2, k("cls1"), 0, 300.0, 100.0),
            unit(3, k("cls2"), 0, 500.0, 100.0),
            unit(4, k("cls1"), 1, 100.0, 300.0),
            unit(5, k("cls1"), 0, 5000.0, 100.0),
            unit(6, k("cls1"), 0, 700.0, 500.0),
            unit(7, k("yard"), 0, 200.0, 200.0),
            unit(8, k("yard"), 0, 600.0, 300.0),
        ];
        let view = Arc::new(WorldView { units, ..default() });
        let mut app = App::new();
        // Time stands still: a double click or tap is two inputs within the window, not a race with the runner.
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::ZERO));
        app.add_plugins(MinimalPlugins)
            .add_message::<SelectionChanged>()
            .add_message::<CameraFocus>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Selection>()
            .init_resource::<Drag>()
            .init_resource::<ControlGroups>()
            .init_resource::<KeyBindings>()
            .init_resource::<MaxSelection>()
            .init_resource::<Aim>()
            .init_resource::<TestAim>()
            .insert_resource(ContentRes(Arc::new(db)))
            .insert_resource(SimLink::new(Box::new(Frozen(view.clone())), Box::new(LocalRouter::new()), PlayerId(0)));
        if real {
            crate::app::configure_sets(&mut app);
            app.insert_resource(crate::sim_link::BenchDriven)
                .init_resource::<crate::ui::hud::HudState>()
                .add_plugins((crate::sim_link::SimLinkPlugin, super::super::InputPlugin))
                .add_systems(Update, inject_aim.after(super::super::orders::aim).before(select_keys).in_set(crate::app::GameSet::Input));
        } else {
            app.add_systems(Update, (select_keys, select).chain());
        }
        for u in &view.units {
            let [x, y, z] = u.pos.to_f32();
            app.world_mut().spawn((SimEntity(u.id), SelectRadius(50.0), GlobalTransform::from(Transform::from_xyz(x, y, -z)), InheritedVisibility::VISIBLE));
        }
        app
    }

    fn aim_at(app: &mut App, x: f32, z: f32) {
        // Screen (x, y) is world (x, z); depth is world y.
        let swap = Mat4::from_cols(Vec4::X, Vec4::Z, Vec4::Y, Vec4::W);
        let clip = Mat4::from_translation(Vec3::new(-1.0, 1.0, 0.5)) * Mat4::from_scale(Vec3::new(2.0 / 800.0, -2.0 / 600.0, 0.0)) * swap;
        let state = Some(AimState {
            cursor: Vec2::new(x, z),
            ray: Ray3d::new(Vec3::new(x, 1000.0, z), Dir3::NEG_Y),
            clip_from_world: clip,
            size: Vec2::new(800.0, 600.0),
        });
        app.world_mut().resource_mut::<Aim>().0 = state;
        app.world_mut().resource_mut::<TestAim>().0 = state;
    }

    fn step(app: &mut App) {
        app.update();
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().clear();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
    }

    fn press(app: &mut App, k: KeyCode) {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(k);
    }

    fn release(app: &mut App, k: KeyCode) {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(k);
    }

    /// Press and release one key over two frames.
    fn tap(app: &mut App, k: KeyCode) {
        press(app, k);
        step(app);
        release(app, k);
        step(app);
    }

    fn drag(app: &mut App, from: (f32, f32), to: (f32, f32)) {
        aim_at(app, from.0, from.1);
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        step(app);
        aim_at(app, to.0, to.1);
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().release(MouseButton::Left);
        step(app);
    }

    fn click(app: &mut App, x: f32, z: f32) {
        drag(app, (x, z), (x, z));
    }

    fn sel(app: &App) -> Vec<EntityId> {
        app.world().resource::<Selection>().0.clone()
    }

    /// Replace the view with one whose visibility list for player 0 leaves out `hide`; `neutral` also makes those units neutral.
    fn hide_from_player(app: &mut App, hide: &[EntityId], neutral: bool) {
        let mut view = (**app.world().resource::<SimLink>().curr()).clone();
        for u in &mut view.units {
            if neutral && hide.contains(&u.id) {
                u.owner = sta_sim::world::NEUTRAL;
            }
        }
        let ids = view.units.iter().map(|u| u.id).filter(|id| !hide.contains(id)).collect();
        view.visibility = vec![(PlayerId(0), ids)];
        app.insert_resource(SimLink::new(Box::new(Frozen(Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
    }

    /// An unseen neutral thing kept drawn (a planet outside every sensor) cannot be selected or inspected by a click;
    /// seen, it is inspected as before.
    #[test]
    fn a_click_on_an_unseen_neutral_selects_nothing_and_a_seen_one_is_inspected() {
        let mut app = app();
        app.insert_resource(crate::shared::local_player::LocalPlayer(Some(PlayerId(0))));
        hide_from_player(&mut app, &[E], true);
        click(&mut app, 100.0, 300.0);
        assert!(sel(&app).is_empty(), "an unseen neutral was clicked through the fog");

        let mut app = app_seen_neutral();
        app.insert_resource(crate::shared::local_player::LocalPlayer(Some(PlayerId(0))));
        click(&mut app, 100.0, 300.0);
        assert_eq!(sel(&app), [E]);
    }

    #[test]
    fn click_reaches_visible_unit_behind_unseen_sphere() {
        let mut app = app();
        app.insert_resource(crate::shared::local_player::LocalPlayer(Some(PlayerId(0))));
        hide_from_player(&mut app, &[A], false);
        let entity = app.world_mut().query::<(Entity, &SimEntity)>().iter(app.world()).find(|(_, id)| id.0 == A).unwrap().0;
        app.world_mut().entity_mut(entity).insert(GlobalTransform::from(Transform::from_xyz(300.0, 100.0, 100.0)));
        click(&mut app, 300.0, 100.0);
        assert_eq!(sel(&app), [B]);
    }

    /// With no local player (a view with no seat, the bench) everything drawn is clickable, whatever the visibility lists say.
    #[test]
    fn without_a_local_player_a_click_inspects_any_drawn_unit() {
        let mut app = app();
        hide_from_player(&mut app, &[E], true);
        click(&mut app, 100.0, 300.0);
        assert_eq!(sel(&app), [E]);
    }

    fn app_seen_neutral() -> App {
        let mut app = app();
        let mut view = (**app.world().resource::<SimLink>().curr()).clone();
        for u in &mut view.units {
            if u.id == E {
                u.owner = sta_sim::world::NEUTRAL;
            }
        }
        view.visibility = vec![(PlayerId(0), view.units.iter().map(|u| u.id).collect())];
        app.insert_resource(SimLink::new(Box::new(Frozen(Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
        app
    }

    fn sorted(mut v: Vec<EntityId>) -> Vec<EntityId> {
        v.sort();
        v
    }

    fn bind(app: &mut App, action: Action, key: KeyCode) {
        app.world_mut().resource_mut::<KeyBindings>().rebind(action, key);
    }

    #[test]
    fn the_key_for_all_takes_the_own_ships_on_screen() {
        let mut app = real_app();
        bind(&mut app, Action::SelectAll, KeyCode::KeyJ);
        aim_at(&mut app, 400.0, 400.0);
        app.world_mut().resource_mut::<Selection>().0 = vec![Y1];
        tap(&mut app, KeyCode::KeyJ);
        assert_eq!(sorted(app.world().resource::<Selection>().0.clone()), [A, B, C, D], "not F, which is off screen, nor E and the yards");
    }

    /// The next idle one after the selected one or the last pick; the camera stays.
    #[test]
    fn the_next_ship_keys_go_through_the_idle_ships_of_a_kind() {
        let mut app = build_with_defs(true, sta_content::Profile::Sta2Classic, |def| if def.odf.starts_with("cls2") { def.class.0 = "constructionrig".into(); });
        bind(&mut app, Action::NextCombatShip, KeyCode::KeyJ);
        bind(&mut app, Action::NextConstructionShip, KeyCode::KeyL);
        bind(&mut app, Action::NextNonCombatShip, KeyCode::KeyI);
        let mut view = (**app.world().resource::<SimLink>().curr()).clone();
        view.units.iter_mut().find(|u| u.id == B).unwrap().speed = Fixed::ONE;
        app.insert_resource(SimLink::new(Box::new(Frozen(Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
        let mut next = |key| {
            tap(&mut app, key);
            app.world().resource::<Selection>().0.clone()
        };
        assert_eq!(next(KeyCode::KeyJ), [A]);
        assert_eq!(next(KeyCode::KeyJ), [F], "B is under way; off screen counts");
        assert_eq!(next(KeyCode::KeyL), [C]);
        assert_eq!(next(KeyCode::KeyJ), [D], "after the last one this key picked");
        assert_eq!(next(KeyCode::KeyJ), [A]);
        assert_eq!(next(KeyCode::KeyI), [C]);
        assert!(app.world_mut().resource_mut::<Messages<CameraFocus>>().drain().next().is_none());
    }

    #[test]
    fn the_leave_key_takes_the_selected_out_of_every_group() {
        let mut app = real_app();
        bind(&mut app, Action::LeaveGroups, KeyCode::KeyJ);
        let mut groups = ControlGroups::default();
        groups.groups[1] = vec![A, B];
        groups.groups[2] = vec![B, C];
        app.insert_resource(groups);
        app.world_mut().resource_mut::<Selection>().0 = vec![B];
        tap(&mut app, KeyCode::KeyJ);
        let groups = app.world().resource::<ControlGroups>();
        assert_eq!((&groups.groups[1][..], &groups.groups[2][..]), (&[A][..], &[C][..]));
        assert_eq!(app.world().resource::<Selection>().0, [B]);
    }

    /// The view keys: the next selected unit, the start of the view, the HUD's steps; nothing while the chat is typed.
    #[test]
    fn the_view_keys_act_on_the_camera_and_the_hud_and_rest_while_a_text_is_typed() {
        use crate::input::view_keys::HudHidden;
        use crate::shared::camera::Orbit;
        let mut app = real_app();
        for (action, key) in [(Action::FocusNext, KeyCode::KeyJ), (Action::ResetView, KeyCode::KeyL), (Action::CentreStart, KeyCode::KeyI), (Action::HideHud, KeyCode::KeyU)] {
            bind(&mut app, action, key);
        }
        let home = (Vec3::new(50.0, 0.0, 60.0), 900.0);
        let cam = app.world_mut().spawn((Camera3d::default(), Orbit { focus: Vec3::ZERO, yaw: 0.5, pitch: 0.7, dist: 400.0, home })).id();
        step(&mut app);
        app.world_mut().get_mut::<Orbit>(cam).unwrap().yaw = 2.0;
        app.world_mut().resource_mut::<Selection>().0 = vec![B, A];
        let x = |app: &App| app.world().get::<Orbit>(cam).unwrap().focus.x;
        tap(&mut app, KeyCode::KeyJ);
        assert_eq!(x(&app), 300.0);
        tap(&mut app, KeyCode::KeyJ);
        assert_eq!(x(&app), 100.0);
        tap(&mut app, KeyCode::KeyL);
        let orbit = app.world().get::<Orbit>(cam).unwrap();
        assert_eq!((orbit.yaw, orbit.pitch, orbit.dist, orbit.focus.x), (0.5, 0.7, 900.0, 100.0), "the place stays");
        tap(&mut app, KeyCode::KeyI);
        assert_eq!(x(&app), 50.0);
        tap(&mut app, KeyCode::KeyU);
        assert_eq!(*app.world().resource::<HudHidden>(), HudHidden(1));
        app.insert_resource(crate::shared::text_entry::CheatInput { open: true, ..default() });
        tap(&mut app, KeyCode::KeyU);
        assert_eq!(*app.world().resource::<HudHidden>(), HudHidden(1));
    }

    #[test]
    fn strategic_click_uses_drawn_icon_and_never_the_replaced_model_sphere() {
        let mut app = app();
        let entity = app
            .world_mut()
            .query::<(Entity, &SimEntity)>()
            .iter(app.world())
            .find(|(_, id)| id.0 == A)
            .unwrap()
            .0;
        let mut icon = Strategic::new(crate::render::strategic::Shape::Arrow, Color::WHITE, 20.0);
        icon.symbol = true;
        icon.shown = 1.0;
        // Deliberately distinct from A's model sphere at (100,100).
        icon.screen = Vec2::new(300.0, 100.0);
        app.world_mut().entity_mut(entity).insert(icon);
        click(&mut app, 100.0, 100.0);
        assert!(sel(&app).is_empty(), "replaced model stole a click");
        click(&mut app, 300.0, 100.0);
        assert_eq!(sel(&app), [A], "drawn icon must win over B's model sphere");
        // Folding hides the icon and must remove its hitbox as well.
        app.world_mut().get_mut::<Strategic>(entity).unwrap().shown = 0.0;
        click(&mut app, 300.0, 100.0);
        assert_eq!(sel(&app), [B]);
    }

    #[test]
    fn offset_model_picking_and_box_use_the_same_visual_centre_as_its_icon() {
        let mut app = app();
        let entity = app
            .world_mut()
            .query::<(Entity, &SimEntity)>()
            .iter(app.world())
            .find(|(_, id)| id.0 == A)
            .unwrap()
            .0;
        app.world_mut().entity_mut(entity).insert(
            Strategic::new(crate::render::strategic::Shape::Arrow, Color::WHITE, 20.0)
                .with_centre(Vec3::new(300.0, 0.0, 100.0)),
        );
        click(&mut app, 100.0, 100.0);
        assert!(sel(&app).is_empty());
        click(&mut app, 400.0, 200.0);
        assert_eq!(sel(&app), [A]);
        drag(&mut app, (380.0, 180.0), (420.0, 220.0));
        assert_eq!(sel(&app), [A]);
    }

    fn cutscene(app: &mut App, on: bool) {
        app.world_mut().insert_resource(crate::shared::run::CineractiveState { on, skippable: false });
    }

    fn queued_orders(app: &mut App) -> usize {
        std::mem::take(&mut app.world_mut().resource_mut::<crate::sim_link::CommandQueue>().0).len()
    }

    /// Through the real plugin: during a cutscene a click, a box and the Stop key do nothing
    /// (no selection change, so no select line, and no order), a kept selection stays inert,
    /// and everything works again when it ends.
    #[test]
    fn nothing_is_selected_or_ordered_during_a_cutscene() {
        let mut app = real_app();
        click(&mut app, 100.0, 100.0);
        assert_eq!(sel(&app), [A]);
        tap(&mut app, KeyCode::KeyS);
        assert_eq!(queued_orders(&mut app), 1, "the rig orders when no cutscene runs");
        cutscene(&mut app, true);
        app.world_mut().resource_mut::<Messages<SelectionChanged>>().clear();
        click(&mut app, 300.0, 100.0);
        drag(&mut app, (0.0, 0.0), (800.0, 250.0));
        tap(&mut app, KeyCode::KeyS);
        tap(&mut app, KeyCode::Digit1);
        let changes = app.world_mut().resource_mut::<Messages<SelectionChanged>>().drain().count();
        assert_eq!(sel(&app), [A], "the old selection is kept, inert");
        assert_eq!(changes, 0, "no selection change, so no select line");
        assert_eq!(queued_orders(&mut app), 0, "no order");
        cutscene(&mut app, false);
        click(&mut app, 300.0, 100.0);
        assert_eq!(sel(&app), [B]);
        tap(&mut app, KeyCode::KeyS);
        assert_eq!(queued_orders(&mut app), 1);
    }

    /// A cutscene clears the selection in the Armada II family, without a select voice, and leaves the groups; Armada I
    /// and STA64's own rules keep it. The points of a path being laid go in every game.
    #[test]
    fn a_cutscene_clears_the_selection_and_the_laid_path() {
        use sta_content::Profile;
        for profile in Profile::ALL {
            let mut app = build_with_profile(true, profile);
            click(&mut app, 100.0, 100.0);
            ctrl_digit(&mut app, KeyCode::Digit0);
            assert_eq!(sel(&app), [A], "{profile:?}");
            // The waypoint key stays down: let go, it would send the path.
            let key = app.world().resource::<KeyBindings>().keys(Action::EnterWaypoint)[0];
            press(&mut app, key);
            step(&mut app);
            let path = crate::shared::selection::WaypointPath { points: vec![(SimVec3::ZERO, false)], laid: true };
            app.insert_resource(path);
            queued_orders(&mut app);
            app.world_mut().resource_mut::<Messages<SelectionChanged>>().clear();
            cutscene(&mut app, true);
            step(&mut app);
            let kept = match profile {
                Profile::Sta1Classic | Profile::Native => vec![A],
                Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => vec![],
            };
            assert_eq!(sel(&app), kept, "{profile:?}");
            assert_eq!(app.world_mut().resource_mut::<Messages<SelectionChanged>>().drain().count(), 0, "{profile:?}");
            assert_eq!(group(&app, 9), [A], "{profile:?}");
            release(&mut app, key);
            step(&mut app);
            cutscene(&mut app, false);
            step(&mut app);
            assert_eq!(queued_orders(&mut app), 0, "the old path goes nowhere, {profile:?}");
        }
    }

    /// A box begun before the cutscene is cancelled when it starts: released after it, it
    /// selects nothing and its node is not left on screen.
    #[test]
    fn a_drag_under_way_is_cancelled_by_a_cutscene() {
        let mut app = real_app();
        app.update();
        aim_at(&mut app, 0.0, 0.0);
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        step(&mut app);
        aim_at(&mut app, 800.0, 250.0);
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.update();
        let visible = |app: &mut App| app.world_mut().query_filtered::<&Visibility, With<SelectBox>>().iter(app.world()).any(|v| *v == Visibility::Visible);
        assert!(visible(&mut app), "the box is drawn while dragging");
        cutscene(&mut app, true);
        step(&mut app);
        assert!(!visible(&mut app), "the box is hidden when the cutscene starts");
        assert!(app.world().resource::<Drag>().start.is_none());
        cutscene(&mut app, false);
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().release(MouseButton::Left);
        step(&mut app);
        assert!(sel(&app).is_empty(), "the old drag selects nothing");
    }

    /// An armed placement or target mode is disarmed when the cutscene starts.
    #[test]
    fn an_armed_mode_is_disarmed_by_a_cutscene() {
        let mut app = real_app();
        app.world_mut().resource_mut::<crate::ui::hud::HudState>().targeting = Some(crate::ui::hud::model::TargetMode::Attack);
        app.update();
        assert!(app.world().resource::<crate::ui::hud::HudState>().targeting.is_some());
        cutscene(&mut app, true);
        app.update();
        assert!(app.world().resource::<crate::ui::hud::HudState>().targeting.is_none());
    }

    #[test]
    fn click_selects_one_and_empty_space_clears() {
        let mut app = app();
        click(&mut app, 100.0, 100.0);
        assert_eq!(sel(&app), [A]);
        click(&mut app, 300.0, 100.0);
        assert_eq!(sel(&app), [B]);
        click(&mut app, 400.0, 400.0);
        assert!(sel(&app).is_empty());
    }

    #[test]
    fn shift_click_adds_and_removes() {
        let mut app = app();
        click(&mut app, 100.0, 100.0);
        press(&mut app, KeyCode::ShiftLeft);
        click(&mut app, 300.0, 100.0);
        assert_eq!(sel(&app), [A, B]);
        click(&mut app, 100.0, 100.0);
        assert_eq!(sel(&app), [B]);
    }

    #[test]
    fn box_selects_own_units_only() {
        let mut app = app();
        // Covers A, B and the enemy E, not C.
        drag(&mut app, (50.0, 50.0), (350.0, 350.0));
        assert_eq!(sel(&app), [A, B]);
        // A box with only an enemy in it selects nothing.
        drag(&mut app, (60.0, 260.0), (150.0, 350.0));
        assert!(sel(&app).is_empty());
    }

    #[test]
    fn world_drag_finishes_over_hud_but_hud_press_never_starts_selection() {
        let mut app = real_app();
        app.insert_resource(crate::ui::hud::HudPointer(false));

        aim_at(&mut app, 50.0, 50.0);
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        step(&mut app);
        app.world_mut().resource_mut::<crate::ui::hud::HudPointer>().0 = true;
        aim_at(&mut app, 350.0, 350.0);
        step(&mut app);
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().release(MouseButton::Left);
        step(&mut app);
        assert_eq!(sel(&app), [A, B], "a world-origin box completes even when released over HUD");
        assert!(app.world().resource::<Drag>().start.is_none());

        aim_at(&mut app, 100.0, 100.0);
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        step(&mut app);
        assert!(app.world().resource::<Drag>().start.is_none(), "HUD press is not a map drag");
        app.world_mut().resource_mut::<crate::ui::hud::HudPointer>().0 = false;
        aim_at(&mut app, 500.0, 100.0);
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().release(MouseButton::Left);
        step(&mut app);
        assert_eq!(sel(&app), [A, B], "releasing a HUD-origin press over the map does not select");
    }

    #[test]
    fn box_takes_ships_never_stations() {
        let mut app = app();
        // Covers ships A, B, the enemy E and the own yard Y1: ships only.
        drag(&mut app, (50.0, 50.0), (350.0, 350.0));
        assert_eq!(sel(&app), [A, B]);
        // A box with only a station in it selects nothing.
        drag(&mut app, (150.0, 150.0), (250.0, 250.0));
        assert!(sel(&app).is_empty());
        // A box over two stations (and nothing else) selects nothing either.
        drag(&mut app, (150.0, 150.0), (650.0, 350.0));
        assert!(sel(&app).is_empty());
    }

    /// The same drawn units with authored Roots selection metadata and a typed
    /// attack mount; no installed content or OS input is needed.
    fn producer_box_app(profile: sta_content::Profile) -> App {
        use sta_content::{DefRef, Hardpoint, UnitDef, WeaponDef, WeaponKind};

        let raw = |name: &str, text: &str| {
            let text = text.to_owned();
            Arc::new(sta_odf::resolve(name, &mut |_| Some(text.clone())).unwrap())
        };
        let mut low = UnitDef::new("low", "craft");
        low.raw = raw("low", "preferredSelect = 0\n");
        let mut combat = UnitDef::new("combat", "craft");
        combat.hardpoints.push(Hardpoint { weapon: DefRef::new("beam"), node: "hp01".into(), arc: None });
        let utility = UnitDef::new("utility", "craft");
        let mut yard = UnitDef::new("yard", "shipyard");
        yard.raw = raw("yard", "buildHardpoint = \"build\"\n");
        yard.build.list.push(DefRef::new("combat"));
        let mut missing = UnitDef::new("missing", "shipyard");
        missing.build.list.push(DefRef::new("combat"));
        let mut empty = UnitDef::new("empty", "shipyard");
        empty.raw = raw("empty", "buildHardpoint = \"build\"\n");
        let db = sta_content::ContentDb::builder()
            .profile(profile)
            .unit(low).unit(combat).unit(utility).unit(yard).unit(missing).unit(empty)
            .weapon(WeaponDef::new("beam", "phaser", WeaponKind::Beam))
            .build().unwrap();
        let mut app = build_with_profile(false, profile);
        let mut view = (**app.world().resource::<SimLink>().curr()).clone();
        for u in &mut view.units {
            let name = match u.id { A | E | F | D => "low", B => "combat", C => "utility", Y1 | Y2 => "yard", _ => unreachable!() };
            u.def = db.key(name).unwrap();
        }
        view.units.push(unit(9, db.key("missing").unwrap().0, 0, 400.0, 300.0));
        view.units.push(unit(10, db.key("empty").unwrap().0, 0, 500.0, 300.0));
        app.world_mut().spawn((SimEntity(EntityId(9)), SelectRadius(50.0), GlobalTransform::from(Transform::from_xyz(400.0, 0.0, 300.0))));
        app.world_mut().spawn((SimEntity(EntityId(10)), SelectRadius(50.0), GlobalTransform::from(Transform::from_xyz(500.0, 0.0, 300.0))));
        app.insert_resource(ContentRes(Arc::new(db)));
        app.insert_resource(SimLink::new(Box::new(Frozen(Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
        app
    }

    /// #1787: Roots classes a producer with a build hardpoint as a ship, so Shift-click adds it
    /// to selected ships; other profiles refuse a station there.
    #[test]
    fn roots_shift_click_adds_a_hardpoint_yard_to_ships() {
        for (profile, want) in [(sta_content::Profile::Fo4, vec![B, Y1]), (sta_content::Profile::Sta2Classic, vec![B])] {
            let mut app = producer_box_app(profile);
            click(&mut app, 300.0, 100.0);
            assert_eq!(sel(&app), [B], "{profile:?}");
            press(&mut app, KeyCode::ShiftLeft);
            click(&mut app, 200.0, 200.0);
            release(&mut app, KeyCode::ShiftLeft);
            assert_eq!(sel(&app), want, "{profile:?}");
        }
    }

    #[test]
    fn roots_box_takes_producers_alone_and_prefers_combat_in_a_mixed_box() {
        let mut roots = producer_box_app(sta_content::Profile::Fo4);
        drag(&mut roots, (150.0, 150.0), (650.0, 350.0));
        assert_eq!(sel(&roots), [Y1, Y2, EntityId(10)], "authored producers, with or without a build list, but not a yard missing a hardpoint");
        press(&mut roots, KeyCode::ShiftLeft);
        drag(&mut roots, (50.0, 50.0), (350.0, 150.0));
        assert_eq!(sel(&roots), [Y1, Y2, EntityId(10), B], "Shift box keeps selected producers and adds the preferred candidate");
        release(&mut roots, KeyCode::ShiftLeft);
        step(&mut roots);
        drag(&mut roots, (50.0, 50.0), (650.0, 350.0));
        assert_eq!(sel(&roots), [B, C], "combat excludes producers and explicit low priority craft, not ordinary utility craft");

        // The key alone decides among craft: no weapon is asked for, and a preferred one sends the others away.
        drag(&mut roots, (450.0, 50.0), (750.0, 550.0));
        assert_eq!(sel(&roots), [C, Y2, EntityId(10)], "the low priority craft is not kept beside them");

        let mut dying = producer_box_app(sta_content::Profile::Fo4);
        let mut view = (**dying.world().resource::<SimLink>().curr()).clone();
        view.units.iter_mut().find(|u| u.id == Y2).unwrap().flags = UnitFlags::DYING;
        dying.insert_resource(SimLink::new(Box::new(Frozen(Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
        drag(&mut dying, (150.0, 150.0), (650.0, 350.0));
        assert_eq!(sel(&dying), [Y1, EntityId(10)], "a dying producer is not box eligible");

        let mut other = producer_box_app(sta_content::Profile::Native);
        drag(&mut other, (150.0, 150.0), (650.0, 350.0));
        assert!(sel(&other).is_empty(), "other profiles still exclude stations");
        drag(&mut other, (50.0, 50.0), (650.0, 350.0));
        assert_eq!(sel(&other), [A, B, C], "other profiles retain their craft-only box behavior");
    }

    /// `preferredSelect` in the box: every Fleet Operations game keeps only preferred craft once one is caught, whatever
    /// order they come in; the Armada games do not read the key.
    #[test]
    fn a_box_keeps_only_preferred_craft_in_fleet_operations() {
        use sta_content::Profile;
        for profile in Profile::ALL {
            let prefers = match profile {
                Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
                Profile::Native | Profile::Sta1Classic | Profile::Sta2Classic => false,
            };
            let mut app = producer_box_app(profile);
            drag(&mut app, (50.0, 50.0), (550.0, 150.0));
            assert_eq!(sel(&app), if prefers { vec![B, C] } else { vec![A, B, C] }, "{profile:?}");
            // Shift: a preferred one selected keeps the others out, and a preferred one caught sends the others away.
            press(&mut app, KeyCode::ShiftLeft);
            drag(&mut app, (50.0, 50.0), (150.0, 150.0));
            assert_eq!(sel(&app).contains(&A), !prefers, "{profile:?}");
            release(&mut app, KeyCode::ShiftLeft);
            step(&mut app);
            drag(&mut app, (50.0, 50.0), (150.0, 150.0));
            assert_eq!(sel(&app), [A], "alone it is taken, {profile:?}");
            press(&mut app, KeyCode::ShiftLeft);
            drag(&mut app, (250.0, 50.0), (350.0, 150.0));
            assert_eq!(sel(&app), if prefers { vec![B] } else { vec![A, B] }, "{profile:?}");
        }
    }

    #[test]
    fn shift_box_over_a_selected_station_drops_it() {
        let mut app = app();
        click(&mut app, 200.0, 200.0);
        assert_eq!(sel(&app), [Y1]);
        press(&mut app, KeyCode::ShiftLeft);
        drag(&mut app, (50.0, 50.0), (350.0, 150.0));
        assert_eq!(sel(&app), [A, B]);
    }

    #[test]
    fn field_yard_click_uses_live_owned_attachments_and_shift_toggles_the_complex() {
        use sta_content::{Profile, ResearchSlot, UnitDef};
        use sta_sim::view::ProducerRow;
        let mut app = app();
        let mut root = UnitDef::new("root", "research");
        root.raw = sta_odf::resolve("root.odf", &mut |name| Some(if name == "root.odf" {
            "#include \"base.odf\"".into()
        } else { "selectPodsTogether = 1".into() })).unwrap().into();
        root.research_slots.push(ResearchSlot { node: "marker".into(), reserved_for: None, pose: None });
        assert!(!root.selects_attached_yards(Profile::Sta1Classic));
        let db = ContentDb::builder().profile(Profile::FleetOps4)
            .unit(root).unit(UnitDef::new("yard", "shipyard")).unit(UnitDef::new("science", "pod")).build().unwrap();
        let k = |name| db.key(name).unwrap().0;
        let mut units = vec![
            unit(1, k("root"), 0, 100., 100.), unit(2, k("yard"), 0, 300., 100.),
            unit(3, k("science"), 0, 500., 100.), unit(4, k("yard"), 1, 100., 300.),
            unit(5, k("yard"), 0, 5000., 100.), unit(7, k("root"), 0, 200., 200.),
            unit(8, k("yard"), 0, 600., 300.),
        ];
        units[4].flags = UnitFlags::SELECTABLE | UnitFlags::DYING;
        let view = Arc::new(WorldView { units, producer_rows: vec![
            ProducerRow { id: A, pods: vec![B, C, E, EntityId(5), EntityId(99)], ..default() },
            ProducerRow { id: Y1, pods: vec![Y2], ..default() },
        ], ..default() });
        app.insert_resource(ContentRes(Arc::new(db)));
        app.insert_resource(SimLink::new(Box::new(Frozen(view)), Box::new(LocalRouter::new()), PlayerId(0)));
        click(&mut app, 300., 100.);
        assert_eq!(sel(&app), [A, B]);
        click(&mut app, 100., 100.);
        assert_eq!(sel(&app), [A, B]);
        press(&mut app, KeyCode::ShiftLeft);
        click(&mut app, 200., 200.);
        assert_eq!(sel(&app), [A, B, Y1, Y2]);
        click(&mut app, 300., 100.);
        assert_eq!(sel(&app), [Y1, Y2]);
        click(&mut app, 600., 300.);
        assert!(sel(&app).is_empty());
    }

    #[test]
    fn field_yard_selection_admits_every_member_or_none() {
        for (cap, used) in [(40, 29), (17, 16)] {
            let mut selected: Vec<_> = (1..=used).map(EntityId).collect();
            let original = selected.clone();
            let group = [EntityId(90), EntityId(91)];
            assert!(!toggle_complex(&mut selected, &group, true, MaxSelection::new(cap)));
            assert_eq!(selected, original);
            selected.pop();
            assert!(toggle_complex(&mut selected, &group, true, MaxSelection::new(cap)));
            assert!(selected.ends_with(&group));
        }
    }

    #[test]
    fn a_click_selects_a_station_but_shift_never_mixes() {
        let mut app = app();
        click(&mut app, 200.0, 200.0);
        assert_eq!(sel(&app), [Y1]);
        // A click on another station replaces; Shift-click does too (never two stations).
        press(&mut app, KeyCode::ShiftLeft);
        click(&mut app, 600.0, 300.0);
        assert_eq!(sel(&app), [Y2]);
        // Shift-click a ship over a station: the ship replaces it.
        click(&mut app, 100.0, 100.0);
        assert_eq!(sel(&app), [A]);
        // Shift-click a station over ships: refused.
        click(&mut app, 200.0, 200.0);
        assert_eq!(sel(&app), [A]);
        click(&mut app, 300.0, 100.0);
        assert_eq!(sel(&app), [A, B]);
    }

    #[test]
    fn double_click_on_a_station_stays_stations_only() {
        let mut app = app();
        click(&mut app, 200.0, 200.0);
        click(&mut app, 200.0, 200.0);
        assert!(sel(&app).iter().all(|id| [Y1, Y2].contains(id)), "{:?}", sel(&app));
        assert!(sel(&app).contains(&Y1));
    }

    #[test]
    fn the_drawn_box_lands_on_the_cursor_at_any_ui_scale() {
        // Cursor positions are logical pixels; a Px value is multiplied by UiScale.
        let (l, t, w, h) = box_node(Vec2::new(300.0, 200.0), Vec2::new(100.0, 400.0), 2.0);
        assert_eq!((l * 2.0, t * 2.0, w * 2.0, h * 2.0), (100.0, 200.0, 200.0, 200.0));
        assert_eq!(box_node(Vec2::new(10.0, 20.0), Vec2::new(30.0, 60.0), 1.0), (10.0, 20.0, 20.0, 40.0));
        // A zero scale cannot divide.
        assert_eq!(box_node(Vec2::ZERO, Vec2::splat(4.0), 0.0), (0.0, 0.0, 4.0, 4.0));
    }

    #[test]
    fn the_box_node_follows_the_cursor_in_the_same_frame() {
        let mut app = app();
        app.insert_resource(UiScale(2.0));
        app.world_mut().spawn((SelectBox, Node::default(), Visibility::Hidden));
        aim_at(&mut app, 100.0, 100.0);
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        step(&mut app);
        aim_at(&mut app, 300.0, 200.0);
        app.update();
        let (node, vis) = app.world_mut().query::<(&Node, &Visibility)>().single(app.world()).unwrap();
        assert_eq!(*vis, Visibility::Visible);
        assert_eq!((node.left, node.top, node.width, node.height), (Val::Px(50.0), Val::Px(50.0), Val::Px(100.0), Val::Px(50.0)));
    }

    #[test]
    fn enemy_is_inspected_alone() {
        let mut app = app();
        click(&mut app, 100.0, 100.0);
        click(&mut app, 100.0, 300.0);
        assert_eq!(sel(&app), [E]);
        assert!(own_selection(app.world().resource::<Selection>(), app.world().resource::<SimLink>()).is_empty());
        press(&mut app, KeyCode::ShiftLeft);
        click(&mut app, 300.0, 100.0);
        assert_eq!(sel(&app), [B]);
    }

    #[test]
    fn double_click_selects_visible_own_units_of_the_class() {
        let mut app = app();
        click(&mut app, 100.0, 100.0);
        click(&mut app, 100.0, 100.0);
        // A, B and D (class 1, on screen): not C (class 2), E (enemy), F (off screen).
        assert_eq!(sorted(sel(&app)), [A, B, D]);
    }

    /// `originalClass` (Fleet Operations hooks, Native): a double click also takes craft whose ODF
    /// or own `originalClass` is the clicked craft's `originalClass`, never a different-kind unit.
    #[test]
    fn double_click_takes_craft_that_share_the_original_class() {
        // C (cls2) names cls1 as its original class: clicking A (cls1) takes it, clicking C takes the cls1 craft.
        let mut app = build_with_defs(false, sta_content::Profile::Fo4, |d| {
            if d.odf == "cls2" { d.original_class = Some("cls1".into()); }
        });
        click(&mut app, 100.0, 100.0);
        click(&mut app, 100.0, 100.0);
        assert_eq!(sorted(sel(&app)), sorted(vec![A, B, C, D]));
        let mut app = build_with_defs(false, sta_content::Profile::Fo4, |d| {
            if d.odf == "cls2" { d.original_class = Some("cls1".into()); }
        });
        click(&mut app, 500.0, 100.0);
        click(&mut app, 500.0, 100.0);
        assert_eq!(sorted(sel(&app)), sorted(vec![A, B, C, D]));
    }

    #[test]
    fn original_class_matching_is_asymmetric_and_craft_only() {
        let mut b = ContentDb::builder().profile(sta_content::Profile::Fo4);
        let mut rank = sta_content::UnitDef::new("rank", "craft");
        rank.original_class = Some("base".into());
        let mut other_rank = sta_content::UnitDef::new("other_rank", "craft");
        other_rank.original_class = Some("base".into());
        let mut own = sta_content::UnitDef::new("own", "craft");
        own.original_class = Some("elsewhere".into());
        let mut mine = sta_content::UnitDef::new("mine_field", "mine");
        mine.original_class = Some("base".into());
        for d in [sta_content::UnitDef::new("base", "craft"), rank, other_rank, own, mine] {
            b = b.unit(d);
        }
        let content = ContentRes(Arc::new(b.build().unwrap()));
        let k = |n: &str| content.0.key(n).unwrap();
        let same = |p, q| same_type(Some(&content), k(p), k(q));
        assert!(same("rank", "other_rank"), "two ranks of one original class");
        assert!(same("rank", "base"), "the candidate's ODF is the key");
        assert!(same("base", "rank"), "no original class: the key is the clicked ODF");
        assert!(!same("own", "base") && !same("own", "rank"), "an own original class replaces the clicked ODF");
        assert!(!same("base", "mine_field"), "a non-craft candidate matches only its own class");
        assert!(!same_type(None, k("rank"), k("base")), "without content only the same def");
    }

    /// UI-32: away from Roots `select_next_ship` steps through the own ships by id, wrapping;
    /// stations are skipped.
    #[test]
    fn select_next_ship_steps_through_the_own_ships() {
        let mut app = app();
        tap(&mut app, KeyCode::BracketLeft);
        assert_eq!(sel(&app), [A], "nothing selected: the first own ship");
        tap(&mut app, KeyCode::BracketLeft);
        assert_eq!(sel(&app), [B]);
        click(&mut app, 700.0, 500.0);
        let last = sel(&app);
        tap(&mut app, KeyCode::BracketLeft);
        assert_eq!(sel(&app), [A], "after the last own ship ({last:?}) it wraps round");
    }

    /// A group key that presses an item of the selected producers gives only that.
    #[test]
    fn a_group_key_gives_way_to_a_build_key() {
        let mut app = app();
        app.world_mut().resource_mut::<ControlGroups>().groups[0] = vec![B];
        app.world_mut().resource_mut::<Selection>().0 = vec![A];
        app.insert_resource(crate::shared::keys::BuildKeys(vec![KeyCode::Digit1]));
        tap(&mut app, KeyCode::Digit1);
        assert_eq!(sel(&app), [A], "the item takes the key");
        app.insert_resource(crate::shared::keys::BuildKeys::default());
        tap(&mut app, KeyCode::Digit1);
        assert_eq!(sel(&app), [B]);
    }

    /// #2400: in the Armada II family the next-ship cycle passes over a ship without a behaviour
    /// controller; a click still selects it. STA64's own profile keeps it in the cycle.
    #[test]
    fn select_next_ship_passes_over_a_ship_without_a_controller() {
        for (profile, next) in [(sta_content::Profile::Sta2Classic, F), (sta_content::Profile::Fo3, F), (sta_content::Profile::Native, C)] {
            let app = build_with_defs(false, profile, |d| d.orders_refused = d.odf == "cls2");
            let link = app.world().resource::<SimLink>();
            let content = app.world().resource::<ContentRes>();
            assert_eq!(next_own_ship(link, Some(content), &[B]), Some(next), "{profile:?}");
            let mut app = build_with_defs(false, profile, |d| d.orders_refused = d.odf == "cls2");
            click(&mut app, 500.0, 100.0);
            assert_eq!(sel(&app), [C], "{profile:?}: a click still selects it");
        }
    }

    /// Press the next-ship key in a world where `edit` has changed the unit views and the defs, and give the selection.
    fn next_ship_key(profile: sta_content::Profile, defs: impl Fn(&mut sta_content::UnitDef), edit: impl Fn(&mut Vec<UnitView>)) -> Vec<EntityId> {
        let mut app = build_with_defs(false, profile, defs);
        let mut view = (**app.world().resource::<SimLink>().curr()).clone();
        edit(&mut view.units);
        app.insert_resource(SimLink::new(Box::new(Frozen(Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
        aim_at(&mut app, 400.0, 300.0);
        let key = if profile == sta_content::Profile::Fo4 { KeyCode::KeyW } else { KeyCode::BracketLeft };
        tap(&mut app, key);
        sel(&app)
    }

    fn set_hull(units: &mut [UnitView], id: EntityId, now: i32, max: i32) {
        let u = units.iter_mut().find(|u| u.id == id).unwrap();
        u.hull = [Fixed::from_int(now), Fixed::from_int(max)];
    }

    fn unit_mut(units: &mut [UnitView], id: EntityId) -> &mut UnitView {
        units.iter_mut().find(|u| u.id == id).unwrap()
    }

    /// A view fraction of `edge` (now `edge`, maximum one), and the next one up.
    fn at(edge: f32) -> [Fixed; 2] {
        [Fixed::from_f64(f64::from(edge)), Fixed::ONE]
    }

    fn above(edge: f32) -> [Fixed; 2] {
        at(edge.next_up())
    }

    /// Shields `s` in the first facing, none in the others.
    fn shields(s: [Fixed; 2]) -> [[Fixed; 2]; 4] {
        [s, [Fixed::ZERO; 2], [Fixed::ZERO; 2], [Fixed::ZERO; 2]]
    }

    /// Roots: "damaged" is hull, crew or shields at or below their edges; zero shields and a
    /// missing crew maximum are not damage, a missing hull maximum is (read from the executable).
    #[test]
    fn roots_damaged_edges() {
        let whole = unit(1, 0, 0, 0.0, 0.0);
        assert!(!roots_damaged(&whole));
        let with = |edit: &dyn Fn(&mut UnitView)| {
            let mut u = whole.clone();
            edit(&mut u);
            roots_damaged(&u)
        };
        assert!(with(&|u| u.hull = at(ROOTS_HULL_EDGE)), "hull at its edge: damaged");
        assert!(!with(&|u| u.hull = above(ROOTS_HULL_EDGE)), "hull above it: whole");
        assert!(with(&|u| u.hull = [Fixed::ZERO, Fixed::ZERO]), "no hull maximum counts as no hull left");
        assert!(with(&|u| u.crew = Some(at(ROOTS_CREW_EDGE))), "crew at its edge: damaged");
        assert!(!with(&|u| u.crew = Some(above(ROOTS_CREW_EDGE))), "crew above it: whole");
        assert!(!with(&|u| u.crew = Some([Fixed::ZERO, Fixed::ZERO])), "no crew maximum is a full crew");
        assert!(with(&|u| u.shields = shields(at(ROOTS_SHIELD_EDGE))), "shields at their edge: damaged");
        assert!(!with(&|u| u.shields = shields(above(ROOTS_SHIELD_EDGE))), "shields above it: whole");
        assert!(!with(&|u| u.shields = shields([Fixed::ZERO, Fixed::ONE])), "shields down to zero are not damage");
        assert!(!with(&|u| u.shields = [[Fixed::ZERO; 2]; 4]), "no shields at all are not damage");
    }

    #[test]
    fn roots_next_damaged_selects_hull_at_its_edge_not_above() {
        let got = next_ship_key(sta_content::Profile::Fo4, |_| {}, |us| {
            unit_mut(us, A).hull = at(ROOTS_HULL_EDGE);
            unit_mut(us, B).hull = above(ROOTS_HULL_EDGE);
        });
        assert_eq!(got, [A]);
    }

    #[test]
    fn roots_next_damaged_selects_low_crew_full_hull() {
        let got = next_ship_key(sta_content::Profile::Fo4, |_| {}, |us| unit_mut(us, B).crew = Some(at(ROOTS_CREW_EDGE)));
        assert_eq!(got, [B]);
    }

    #[test]
    fn roots_next_damaged_selects_a_slowed_ship() {
        let mut app = build_with_defs(false, sta_content::Profile::Fo4, |_| {});
        let mut view = (**app.world().resource::<SimLink>().curr()).clone();
        view.effect_bar_rows.push(sta_sim::view::EffectBarRow { unit: C, kind: sta_sim::view::EffectBarKind::Slow, caster: ContentKey::NONE, ticks_left: None });
        app.insert_resource(SimLink::new(Box::new(Frozen(Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
        aim_at(&mut app, 400.0, 300.0);
        tap(&mut app, KeyCode::KeyW);
        assert_eq!(sel(&app), [C]);
    }

    /// Miners and producers are left out even when damaged; an own station that produces nothing
    /// is taken. Newest first.
    #[test]
    fn roots_next_damaged_skips_miners_and_producers_and_takes_other_stations() {
        let defs = |d: &mut sta_content::UnitDef| match d.odf.as_str() {
            "cls1" => d.miner = true,
            "cls2" => d.class = sta_content::ClassLabel::new("sensor"),
            _ => {}
        };
        let damage = |us: &mut Vec<UnitView>| {
            for id in [A, C, Y1] {
                unit_mut(us, id).hull = at(ROOTS_HULL_EDGE);
            }
        };
        assert_eq!(next_ship_key(sta_content::Profile::Fo4, defs, damage), [C], "the sensor, not the miner or the yard");
        assert_eq!(next_ship_key(sta_content::Profile::Fo4, |_| {}, damage), [C, A], "without the exclusions both craft, newest first");
        let trading = |d: &mut sta_content::UnitDef| if d.odf == "yard" { d.class = sta_content::ClassLabel::new("trading_station") };
        assert!(next_ship_key(sta_content::Profile::Fo4, trading, |us| unit_mut(us, Y1).hull = at(ROOTS_HULL_EDGE)).is_empty(), "the trading station is a producer");
    }

    /// A craft that a yard takes apart is no longer drawn, so the key passes it over.
    #[test]
    fn roots_next_damaged_passes_over_a_craft_being_taken_apart() {
        for apart in [false, true] {
            let mut app = build_with_defs(false, sta_content::Profile::Fo4, |_| {});
            aim_at(&mut app, 400.0, 400.0);
            let mut view = (**app.world().resource::<SimLink>().curr()).clone();
            unit_mut(&mut view.units, C).hull = at(ROOTS_HULL_EDGE);
            view.recycled_at_yard = if apart { vec![C] } else { Vec::new() };
            app.insert_resource(SimLink::new(Box::new(Frozen(Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
            tap(&mut app, KeyCode::KeyW);
            assert_eq!(sel(&app).is_empty(), apart);
        }
    }

    #[test]
    fn roots_next_damaged_includes_controllerless_unit() {
        let got = next_ship_key(sta_content::Profile::Fo4, |d| d.orders_refused = d.odf == "cls2", |us| unit_mut(us, C).hull = at(ROOTS_HULL_EDGE));
        assert_eq!(got, [C]);
    }

    /// Only objects whose origin is in the view: the damaged ship far off screen is not taken.
    #[test]
    fn roots_next_damaged_keeps_to_the_view() {
        let got = next_ship_key(sta_content::Profile::Fo4, |_| {}, |us| {
            unit_mut(us, F).hull = at(ROOTS_HULL_EDGE);
            unit_mut(us, D).hull = at(ROOTS_HULL_EDGE);
        });
        assert_eq!(got, [D]);
    }

    /// The key's pick among damaged own ships: `spots` gives units their place and radius, `clip` the camera.
    fn roots_key_with_camera(spots: &[(EntityId, Vec3, f32)], clip: Mat4) -> Vec<EntityId> {
        let mut app = build_with_defs(false, sta_content::Profile::Fo4, |_| {});
        let mut view = (**app.world().resource::<SimLink>().curr()).clone();
        for (id, ..) in spots {
            unit_mut(&mut view.units, *id).hull = at(ROOTS_HULL_EDGE);
        }
        app.insert_resource(SimLink::new(Box::new(Frozen(Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
        let mut roots = app.world_mut().query::<(&SimEntity, &mut GlobalTransform, &mut SelectRadius)>();
        for (u, mut gt, mut radius) in roots.iter_mut(app.world_mut()) {
            if let Some((_, p, r)) = spots.iter().find(|s| s.0 == u.0) {
                *gt = GlobalTransform::from(Transform::from_translation(*p));
                radius.0 = *r;
            }
        }
        let size = Vec2::new(800.0, 600.0);
        app.world_mut().resource_mut::<Aim>().0 = Some(AimState { cursor: size / 2.0, ray: Ray3d::new(Vec3::ZERO, Dir3::NEG_Z), clip_from_world: clip, size });
        tap(&mut app, KeyCode::KeyW);
        sel(&app)
    }

    /// A camera at the origin that looks along -z.
    fn perspective() -> Mat4 {
        use bevy::camera::CameraProjection;
        PerspectiveProjection { fov: 1.0, aspect_ratio: 800.0 / 600.0, near: 1.0, ..default() }.get_clip_from_view()
    }

    /// The object must be drawn, by its bounding sphere: a large model whose origin is behind the camera is taken
    /// when the origin's mirrored projection is in the view, a small one there is not drawn.
    #[test]
    fn roots_next_damaged_takes_a_drawn_model_whose_origin_is_behind_the_camera() {
        let behind = Vec3::new(2.0, 1.0, 20.0);
        assert_eq!(roots_key_with_camera(&[(A, behind, 100.0), (B, behind, 5.0)], perspective()), [A]);
        // Drawn as well, but the mirrored projection of its origin is off the view.
        assert!(roots_key_with_camera(&[(A, Vec3::new(60.0, 0.0, 20.0), 100.0)], perspective()).is_empty());
        // The origin beside the view: drawn, and still not taken.
        assert!(roots_key_with_camera(&[(A, Vec3::new(-30.0, 0.0, -20.0), 100.0)], perspective()).is_empty());
        assert_eq!(roots_key_with_camera(&[(A, Vec3::new(0.0, 0.0, -20.0), 5.0)], perspective()), [A]);
    }

    /// An origin exactly on the view's edges and corners is in it, just past them it is not.
    #[test]
    fn roots_next_damaged_counts_the_edges_of_the_view() {
        let clip = Mat4::from_translation(Vec3::new(0.0, 0.0, 0.5)) * Mat4::from_scale(Vec3::new(1.0 / 400.0, 1.0 / 300.0, 1.0 / 1000.0));
        let at = |x: f32, y: f32| roots_key_with_camera(&[(A, Vec3::new(x, y, 0.0), 50.0)], clip);
        for (x, y) in [(-400.0, 0.0), (400.0, 0.0), (0.0, 300.0), (0.0, -300.0), (400.0, -300.0)] {
            assert_eq!(at(x, y), [A], "{x} {y}");
        }
        for (x, y) in [(-401.0, 0.0), (401.0, 0.0), (0.0, 301.0), (0.0, -301.0)] {
            assert!(at(x, y).is_empty(), "{x} {y}");
        }
    }

    /// A damaged own unit that is not drawn is passed over: one without a root (`render::units` drops the hidden
    /// ones) and one whose root is switched off. A cloaked own one is drawn, so taken.
    #[test]
    fn roots_next_damaged_passes_over_undrawn_units() {
        let mut app = build_with_defs(false, sta_content::Profile::Fo4, |_| {});
        let mut view = (**app.world().resource::<SimLink>().curr()).clone();
        for id in [A, B, C] {
            unit_mut(&mut view.units, id).hull = at(ROOTS_HULL_EDGE);
        }
        unit_mut(&mut view.units, C).flags = UnitFlags::SELECTABLE | UnitFlags::CLOAKED;
        app.insert_resource(SimLink::new(Box::new(Frozen(Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
        aim_at(&mut app, 400.0, 300.0);
        tap(&mut app, KeyCode::KeyW);
        assert_eq!(sel(&app), [C, B, A]);
        let mut roots = app.world_mut().query::<(Entity, &SimEntity)>();
        let root = |app: &App, roots: &mut QueryState<(Entity, &SimEntity)>, id| roots.iter(app.world()).find(|(_, u)| u.0 == id).unwrap().0;
        let (a, b) = (root(&app, &mut roots, A), root(&app, &mut roots, B));
        app.world_mut().despawn(a);
        app.world_mut().entity_mut(b).insert(InheritedVisibility::HIDDEN);
        tap(&mut app, KeyCode::KeyW);
        assert_eq!(sel(&app), [C]);
    }

    /// The key clears the selection first: with nothing damaged the selection ends empty.
    #[test]
    fn roots_next_damaged_with_nothing_damaged_clears_the_selection() {
        let mut app = build_with_defs(false, sta_content::Profile::Fo4, |_| {});
        click(&mut app, 100.0, 100.0);
        assert_eq!(sel(&app), [A]);
        aim_at(&mut app, 400.0, 300.0);
        tap(&mut app, KeyCode::KeyW);
        assert!(sel(&app).is_empty());
    }

    /// More damaged objects than the key takes: the newest ones, up to its cap.
    #[test]
    fn roots_next_damaged_takes_the_newest_up_to_the_cap() {
        let mut app = build_with_defs(false, sta_content::Profile::Fo4, |_| {});
        let mut view = (**app.world().resource::<SimLink>().curr()).clone();
        let def = view.units[0].def;
        let first = 100;
        let ids: Vec<EntityId> = (0..=ROOTS_DAMAGED_CAP as u32).map(|i| EntityId(first + i)).collect();
        for &id in &ids {
            let mut u = unit(id.0, def.0, 0, 400.0, 300.0);
            u.hull = at(ROOTS_HULL_EDGE);
            view.units.push(u);
            app.world_mut().spawn((SimEntity(id), SelectRadius(50.0), GlobalTransform::from(Transform::from_xyz(400.0, 0.0, 300.0)), InheritedVisibility::VISIBLE));
        }
        app.insert_resource(SimLink::new(Box::new(Frozen(Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
        aim_at(&mut app, 400.0, 300.0);
        tap(&mut app, KeyCode::KeyW);
        let want: Vec<EntityId> = ids.iter().rev().take(ROOTS_DAMAGED_CAP).copied().collect();
        assert_eq!(sel(&app), want);
    }

    /// Fleet Operations 4 runs the stock executable: the next-ship cycle, not the damaged one.
    #[test]
    fn fo4_evolution_next_ship_cycles_controlled_ships_not_damaged() {
        let got = next_ship_key(sta_content::Profile::FleetOps4, |_| {}, |us| set_hull(us, B, 10, 100));
        assert_eq!(got, [A], "the first own ship, not the damaged one");
        let got = next_ship_key(sta_content::Profile::FleetOps4, |d| d.orders_refused = d.odf == "cls1", |_| {});
        assert_eq!(got, [C], "a ship without a controller is passed over");
    }

    #[test]
    fn select_type_key_takes_every_own_unit_of_the_class() {
        let mut app = app();
        click(&mut app, 100.0, 100.0);
        tap(&mut app, KeyCode::KeyY);
        assert_eq!(sorted(sel(&app)), [A, B, F, D]);
    }

    /// Unit B in its dying phase: the view's flag, as the sim sets it under `dying_phase`.
    fn make_dying(app: &mut App, id: EntityId) {
        let mut view = (**app.world().resource::<SimLink>().curr()).clone();
        let u = view.units.iter_mut().find(|u| u.id == id).unwrap();
        u.flags = u.flags | sta_sim::view::UnitFlags::DYING;
        app.insert_resource(SimLink::new(Box::new(Frozen(Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(0)));
    }

    /// A unit in its dying phase cannot be picked by a click, a box, select-by-type, next-ship or a group
    /// recall (INTERIM: the original's pick rule for such a unit is not established); the same actions on a
    /// living unit are as before, so with the switch off (no unit is ever dying) nothing changes.
    #[test]
    fn a_dying_unit_cannot_be_picked() {
        // The same actions with nothing dying: B is picked each time.
        let mut app = app();
        click(&mut app, 300.0, 100.0);
        assert_eq!(sel(&app), [B]);
        drag(&mut app, (50.0, 50.0), (350.0, 150.0));
        assert_eq!(sel(&app), [A, B]);
        click(&mut app, 100.0, 100.0);
        tap(&mut app, KeyCode::KeyY);
        assert_eq!(sorted(sel(&app)), [A, B, F, D]);
        let link = app.world().resource::<SimLink>();
        assert_eq!(next_own_ship(link, None, &[A]), Some(B));

        // B dying.
        let mut app = build(false);
        make_dying(&mut app, B);
        click(&mut app, 300.0, 100.0);
        assert!(sel(&app).is_empty(), "a click on a dying unit selects nothing");
        drag(&mut app, (50.0, 50.0), (350.0, 150.0));
        assert_eq!(sel(&app), [A], "a box leaves the dying unit out");
        click(&mut app, 100.0, 100.0);
        tap(&mut app, KeyCode::KeyY);
        assert_eq!(sorted(sel(&app)), [A, F, D], "select-by-type leaves it out");
        let link = app.world().resource::<SimLink>();
        assert_eq!(next_own_ship(link, None, &[A]), Some(C), "next-ship skips it");
        app.world_mut().resource_mut::<ControlGroups>().groups[0] = vec![A, B];
        tap(&mut app, KeyCode::Digit1);
        assert_eq!(sel(&app), [A], "a group recall leaves it out");
    }

    /// A key picks no own unit the player does not see (`clearsFog = 0`); it stays in its group.
    #[test]
    fn keys_do_not_pick_an_own_unit_out_of_sight() {
        let mut app = build_with_defs(false, sta_content::Profile::Fo4, |def| def.clears_fog = false);
        let mut view = (**app.world().resource::<SimLink>().curr()).clone();
        view.visibility = vec![(PlayerId(0), view.units.iter().map(|u| u.id).filter(|&id| id != B).collect())];
        let source = Frozen(Arc::new(view));
        app.insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)));
        app.world_mut().resource_mut::<ControlGroups>().groups[0] = vec![A, B];
        tap(&mut app, KeyCode::Digit1);
        assert_eq!(sel(&app), [A]);
        assert_eq!(group(&app, 0), [A, B]);
    }

    #[test]
    fn control_group_assign_recall_and_double_tap_focus() {
        let mut app = app();
        drag(&mut app, (50.0, 50.0), (350.0, 150.0));
        assert_eq!(sel(&app), [A, B]);
        press(&mut app, KeyCode::ControlLeft);
        tap(&mut app, KeyCode::Digit1);
        release(&mut app, KeyCode::ControlLeft);
        step(&mut app);
        click(&mut app, 500.0, 100.0);
        assert_eq!(sel(&app), [C]);
        tap(&mut app, KeyCode::Digit1);
        assert_eq!(sel(&app), [A, B]);
        tap(&mut app, KeyCode::Digit1);
        let focus: Vec<_> = app.world_mut().resource_mut::<Messages<CameraFocus>>().drain().collect();
        assert_eq!(focus.len(), 1);
        // The member nearest the mean (200, 100): A and B tie, the first wins.
        assert!((focus[0].0 - Vec3::new(100.0, 0.0, 100.0)).length() < 1.0, "{:?}", focus[0].0);
        // An empty group recalls nothing.
        tap(&mut app, KeyCode::Digit2);
        assert_eq!(sel(&app), [A, B]);
    }

    #[test]
    fn rebinding_moves_the_action_to_another_key() {
        let mut app = app();
        app.world_mut().resource_mut::<KeyBindings>().rebind(crate::shared::keys::Action::SelectType, KeyCode::KeyQ);
        click(&mut app, 100.0, 100.0);
        tap(&mut app, KeyCode::KeyY);
        assert_eq!(sel(&app), [A]);
        tap(&mut app, KeyCode::KeyQ);
        assert_eq!(sorted(sel(&app)), [A, B, F, D]);
    }

    fn ctrl_digit(app: &mut App, digit: KeyCode) {
        press(app, KeyCode::ControlLeft);
        tap(app, digit);
        release(app, KeyCode::ControlLeft);
        step(app);
    }

    fn group(app: &App, n: usize) -> Vec<EntityId> {
        sorted(app.world().resource::<ControlGroups>().groups[n].clone())
    }

    #[test]
    fn shift_digit_adds_to_the_group_and_keeps_it_when_nothing_is_selected() {
        let mut app = app();
        click(&mut app, 100.0, 100.0);
        ctrl_digit(&mut app, KeyCode::Digit1);
        click(&mut app, 300.0, 100.0);
        press(&mut app, KeyCode::ShiftLeft);
        tap(&mut app, KeyCode::Digit1);
        release(&mut app, KeyCode::ShiftLeft);
        step(&mut app);
        assert_eq!(group(&app, 0), [A, B]);
        // Nothing selected: Shift+1 changes nothing.
        click(&mut app, 400.0, 400.0);
        press(&mut app, KeyCode::ShiftLeft);
        tap(&mut app, KeyCode::Digit1);
        release(&mut app, KeyCode::ShiftLeft);
        assert_eq!(group(&app, 0), [A, B]);
        // Shift+1 did not recall: the selection is still empty.
        assert!(sel(&app).is_empty());
    }

    #[test]
    fn ctrl_digit_replaces_and_empty_selection_empties() {
        let mut app = app();
        drag(&mut app, (50.0, 50.0), (350.0, 150.0));
        ctrl_digit(&mut app, KeyCode::Digit1);
        click(&mut app, 500.0, 100.0);
        ctrl_digit(&mut app, KeyCode::Digit1);
        assert_eq!(group(&app, 0), [C]);
        click(&mut app, 400.0, 400.0);
        ctrl_digit(&mut app, KeyCode::Digit1);
        assert!(group(&app, 0).is_empty());
    }

    /// The tenth group is the zero key's.
    #[test]
    fn the_zero_key_has_a_group_of_its_own() {
        let mut app = app();
        click(&mut app, 100.0, 100.0);
        ctrl_digit(&mut app, KeyCode::Digit0);
        click(&mut app, 300.0, 100.0);
        ctrl_digit(&mut app, KeyCode::Digit9);
        assert_eq!((group(&app, 9), group(&app, 8)), (vec![A], vec![B]));
        tap(&mut app, KeyCode::Digit0);
        assert_eq!(sel(&app), [A]);
    }

    #[test]
    fn a_unit_is_in_one_group_at_a_time() {
        let mut app = app();
        drag(&mut app, (50.0, 50.0), (350.0, 150.0));
        ctrl_digit(&mut app, KeyCode::Digit1);
        click(&mut app, 300.0, 100.0);
        ctrl_digit(&mut app, KeyCode::Digit2);
        assert_eq!(group(&app, 0), [A]);
        assert_eq!(group(&app, 1), [B]);
    }

    #[test]
    fn alt_digit_selects_and_centres_at_once() {
        let mut app = app();
        click(&mut app, 500.0, 100.0);
        ctrl_digit(&mut app, KeyCode::Digit3);
        click(&mut app, 100.0, 100.0);
        press(&mut app, KeyCode::AltLeft);
        tap(&mut app, KeyCode::Digit3);
        release(&mut app, KeyCode::AltLeft);
        assert_eq!(sel(&app), [C]);
        let focus: Vec<_> = app.world_mut().resource_mut::<Messages<CameraFocus>>().drain().collect();
        assert_eq!(focus.len(), 1);
        assert!((focus[0].0 - Vec3::new(500.0, 0.0, 100.0)).length() < 1.0);
    }

    #[test]
    fn roots_alt_group_recalls_station_from_mixed_group_without_changing_membership() {
        let mut app = build_with_profile(false, sta_content::Profile::Fo4);
        click(&mut app, 200.0, 200.0);
        assert_eq!(sel(&app), [Y1]);
        ctrl_digit(&mut app, KeyCode::Digit1);
        click(&mut app, 100.0, 100.0);
        press(&mut app, KeyCode::ShiftLeft);
        tap(&mut app, KeyCode::Digit1);
        release(&mut app, KeyCode::ShiftLeft);
        step(&mut app);
        assert_eq!(group(&app, 0), [A, Y1]);

        tap(&mut app, KeyCode::Digit1);
        assert_eq!(sorted(sel(&app)), [A, Y1], "ordinary recall keeps its full group");
        press(&mut app, KeyCode::AltLeft);
        tap(&mut app, KeyCode::Digit1);
        release(&mut app, KeyCode::AltLeft);
        assert_eq!(sel(&app), [Y1]);
        assert_eq!(group(&app, 0), [A, Y1]);
        let focus: Vec<_> = app.world_mut().resource_mut::<Messages<CameraFocus>>().drain().collect();
        assert_eq!(focus.len(), 1);
        assert!((focus[0].0 - Vec3::new(200.0, 0.0, 200.0)).length() < 1.0);
    }

    #[test]
    fn roots_alt_ship_only_and_other_profile_mixed_recall_stay_full() {
        let mut roots = build_with_profile(false, sta_content::Profile::Fo4);
        roots.world_mut().resource_mut::<ControlGroups>().groups[0] = vec![A, B];
        press(&mut roots, KeyCode::AltLeft);
        tap(&mut roots, KeyCode::Digit1);
        release(&mut roots, KeyCode::AltLeft);
        assert_eq!(sel(&roots), [A, B]);

        let mut other = app();
        other.world_mut().resource_mut::<ControlGroups>().groups[0] = vec![A, Y1];
        press(&mut other, KeyCode::AltLeft);
        tap(&mut other, KeyCode::Digit1);
        release(&mut other, KeyCode::AltLeft);
        assert_eq!(sel(&other), [A, Y1]);
        assert_eq!(group(&other, 0), [A, Y1]);
    }

    #[test]
    fn roots_built_ship_inherits_station_group_without_changing_selection() {
        let mut roots = build_with_profile(true, sta_content::Profile::Fo4);
        step(&mut roots);
        roots.world_mut().resource_mut::<ControlGroups>().groups[0] = vec![Y1, A];
        roots.world_mut().resource_mut::<Selection>().0 = vec![C];
        roots.world_mut().write_message(SimMsg(SimEvent::Built { builder: Y1, id: B }));
        step(&mut roots);
        assert_eq!(group(&roots, 0), [A, B, Y1]);
        assert_eq!(sel(&roots), [C], "building a ship does not select it");
        tap(&mut roots, KeyCode::Digit1);
        assert_eq!(sorted(sel(&roots)), [A, B, Y1], "the next recall sees the inherited ship");

        roots.world_mut().write_message(SimMsg(SimEvent::Built { builder: A, id: F }));
        step(&mut roots);
        assert_eq!(group(&roots, 0), [A, B, Y1], "a grouped craft is not a station builder");

        let mut other = build_with_profile(true, sta_content::Profile::Native);
        step(&mut other);
        other.world_mut().resource_mut::<ControlGroups>().groups[0] = vec![Y1];
        other.world_mut().write_message(SimMsg(SimEvent::Built { builder: Y1, id: B }));
        step(&mut other);
        assert_eq!(group(&other, 0), [Y1], "other profiles keep their group behavior");
    }

    #[test]
    fn selection_stops_at_the_cap() {
        assert_eq!(MaxSelection::new(5).get(), 17);
        assert_eq!(MaxSelection::new(500).get(), 120);
        assert_eq!(MaxSelection::default().get(), 40);
        let mut v: Vec<EntityId> = (0..30).map(EntityId).collect();
        cap(&mut v, MaxSelection::new(17));
        assert_eq!(v.len(), 17);
    }

    #[test]
    fn group_tap_window_is_750_ms() {
        assert_eq!(GROUP_TAP, 0.75);
    }
}
