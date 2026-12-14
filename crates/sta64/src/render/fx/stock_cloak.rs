//! The stock look of a craft's cloak (#1739): its hull's opacity while the cloak engages, holds and
//! disengages, per game. Rules read from the executables, static; the rest of the look (the
//! per-vertex shimmer and the cloaked texture material) is not drawn yet (TODO.md).
//!
//! - **Armada II family** (`Sta2Classic`, `Fo3`, `FleetOps4`): the opacity runs linearly from full to
//!   the cloaked opacity over the device's `effectTimer` while engaging, holds it while cloaked, and
//!   runs back over `effectTimer` while disengaging. The cloaked opacity is an engine constant (the
//!   ODF's `transparency` is not read): [`CLOAKED_ALPHA`].
//! - **Roots** (`Fo4`): the same ramp, to [`ROOTS_CLOAKED_ALPHA`].
//! - **Armada I** (`Sta1Classic`): while a craft engages or disengages its opacity is one global value
//!   shared by every transitioning craft, which ping-pongs between 0 and 1 by [`PING_STEP`] per
//!   simulate call of a cloaking device, so it is not tied to `effectTimer` (read from the executable,
//!   static; the step runs only in a device's engage and decloak steps). It starts the game at
//!   [`PING_START`], climbing. Cloaked: [`CLOAKED_ALPHA`]. Not established: how many device simulate
//!   calls the original makes per second; STA64 counts one per sim tick per transitioning device.
//!
//! Only what the viewer sees is drawn: an enemy's cloaked craft is not in the view at all (RND-02).
//! The opacity is written to [`UnitFade::cloak`], the Refit look's own channel; under the Refit look
//! this module does nothing and [`super::specials`] keeps its fixed ramp and bands.

use bevy::prelude::*;
use sta_content::Profile;
use sta_sim::Tick;
use sta_sim::view::{CloakPhase, CloakRow};

use super::specials::UnitFade;
use crate::clock::AnimClock;
use crate::render::profile::{Effect, ProfileEffects, RenderProfile};
use crate::sim_link::{ContentRes, SimEntity, SimLink};

/// Opacity of a fully cloaked craft its viewer sees: the engines' constant (read from the executable, static).
pub const CLOAKED_ALPHA: f32 = 0.2;
/// Roots' patched constant (read from the executable, static).
pub const ROOTS_CLOAKED_ALPHA: f32 = 0.6;
/// Armada I's global ping-pong step per simulate call of a cloaking device (read from the executable, static).
pub const PING_STEP: f32 = 0.005;
/// Armada I's global ping-pong value when the game starts, the first step climbing: the transition
/// material is made at this opacity and the step's sign starts positive (read from the executable, static).
pub const PING_START: f32 = 0.5;

/// The opacity a fully cloaked craft keeps in `profile`.
pub fn cloaked_alpha(profile: Profile) -> f32 {
    if profile == Profile::Fo4 { ROOTS_CLOAKED_ALPHA } else { CLOAKED_ALPHA }
}

/// Armada I's one shared opacity, which every transitioning craft shows: a triangle wave between 0
/// and 1 of 200 steps a leg, counted in whole simulate calls so it does not drift. It starts at
/// [`PING_START`], climbing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ping {
    /// Calls since the wave was at 0 and climbing, modulo the period.
    calls: u32,
    pub value: f32,
}

impl Default for Ping {
    fn default() -> Self {
        let calls = (PING_START / PING_STEP).round() as u32;
        Ping { calls, value: calls as f32 * PING_STEP }
    }
}

impl Ping {
    const LEG: u32 = 200;

    /// `calls` simulate calls of cloaking devices.
    pub fn advance(&mut self, calls: u32) {
        self.calls = ((u64::from(self.calls) + u64::from(calls)) % u64::from(2 * Self::LEG)) as u32;
        let leg = if self.calls <= Self::LEG { self.calls } else { 2 * Self::LEG - self.calls };
        self.value = leg as f32 * PING_STEP;
    }
}

/// How far a transition has come, 0..1, `frac` of a tick after the view's tick.
fn progress(row: &CloakRow, frac: f32) -> f32 {
    if row.total == 0 {
        return 1.0;
    }
    // The row's `left` is as of the view's tick; the drawn moment lies `frac` of a tick before it.
    let left = (row.left as f32 + 1.0 - frac.clamp(0.0, 1.0)).min(row.total as f32);
    (1.0 - left / row.total as f32).clamp(0.0, 1.0)
}

/// The hull opacity of a craft with cloak `row` (`None`: its cloak is off) in `profile`; `ping` is Armada I's shared value.
pub fn alpha(profile: Profile, row: Option<&CloakRow>, frac: f32, ping: f32) -> f32 {
    let Some(row) = row else { return 1.0 };
    let cloaked = cloaked_alpha(profile);
    match row.phase {
        CloakPhase::Cloaked => cloaked,
        _ if profile == Profile::Sta1Classic => ping,
        CloakPhase::Engaging => 1.0 + (cloaked - 1.0) * progress(row, frac),
        CloakPhase::Disengaging => cloaked + (1.0 - cloaked) * progress(row, frac),
    }
}

/// Whether the stock cloak look is the one drawn. Without the profile resources (windowless tests of
/// other effects) it is not.
pub(crate) fn stock_cloak(profile: Option<&RenderProfile>, effects: Option<&ProfileEffects>) -> bool {
    match (profile, effects) {
        (Some(p), Some(e)) => e.implementation(*p, Effect::Cloak) == RenderProfile::Stock,
        _ => false,
    }
}

pub(crate) fn is_stock(profile: Option<Res<RenderProfile>>, effects: Option<Res<ProfileEffects>>) -> bool {
    stock_cloak(profile.as_deref(), effects.as_deref())
}

pub(crate) fn is_refit(profile: Option<Res<RenderProfile>>, effects: Option<Res<ProfileEffects>>) -> bool {
    !stock_cloak(profile.as_deref(), effects.as_deref())
}

/// Write each craft's stock cloak opacity into its [`UnitFade`].
#[allow(clippy::type_complexity)]
pub(crate) fn fade_units(
    mut cmds: Commands,
    clock: Res<AnimClock>,
    link: Res<SimLink>,
    content: Option<Res<ContentRes>>,
    mut ping: Local<Ping>,
    mut last: Local<Option<Tick>>,
    mut q: Query<(Entity, &SimEntity, Option<&mut UnitFade>), Without<super::specials::ManualFade>>,
) {
    let profile = content.map_or(Profile::Sta2Classic, |c| c.0.profile());
    let view = link.curr();
    if profile == Profile::Sta1Classic {
        let ticks = view.tick.saturating_sub(last.unwrap_or(view.tick));
        let calls = view.cloak_rows.iter().filter(|r| r.phase != CloakPhase::Cloaked).count() as u32;
        ping.advance(ticks.saturating_mul(u64::from(calls)).min(1_000_000) as u32);
    }
    *last = Some(view.tick);
    for (e, id, fade) in &mut q {
        let a = alpha(profile, view.cloak_of(id.0), clock.alpha(), ping.value);
        match fade {
            None => {
                cmds.entity(e).try_insert(UnitFade { cloak: a, build: 1.0 });
            }
            Some(mut f) => {
                if f.cloak != a {
                    f.cloak = a;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(phase: CloakPhase, left: Tick) -> CloakRow {
        CloakRow { id: sta_sim::EntityId(1), phase, left, total: 30 }
    }

    #[test]
    fn the_ramp_runs_over_the_timer_between_full_and_the_cloaked_opacity() {
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let end = cloaked_alpha(profile);
            // Engaging: full at the start (one tick ahead of the view's tick), halfway at half, the end at none left.
            assert_eq!(alpha(profile, Some(&row(CloakPhase::Engaging, 29)), 0.0, 0.0), 1.0, "{profile:?}");
            let mid = alpha(profile, Some(&row(CloakPhase::Engaging, 15)), 1.0, 0.0);
            assert!((mid - (1.0 + end) / 2.0).abs() < 1e-5, "{profile:?} {mid}");
            assert!((alpha(profile, Some(&row(CloakPhase::Engaging, 0)), 1.0, 0.0) - end).abs() < 1e-6, "{profile:?}");
            // Cloaked holds it; off is opaque.
            assert_eq!(alpha(profile, Some(&row(CloakPhase::Cloaked, 0)), 0.5, 0.0), end);
            assert_eq!(alpha(profile, None, 0.5, 0.0), 1.0);
            // Disengaging: from the cloaked opacity back to full.
            assert!((alpha(profile, Some(&row(CloakPhase::Disengaging, 29)), 0.0, 0.0) - end).abs() < 1e-6, "{profile:?}");
            assert!((alpha(profile, Some(&row(CloakPhase::Disengaging, 0)), 1.0, 0.0) - 1.0).abs() < 1e-6, "{profile:?}");
        }
    }

    #[test]
    fn roots_cloaks_to_a_higher_opacity_than_the_other_games() {
        assert_eq!(cloaked_alpha(Profile::Fo4), 0.6);
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
            assert_eq!(cloaked_alpha(profile), 0.2, "{profile:?}");
        }
    }

    #[test]
    fn the_ramp_is_monotonic_and_follows_the_device_timer_length() {
        // A 10 s timer (300 ticks) and a 1 s one differ in how long the same fall takes.
        let at = |total: Tick, left: Tick| alpha(Profile::Sta2Classic, Some(&CloakRow { id: sta_sim::EntityId(1), phase: CloakPhase::Engaging, left, total }), 1.0, 0.0);
        assert!((at(300, 150) - at(30, 15)).abs() < 1e-5, "half of any timer is the same opacity");
        let fall: Vec<f32> = (0..=30).rev().map(|left| at(30, left)).collect();
        assert!(fall.windows(2).all(|w| w[1] <= w[0]));
        assert!(at(300, 299) > 0.99 && at(30, 29) < 0.98, "ten times slower: one tick in is a tenth of the fall");
    }

    #[test]
    fn armada_one_transitions_show_one_shared_ping_pong_not_the_timer() {
        let mut ping = Ping::default();
        assert_eq!(ping.value, PING_START, "the game starts at the transition material's own opacity");
        ping.advance(100);
        assert!((ping.value - 1.0).abs() < 1e-4, "climbing first: {}", ping.value);
        ping.advance(100);
        assert!((ping.value - 0.5).abs() < 1e-4);
        let (a, b) = (row(CloakPhase::Engaging, 29), row(CloakPhase::Disengaging, 3));
        assert_eq!(alpha(Profile::Sta1Classic, Some(&a), 0.0, ping.value), ping.value);
        assert_eq!(alpha(Profile::Sta1Classic, Some(&b), 0.9, ping.value), ping.value, "every transitioning craft shows the same value");
        assert_eq!(alpha(Profile::Sta1Classic, Some(&row(CloakPhase::Cloaked, 0)), 0.0, ping.value), CLOAKED_ALPHA);
        // Down to 0 after 300 calls in all, then back up: a triangle wave of period 400 calls.
        ping.advance(100);
        assert!(ping.value.abs() < 1e-3);
        ping.advance(100);
        assert!((ping.value - 0.5).abs() < 1e-3);
        ping.advance(50);
        assert!((ping.value - 0.75).abs() < 1e-3);
        // More devices in transition make it run faster: the same ticks, double the calls.
        let (mut one, mut two) = (Ping::default(), Ping::default());
        one.advance(40);
        two.advance(80);
        assert!((two.value - PING_START - 2.0 * (one.value - PING_START)).abs() < 1e-4);
    }

    use crate::app::configure_sets;
    use crate::render::units::add_view_systems;
    use crate::sim_link::SimLinkPlugin;
    use bevy::time::TimeUpdateStrategy;
    use sta_sim::command::LocalRouter;
    use sta_sim::fake::ScriptedSource;
    use sta_sim::{PlayerId, TickOutput, WorldSource, WorldView};
    use std::sync::Arc;
    use std::time::Duration;

    /// Unit 1 engages from tick 10 for 30 ticks, is cloaked until 100, then disengages for 30.
    struct Cloaking(ScriptedSource);

    fn patch(v: Arc<WorldView>) -> Arc<WorldView> {
        let mut v = (*v).clone();
        let phase = match v.tick {
            10..40 => Some((CloakPhase::Engaging, 40 - v.tick)),
            40..100 => Some((CloakPhase::Cloaked, 0)),
            100..130 => Some((CloakPhase::Disengaging, 130 - v.tick)),
            _ => None,
        };
        v.cloak_rows = phase.map(|(phase, left)| CloakRow { id: sta_sim::EntityId(1), phase, left, total: 30 }).into_iter().collect();
        Arc::new(v)
    }

    impl WorldSource for Cloaking {
        fn step(&mut self, c: &[sta_sim::command::Command]) -> TickOutput {
            let o = self.0.step(c);
            TickOutput { view: patch(o.view), events: o.events }
        }
        fn view(&self) -> Arc<WorldView> {
            patch(self.0.view())
        }
    }

    fn drive(profile: Profile, look: Option<RenderProfile>) -> Vec<f32> {
        let db = sta_content::fake::db();
        let mut b = sta_content::ContentDb::builder().profile(profile).features(db.features().clone());
        for w in db.weapons() {
            b = b.weapon(w.clone());
        }
        for u in db.units() {
            b = b.unit(u.clone());
        }
        let db = b.build().unwrap();
        let src = Cloaking(ScriptedSource::from_json5(r#"{ units: [{ id: 1, def: "fx_cruiser", owner: 0, hull: 800, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }], events: [] }"#, &db).unwrap());
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 30.0)))
            .add_plugins(SimLinkPlugin)
            .insert_resource(ContentRes(Arc::new(db)))
            .insert_resource(SimLink::new(Box::new(src), Box::new(LocalRouter::new()), PlayerId(0)))
            .add_plugins(super::super::specials::SpecialsFxPlugin);
        if let Some(look) = look {
            app.insert_resource(look);
        }
        add_view_systems(&mut app);
        configure_sets(&mut app);
        let mut out = Vec::new();
        for _ in 0..150 {
            app.update();
            let w = app.world_mut();
            let mut q = w.query::<(&SimEntity, &UnitFade)>();
            out.push(q.iter(w).find(|(s, _)| s.0.0 == 1).map_or(f32::NAN, |(_, f)| f.cloak));
        }
        out
    }

    #[test]
    fn the_stock_look_drives_the_hull_opacity_from_the_sim_ramp_and_refit_keeps_its_own() {
        for (profile, end) in [(Profile::Sta2Classic, 0.2), (Profile::Fo4, 0.6)] {
            let a = drive(profile, Some(RenderProfile::Stock));
            let min = a.iter().cloned().fold(f32::MAX, f32::min);
            assert!((min - end).abs() < 1e-4, "{profile:?}: reaches the cloaked opacity, got {min}");
            assert!(a.iter().all(|x| *x >= end - 1e-4 && *x <= 1.0 + 1e-4));
            assert_eq!(*a.last().unwrap(), 1.0, "opaque again after the disengage");
            // The fall takes the device's timer (30 ticks), not Refit's 75: halfway down well before 75 ticks in.
            let first = a.iter().position(|x| *x < 1.0).unwrap();
            let low = a.iter().position(|x| (x - end).abs() < 1e-4).unwrap();
            assert!((28..=33).contains(&(low - first)), "{profile:?}: {first} {low}");
        }
        // Under Refit (and with no profile resources) the old flag-driven fade does not see rows: no flag, no fade.
        let refit = drive(Profile::Sta2Classic, Some(RenderProfile::Refit));
        assert!(refit.iter().all(|x| *x == 1.0));
    }

    #[test]
    fn armada_one_engages_from_the_shared_value_climbing_and_holds_the_cloaked_opacity() {
        let a = drive(Profile::Sta1Classic, Some(RenderProfile::Stock));
        let first = a.iter().position(|x| *x < 1.0).expect("the engage shows");
        let cloaked = a.iter().position(|x| (x - CLOAKED_ALPHA).abs() < 1e-6).expect("reaches the cloaked opacity");
        // The engage starts at the game's start value and climbs one step per tick of one device,
        // whatever the device's timer: the ship does not vanish at once.
        assert!((a[first] - PING_START).abs() <= 2.0 * PING_STEP, "{}", a[first]);
        let engage = &a[first..cloaked];
        assert!(engage.windows(2).all(|w| w[1] >= w[0]), "climbing: {engage:?}");
        assert!(engage.iter().all(|x| *x >= PING_START - 1e-6 && *x <= 1.0));
        let top = *engage.last().unwrap();
        assert!((top - (PING_START + 30.0 * PING_STEP)).abs() <= 3.0 * PING_STEP, "30 engage ticks of one device: {top}");
        // Held while cloaked; the disengage picks the shared value up where the engage left it.
        let off = cloaked + a[cloaked..].iter().position(|x| (x - CLOAKED_ALPHA).abs() > 1e-6).unwrap();
        assert!(a[cloaked..off].iter().all(|x| (x - CLOAKED_ALPHA).abs() < 1e-6));
        assert!((a[off] - top).abs() <= 2.0 * PING_STEP, "{} after {top}", a[off]);
        assert_eq!(*a.last().unwrap(), 1.0, "opaque again after the disengage");
    }
}
