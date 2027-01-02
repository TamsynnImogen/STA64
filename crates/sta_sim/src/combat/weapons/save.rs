//! What the snapshot and the digest take from the weapons.

use super::*;

/// Marks the flight of a shot in the weapons digest.
const FLIGHT_TAG: u64 = 0x666c_6967_6874_5f31;

/// Marks the beams block of the weapons digest (hashed only when a beam is in flight).
const BEAMS_TAG: u64 = 0x6265_616d_735f_3031;

pub(crate) type CannonProgressRec = Vec<((EntityId, u8), CannonProgress)>;
/// [`Weapons::shift_nodes_rec`]: per mount, the weapon and the node it fired from last.
pub(crate) type ShiftNodesRec = Vec<((EntityId, u8), (ContentKey, u16))>;
/// [`Weapons::banks_rec`]: the mounts of cannons that bank shots.
pub(crate) type BanksRec = Vec<((EntityId, u8), BankMount)>;

/// [`Weapons::hit_locations_rec`]: `(shot id, location)` and `(beam index, location)` rows.
pub(crate) type HitLocationsRec = (Vec<(u32, u8)>, Vec<(usize, u8)>);

/// The current targets of the last tick, ascending unit id: by a held special, by a guard order, and
/// in place of an attack order's.
pub(crate) type LastTargets = (Vec<(EntityId, EntityId)>, Vec<(EntityId, EntityId)>, Vec<(EntityId, Option<EntityId>)>);

/// [`Weapons`] as the snapshot stores it (SIM-10).
#[derive(Serialize, Deserialize)]
pub(crate) struct WeaponsRec {
    pub(super) attack: Vec<(EntityId, EntityId)>,
    pub(super) mounts: Vec<(EntityId, Vec<Mount>)>,
    pub(super) shots: Vec<Shot>,
    pub(super) next_shot: u32,
    /// Point-defence cycle timers (SIM-06); a format change for snapshot.rs.
    pub(super) pd: PdRec,
}

impl Weapons {
    /// The rows [`Weapons::current_target`] reads before the next tick sets them anew
    /// (`Sim::beneficial_picks`), for the snapshot.
    pub(crate) fn last_targets(&self) -> LastTargets {
        (self.special_fire.clone(), self.guard_fire.clone(), self.beneficial_picks.clone())
    }

    /// `None` for rows out of order.
    pub(crate) fn restore_last_targets(&mut self, (special, guard, picks): LastTargets) -> Option<()> {
        let ascending = |rows: &[(EntityId, EntityId)]| rows.windows(2).all(|w| w[0].0 < w[1].0);
        if !ascending(&special) || !ascending(&guard) || !picks.windows(2).all(|w| w[0].0 < w[1].0) {
            return None;
        }
        (self.special_fire, self.guard_fire, self.beneficial_picks) = (special, guard, picks);
        Some(())
    }

    pub(crate) fn to_rec(&self) -> WeaponsRec {
        WeaponsRec {
            attack: self.attack.iter().map(|(id, t)| (id, *t)).collect(),
            mounts: self.mounts.iter().map(|(id, m)| (id, m.clone())).collect(),
            shots: self.shots.clone(),
            next_shot: self.next_shot,
            pd: self.pd.to_rec(),
        }
    }

    /// `None` if the rows are not ascending by id.
    pub(crate) fn from_rec(r: WeaponsRec) -> Option<Weapons> {
        Some(Weapons {
            pulse_shots: Vec::new(),
            ammunition: Default::default(),
            attack: Table::from_rows(r.attack)?,
            turret_angles: BTreeMap::new(),
            mounts: Table::from_rows(r.mounts)?,
            cannon_cycles: BTreeMap::new(),
            cannon_history: BTreeMap::new(),
            shift_nodes: BTreeMap::new(),
            banks: BTreeMap::new(),
            shots: r.shots,
            beams: Vec::new(),
            next_shot: r.next_shot,
            legacy_damage_through: 0,
            pd: Pd::from_rec(r.pd)?,
            held: Vec::new(),
            quiet: Vec::new(),
            unordered: Vec::new(),
            sole: Vec::new(),
            attack_points: Vec::new(),
            hidden: Vec::new(),
            ended: Vec::new(),
            landings: Vec::new(),
            crew_delay: Vec::new(),
            guard_fire: Vec::new(),
            special_fire: Vec::new(),
            beneficial_picks: Vec::new(),
            invalid: Vec::new(),
            first_waits: Vec::new(),
        })
    }

    /// The `HardpointShift` mounts' last nodes, as the snapshot stores them (a record of its own).
    pub(crate) fn shift_nodes_rec(&self) -> ShiftNodesRec {
        self.shift_nodes.iter().map(|(&mount, &node)| (mount, node)).collect()
    }

    /// Puts back [`Weapons::shift_nodes_rec`]; `None` (a corrupt record) when the rows do not
    /// ascend or name a mount whose unit is gone.
    pub(crate) fn restore_shift_nodes(&mut self, rows: ShiftNodesRec, units: &Entities) -> Option<()> {
        if !rows.windows(2).all(|w| w[0].0 < w[1].0) || rows.iter().any(|((id, _), _)| !units.contains(*id)) {
            return None;
        }
        self.shift_nodes = rows.into_iter().collect();
        Some(())
    }

    /// The shot banks, as the snapshot stores them (a record of its own).
    pub(crate) fn banks_rec(&self) -> BanksRec {
        self.banks.iter().map(|(&mount, &bank)| (mount, bank)).collect()
    }

    /// Puts back [`Weapons::banks_rec`]; `None` (a corrupt record) when the rows do not ascend or name a mount
    /// whose unit is gone.
    pub(crate) fn restore_banks(&mut self, rows: BanksRec, units: &Entities) -> Option<()> {
        if !rows.windows(2).all(|w| w[0].0 < w[1].0) || rows.iter().any(|((id, _), _)| !units.contains(*id)) {
            return None;
        }
        self.banks = rows.into_iter().collect();
        Some(())
    }

    pub(crate) fn cannon_progress_rec(&self) -> CannonProgressRec {
        self.cannon_cycles.iter().map(|(&mount, &progress)| (mount, progress)).collect()
    }

    pub(crate) fn restore_cannon_progress(&mut self, rows: CannonProgressRec, units: &Entities, db: Option<&ContentDb>) -> Option<()> {
        if !rows.windows(2).all(|w| w[0].0 < w[1].0) {
            return None;
        }
        for ((id, index), progress) in rows {
            let db = db?;
            let unit = db.unit(units.get(id)?.def)?;
            let weapon = db.weapon(unit.hardpoints.get(usize::from(index))?.weapon.key)?;
            if !progress.fits(db, weapon) {
                return None;
            }
            self.cannon_cycles.insert((id, index), progress);
        }
        Some(())
    }

    pub(crate) fn legacy_damage_through(&self) -> u32 {
        self.legacy_damage_through
    }

    pub(crate) fn restore_legacy_damage(&mut self, through: Option<u32>) -> Option<()> {
        let through = through.unwrap_or(self.next_shot);
        if through > self.next_shot {
            return None;
        }
        self.legacy_damage_through = self.shots.iter().filter(|s| s.id <= through).map(|s| s.id).max().unwrap_or(0);
        Some(())
    }

    /// The hit locations rolled at fire, as the snapshot stores them (a record of its own):
    /// the shots' by shot id, the beams' by their place in fire order.
    pub(crate) fn hit_locations_rec(&self) -> HitLocationsRec {
        (
            self.shots.iter().filter_map(|s| s.location.map(|at| (s.id, at.index()))).collect(),
            self.beams.iter().enumerate().filter_map(|(i, b)| b.location.map(|at| (i, at.index()))).collect(),
        )
    }

    /// The aim nodes of the shots that carry one, by shot id, as the snapshot stores them (a
    /// record of its own, after [`Weapons::hit_locations_rec`]).
    pub(crate) fn aim_nodes_rec(&self) -> Vec<(u32, u16)> {
        self.shots.iter().filter_map(|s| s.aim_node.map(|node| (s.id, node))).collect()
    }

    /// Puts back [`Weapons::aim_nodes_rec`] after the hit locations; `false` (a corrupt record)
    /// when the ids do not ascend or a row names a shot that is not in flight or carries no
    /// location. A node past the target's list aims at its centre.
    pub(crate) fn restore_aim_nodes(&mut self, rows: Vec<(u32, u16)>) -> bool {
        if rows.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return false;
        }
        for (id, node) in rows {
            let Some(shot) = self.shots.iter_mut().find(|s| s.id == id && s.location.is_some()) else { return false };
            shot.aim_node = Some(node);
        }
        true
    }

    /// Puts back [`Weapons::hit_locations_rec`]; `false` (a corrupt record) when a row names a
    /// shot or beam that is not there, a location past the hull, or rows are out of order.
    pub(crate) fn restore_hit_locations(&mut self, (shots, beams): HitLocationsRec) -> bool {
        if shots.windows(2).any(|pair| pair[0].0 >= pair[1].0) || beams.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return false;
        }
        for (id, at) in shots {
            let (Some(shot), Some(at)) = (self.shots.iter_mut().find(|s| s.id == id), AimLocation::from_index(at)) else { return false };
            shot.location = Some(at);
        }
        for (i, at) in beams {
            let (Some(beam), Some(at)) = (self.beams.get_mut(i), AimLocation::from_index(at)) else { return false };
            beam.location = Some(at);
        }
        true
    }

    /// The flights of the shots that have one, by shot id, as the snapshot stores them (its own record).
    pub(crate) fn flights_rec(&self) -> Vec<(u32, super::flight::Flight)> {
        self.shots.iter().filter_map(|s| s.flight.map(|f| (s.id, f))).collect()
    }

    pub(crate) fn flight_heading_y_rec(&self) -> Vec<(u32, Fixed)> {
        self.shots.iter().filter_map(|s| s.flight.filter(|f| f.heading_y != Fixed::ZERO).map(|f| (s.id, f.heading_y))).collect()
    }

    /// Puts back the flights a snapshot taken at `tick` held; `false` (a corrupt record) when the ids do not
    /// ascend, a row names a shot that is not in flight, a shot whose weapon does not fly this way (its switch is
    /// off, or it is not a torpedo with a `lifeSpan`), or a flight no live game could have made (see
    /// `flight::plausible`).
    pub(crate) fn set_flights(&mut self, db: Option<&ContentDb>, rows: Vec<(u32, super::flight::Flight)>, height: Vec<(u32, Fixed)>, tick: u64) -> bool {
        if rows.windows(2).any(|w| w[0].0 >= w[1].0)
            || height.windows(2).any(|w| w[0].0 >= w[1].0)
            || !height.is_empty() && !db.is_some_and(|d| super::flight::stock(d.profile()))
        {
            return false;
        }
        let mut height = height.into_iter().peekable();
        for (id, mut f) in rows {
            let Some(s) = self.shots.iter_mut().find(|s| s.id == id) else { return false };
            if let Some(&(which, y)) = height.peek() && which == id {
                if y == Fixed::ZERO { return false; }
                f.heading_y = y;
                height.next();
            }
            let life = db.and_then(|db| db.weapon(s.weapon).and_then(|w| super::flight::life_ticks(db.profile(), db.weapon_features(w), w)));
            if !life.is_some_and(|life| super::flight::plausible(&f, tick, life)) {
                return false;
            }
            s.flight = Some(f);
        }
        height.next().is_none()
    }

    /// A snapshot from before shots had a flight: each shot that would fly this way gets one, its heading toward
    /// its target and its life counted from `tick` (INTERIM: the launch is not known).
    pub(crate) fn adopt_flights(&mut self, db: &ContentDb, units: &Entities, tick: u64) {
        for s in &mut self.shots {
            let Some(w) = db.weapon(s.weapon) else { continue };
            s.flight = super::flight::adopt(db.profile(), db.weapon_features(w), w, s.pos, units.get(s.target), tick);
        }
    }

    /// The point-defence rows, as the snapshot stores them.
    #[cfg(test)]
    pub(crate) fn pd_rec(&self) -> PdRec {
        self.pd.to_rec()
    }

    /// Nothing to hash: the digest then equals the one from before weapons.
    pub(crate) fn is_empty(&self) -> bool {
        self.ammunition.is_empty() && self.attack.is_empty()
            && self.mounts.is_empty()
            && self.turret_angles.is_empty()
            && self.cannon_cycles.is_empty()
            && self.cannon_history.is_empty()
            && self.shift_nodes.is_empty()
            && self.banks.is_empty()
            && self.shots.is_empty()
            && self.beams.is_empty()
            && self.next_shot == 0
            && self.pd.is_empty()
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        self.ammunition.hash_into(h);
        if !self.turret_angles.is_empty() {
            h.str("native-turret-angles");
            h.u64(self.turret_angles.len() as u64);
            for (&(unit, slot), &[yaw, pitch]) in &self.turret_angles {
                h.u64(unit.0 as u64);
                h.u64(u64::from(slot));
                h.fixed(yaw);
                h.fixed(pitch);
            }
        }
        if !self.cannon_history.is_empty() {
            h.str("fleet-ops-cannon-target-history");
            h.u64(self.cannon_history.len() as u64);
            for (&(id, slot), targets) in &self.cannon_history {
                h.u64(u64::from(id.0));
                h.u64(u64::from(slot));
                h.u64(targets.len() as u64);
                for target in targets { h.u64(u64::from(target.0)); }
            }
        }
        h.u64(self.attack.len() as u64);
        for (id, t) in self.attack.iter() {
            h.u64(id.0 as u64);
            h.u64(t.0 as u64);
        }
        h.u64(self.mounts.len() as u64);
        for (id, ms) in self.mounts.iter() {
            h.u64(id.0 as u64);
            for m in ms {
                h.u64(m.ready);
            }
        }
        if !self.cannon_cycles.is_empty() {
            h.str("fleet_ops_cannon_cycles");
            h.u64(self.cannon_cycles.len() as u64);
            for (&(id, mount), cycle) in &self.cannon_cycles {
                h.u64(u64::from(id.0));
                h.u64(u64::from(mount));
                h.u64(u64::from(cycle.next));
                h.u64(u64::from(cycle.reset_at.is_some()));
                h.u64(cycle.reset_at.unwrap_or(0));
            }
        }
        if !self.shift_nodes.is_empty() {
            h.str("shift_nodes");
            h.u64(self.shift_nodes.len() as u64);
            for (&(id, mount), &(weapon, node)) in &self.shift_nodes {
                h.u64(u64::from(id.0));
                h.u64(u64::from(mount));
                h.u64(u64::from(weapon.0));
                h.u64(u64::from(node));
            }
        }
        if !self.banks.is_empty() {
            h.str("shot_banks");
            h.u64(self.banks.len() as u64);
            for (&(id, mount), bank) in &self.banks {
                h.u64(u64::from(id.0));
                h.u64(u64::from(mount));
                h.u64(u64::from(bank.target.0));
                h.u64(bank.not_before);
            }
        }
        h.u64(self.shots.len() as u64);
        for s in &self.shots {
            h.u64(s.id as u64);
            h.u64(s.shooter.0 as u64);
            h.u64(s.weapon.0 as u64);
            h.u64(s.target.0 as u64);
            for f in [s.pos.x, s.pos.y, s.pos.z, s.step, s.damage] {
                h.fixed(f);
            }
            // Only a flown shot, so the digest of a game without `ordnance_flight` is unchanged.
            if let Some(f) = s.flight {
                h.u64(FLIGHT_TAG);
                h.fixed(f.heading.0);
                h.fixed(f.heading.1);
                h.u64(f.ends);
                if f.heading_y != Fixed::ZERO {
                    h.str("ordnance_heading_y");
                    h.fixed(f.heading_y);
                }
            }
            // Only a shot that carries a location, so other games' digests are unchanged.
            if let Some(at) = s.location {
                h.str("hit-location");
                h.u64(u64::from(at.index()));
                if let Some(node) = s.aim_node {
                    h.str("aim-node");
                    h.u64(u64::from(node));
                }
            }
        }
        h.u64(self.next_shot as u64);
        if self.legacy_damage_through != 0 {
            h.str("launch_weapon_damage");
            h.u64(self.legacy_damage_through as u64);
        }
        if !self.pd.is_empty() {
            self.pd.hash_into(h);
        }
        // Only when a beam is in flight, so the digest of a game without
        // `beam_damage_at_end` is the one from before it.
        if !self.beams.is_empty() {
            h.u64(BEAMS_TAG);
            h.u64(self.beams.len() as u64);
            for b in &self.beams {
                h.u64(b.shooter.0 as u64);
                h.u64(b.weapon.0 as u64);
                h.u64(b.target.0 as u64);
                h.u64(b.ends);
                h.fixed(b.damage);
                h.fixed(b.range);
            }
            for (i, beam) in self.beams.iter().enumerate() {
                if let Some(aim) = beam.a1_aim {
                    h.str("armada-one-beam-aim");
                    h.u64(i as u64);
                    aim.hash_into(h);
                }
                if let Some(at) = beam.location {
                    h.str("hit-location");
                    h.u64(i as u64);
                    h.u64(u64::from(at.index()));
                }
            }
        }
    }
}
