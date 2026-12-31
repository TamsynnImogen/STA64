//! The nanite scramble on the Armada II / Fleet Operations stock HUD: while a nanite hit holds the
//! local player, the HUD's panels drift across the window, bounce off its edges and off each other,
//! and glide back to their places before the effect ends. Buttons keep working: the panels move,
//! nothing is disabled.
//!
//! Rules (read from the Armada II executable, static; the Fleet Operations hooks and the Roots
//! engine leave these routines as they are, so every Armada II-family profile follows them):
//!
//! - Only the client of the hit player runs it; another player's screen never moves. The panels
//!   and their home rectangles are taken when it starts.
//! - Speeds are whole pixels per step, drawn per axis from `0..=movementSpeed` minus half the speed.
//!   At the start the vertical draw subtracts the whole speed instead, so every panel first moves up
//!   or stands still (the original's quirk, kept). Each panel keeps its direction for `minTime` plus
//!   a random part of the span to `maxTime` (a fraction at the start, whole seconds on later draws).
//! - A step moves each panel by its speed cut to whole pixels, with no scaling by the step's length.
//!   A panel that then overlaps another undoes the step and reverses its speed on the axis it entered
//!   by most recently (the smaller whole-number quotient of overlap depth by whole-pixel speed; both
//!   axes when the quotients are equal, the other axis when one speed is zero). A panel past a window edge is put back inside and reverses on that axis.
//! - From `startReturnTime` seconds before the end, each panel glides back in a straight line at the
//!   speed that brings it home when the effect ends.
//!
//! The random draws come from a client generator, not the simulation's, so nothing here touches
//! determinism. A step is one simulation tick, in whole pixels of the HUD's layout space (the units
//! its panels are placed in, not window pixels), and nothing moves while the game is paused
//! (measured on the original, #1772). The panels are the ones the original marks as movable
//! ([`MOVABLE_PANELS`] and the command palette; the info panel at the size it had when the scramble
//! started). INTERIM (STA64's own choice, with a line in the PR's TODO file): panels snap home when
//! the effect ends. Armada I keeps its own rule (the control grid's buttons trade places,
//! [`crate::ui::hud::model::scramble_buttons`]) until its consumer is traced.

use std::collections::HashMap;

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use sta_content::{A2Effect, stock_special::{NaniteDrift, StockSpecial}};
use sta_core::{TICK_HZ, Tick};

use super::{StockBody, StockState, layout::StockLayout};
use crate::ui::hud::{HudFeed, layout::R, model};
use crate::shared::ui_profile::UiProfile;
use crate::ui::radar::RadarRoot;

/// A rectangle in whole screen pixels, edges exclusive on the right and bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Px {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Px {
    fn of(r: R) -> Self {
        let (left, top) = (r.x.round() as i32, r.y.round() as i32);
        Self { left, top, right: (r.x + r.w).round() as i32, bottom: (r.y + r.h).round() as i32 }
    }

    fn shift(&mut self, dx: i32, dy: i32) {
        self.left += dx;
        self.right += dx;
        self.top += dy;
        self.bottom += dy;
    }

    fn overlaps(&self, other: &Px) -> bool {
        other.left < self.right && self.left < other.right && other.top < self.bottom && self.top < other.bottom
    }
}

/// The client's own random draws (splitmix64): never the simulation's generator.
#[derive(Debug, Clone)]
pub(super) struct ClientRng(u64);

impl ClientRng {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn from_entropy() -> Self {
        let mut bytes = [0u8; 8];
        Self::new(getrandom::fill(&mut bytes).map_or(0x5eed, |()| u64::from_le_bytes(bytes)))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A whole number in `0..n`; zero when `n` is zero.
    fn below(&mut self, n: u32) -> u32 {
        if n == 0 { 0 } else { (self.next() % u64::from(n)) as u32 }
    }

    /// A fraction of `span`, in `0..span`.
    fn fraction(&mut self, span: f32) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32 * span
    }
}

#[derive(Debug, Clone)]
pub(super) struct Panel {
    pub home: Px,
    pub at: Px,
    /// Pixels per step while drifting; pixels per second while returning.
    pub velocity: Vec2,
    /// Seconds left before the next direction draw.
    pub timer: f32,
    /// The part of a pixel the return glide still owes.
    carry: Vec2,
}

impl Panel {
    pub(crate) fn offset(&self) -> IVec2 {
        IVec2::new(self.at.left - self.home.left, self.at.top - self.home.top)
    }
}

/// One scramble on the local player's HUD.
#[derive(Debug, Clone)]
pub(super) struct Drift {
    pub params: Params,
    pub panels: Vec<Panel>,
    rng: ClientRng,
    returning: bool,
}

/// The ordnance's keys in the units the steps use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Params {
    pub speed: i32,
    pub min_time: f32,
    pub max_time: f32,
    pub return_time: f32,
}

impl From<NaniteDrift> for Params {
    fn from(d: NaniteDrift) -> Self {
        Self {
            speed: d.speed.max(0),
            min_time: d.min_time.to_f32(),
            max_time: d.max_time.to_f32(),
            return_time: d.return_time.to_f32(),
        }
    }
}

impl Drift {
    pub(crate) fn start(params: Params, homes: &[Px], mut rng: ClientRng) -> Self {
        let speed = params.speed as f32;
        let panels = homes
            .iter()
            .map(|&home| {
                let vx = rng.below(params.speed as u32 + 1) as f32 - speed * 0.5;
                // The original subtracts the whole speed here (and half of it on later draws).
                let vy = rng.below(params.speed as u32 + 1) as f32 - speed;
                let timer = params.min_time + rng.fraction(params.max_time - params.min_time);
                Panel { home, at: home, velocity: Vec2::new(vx, vy), timer, carry: Vec2::ZERO }
            })
            .collect();
        Self { params, panels, rng, returning: false }
    }

    /// One step of `dt` seconds with `remaining` seconds of the effect left, in a `screen` of whole
    /// pixels.
    pub(crate) fn step(&mut self, dt: f32, remaining: f32, screen: IVec2) {
        if remaining >= self.params.return_time {
            for i in 0..self.panels.len() {
                self.drift(i, dt, screen);
            }
        } else {
            self.glide_home(dt, remaining);
        }
    }

    fn draw(&mut self) -> f32 {
        self.rng.below(self.params.speed as u32 + 1) as f32 - self.params.speed as f32 * 0.5
    }

    fn drift(&mut self, i: usize, dt: f32, screen: IVec2) {
        self.panels[i].timer -= dt;
        if self.panels[i].timer < 0.0 {
            let velocity = Vec2::new(self.draw(), self.draw());
            let whole = (self.params.max_time - self.params.min_time).max(0.0) as u32;
            let timer = self.rng.below(whole) as f32 + self.params.min_time;
            let panel = &mut self.panels[i];
            panel.velocity = velocity;
            panel.timer = timer;
        }
        let (sx, sy) = (self.panels[i].velocity.x as i32, self.panels[i].velocity.y as i32);
        self.panels[i].at.shift(sx, sy);
        let at = self.panels[i].at;
        if let Some(other) = (0..self.panels.len()).find(|&j| j != i && at.overlaps(&self.panels[j].at)) {
            let other = self.panels[other].at;
            let panel = &mut self.panels[i];
            let v = panel.velocity;
            if v.x == 0.0 {
                panel.velocity.y = -v.y;
            } else if v.y == 0.0 {
                panel.velocity.x = -v.x;
            } else {
                // Depth of the overlap on each axis, measured against the direction of travel, divided
                // by the whole-pixel step as whole numbers (the original divides integers): the smaller
                // quotient is the axis the panel crossed into the other last.
                let depth_x = if v.x > 0.0 { at.right - other.left } else { other.right - at.left };
                let depth_y = if v.y > 0.0 { at.bottom - other.top } else { other.bottom - at.top };
                // A speed under one whole pixel (an odd movementSpeed) divides by one: STA64's guard;
                // the original divides by zero there (read from the executable, static).
                let per_x = depth_x / sx.abs().max(1);
                let per_y = depth_y / sy.abs().max(1);
                if per_x == per_y {
                    panel.velocity = -v;
                } else if per_x < per_y {
                    panel.velocity.x = -v.x;
                } else {
                    panel.velocity.y = -v.y;
                }
            }
            panel.at.shift(-sx, -sy);
        }
        let panel = &mut self.panels[i];
        if panel.at.left < 0 {
            panel.velocity.x = -panel.velocity.x;
            panel.at.shift(-panel.at.left, 0);
        }
        if panel.at.right >= screen.x {
            panel.velocity.x = -panel.velocity.x;
            panel.at.shift(screen.x - panel.at.right, 0);
        }
        if panel.at.top < 0 {
            panel.velocity.y = -panel.velocity.y;
            panel.at.shift(0, -panel.at.top);
        }
        if panel.at.bottom >= screen.y {
            panel.velocity.y = -panel.velocity.y;
            panel.at.shift(0, screen.y - panel.at.bottom);
        }
    }

    fn glide_home(&mut self, dt: f32, remaining: f32) {
        if !self.returning {
            self.returning = true;
            for panel in &mut self.panels {
                let to_home = panel.offset().as_vec2() * -1.0;
                panel.velocity = if remaining > 0.0 { to_home / remaining } else { Vec2::ZERO };
                panel.carry = Vec2::ZERO;
                if remaining <= 0.0 {
                    panel.at = panel.home;
                }
            }
        }
        for panel in &mut self.panels {
            panel.carry += panel.velocity * dt;
            let (mx, my) = (panel.carry.x as i32, panel.carry.y as i32);
            panel.carry -= Vec2::new(mx as f32, my as f32);
            panel.at.shift(mx, my);
        }
    }
}

/// The scramble now running on this client, and the offsets it has put on HUD nodes.
#[derive(Resource, Default)]
pub(in crate::ui::hud) struct DriftState {
    run: Option<Run>,
    applied: HashMap<Entity, Vec2>,
    solid: SolidMemo,
}

/// The pointer-solid rectangles as the HUD built them and as this module last shifted them, so a
/// frame in which the HUD did not rebuild them is shifted from the built ones again, not twice.
#[derive(Default, Debug)]
pub(super) struct SolidMemo {
    built: Vec<R>,
    shifted: Vec<R>,
}

impl SolidMemo {
    /// Moves each rectangle inside a panel's home by that panel's offset.
    pub(crate) fn shift(&mut self, solid: &mut Vec<R>, homes: &[R], offsets: &[Vec2]) {
        if *solid != self.shifted {
            self.built.clone_from(solid);
        }
        solid.clone_from(&self.built);
        for r in solid.iter_mut() {
            if let Some(i) = home_of(homes, *r) {
                r.x += offsets[i].x;
                r.y += offsets[i].y;
            }
        }
        self.shifted.clone_from(solid);
    }

    /// Puts back the built rectangles when they still carry a shift.
    pub(crate) fn restore(&mut self, solid: &mut Vec<R>) {
        if !self.shifted.is_empty() && *solid == self.shifted {
            solid.clone_from(&self.built);
        }
        *self = Self::default();
    }
}

struct Run {
    until: Tick,
    last_tick: Tick,
    /// Each panel's home in floating screen units, for matching HUD nodes and pointer rectangles.
    homes: Vec<R>,
    drift: Drift,
}

/// The panels the scramble may move, by the name before `PanelArea` in the GUI cfg (lower case, as
/// the layout stores it): the cinematic view, the minimap, the ship display, the button panel, the
/// resource panel and the replay panel. The command palette, which has no panel key, joins them in
/// [`panel_homes`]. The communication, objectives, message, pause and every other window stay where
/// they are (Armada II, read from the executable, static: each interface says whether it may be
/// moved; the Fleet Operations hooks and the Roots engine leave that as it is).
const MOVABLE_PANELS: [&str; 6] = ["cinematic", "minimap", "info", "button", "resource", "replay"];

/// The home rectangles of the panels that drift, on this layout and selection: the cfg's visible
/// [`MOVABLE_PANELS`] and the command palette.
pub(super) fn panel_homes(layout: &StockLayout, feed: &HudFeed) -> Vec<R> {
    let variant = layout.info_variant(&model::info(feed));
    let mut homes: Vec<R> = layout
        .cfg
        .panels
        .keys()
        .filter(|name| MOVABLE_PANELS.contains(&name.as_str()))
        .filter_map(|name| if name == "info" { layout.info_area(variant) } else { layout.panel(name) })
        .collect();
    if let Some(palette) = layout.palette() {
        let cells: Vec<R> = super::visible_cells(&palette, layout.hud);
        if let Some(first) = cells.first() {
            let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.right(), first.bottom());
            for c in &cells {
                x0 = x0.min(c.x);
                y0 = y0.min(c.y);
                x1 = x1.max(c.right());
                y1 = y1.max(c.bottom());
            }
            homes.push(R::new(x0, y0, x1 - x0, y1 - y0));
        }
    }
    let mut unique: Vec<R> = Vec::with_capacity(homes.len());
    for home in homes {
        if !unique.contains(&home) {
            unique.push(home);
        }
    }
    unique
}

/// The scramble that holds this client's own player (end tick, nanite weapon); none on the Armada I
/// HUD, which keeps its own rule.
pub(super) fn local_scramble(feed: &HudFeed, a1_hud: bool) -> Option<(Tick, sta_core::ContentKey)> {
    if a1_hud {
        return None;
    }
    feed.view.a1_specials.scramble(feed.player).map(|s| (s.until, s.weapon))
}

/// The nanite weapon's keys behind a scramble.
fn params_of(feed: &HudFeed, weapon: sta_core::ContentKey) -> Params {
    let drift = feed
        .content
        .as_deref()
        .and_then(|db| db.weapon(weapon))
        .and_then(|w| w.a2_special)
        .and_then(|s| match s.effect {
            A2Effect::Stock(StockSpecial::Nanites { drift, .. }) => Some(drift),
            _ => None,
        })
        .unwrap_or_default();
    drift.into()
}

/// Index of the smallest home that holds `r` (one pixel of slack for rounding).
fn home_of(homes: &[R], r: R) -> Option<usize> {
    const SLACK: f32 = 1.0;
    homes
        .iter()
        .enumerate()
        .filter(|(_, h)| {
            r.x >= h.x - SLACK && r.y >= h.y - SLACK && r.right() <= h.right() + SLACK && r.bottom() <= h.bottom() + SLACK
        })
        .min_by(|(_, a), (_, b)| (a.w * a.h).total_cmp(&(b.w * b.h)))
        .map(|(i, _)| i)
}

/// Runs the scramble for the local player and moves the stock HUD's panel nodes (and the pointer's
/// panel rectangles) by each panel's offset.
#[allow(clippy::too_many_arguments)] // Bevy injects these system parameters.
pub(in crate::ui::hud) fn update(
    feed: Res<HudFeed>,
    profile: Option<Res<UiProfile>>,
    mut stock: ResMut<StockState>,
    mut state: ResMut<DriftState>,
    bodies: Query<Entity, With<StockBody>>,
    radar: Query<Entity, With<RadarRoot>>,
    nodes: Query<(&ComputedNode, &UiGlobalTransform, Option<&Children>)>,
    mut transforms: Query<&mut UiTransform>,
) {
    let scramble = local_scramble(&feed, super::a1::is_a1(profile.as_deref()));
    let (Some(layout), Some((until, weapon))) = (stock.layout.as_ref(), scramble) else {
        // INTERIM: the panels snap home when the effect ends (the original's clean-up is not decoded).
        state.run = None;
        if !state.solid.shifted.is_empty() {
            let state = &mut *state;
            state.solid.restore(&mut stock.solid);
        }
        clear(&mut state, &mut transforms);
        return;
    };
    let tick = feed.view.tick;
    if state.run.as_ref().is_none_or(|run| run.until != until) {
        let homes = panel_homes(layout, &feed);
        let px: Vec<Px> = homes.iter().copied().map(Px::of).collect();
        let drift = Drift::start(params_of(&feed, weapon), &px, ClientRng::from_entropy());
        // The first step happens on this tick, as the original's first call both starts and moves.
        state.run = Some(Run { until, last_tick: tick.saturating_sub(1), homes, drift });
    }
    let screen = IVec2::new(layout.screen.x.round() as i32, layout.screen.y.round() as i32);
    let run = state.run.as_mut().expect("started above");
    // One step per simulation tick, in the HUD's layout units, none while paused (measured, #1772).
    let dt = 1.0 / TICK_HZ as f32;
    // A long hitch steps at most two seconds' worth.
    let steps = tick.saturating_sub(run.last_tick).min(2 * u64::from(TICK_HZ));
    for k in 0..steps {
        let at = tick - steps + k + 1;
        let remaining = until.saturating_sub(at) as f32 * dt;
        run.drift.step(dt, remaining, screen);
    }
    run.last_tick = run.last_tick.max(tick);
    let offsets: Vec<Vec2> = run.drift.panels.iter().map(|p| p.offset().as_vec2()).collect();
    let homes = run.homes.clone();

    // Pointer-solid rectangles move with their panels.
    state.solid.shift(&mut stock.solid, &homes, &offsets);

    // Walk the HUD's nodes from the stock body and the minimap root down; the first node that lies
    // inside a panel's home carries that panel's offset (its children follow it).
    let mut next: HashMap<Entity, Vec2> = HashMap::new();
    let mut stack: Vec<Entity> = bodies.iter().chain(radar.iter()).collect();
    while let Some(entity) = stack.pop() {
        let Ok((computed, global, children)) = nodes.get(entity) else { continue };
        let size = computed.size() * computed.inverse_scale_factor();
        let applied = state.applied.get(&entity).copied().unwrap_or(Vec2::ZERO);
        let centre = global.translation * computed.inverse_scale_factor() - applied;
        let rect = R::new(centre.x - size.x / 2.0, centre.y - size.y / 2.0, size.x, size.y);
        if size.x > 0.0 && size.y > 0.0 && let Some(i) = home_of(&homes, rect) {
            next.insert(entity, offsets[i]);
            continue;
        }
        if let Some(children) = children {
            stack.extend(children.iter());
        }
    }
    for (&entity, _) in state.applied.iter().filter(|(e, _)| !next.contains_key(e)) {
        if let Ok(mut t) = transforms.get_mut(entity) {
            t.translation = Val2::ZERO;
        }
    }
    for (&entity, offset) in &next {
        if let Ok(mut t) = transforms.get_mut(entity) {
            let want = Val2::px(offset.x, offset.y);
            if t.translation != want {
                t.translation = want;
            }
        }
    }
    state.applied = next;
}

fn clear(state: &mut DriftState, transforms: &mut Query<&mut UiTransform>) {
    for (entity, _) in state.applied.drain() {
        if let Ok(mut t) = transforms.get_mut(entity) {
            t.translation = Val2::ZERO;
        }
    }
}

#[cfg(test)]
#[path = "drift_tests.rs"]
mod tests;
