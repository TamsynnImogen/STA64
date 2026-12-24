//! How the games differ in what their after-match log makes of a replaced craft (ADR 0017).

use sta_content::Profile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Successor {
    /// The game has no replacement weapon, no rank promotion and no scripted swap that its log could
    /// follow (read from the executables, static).
    NotRecorded,
    /// The new craft goes on under the old one's entry or opens its own, as the change says (read
    /// from the 3.x, 4.0 and Roots hooks, static).
    Recorded,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct ShipLogRules {
    pub successor: Successor,
}

const STOCK: ShipLogRules = ShipLogRules { successor: Successor::NotRecorded };
const FLEET_OPS: ShipLogRules = ShipLogRules { successor: Successor::Recorded };

impl ShipLogRules {
    pub(super) fn of(profile: Profile) -> &'static Self {
        match profile {
            Profile::Sta1Classic | Profile::Sta2Classic => &STOCK,
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => &FLEET_OPS,
            // STA64's own game has no after-match log yet.
            Profile::Native => &STOCK,
        }
    }
}
