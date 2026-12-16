//! Initialized crew stock and officer maximum, separate from mined resources.

use super::*;

pub(crate) type PersonnelRows = Vec<(PlayerId, Option<i64>, Option<i64>)>;

impl Economy {
    /// Debit only initialized live crew, preserving officer limits and any
    /// over-capacity stock. Returns the exact amount available to the caller.
    pub(crate) fn withdraw_crew(&mut self, player: PlayerId, wanted: Fixed) -> Fixed {
        let Ok(i) = self.personnel.binary_search_by_key(&player, |r| r.0) else {
            return Fixed::ZERO;
        };
        let Some(held) = self.personnel[i].1 else { return Fixed::ZERO };
        let taken = wanted.max(Fixed::ZERO).min(held.max(Fixed::ZERO));
        self.personnel[i].1 = Some(held - taken);
        taken
    }

    pub fn crew_of(&self, player: PlayerId) -> Option<Fixed> {
        self.personnel
            .binary_search_by_key(&player, |r| r.0)
            .ok()
            .and_then(|i| self.personnel[i].1)
    }

    /// The limit as the setup or a script wrote it (`Team+0x164`), before the
    /// seat race's multiplier.
    pub fn officer_base(&self, player: PlayerId) -> Option<Fixed> {
        self.personnel
            .binary_search_by_key(&player, |r| r.0)
            .ok()
            .and_then(|i| self.personnel[i].2)
    }

    /// The officer cap: `floor(maxOfficerMultiplier * limit)` of the seat's
    /// current race (read from the executable, static;
    /// the multiplier is 1 unless the race ODF sets it), so a re-race takes effect at once.
    /// A negative limit a script wrote caps at zero.
    pub fn officer_limit(&self, player: PlayerId) -> Option<Fixed> {
        let base = self.officer_base(player)?.max(Fixed::ZERO);
        let m = self.seat_rule(player).officer_multiplier;
        if m == Fixed::ONE {
            return Some(base);
        }
        let product = (i128::from(base.to_bits()) * i128::from(m.to_bits())) >> 32;
        Some(Fixed::from_bits(((product >> 32) << 32).clamp(0, i128::from(i64::MAX)) as i64))
    }

    /// `Edit::MaxOfficers` for a seat: the original writes the field raw
    /// (read from the executable, static), so a seat whose data gave no limit
    /// takes the script's value as its limit, and a negative value is kept as
    /// written ([`Economy::officer_limit`] caps it at zero).
    pub(crate) fn edit_officer_limit(&mut self, player: PlayerId, value: Fixed) -> bool {
        let value = value.max(Fixed::from_int(-1_000_000_000)).min(Fixed::from_int(1_000_000_000));
        match self.personnel.binary_search_by_key(&player, |r| r.0) {
            Ok(i) => self.personnel[i].2 = Some(value),
            Err(i) => self.personnel.insert(i, (player, None, Some(value))),
        }
        true
    }

    /// Roots officer-cap carriers: add `delta` to the seat's raw officer limit, unclamped (the
    /// original adds to the field with no bound; read from the executable, static). A seat with no
    /// configured limit has no cap to move and keeps none.
    pub(crate) fn shift_officer_base(&mut self, player: PlayerId, delta: i64) {
        let Ok(i) = self.personnel.binary_search_by_key(&player, |r| r.0) else { return };
        if let Some(limit) = self.personnel[i].2 {
            let next = Fixed::from_bits(limit.to_bits().saturating_add(Fixed::from_int(delta as i32).to_bits()));
            self.personnel[i].2 = Some(next.max(Fixed::from_int(-1_000_000_000)).min(Fixed::from_int(1_000_000_000)));
        }
    }

    /// `Edit::TeamCrew` for a seat: a raw write in the original (read from the
    /// executable, static), so a seat with no stock yet starts one.
    pub(crate) fn edit_team_crew(&mut self, player: PlayerId, value: Fixed) -> bool {
        let value = value.max(Fixed::ZERO).min(Fixed::from_int(1_000_000_000));
        match self.personnel.binary_search_by_key(&player, |r| r.0) {
            Ok(i) => self.personnel[i].1 = Some(value),
            Err(i) => self.personnel.insert(i, (player, Some(value), None)),
        }
        true
    }

    pub(crate) fn set_personnel(&mut self, player: PlayerId, crew: Option<Fixed>, limit: Option<Fixed>) {
        if crew.is_none() && limit.is_none() {
            return;
        }
        let row = (player, crew, limit);
        match self.personnel.binary_search_by_key(&player, |r| r.0) {
            Ok(i) => self.personnel[i] = row,
            Err(i) => self.personnel.insert(i, row),
        }
    }

    pub(super) fn hash_personnel(&self, h: &mut Fnv) {
        if self.personnel.is_empty() {
            return;
        }
        h.u64(0x7065_7273_6f6e_7631);
        h.u64(self.personnel.len() as u64);
        for &(player, crew, limit) in &self.personnel {
            h.u64(u64::from(player.0));
            for value in [crew, limit] {
                h.u64(u64::from(value.is_some()));
                if let Some(value) = value {
                    h.fixed(value);
                }
            }
        }
    }

    pub(crate) fn personnel_rec(&self) -> PersonnelRows {
        self.personnel
            .iter()
            .map(|&(player, crew, limit)| (player, crew.map(Fixed::to_bits), limit.map(Fixed::to_bits)))
            .collect()
    }

    pub(crate) fn restore_personnel(
        &mut self,
        rows: PersonnelRows,
        players: &[(PlayerId, sta_core::TeamId)],
    ) -> Result<(), &'static str> {
        if rows.windows(2).any(|w| w[0].0 >= w[1].0) {
            return Err("personnel rows out of order/duplicate");
        }
        if rows.iter().any(|(player, crew, limit)| {
            !players.iter().any(|p| p.0 == *player)
                || (crew.is_none() && limit.is_none())
                // Neither the team pool (SIM-54) nor a script's limit has a floor at 0.
                || limit.is_some_and(|v| v < -(1_000_000_000i64 << 32))
                || crew.is_some_and(|v| v < -(1_000_000_000i64 << 32))
        }) {
            return Err("invalid personnel player/value");
        }
        self.personnel = rows
            .into_iter()
            .map(|(p, c, l)| (p, c.map(Fixed::from_bits), l.map(Fixed::from_bits)))
            .collect();
        Ok(())
    }
}
