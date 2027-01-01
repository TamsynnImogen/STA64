//! The order point of the main view and its height (the goal height of a move).
//!
//! Rule STA64 follows (grades: read from the Armada II executable and the Fleet Operations hook, static; the
//! per-install values are read from data; nothing here was measured on the bench):
//! - Each frame the point is where the pointer's ray meets a horizontal plane. That plane's height comes from
//!   `cfgTACTICAL_WHERE_MODE` ([`sta_content::OverviewCfg::where_mode`]): 1 the camera's look-at height (INTERIM:
//!   the original reads its tactical camera's point of interest, which STA64's orbit camera stands in for), 2 the
//!   live mean height of the selection, 3 a height kept until the selection changes, then reset to the mean of
//!   each selected craft's destination height (its position's where it has none; INTERIM: the destination the
//!   client last ordered stands in for the end of the craft's path), any other value the zero plane.
//! - Holding the height key ([`KeyBindings::height_action`]: Shift, as in Armada II) with no left button held
//!   freezes the point's x and z; its height is where the ray meets the vertical plane through the point that
//!   faces the camera (the camera's forward vector, flattened, is its normal), clamped to the header's combat
//!   floor and ceiling. Mode 3 keeps that height after the key is let go, until the selection changes.
//!   STA64's own: on the frame a left press ends a lift the point stays where it was, since an armed command takes
//!   the click there.
//! - Armada I has no such gesture and no where mode: every point order sits on the plane midway between its combat
//!   floor and ceiling. The Fleet Operations family turns the gesture off with `DISABLE_HEIGHT_CHANGE = 1`.
//! - Moves, warp moves, patrols and rally points given in the main view go to this point, and each waypoint
//!   ([`Action::EnterWaypoint`] held) keeps the height it was laid at. The minimap's warp move takes this height;
//!   its other orders go to the middle of the combat floor and ceiling.
//! - Feedback ([`draw`]): while the cursor's action is a move, warp move, patrol or rally, with an own selection,
//!   nothing hovered and no selection band, a white square at the point (a quarter of `GRID_FX_MAX_SIZE` each
//!   side) and a vertical post from the point to the zero plane, green above it and red at or below. The hovered
//!   unit gets a post too. The posts follow the gesture's switch (Fleet Operations with the switch on keeps the
//!   square and loses the posts); Armada I draws the square on its mid plane and no post (read from the
//!   executable, static). None of it is drawn while the in-game menu, a mission window, the chat box or the
//!   editor has the input (`order_point_shown` in `input`): the point stands still then.
//! - The order ring ([`OrderRings`], [`draw_rings`]): a point order without a target that was taken leaves a white
//!   square at its point, which turns and shrinks away within a moment (the `GRID_FX_*` entries, [`GridFx`]; read
//!   from the Armada I and Armada II executables, static; the Fleet Operations hooks and Roots leave the routine
//!   alone). STA64 draws the square and the ring as outlines, and steps the ring by time where the originals step
//!   it once per drawn frame ([`OrderRing::step_seconds`]).
//!
//! No sim, replay or wire format changes: an order already carries its point.

use bevy::prelude::*;
use sta_sim::EntityId;

use crate::shared::keys::{Action, KeyBindings};
use super::orders::{Aim, GroundAt};
use crate::shared::selection::OrderTargets;
use super::select::own_selection;
use crate::sim_link::{ContentRes, Selection, SimLink};

/// What decides the order point for the mounted content.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WhereRule {
    /// `cfgTACTICAL_WHERE_MODE`.
    pub mode: i64,
    /// The player may lift the point (and the height posts are drawn).
    pub lift: bool,
    /// Armada I: every point order on this plane, whatever else holds.
    pub fixed: Option<f32>,
    /// The combat floor and ceiling.
    pub bounds: (f32, f32),
    /// Half the side of the order point's square.
    pub square: f32,
}

/// The order point's square is this share of `GRID_FX_MAX_SIZE` on each side of the point (read from the
/// executables, static).
const SQUARE_SHARE: f32 = 0.25;

/// The frames the originals are taken to draw in a second, where they count a ring's life in drawn frames (STA64's
/// figure, the same as for Armada I's chat lines; no frame rate of theirs was measured).
const ORIGINAL_FRAMES_PER_SECOND: f64 = 30.0;

/// The numbers of the order ring and of the order point's square: the `GRID_FX_*` entries of `RTS_CFG.h`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridFx {
    /// `GRID_FX_MAX_SIZE`: the ring's first size, from its centre to a corner.
    pub max_size: f32,
    /// `GRID_FX_MIN_SIZE`: a ring that a step made smaller than this is gone.
    pub min_size: f32,
    /// `GRID_FX_GROWTH_RATE`: the factor of one step.
    pub growth_rate: f32,
    /// `GRID_FX_GROWTH_INTERVAL`: the seconds of real time between two steps, where it is longer than a frame of
    /// the originals ([`OrderRing::step_seconds`]).
    pub growth_interval: f32,
    /// `GRID_FX_ROTATION_SPEED`: the ring's turn about the vertical in radians at its first size; the turn shrinks
    /// with the ring.
    pub rotation_speed: f32,
}

impl GridFx {
    /// What the executables hold for an entry the header does not set, the same in every game (read from the
    /// Armada I and Armada II executables, static; no stock header sets an entry: read from data).
    pub const BUILT_IN: GridFx = GridFx { max_size: 50.0, min_size: 2.0, growth_rate: 0.83, growth_interval: 0.01, rotation_speed: 2.0 };

    /// The header's entries, and the built-in value for each it does not set.
    pub fn of(cfg: &sta_content::OverviewCfg) -> GridFx {
        let or = |entry: Option<sta_sim::Fixed>, built_in: f32| entry.map_or(built_in, sta_sim::Fixed::to_f32);
        let d = GridFx::BUILT_IN;
        GridFx {
            max_size: or(cfg.grid_fx_max_size, d.max_size),
            min_size: or(cfg.grid_fx_min_size, d.min_size),
            growth_rate: or(cfg.grid_fx_growth_rate, d.growth_rate),
            growth_interval: or(cfg.grid_fx_growth_interval, d.growth_interval),
            rotation_speed: or(cfg.grid_fx_rotation_speed, d.rotation_speed),
        }
    }
}

/// One order ring: the mark a point order without a target leaves at its point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrderRing {
    /// The order's point, in sim space.
    pub at: Vec3,
    /// From the centre to a corner; `None` until the ring was drawn once.
    size: Option<f32>,
    /// The real time of the last step (of the first frame, before any step).
    stepped: f64,
}

impl OrderRing {
    /// The corners of a ring of `size` at `at` (sim space): a square turned about the vertical by the rotation
    /// speed times its size over its first size.
    pub fn corners(at: Vec3, size: f32, fx: &GridFx) -> [Vec3; 4] {
        let angle = fx.rotation_speed * size / fx.max_size;
        let (s, c) = (angle.sin() * size, angle.cos() * size);
        [(s, c), (c, -s), (-s, -c), (-c, s)].map(|(dx, dz)| at + Vec3::new(dx, 0.0, dz))
    }

    /// The seconds between two steps: the header's interval, and never less than one frame of the originals. They
    /// step a ring at most once per drawn frame, so with their short built-in interval its life is a number of
    /// frames; STA64 takes [`ORIGINAL_FRAMES_PER_SECOND`] of them for a second, so that the ring lasts as long at
    /// any frame rate (an accepted difference: `docs/DIFFERENCES.md`, "Menus and HUD").
    pub fn step_seconds(fx: &GridFx) -> f64 {
        f64::from(fx.growth_interval).max(1.0 / ORIGINAL_FRAMES_PER_SECOND)
    }

    /// One drawn frame at the real time `now`: the corners to draw, and whether the ring is still there afterwards.
    /// The ring is drawn first and stepped after, as the originals do it; it takes every step whose time has come
    /// since the last frame ([`Self::step_seconds`]), so a slow frame costs it no life and a fast one gives it none.
    pub fn frame(&mut self, fx: &GridFx, now: f64) -> ([Vec3; 4], bool) {
        let size = match self.size {
            Some(size) => size,
            None => {
                self.stepped = now;
                fx.max_size
            }
        };
        self.size = Some(size);
        let corners = Self::corners(self.at, size, fx);
        let every = Self::step_seconds(fx);
        let mut next = size;
        // A ring below the smallest size is gone: the loop ends there, however long the frame took.
        while now - self.stepped >= every && next >= fx.min_size {
            self.stepped += every;
            next *= fx.growth_rate;
        }
        self.size = Some(next);
        (corners, next >= fx.min_size)
    }
}

/// The order rings on the map. Written by whoever gives a point order without a target (`input::orders`, the HUD's
/// armed commands); stepped and drawn by [`draw_rings`].
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct OrderRings(pub Vec<OrderRing>);

impl OrderRings {
    /// A new ring at the order's point `at` (sim space).
    pub fn add(&mut self, at: Vec3) {
        self.0.push(OrderRing { at, size: None, stepped: 0.0 });
    }
}

impl WhereRule {
    /// The rule of `db` for a match of map depth `depth` (no content: STA64's own, which follows Armada II).
    pub fn of(db: Option<&sta_content::ContentDb>, depth: sta_content::MapDepth) -> WhereRule {
        let profile = db.map_or(sta_content::Profile::Native, sta_content::ContentDb::profile);
        let cfg = db.map(|d| d.rules().overview).unwrap_or_default();
        let bounds = cfg.match_height_bounds(profile, depth);
        let a1 = profile == sta_content::Profile::Sta1Classic;
        WhereRule {
            mode: cfg.where_mode(),
            lift: cfg.height_change(profile),
            fixed: a1.then_some((bounds.0 + bounds.1) * 0.5),
            bounds,
            square: GridFx::of(&cfg).max_size * SQUARE_SHARE,
        }
    }

    /// The middle of the combat floor and ceiling: the minimap's height for every order but a warp move.
    pub fn middle(&self) -> f32 {
        (self.bounds.0 + self.bounds.1) * 0.5
    }

    /// The height of a minimap order: the main view's order height for a warp move, else the middle of the
    /// combat floor and ceiling (read from the Armada II executable, static; the Fleet Operations family runs
    /// the same code). Armada I's fixed plane is that middle too.
    pub fn minimap_height(&self, where_y: f32, warp: bool) -> f32 {
        match self.fixed {
            Some(y) => y,
            None if warp => where_y,
            None => self.middle(),
        }
    }

    /// Whether the add modifier (Shift) held at a click queues the move: always where the content has no
    /// height gesture (STA64's own rule, #1173), else only while the player chose "Shift queues orders
    /// (legacy)" (in Armada II Shift lifts the point and does not queue: read from the executable, static).
    pub fn queue_held(&self, bindings: &KeyBindings, keys: &ButtonInput<KeyCode>) -> bool {
        (bindings.shift_queues || !self.lift) && bindings.pressed(Action::AddModifier, keys)
    }

    /// Whether the height key is held for a lift: the gesture is on and no left button is held (a band drag
    /// with Shift never lifts the point).
    pub fn lifting(&self, bindings: &KeyBindings, keys: &ButtonInput<KeyCode>, buttons: &ButtonInput<MouseButton>) -> bool {
        self.lift && bindings.pressed(bindings.height_action(), keys) && !buttons.pressed(MouseButton::Left)
    }
}

/// The order point this frame and the height it is kept at.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct WherePoint {
    /// The point's height (the where height).
    pub y: f32,
    /// The point in sim space, when the pointer's ray finds one.
    pub point: Option<Vec3>,
    /// The height key is lifting the point this frame.
    pub lifting: bool,
    /// The selection the kept height was taken for.
    selection: Vec<EntityId>,
}


use crate::shared::selection::WaypointPath;

/// The height of a lift: where `ray` (render space) meets the vertical plane through `anchor` (sim space) whose
/// normal is the camera's `forward` (render space) without its vertical part, clamped to `bounds`. `None` when
/// the camera looks straight down or the ray runs parallel to the plane or away from it.
pub fn lift_height(ray: Ray3d, anchor: Vec3, forward: Vec3, bounds: (f32, f32)) -> Option<f32> {
    let normal = Vec3::new(forward.x, 0.0, forward.z).try_normalize()?;
    let anchor = Vec3::new(anchor.x, anchor.y, -anchor.z);
    let dir = *ray.direction;
    let denom = dir.dot(normal);
    if denom.abs() < 1e-6 {
        return None;
    }
    let t = (anchor - ray.origin).dot(normal) / denom;
    if t <= 0.0 {
        return None;
    }
    Some((ray.origin.y + dir.y * t).clamp(bounds.0, bounds.1))
}

/// Mode 3's height on a selection change: the mean over `own` of each unit's destination height where the client
/// ordered one, else its position's; 0 for no unit.
pub fn kept_height(view: &sta_sim::WorldView, own: &[EntityId], targets: &OrderTargets) -> f32 {
    let heights: Vec<f32> = own
        .iter()
        .filter_map(|id| targets.0.get(id).map(|to| to.y.to_f32()).or_else(|| view.unit(*id).map(|u| u.pos.y.to_f32())))
        .collect();
    mean(&heights)
}

/// Mode 2's height: the live mean height of `own`; 0 for no unit.
pub fn live_height(view: &sta_sim::WorldView, own: &[EntityId]) -> f32 {
    let heights: Vec<f32> = own.iter().filter_map(|id| view.unit(*id).map(|u| u.pos.y.to_f32())).collect();
    mean(&heights)
}

fn mean(v: &[f32]) -> f32 {
    if v.is_empty() { 0.0 } else { v.iter().sum::<f32>() / v.len() as f32 }
}

/// The height of the plane the point sits on while it is not lifted, for `mode` (see the module docs).
fn plane_height(rule: &WhereRule, kept: f32, camera_y: Option<f32>, live: impl FnOnce() -> f32) -> f32 {
    if let Some(y) = rule.fixed {
        return y;
    }
    match rule.mode {
        1 => camera_y.unwrap_or(0.0),
        2 => live(),
        3 => kept,
        _ => 0.0,
    }
}

/// Place the order point for this frame (see the module docs). Runs after the selection and before the orders.
#[allow(clippy::too_many_arguments)] // Bevy injects these system parameters.
pub fn track(
    aim: Res<Aim>,
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<KeyBindings>,
    selection: Res<Selection>,
    link: Res<SimLink>,
    content: Option<Res<ContentRes>>,
    targets: Res<OrderTargets>,
    camera: Query<(&GlobalTransform, Option<&crate::shared::camera::Orbit>), crate::shared::camera::MainCamera>,
    mut point: ResMut<WherePoint>,
    (special, doubles): (Option<Res<super::input_map::SpecialControls>>, Option<Res<super::input_map::DoubleClicks>>),
) {
    let view = link.curr();
    let rule = WhereRule::of(content.as_deref().map(|c| &*c.0), view.attrs.map_depth);
    if point.selection != selection.0 {
        point.selection.clone_from(&selection.0);
        point.y = kept_height(view, &own_selection(&selection, &link), &targets);
    }
    let cam = camera.single().ok();
    // A key the input map gives a special-weapon control does not lift the point while that control holds.
    let no_doubles = super::input_map::DoubleClicks::default();
    let doubles = doubles.as_deref().unwrap_or(&no_doubles);
    let claimed = special.as_deref().is_some_and(|special| bindings.keys(bindings.height_action()).iter()
        .any(|&key| keys.pressed(key) && special.holds_key(key, &keys, &buttons, doubles)));
    if point.lifting && buttons.just_pressed(MouseButton::Left) && bindings.pressed(bindings.height_action(), &keys) {
        point.lifting = false;
        return;
    }
    if rule.lifting(&bindings, &keys, &buttons)
        && !claimed
        && let (Some(a), Some(anchor), Some((gt, _))) = (aim.0, point.point, cam)
    {
        point.lifting = true;
        if let Some(y) = lift_height(a.ray, anchor, *gt.forward(), rule.bounds) {
            point.y = y;
            point.point = Some(Vec3::new(anchor.x, y, anchor.z));
        }
        return;
    }
    point.lifting = false;
    let camera_y = cam.and_then(|(_, orbit)| orbit.map(|o| o.focus.y));
    let y = plane_height(&rule, point.y, camera_y, || live_height(view, &own_selection(&selection, &link)));
    point.y = y;
    point.point = aim.0.and_then(|a| GroundAt::Ray(a.ray).on_plane(y));
}

/// The post colour of a point at height `y`: green above the zero plane, red at or below it (read from the
/// executable, static).
pub fn post_colour(y: f32) -> Color {
    if y > 0.0 { Color::srgb(0.0, 1.0, 0.0) } else { Color::srgb(1.0, 0.0, 0.0) }
}

/// Whether the square is drawn: the cursor's action is a move, warp move, patrol or rally, there is an own
/// selection, nothing is hovered and no band is being dragged.
pub fn shows_marker(cursor: &str, own_selected: bool, hovered: bool, banding: bool) -> bool {
    matches!(cursor, "c_move" | "c_warp" | "c_patrol" | "c_rally") && own_selected && !hovered && !banding
}

fn to_render(p: Vec3) -> Vec3 {
    Vec3::new(p.x, p.y, -p.z)
}

/// Draw the order point's square and posts, the hovered unit's post and the waypoints laid (see the module docs).
#[allow(clippy::too_many_arguments)] // Bevy injects these system parameters.
pub fn draw(
    point: Option<Res<WherePoint>>,
    path: Option<Res<WaypointPath>>,
    link: Option<Res<SimLink>>,
    selection: Option<Res<Selection>>,
    content: Option<Res<ContentRes>>,
    wanted: Option<Res<crate::ui::cursor::WantedCursor>>,
    hovered: Option<Res<crate::shared::selection::HoveredUnit>>,
    drag: Option<Res<super::select::Drag>>,
    mut gizmos: Gizmos,
) {
    let (Some(point), Some(link), Some(selection)) = (point, link, selection) else { return };
    let rule = WhereRule::of(content.as_deref().map(|c| &*c.0), link.curr().attrs.map_depth);
    let half = rule.square;
    let hovered = hovered.and_then(|h| h.0);
    if rule.lift
        && let Some(u) = hovered.and_then(|id| link.curr().unit(id))
    {
        let p = Vec3::from(u.pos.to_f32());
        gizmos.line(to_render(p), to_render(Vec3::new(p.x, 0.0, p.z)), post_colour(p.y));
    }
    if let Some(path) = path {
        let points: Vec<Vec3> = path.points.iter().map(|(p, _)| to_render(Vec3::from(p.to_f32()))).collect();
        for pair in points.windows(2) {
            gizmos.line(pair[0], pair[1], Color::srgb(0.0, 1.0, 0.0));
        }
    }
    let own = !own_selection(&selection, &link).is_empty();
    let cursor = wanted.map_or(crate::ui::cursor::DEFAULT, |w| w.0);
    let banding = drag.is_some_and(|d| d.banding());
    let Some(p) = point.point.filter(|_| shows_marker(cursor, own, hovered.is_some(), banding)) else { return };
    let c = to_render(p);
    let corners = [(-half, -half), (half, -half), (half, half), (-half, half)].map(|(dx, dz)| c + Vec3::new(dx, 0.0, dz));
    for i in 0..4 {
        gizmos.line(corners[i], corners[(i + 1) % 4], Color::WHITE);
    }
    if rule.lift {
        gizmos.line(c, Vec3::new(c.x, 0.0, c.z), post_colour(p.y));
    }
}

/// Step and draw the order rings (see the module docs). They follow real time, so they run on while the game is
/// paused; a match that ended takes its rings with it.
pub fn draw_rings(
    mut rings: ResMut<OrderRings>,
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    clock: Option<Res<crate::clock::AnimClock>>,
    mut gizmos: Gizmos,
) {
    if rings.0.is_empty() {
        return;
    }
    let (Some(_), Some(clock)) = (link, clock) else {
        rings.0.clear();
        return;
    };
    let fx = GridFx::of(&content.as_deref().map(|c| c.0.rules().overview).unwrap_or_default());
    let now = clock.wall();
    rings.0.retain_mut(|ring| {
        let (corners, stays) = ring.frame(&fx, now);
        for i in 0..4 {
            gizmos.line(to_render(corners[i]), to_render(corners[(i + 1) % 4]), Color::WHITE);
        }
        stays
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_content::{ContentDb, Profile};

    fn db(profile: Profile, header: &str) -> ContentDb {
        let fake = sta_content::fake::db();
        let rules = sta_content::Rules::from_header(header).0;
        ContentDb::builder().profile(profile).features(fake.features().clone()).build().unwrap().with_rules(rules)
    }

    /// A camera at height 100 looking along render -z (sim +z), level; the point at sim (0, 0, 500).
    #[test]
    fn the_lift_is_where_the_ray_meets_the_camera_facing_vertical_plane_and_is_clamped() {
        let forward = Vec3::NEG_Z;
        let anchor = Vec3::new(0.0, 0.0, 500.0);
        // A ray from (0, 100, 0) down to (0, 40, -500) in render space meets the plane z = -500 at y = 40.
        let ray = Ray3d::new(Vec3::new(0.0, 100.0, 0.0), Dir3::new(Vec3::new(0.0, -60.0, -500.0)).unwrap());
        assert!((lift_height(ray, anchor, forward, (-100.0, 100.0)).unwrap() - 40.0).abs() < 1e-3);
        // Clamped to the floor and ceiling.
        assert_eq!(lift_height(ray, anchor, forward, (-10.0, 30.0)), Some(30.0));
        let low = Ray3d::new(Vec3::new(0.0, 100.0, 0.0), Dir3::new(Vec3::new(0.0, -300.0, -500.0)).unwrap());
        assert_eq!(lift_height(low, anchor, forward, (-10.0, 30.0)), Some(-10.0));
        // A tilted camera: only its flattened forward counts.
        let tilted = Vec3::new(0.0, -0.8, -0.6);
        assert!((lift_height(ray, anchor, tilted, (-100.0, 100.0)).unwrap() - 40.0).abs() < 1e-3);
        // Straight down, or a ray away from the plane: no lift.
        assert_eq!(lift_height(ray, anchor, Vec3::NEG_Y, (-100.0, 100.0)), None);
        let away = Ray3d::new(Vec3::new(0.0, 100.0, 0.0), Dir3::Z);
        assert_eq!(lift_height(away, anchor, forward, (-100.0, 100.0)), None);
    }

    #[test]
    fn the_where_mode_table_gives_the_plane_height() {
        let rule = |mode| WhereRule { mode, ..WhereRule::of(None, sta_content::MapDepth::Normal) };
        assert_eq!(plane_height(&rule(0), 7.0, Some(12.0), || 3.0), 0.0);
        assert_eq!(plane_height(&rule(4), 7.0, Some(12.0), || 3.0), 0.0);
        assert_eq!(plane_height(&rule(1), 7.0, Some(12.0), || 3.0), 12.0);
        assert_eq!(plane_height(&rule(2), 7.0, Some(12.0), || 3.0), 3.0);
        assert_eq!(plane_height(&rule(3), 7.0, Some(12.0), || 3.0), 7.0);
        // Armada I: the fixed mid plane, whatever the mode.
        let a1 = WhereRule::of(Some(&db(Profile::Sta1Classic, "float SHIP_COMBAT_FLOOR = 10.0;\nfloat SHIP_COMBAT_CEILING = 50.0;\n")), sta_content::MapDepth::Normal);
        assert_eq!(a1.fixed, Some(30.0));
        assert_eq!(plane_height(&a1, 7.0, Some(12.0), || 3.0), 30.0);
    }

    /// A special-weapon control on the height key's key takes it from the lift while its chord holds.
    #[test]
    fn a_weapons_control_on_the_height_key_lifts_nothing() {
        use super::super::input_map::{InputMap, SpecialControls};
        let lifts = |map: &str| {
            let mut app = App::new();
            let mut bindings = KeyBindings::default();
            bindings.shift_queues = true;
            bindings.rebind(Action::HeightModifier, KeyCode::KeyH);
            let ray = Ray3d::new(Vec3::new(0.0, 100.0, 0.0), Dir3::new(Vec3::new(0.0, -60.0, -500.0)).unwrap());
            let link = SimLink::new(Box::new(sta_sim::Sim::new(1)), Box::new(sta_sim::command::LocalRouter::new()), sta_sim::PlayerId(1));
            app.insert_resource(Aim(Some(super::super::select::AimState { cursor: Vec2::ZERO, ray, clip_from_world: Mat4::IDENTITY, size: Vec2::ONE })))
                .init_resource::<ButtonInput<MouseButton>>().init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<Selection>().init_resource::<OrderTargets>().insert_resource(link).insert_resource(bindings)
                .insert_resource(WherePoint { point: Some(Vec3::new(0.0, 0.0, 500.0)), ..Default::default() })
                .insert_resource(SpecialControls(InputMap::parse(map).0.controls().to_vec()))
                .add_systems(Update, track);
            app.world_mut().spawn((Camera3d::default(), GlobalTransform::default()));
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyH);
            app.update();
            app.world().resource::<WherePoint>().lifting
        };
        assert!(lifts("wc_zz_beam {\n+ keyboard J\n}\n"));
        assert!(!lifts("wc_zz_beam {\n+ keyboard H\n}\n"));
        assert!(lifts("wc_zz_beam {\n+ keyboard H\n+ keyboard Shift\n}\n"), "the chord does not hold");
    }

    /// Each profile's gate: Armada II and STA64's own content lift and draw posts; the Fleet Operations family
    /// reads its switch (the square stays); Armada I has neither, and its square all the same.
    #[test]
    fn the_gesture_follows_each_profile_and_its_switch() {
        let off = "int DISABLE_HEIGHT_CHANGE = 1;\n";
        for (profile, header, lift) in [
            (Profile::Sta2Classic, off, true),
            (Profile::Native, "", true),
            (Profile::Fo3, off, false),
            (Profile::FleetOps4, off, false),
            (Profile::Fo4, off, false),
            (Profile::Fo4, "", true),
            (Profile::Sta1Classic, "", false),
        ] {
            let rule = WhereRule::of(Some(&db(profile, header)), sta_content::MapDepth::Normal);
            // A header without the entry: a quarter of the executables' own size, in every game.
            assert_eq!((rule.lift, rule.square), (lift, GridFx::BUILT_IN.max_size * 0.25), "{profile:?} {header:?}");
        }
        // Roots' shipped where mode 0: every manual point order on the zero plane.
        let roots = WhereRule::of(Some(&db(Profile::Fo4, "int cfgTACTICAL_WHERE_MODE = 0;\nint DISABLE_HEIGHT_CHANGE = 1;\n")), sta_content::MapDepth::Normal);
        assert_eq!(plane_height(&roots, 25.0, Some(12.0), || 3.0), 0.0);
    }

    #[test]
    fn shift_lifts_in_armada_two_and_queues_only_with_the_legacy_choice_or_without_the_gesture() {
        let a2 = WhereRule::of(Some(&db(Profile::Sta2Classic, "")), sta_content::MapDepth::Normal);
        let fo = WhereRule::of(Some(&db(Profile::Fo3, "int DISABLE_HEIGHT_CHANGE = 1;\n")), sta_content::MapDepth::Normal);
        let mut keys = ButtonInput::<KeyCode>::default();
        let mut buttons = ButtonInput::<MouseButton>::default();
        keys.press(KeyCode::ShiftLeft);
        let mut bindings = crate::shared::keys::KeyBindings::default();
        assert!(a2.lifting(&bindings, &keys, &buttons) && !a2.queue_held(&bindings, &keys));
        assert!(!fo.lifting(&bindings, &keys, &buttons) && fo.queue_held(&bindings, &keys));
        // A left button held (a band drag): no lift.
        buttons.press(MouseButton::Left);
        assert!(!a2.lifting(&bindings, &keys, &buttons));
        buttons.release(MouseButton::Left);
        // Legacy: Shift queues, the height key lifts.
        bindings.shift_queues = true;
        assert!(!a2.lifting(&bindings, &keys, &buttons) && a2.queue_held(&bindings, &keys));
        keys.press(KeyCode::Backquote);
        assert!(a2.lifting(&bindings, &keys, &buttons));
    }

    /// A left press with the height key held takes the lifted point as the last frame showed it, in every where mode;
    /// holding the button on (a band drag) goes back to the plane.
    #[test]
    fn a_left_press_during_a_lift_keeps_the_lifted_point() {
        use bevy::ecs::system::RunSystemOnce;
        for mode in [0, 3] {
            let mut world = World::new();
            world.insert_resource(SimLink::new(Box::new(sta_sim::Sim::new(1)), Box::new(sta_sim::command::LocalRouter::new()), sta_sim::PlayerId(0)));
            world.insert_resource(ContentRes(std::sync::Arc::new(db(Profile::Sta2Classic, &format!("int cfgTACTICAL_WHERE_MODE = {mode};\n")))));
            world.init_resource::<Selection>();
            world.init_resource::<OrderTargets>();
            world.init_resource::<KeyBindings>();
            world.init_resource::<WherePoint>();
            world.init_resource::<ButtonInput<KeyCode>>();
            world.init_resource::<ButtonInput<MouseButton>>();
            world.spawn((Camera3d::default(), GlobalTransform::default()));
            // The camera looks along render -z from (0, 100, 0).
            let frame = |world: &mut World, down: f32| {
                let ray = Ray3d::new(Vec3::new(0.0, 100.0, 0.0), Dir3::new(Vec3::new(0.0, down, -500.0)).unwrap());
                world.insert_resource(Aim(Some(crate::input::select::AimState { cursor: Vec2::ZERO, ray, clip_from_world: Mat4::IDENTITY, size: Vec2::ONE })));
                world.run_system_once(track).unwrap();
                let order = world.resource::<WherePoint>();
                (order.point.unwrap(), order.lifting)
            };
            let near = |a: Vec3, b: Vec3| a.distance(b) < 0.1;
            let (ground, lifting) = frame(&mut world, -100.0);
            assert!(near(ground, Vec3::new(0.0, 0.0, 500.0)) && !lifting, "mode {mode}: {ground}");
            world.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ShiftLeft);
            let (lifted, lifting) = frame(&mut world, -60.0);
            assert!(near(lifted, Vec3::new(0.0, 40.0, 500.0)) && lifting, "mode {mode}: {lifted}");
            world.resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
            assert_eq!(frame(&mut world, -50.0).0, lifted, "mode {mode}: the press");
            world.resource_mut::<ButtonInput<MouseButton>>().clear_just_pressed(MouseButton::Left);
            let (held, lifting) = frame(&mut world, -50.0);
            assert!(!near(held, lifted) && !lifting, "mode {mode}: {held}");
        }
    }

    /// The order point's bounds and the minimap's middle height follow the match's map depth in the Armada II
    /// family; a missing entry takes the Armada II executable's own value, not Armada I's; Armada I and STA64's
    /// own content keep the plain pair.
    #[test]
    fn the_order_height_bounds_follow_the_map_depth() {
        use sta_content::MapDepth::{Deep, Normal, Skinny};
        let header = "float SKINNY_SHIP_COMBAT_FLOOR = -5.0;\nfloat SKINNY_SHIP_COMBAT_CEILING = 25.0;\nfloat SHIP_COMBAT_FLOOR = -20.0;\nfloat SHIP_COMBAT_CEILING = 60.0;\nfloat DEEP_SPACE_SHIP_COMBAT_FLOOR = -90.0;\nfloat DEEP_SPACE_SHIP_COMBAT_CEILING = 150.0;\n";
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let at = |depth| WhereRule::of(Some(&db(profile, header)), depth);
            assert_eq!(at(Skinny).bounds, (-5.0, 25.0), "{profile:?}");
            assert_eq!(at(Normal).bounds, (-20.0, 60.0), "{profile:?}");
            assert_eq!(at(Deep).bounds, (-90.0, 150.0), "{profile:?}");
            assert_eq!(at(Deep).minimap_height(0.0, false), 30.0, "{profile:?}");
            // A header without the entries: the executable's own bands.
            let bare = |depth| WhereRule::of(Some(&db(profile, "")), depth).bounds;
            assert_eq!((bare(Skinny), bare(Normal), bare(Deep)), ((-400.0, 400.0), (-1250.0, 1250.0), (-3000.0, 3000.0)), "{profile:?}");
        }
        // Armada I and STA64's own content: the plain pair whatever the depth.
        for profile in [Profile::Sta1Classic, Profile::Native] {
            let at = |depth| WhereRule::of(Some(&db(profile, header)), depth).bounds;
            assert_eq!((at(Skinny), at(Deep)), ((-20.0, 60.0), (-20.0, 60.0)), "{profile:?}");
        }
    }

    #[test]
    fn the_minimap_warp_takes_the_where_height_and_the_rest_the_middle() {
        let a2 = WhereRule::of(Some(&db(Profile::Sta2Classic, "float SHIP_COMBAT_FLOOR = -20.0;\nfloat SHIP_COMBAT_CEILING = 60.0;\n")), sta_content::MapDepth::Normal);
        assert_eq!(a2.minimap_height(35.0, true), 35.0);
        assert_eq!(a2.minimap_height(35.0, false), 20.0);
        let a1 = WhereRule::of(Some(&db(Profile::Sta1Classic, "float SHIP_COMBAT_FLOOR = 10.0;\nfloat SHIP_COMBAT_CEILING = 50.0;\n")), sta_content::MapDepth::Normal);
        assert_eq!((a1.minimap_height(35.0, true), a1.minimap_height(35.0, false)), (30.0, 30.0));
    }

    #[test]
    fn the_post_is_green_above_the_plane_and_red_at_or_below_and_the_square_needs_a_point_order_cursor() {
        assert_eq!(post_colour(0.5), Color::srgb(0.0, 1.0, 0.0));
        assert_eq!(post_colour(0.0), Color::srgb(1.0, 0.0, 0.0));
        assert_eq!(post_colour(-3.0), Color::srgb(1.0, 0.0, 0.0));
        for c in ["c_move", "c_warp", "c_patrol", "c_rally"] {
            assert!(shows_marker(c, true, false, false), "{c}");
            assert!(!shows_marker(c, false, false, false) && !shows_marker(c, true, true, false) && !shows_marker(c, true, false, true));
        }
        assert!(!shows_marker("c_attack", true, false, false) && !shows_marker("c_select", true, false, false));
        let a2 = WhereRule::of(Some(&db(Profile::Sta2Classic, "float GRID_FX_MAX_SIZE = 12.0;\n")), sta_content::MapDepth::Normal);
        assert_eq!(a2.square, 3.0);
        let a1 = WhereRule::of(Some(&db(Profile::Sta1Classic, "float GRID_FX_MAX_SIZE = 12.0;\n")), sta_content::MapDepth::Normal);
        assert_eq!((a1.square, a1.lift), (3.0, false), "Armada I: the square, no post");
    }

    /// The header's entries, else the executables' own.
    #[test]
    fn the_order_rings_numbers_are_the_headers_or_the_built_in_ones() {
        let of = |header: &str| GridFx::of(&db(Profile::Sta2Classic, header).rules().overview);
        assert_eq!(of(""), GridFx::BUILT_IN);
        let set = of("float GRID_FX_MAX_SIZE = 12.0;\nfloat GRID_FX_MIN_SIZE = 3.0;\nfloat GRID_FX_GROWTH_RATE = 0.5;\nfloat GRID_FX_GROWTH_INTERVAL = 2.0;\nfloat GRID_FX_ROTATION_SPEED = 4.0;\n");
        assert_eq!(set, GridFx { max_size: 12.0, min_size: 3.0, growth_rate: 0.5, growth_interval: 2.0, rotation_speed: 4.0 });
        // A rate that would not shrink the ring is not taken.
        assert_eq!(of("float GRID_FX_GROWTH_RATE = 1.0;\n").growth_rate, GridFx::BUILT_IN.growth_rate);
    }

    /// A ring starts at the largest size, is drawn before it is stepped, steps once per interval of real time and is
    /// gone after the step that makes it smaller than the smallest size.
    #[test]
    fn an_order_ring_shrinks_a_step_per_interval_and_goes_below_the_smallest_size() {
        let fx = GridFx { max_size: 8.0, min_size: 3.0, growth_rate: 0.5, growth_interval: 1.0, rotation_speed: 0.0 };
        let mut rings = OrderRings::default();
        rings.add(Vec3::new(100.0, 5.0, -20.0));
        let ring = &mut rings.0[0];
        let far = |corners: [Vec3; 4]| corners.map(|c| (c.distance(Vec3::new(100.0, 5.0, -20.0)) * 100.0).round() / 100.0);
        // The first frame, long after the order: full size, no step.
        let (corners, stays) = ring.frame(&fx, 50.0);
        assert_eq!((far(corners), stays), ([8.0; 4], true));
        assert!(corners.iter().all(|c| c.y == 5.0), "flat at the order's height");
        // Within the interval: no step.
        assert_eq!(ring.frame(&fx, 50.5).0, corners);
        // The interval has passed: drawn at the old size, then stepped.
        let (corners, stays) = ring.frame(&fx, 51.0);
        assert_eq!((far(corners), stays), ([8.0; 4], true));
        let (corners, stays) = ring.frame(&fx, 51.5);
        assert_eq!((far(corners), stays), ([4.0; 4], true), "the interval counts from the last step");
        // The step to 2 is below the smallest size: this frame is the last.
        let (corners, stays) = ring.frame(&fx, 52.0);
        assert_eq!((far(corners), stays), ([4.0; 4], false));
    }

    /// The ring lasts as long at any frame rate: the built-in ring takes its steps a thirtieth of a second apart,
    /// one frame of the originals, whether a frame is shorter or longer than that.
    #[test]
    fn an_order_ring_lasts_as_long_at_any_frame_rate() {
        let fx = GridFx::BUILT_IN;
        assert_eq!(OrderRing::step_seconds(&fx), 1.0 / 30.0, "the built-in interval is shorter than a frame of the originals");
        assert_eq!(OrderRing::step_seconds(&GridFx { growth_interval: 2.0, ..fx }), 2.0, "a longer interval of the header counts");
        // 50 * 0.83^n is below 2 from n = 18 on: 18 steps, 0.6 seconds.
        let life = |frames_per_second: f64| {
            let mut rings = OrderRings::default();
            rings.add(Vec3::ZERO);
            let mut frame = 0u32;
            while rings.0[0].frame(&fx, f64::from(frame) / frames_per_second).1 {
                frame += 1;
                assert!(frame < 10_000, "the ring never goes");
            }
            f64::from(frame) / frames_per_second
        };
        for frames_per_second in [20.0, 30.0, 60.0, 144.0, 1000.0] {
            let seconds = life(frames_per_second);
            assert!((0.6 - 1e-6..0.6 + 1.0 / frames_per_second + 1e-6).contains(&seconds), "{frames_per_second} frames a second: {seconds} s");
        }
        // One very long frame: the ring is drawn once more at its size and is gone, with no step left over.
        let mut rings = OrderRings::default();
        rings.add(Vec3::ZERO);
        assert!(rings.0[0].frame(&fx, 10.0).1);
        assert!(!rings.0[0].frame(&fx, 70.0).1);
    }

    /// The ring is a square whose turn is the rotation speed at full size and shrinks with it.
    #[test]
    fn an_order_ring_turns_by_its_size_over_its_first_size() {
        let fx = GridFx { max_size: 10.0, rotation_speed: std::f32::consts::FRAC_PI_2, ..GridFx::BUILT_IN };
        let near = |a: Vec3, b: Vec3| a.distance(b) < 1e-3;
        // Full size: a quarter turn, the first corner on +x.
        let full = OrderRing::corners(Vec3::ZERO, 10.0, &fx);
        assert!(near(full[0], Vec3::new(10.0, 0.0, 0.0)) && near(full[1], Vec3::new(0.0, 0.0, -10.0)), "{full:?}");
        // Half size: an eighth of a turn.
        let half = OrderRing::corners(Vec3::ZERO, 5.0, &fx);
        let d = 5.0 * std::f32::consts::FRAC_1_SQRT_2;
        assert!(near(half[0], Vec3::new(d, 0.0, d)) && near(half[2], Vec3::new(-d, 0.0, -d)), "{half:?}");
        // Neighbouring corners are a square's: the same distance apart.
        let side = |c: [Vec3; 4], i: usize| c[i].distance(c[(i + 1) % 4]);
        assert!((0..4).all(|i| (side(half, i) - side(half, 0)).abs() < 1e-3));
    }
}
