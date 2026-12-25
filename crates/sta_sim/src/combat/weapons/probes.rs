//! Probe launchers, which fire by themselves at everything in reach.

use super::*;

/// The probe launcher's reach test ([`Weapons::fire_probes`]): the centre distance `d` less both radii
/// against the range squared, as the engine compares them (read from the executable, static). Worked in
/// 128-bit integers, so no distance or range overflows.
fn probe_reach(d: (Fixed, Fixed, Fixed), radii: Fixed, range: Fixed) -> bool {
    // In 1/65536 of a unit: a square is in 2^-32 units.
    let b = |v: Fixed| i128::from(v.to_bits() >> 16);
    let distance_sq = b(d.0).pow(2) + b(d.1).pow(2) + b(d.2).pow(2);
    // `range^2 + radii`, in 2^-16 units: the distance may not pass it.
    let bound = b(range).pow(2) / 65_536 + b(radii);
    // A bound past 2^44 units is beyond any distance on a map, and its square would not fit.
    bound >= 0 && (bound >= 1 << 60 || distance_sq <= bound * bound)
}

impl Weapons {
    /// The probe launchers of `u` (Armada II family; [`crate::specials::probe`]): each ready one hits every craft
    /// and station in its reach but `u` itself, up to its `maxTargets` and past its `hitCondition` and `validTargets`, and puts a probe
    /// at `u` aimed at each; with none it fires one probe at a point its range away. A launcher is ready on its shot
    /// timer, as any weapon's; a unit that is dying, has its weapons off or is held fires none. The reach test is
    /// the engine's: the centre distance less both radii against the range squared (read from the executable,
    /// static; the Fleet Operations hooks leave the reach and the probe alone).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn fire_probes(&mut self, tick: u64, db: &ContentDb, units: &Entities, u: &Entity, def: &sta_content::UnitDef,
        teams: crate::relations::Diplomacy<'_>, specials: &mut Specials, rng: &mut Rng)
    {
        if u.flags.contains(UnitFlags::WEAPONS_OFF) || u.flags.contains(UnitFlags::DYING) || u.is_unfinished()
            || self.held.binary_search(&u.id).is_ok() || specials.stasis(u.id, tick)
        {
            return;
        }
        self.init_mounts(tick, db, u.id, def, rng);
        for (i, hp) in def.hardpoints.iter().enumerate() {
            let Some(w) = db.weapon(hp.weapon.key) else { continue };
            let Some(probe) = w.probe else { continue };
            if self.mounts.get(u.id).is_some_and(|m| m[i].ready > tick) {
                continue;
            }
            let mut aims = Vec::new();
            for t in units.iter() {
                if aims.len() as u32 >= probe.max_targets {
                    break;
                }
                if t.id == u.id || !matches!(t.kind, EntityKind::Craft | EntityKind::Station) || t.hull[0] <= Fixed::ZERO
                    || t.flags.contains(UnitFlags::DYING)
                {
                    continue;
                }
                let relation = teams.view(u.owner, t.owner);
                if super::hit_condition::hit_condition(db, w, probe.hit_condition, relation, t) == super::hit_condition::Condition::Skip
                    || super::hit_condition::passes_over(db.profile(), w, probe.hit_condition, relation, specials.cloak_state(t.id), self.invalid_for(t.id, u.owner))
                    || !super::hit_roll::valid_target(db, w, t)
                {
                    continue;
                }
                let radius = |e: &Entity| db.unit(e.def).map_or(Fixed::ZERO, |d| d.radius);
                let (dx, dy, dz) = (t.pos.x - u.pos.x, t.pos.y - u.pos.y, t.pos.z - u.pos.z);
                if dx.abs() > w.range || dz.abs() > w.range {
                    continue;
                }
                if probe_reach((dx, dy, dz), radius(t) + radius(u), w.range) {
                    aims.push((t.pos, t.id));
                }
            }
            if aims.is_empty() {
                // A point the launcher's range away, in a direction drawn from the sim's RNG on the ground plane
                // (INTERIM: the original's draw is not traced).
                let (x, z) = (draw(rng) * Fixed::from_int(2) - Fixed::ONE, draw(rng) * Fixed::from_int(2) - Fixed::ONE);
                let length = (x * x + z * z).sqrt();
                let (x, z) = if length > Fixed::ZERO { (x / length, z / length) } else { (Fixed::ONE, Fixed::ZERO) };
                aims.push((Vec3 { x: u.pos.x + x * w.range, y: u.pos.y, z: u.pos.z + z * w.range }, EntityId::NONE));
            }
            for (goal, target) in aims {
                specials.launch_probe(db, tick, u.owner, w.key, u.pos, goal, target);
            }
            if let Some(m) = self.mounts.get_mut(u.id) {
                m[i].ready = tick.saturating_add(shot_reload(true, w, Fixed::ONE, rng));
            }
        }
    }
}
