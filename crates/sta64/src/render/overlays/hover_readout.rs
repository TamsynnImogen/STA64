//! How long the pointer has rested on one team's units, for the health bars.

use bevy::prelude::*;
use sta_sim::{EntityId, PlayerId};

use crate::shared::selection::HoveredUnit;
use crate::sim_link::SimLink;

/// The Armada II hover readout: how long the pointer has rested on one team's units, for the
/// health bars (issue 1046). The bars appear above [`HoverReadout::BARS_ABOVE`] and brighten with
/// the fade. Only the Armada II look reads it; every other look ignores it.
///
/// Rules (grades: "static" is read from the Armada II executable):
/// - `fade` grows by `dt / FADE_SECONDS` each display tick and is capped at 1 [static].
/// - It resets to 0 when the hovered unit's team changes [static]. "Nothing hovered" and a neutral
///   (unowned) unit are one team, which shows no bars [static; measured on an unowned planet]: the
///   fade runs between them and shows nothing. Moving straight to another unit of the same team
///   keeps it [static].
/// - The clock is real time, not sim time: it keeps running while the game is paused [measured at
///   normal speed]. Its behaviour at other game speeds was not measured: interim, real time is used.
/// - Within the frame of a team change the fade is 0 and does not also grow; the order inside one
///   tick is not established [interim, one frame].
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct HoverReadout {
    /// The hovered unit.
    pub unit: Option<EntityId>,
    /// Its team (owner); `None` while nothing is hovered or the unit is neutral (unowned).
    pub team: Option<PlayerId>,
    /// 0 to 1.
    pub fade: f32,
}

impl HoverReadout {
    /// Seconds for the fade to run from 0 to 1 [static].
    pub const FADE_SECONDS: f32 = 2.0;
    /// Bars are drawn only above this fade, so from 1.0 s on [static, measured].
    pub const BARS_ABOVE: f32 = 0.5;

    /// One display tick of `dt` seconds with the unit under the pointer and its team (`None` for
    /// nothing hovered or a neutral unit).
    pub fn tick(&mut self, dt: f32, unit: Option<EntityId>, team: Option<PlayerId>) {
        self.unit = unit;
        if team != self.team {
            self.team = team;
            self.fade = 0.0;
        } else {
            self.fade = (self.fade + dt.max(0.0) / Self::FADE_SECONDS).min(1.0);
        }
    }

    /// Whether the bars are up at all.
    pub fn bars_up(&self) -> bool {
        self.unit.is_some() && self.team.is_some() && self.fade > Self::BARS_ABOVE
    }
}

/// Run the readout on real time, so it goes on while the game is paused.
pub fn tick_readout(time: Option<Res<Time<Real>>>, hovered: Option<Res<HoveredUnit>>, link: Option<Res<SimLink>>, mut readout: ResMut<HoverReadout>) {
    let dt = time.map_or(0.0, |t| t.delta_secs());
    let unit = hovered.and_then(|h| h.0).and_then(|id| link.as_deref()?.curr().unit(id).map(|u| (id, u.owner)));
    // The original's team 0 is STA64's neutral owner: the same team as "nothing hovered".
    let team = unit.map(|(_, owner)| owner).filter(|o| *o != sta_sim::world::NEUTRAL);
    readout.tick(dt, unit.map(|(id, _)| id), team);
}
