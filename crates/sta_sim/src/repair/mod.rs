//! Repair policies, kept separate from gameplay wiring. What differs between the games: [`rules`].

pub mod dock;
pub(crate) mod downed_shields;
mod passive;
mod retreat;
pub(crate) mod retreat_spots;
pub(crate) mod rules;
pub mod service;
pub mod ship;
pub mod time;
pub mod yard;

pub use dock::{DockBounds, a2_dock_offset, repair_side};
pub use service::{Repairs, RepairsRec};
pub(crate) use service::{DockMotionsRec, Unreached};
pub use time::{RepairTimeFactors, a2_modified_system_time, seconds_per_hit_point};
pub use yard::{FLEET_OPS_QUEUE_WEIGHT, STOCK_QUEUE_WEIGHT, YardCandidate, select_a2_yard, select_repair_yard};

#[cfg(test)]
mod downed_shields_tests;
#[cfg(test)]
mod passive_tests;
#[cfg(test)]
mod retreat_tests;
#[cfg(test)]
mod rules_tests;
#[cfg(test)]
mod service_tests;
#[cfg(test)]
mod ship_tests;
#[cfg(test)]
mod trip_mark_tests;
#[cfg(test)]
mod trip_tests;
