//! What the level of a single-player campaign mission does to damage: the human player's craft and stations take
//! `EASY_DAMAGE` or `HARD_DAMAGE` times as much ([`sta_content::CfgRules::damage_difficulty_factor`]). A hit is scaled as
//! a whole, before anything of it reaches shields, hull, systems or crew, and so are the points of a script's
//! `Damage<System>`. Nobody takes a factor on the normal level, in a skirmish or in a network game (read from the
//! executables, static). Resolved once at the start and saved with the match.

use sta_content::ContentDb;
use sta_core::{Fixed, PlayerId};

use super::damage::Subsystems;
use super::rules::campaign_level_scales_damage;
use crate::setup::{Control, GameOptions, GameSetup};
use crate::world::{EntityKind, Fnv};

/// The factor on the damage each human seat's units take, ascending seat.
pub(crate) type Rows = Vec<(PlayerId, Fixed)>;

pub(crate) fn rows(s: &GameSetup) -> Rows {
    let humans = s.players.iter().filter(|p| p.control == Control::Human).map(|p| p.id);
    rows_of(&s.content, &s.options, s.networked(), humans)
}

/// [`rows`] from its parts. `networked`: a seat is played on another machine, so the game is not single-player.
pub(crate) fn rows_of(db: &ContentDb, options: &GameOptions, networked: bool, humans: impl Iterator<Item = PlayerId>) -> Rows {
    let level = options.campaign_difficulty.filter(|_| !networked && campaign_level_scales_damage(db.profile()));
    let Some(factor) = level.and_then(|level| db.rules().cfg.damage_difficulty_factor(level)) else { return Vec::new() };
    let mut rows: Rows = humans.map(|p| (p, factor.max(Fixed::ZERO))).collect();
    rows.sort_by_key(|&(p, _)| p);
    rows.dedup_by_key(|&mut (p, _)| p);
    rows
}

/// `damage` times `factor`; what heals or does nothing stays as it is.
pub(crate) fn scaled(damage: Fixed, factor: Fixed) -> Fixed {
    if damage <= Fixed::ZERO {
        return damage;
    }
    let bits = (i128::from(damage.to_bits()) * i128::from(factor.to_bits())) >> 32;
    Fixed::from_bits(bits.clamp(0, i128::from(i64::MAX)) as i64)
}

impl Subsystems {
    pub(crate) fn set_difficulty(&mut self, rows: Rows) {
        self.difficulty = rows;
    }

    pub(crate) fn difficulty_rows(&self) -> &Rows {
        &self.difficulty
    }

    /// `None` for rows out of order, below zero or for content whose game has no such factor.
    pub(crate) fn restore_difficulty(&mut self, rows: Rows, db: Option<&ContentDb>) -> Option<()> {
        let valid = rows.windows(2).all(|w| w[0].0 < w[1].0)
            && rows.iter().all(|&(_, factor)| factor >= Fixed::ZERO)
            && (rows.is_empty() || db.is_some_and(|db| campaign_level_scales_damage(db.profile())));
        valid.then(|| self.difficulty = rows)
    }

    /// `damage` as a `kind` of `owner` takes it on the mission's level.
    pub(crate) fn difficulty_scaled(&self, owner: PlayerId, kind: EntityKind, damage: Fixed) -> Fixed {
        match self.difficulty.iter().find(|(p, _)| *p == owner) {
            Some(&(_, factor)) if matches!(kind, EntityKind::Craft | EntityKind::Station) => scaled(damage, factor),
            _ => damage,
        }
    }

    pub(super) fn hash_difficulty(&self, h: &mut Fnv) {
        if self.difficulty.is_empty() {
            return;
        }
        h.str("campaign-damage-v1");
        h.u64(self.difficulty.len() as u64);
        for &(seat, factor) in &self.difficulty {
            h.u64(u64::from(seat.0));
            h.fixed(factor);
        }
    }
}

#[cfg(test)]
#[path = "difficulty_tests.rs"]
mod tests;
