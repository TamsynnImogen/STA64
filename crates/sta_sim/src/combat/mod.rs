//! Combat: weapons (SIM-04), damage (SIM-05), point defence (SIM-06), the dying phase (#1100).

pub(crate) mod a1_beam;
pub(crate) mod a1_area_cannon;
pub(crate) mod ammunition;
pub mod boarding;
pub(crate) mod cannon_targets;
pub mod casualty;
pub mod damage;
pub(crate) mod death_rings;
pub(crate) mod difficulty;
pub mod dying;
pub(crate) mod effect_objects;
pub mod flight;
pub(crate) mod fire_node;
pub(crate) mod ordnance_motion;
pub(crate) mod hit_condition;
pub mod hit_roll;
pub(crate) mod rules;
pub(crate) mod system_rules;
pub mod invalid_target;
pub mod muzzle;
pub mod pd;
pub(crate) mod target_lists;
pub mod targeting;
pub mod weapons;
#[cfg(test)]
mod artillery_tests;
#[cfg(test)]
mod artillery_defence_tests;

#[cfg(test)]
mod boarding_tests;
#[cfg(test)]
mod casualty_tests;
#[cfg(test)]
mod transport_attack_tests;
#[cfg(test)]
mod rules_tests;
#[cfg(test)]
mod damage_tests;
#[cfg(test)]
mod shield_zero_tests;
#[cfg(test)]
pub(crate) mod subsystem_tests;
#[cfg(test)]
mod pool_regen_tests;
#[cfg(test)]
mod a1_derelict_tests;
#[cfg(test)]
mod a1_fire_node_tests;
#[cfg(test)]
pub(crate) mod pd_tests;
#[cfg(test)]
mod hit_roll_tests;
#[cfg(test)]
mod valid_targets_tests;
#[cfg(test)]
mod crew_delay_tests;
#[cfg(test)]
mod weapon_wait_tests;
#[cfg(test)]
mod beam_end_tests;
#[cfg(test)]
pub(crate) mod flight_tests;
#[cfg(test)]
mod dying_tests;
#[cfg(test)]
mod weapons_tests;
#[cfg(test)]
pub(crate) mod engine_timing_tests;
#[cfg(test)]
mod first_shot_tests;
#[cfg(test)]
mod automatic_target_tests;
#[cfg(test)]
mod targeting_tests;
#[cfg(test)]
mod lost_target_tests;
#[cfg(test)]
mod special_fire_tests;
#[cfg(test)]
mod shot_energy_tests;
#[cfg(test)]
mod granted_weapons_tests;
#[cfg(test)]
mod invalid_target_tests;
