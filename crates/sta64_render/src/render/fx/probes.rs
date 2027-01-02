//! The probe torpedoes in flight (Armada II family), every look.
//!
//! - **What.** A streak with the ordnance's `Sprite` in the sprite's own blend: from where the probe is back towards
//!   where it was launched, `Length` long and no longer than it has flown, `Radius` its full width (read from the
//!   executable, static). Its light goes with it (`special_lights`).
//! - **Where.** The sim flies it (`appearance.probes`); between two simulation steps it is drawn on the way from the last
//!   place to the present one.
//! - **When.** While the sim lists it; a probe the local player cannot see is drawn only for its owner (STA64's rule, as
//!   for the other special-weapon drawings).

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use sta_sim::appearance::ProbeRow;
use sta_sim::{ContentKey, PlayerId};

use crate::clock::AnimClock;
use crate::render::fog::FogState;
use crate::render::units::to_bevy;
use crate::shared::local_player::LocalPlayer;
use crate::sim_link::{ContentRes, SimLink};

/// The engine's own `Length` and `Radius` of an ordnance that gives none (read from the executable, static).
const LENGTH: f32 = 10.0;
const WIDTH: f32 = 0.05;

/// A probe this frame, in render space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Placed {
    pub weapon: ContentKey,
    pub head: Vec3,
    pub from: Vec3,
}

/// A probe's streak.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Streak {
    /// The sprite's name, lower case.
    pub sprite: String,
    pub head: Vec3,
    pub tail: Vec3,
    pub width: f32,
}

/// Where `row`'s probe is, `alpha` of the way through the present simulation step.
fn placed(row: &ProbeRow, alpha: f32) -> Placed {
    let (at, from) = (to_bevy(row.at.to_f32()), to_bevy(row.from.to_f32()));
    Placed { weapon: row.weapon, head: at - to_bevy(row.step.to_f32()) * (1.0 - alpha), from }
}

/// The probes `me` may see: all without a local player, its own, and those `in_sight`.
pub(super) fn seen<'a>(rows: &'a [ProbeRow], alpha: f32, me: Option<PlayerId>, in_sight: impl Fn(Vec3) -> bool + 'a) -> impl Iterator<Item = Placed> + 'a {
    rows.iter().map(move |row| (row.owner, placed(row, alpha)))
        .filter(move |&(owner, probe)| me.is_none_or(|p| p == owner) || in_sight(probe.head))
        .map(|(_, probe)| probe)
}

/// `probe`'s streak; `None` without a `Sprite`, or while it has not left its launcher.
fn streak(probe: &Placed, look: &sta_content::def::ShotLook) -> Option<Streak> {
    let sprite = look.sprite.as_deref()?.trim().to_ascii_lowercase();
    let back = probe.from - probe.head;
    let tail = probe.head + back.clamp_length_max(look.length.unwrap_or(LENGTH).max(0.0));
    (tail != probe.head).then(|| Streak { sprite, head: probe.head, tail, width: look.radius.unwrap_or(WIDTH) })
}

/// The streaks of this frame.
#[derive(SystemParam)]
pub struct ProbeStreaks<'w> {
    link: Option<Res<'w, SimLink>>,
    content: Option<Res<'w, ContentRes>>,
    clock: Option<Res<'w, AnimClock>>,
    local: Option<Res<'w, LocalPlayer>>,
    fog: Option<Res<'w, FogState>>,
}

impl ProbeStreaks<'_> {
    pub(super) fn now(&self) -> Vec<Streak> {
        let (Some(link), Some(content)) = (&self.link, &self.content) else { return Vec::new() };
        let alpha = self.clock.as_deref().map_or(1.0, AnimClock::alpha);
        let me = self.local.as_ref().and_then(|l| l.0);
        let in_sight = |at: Vec3| self.fog.as_ref().is_none_or(|f| f.grid.visible_at(at.x, -at.z));
        seen(&link.curr().appearance.probes, alpha, me, in_sight)
            .filter_map(|probe| streak(&probe, &content.0.weapon(probe.weapon)?.look))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_sim::{Fixed, Vec3 as SimVec3};

    fn v(x: i32) -> SimVec3 {
        SimVec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO }
    }

    fn row(at: i32) -> ProbeRow {
        ProbeRow { owner: PlayerId(1), weapon: ContentKey::NONE, at: v(at), from: v(0), step: v(4) }
    }

    /// The streak trails the probe, as long as `Length` and never past the launcher; nothing without a `Sprite`.
    #[test]
    fn a_probe_trails_a_streak_back_towards_its_launcher() {
        let mut look = sta_content::def::ShotLook { sprite: Some("Glow".into()), length: Some(30.0), radius: Some(5.0), ..Default::default() };
        let drawn = |at, alpha, look: &_| streak(&placed(&row(at), alpha), look);
        assert_eq!(drawn(100, 1.0, &look), Some(Streak { sprite: "glow".into(), head: Vec3::X * 100.0, tail: Vec3::X * 70.0, width: 5.0 }));
        assert_eq!(drawn(100, 0.5, &look).unwrap().head, Vec3::X * 98.0, "half a step back");
        assert_eq!(drawn(20, 1.0, &look).unwrap().tail, Vec3::ZERO, "no longer than it has flown");
        assert_eq!(drawn(4, 0.0, &look), None, "still at its launcher");
        look.length = None;
        assert_eq!(drawn(100, 1.0, &look).unwrap().tail, Vec3::X * 90.0);
        look.sprite = None;
        assert_eq!(drawn(100, 1.0, &look), None);
    }

    #[test]
    fn another_players_probe_is_drawn_in_sight_alone() {
        let rows = [row(100)];
        let count = |me: Option<u8>, sight: bool| seen(&rows, 1.0, me.map(PlayerId), move |_| sight).count();
        assert_eq!((count(Some(1), false), count(None, false), count(Some(2), false), count(Some(2), true)), (1, 1, 0, 1));
    }
}
