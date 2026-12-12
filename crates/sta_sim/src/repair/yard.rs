//! Pure A2 repair-yard choice over candidates already deemed eligible.
//!
//! The rule follows a controlled original-instruction reference: compare
//! surface distance / ship speed + weight * queue length. Stock Armada II
//! weighs the queue 5; the Fleet Operations hooks replace the routine and
//! weigh it 2 (read from the hooks, static; the Dominion War hook patches the
//! call to it). The native float near-tie rounding and live A2/Roots behavior
//! have not been measured.

use crate::{EntityId, Fixed};

/// A yard supplied by the caller in native traversal order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YardCandidate {
    pub id: EntityId,
    /// Center distance minus both radii; negative values are retained.
    pub surface_distance: Fixed,
    /// Repair queue length used by the reference score.
    pub queued: u32,
}

/// Stock Armada II's queue weight in the yard score.
pub const STOCK_QUEUE_WEIGHT: u32 = 5;
/// The Fleet Operations hooks' queue weight (their replacement routine doubles the queue length).
pub const FLEET_OPS_QUEUE_WEIGHT: u32 = 2;

/// Select the lowest-scoring eligible yard with the stock Armada II weight
/// (see [`select_repair_yard`]).
pub fn select_a2_yard(candidates: &[YardCandidate], speed: Fixed) -> Option<EntityId> {
    select_repair_yard(candidates, speed, STOCK_QUEUE_WEIGHT)
}

/// Select the lowest-scoring eligible yard, preserving the first exact tie;
/// each queued ship adds `queue_weight` seconds of travel to a yard's score.
///
/// `speed` is expected to be the same positive ship speed for every candidate.
/// Empty candidates or a nonpositive speed produce no selection.
/// This validation is STA64's input contract; malformed native speed inputs
/// are outside the measured rule.
pub fn select_repair_yard(candidates: &[YardCandidate], speed: Fixed, queue_weight: u32) -> Option<EntityId> {
    if speed <= Fixed::ZERO {
        return None;
    }

    let speed_bits = speed.to_bits() as i128;
    let mut best: Option<(EntityId, i128)> = None;

    for candidate in candidates {
        // Multiplying the reference score by positive speed preserves its
        // ordering while avoiding division and Fixed's wrapping operations.
        // Even the full-range product is below 2^98, within i128.
        let score = candidate.surface_distance.to_bits() as i128
            + speed_bits * i128::from(queue_weight) * i128::from(candidate.queued);
        if match best {
            None => true,
            Some((_, best_score)) => score < best_score,
        } {
            best = Some((candidate.id, score));
        }
    }

    best.map(|(id, _)| id)
}
