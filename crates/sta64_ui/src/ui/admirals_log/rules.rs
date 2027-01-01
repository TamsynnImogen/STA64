//! How the games of the Armada II family differ in what their after-match log records (ADR 0017).

use sta_content::Profile;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct LogRules {
    /// A craft that boarders take ends on the old owner's list and opens an entry on the new owner's. Without it the old
    /// entry goes on.
    pub taken_changes_lists: bool,
    /// A craft destroyed while its decommission order runs is a loss, not recycled.
    pub loss_on_the_way_to_the_yard: bool,
}

/// Read from the executable, static.
const STOCK: LogRules = LogRules { taken_changes_lists: true, loss_on_the_way_to_the_yard: true };
/// INTERIM: the hooks put records of their own in place of both; what they write is not read.
const FLEET_OPS: LogRules = LogRules { taken_changes_lists: false, loss_on_the_way_to_the_yard: false };

impl LogRules {
    pub(super) fn of(profile: Profile) -> &'static Self {
        match profile {
            Profile::Sta2Classic => &STOCK,
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => &FLEET_OPS,
            // No log.
            Profile::Sta1Classic | Profile::Native => &STOCK,
        }
    }
}
