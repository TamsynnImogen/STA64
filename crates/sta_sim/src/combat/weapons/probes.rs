//! Probe launchers, which fire by themselves at everything in reach.

use super::*;
use crate::avoid::object_centre;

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

/// Whether a unit's probe launchers fire by themselves.
pub(super) fn probe_launchers_fire(profile: Profile) -> bool {
    match profile {
        // Read from the executables and the hooks, static.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // No probe launchers.
        Profile::Sta1Classic => false,
        // Ours, not chosen.
        Profile::Native => false,
    }
}

/// Whether `w` is a probe launcher that fires on its timer; a special one waits for its order.
pub(super) fn fires_by_itself(w: &sta_content::WeaponDef) -> bool {
    w.probe.is_some() && w.a2_special.is_none()
}

impl Weapons {
    /// The probe launchers of `u` ([`probe_launchers_fire`]; [`crate::specials::probe`]): each ready one hits every craft
    /// and station in its reach but `u` itself, up to its `maxTargets` and past its `hitCondition` and `validTargets`, and puts a probe
    /// at `u` aimed at each; with none it fires one probe at a point its range away. A launcher is ready on its shot
    /// timer, as any weapon's; a unit that is dying, has its weapons off or is held fires none. The reach test is
    /// the engine's: the centre distance less both radii against the range squared (read from the executable,
    /// static; the Fleet Operations hooks leave the reach and the probe alone).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn fire_probes(&mut self, tick: u64, db: &ContentDb, units: &Entities, u: &Entity, def: &sta_content::UnitDef,
        teams: crate::relations::Diplomacy<'_>, specials: &mut Specials, rng: &mut Rng, events: &mut Vec<SimEvent>)
    {
        if u.flags.contains(UnitFlags::WEAPONS_OFF) || u.flags.contains(UnitFlags::DYING) || u.is_unfinished()
            || self.held.binary_search(&u.id).is_ok() || specials.stasis(u.id, tick)
        {
            return;
        }
        self.init_mounts(tick, db, u.id, def, rng);
        for (i, hp) in def.hardpoints.iter().enumerate() {
            let Some(w) = db.weapon(hp.weapon.key).filter(|w| fires_by_itself(w)) else { continue };
            let Some(probe) = w.probe else { continue };
            if self.mounts.get(u.id).is_some_and(|m| m[i].ready > tick) {
                continue;
            }
            let mut aims: Vec<_> = self.area_candidates(db, units, u, w, w.range, probe.hit_condition, teams, specials)
                .take(probe.max_targets as usize).map(|t| (t.pos, t.id)).collect();
            if aims.is_empty() {
                aims.push((random_point(u.pos, w.range, rng), EntityId::NONE));
            }
            for (goal, target) in aims {
                specials.launch_probe(db, tick, u.owner, w.key, u.pos, goal, target);
            }
            // One sound for the volley.
            events.push(SimEvent::WeaponFireSound { shooter: u.id, weapon: w.key });
            if let Some(m) = self.mounts.get_mut(u.id) {
                m[i].ready = tick.saturating_add(shot_reload(true, w, Fixed::ONE, rng));
            }
        }
    }

    /// Every craft and station but `u` itself that `u`'s non-special area launcher `w` may hit, ascending by id: past its
    /// `hitCondition` and `validTargets`, and in reach at `range`. The area cannon has the engine's own reach ([`probe_reach`]),
    /// the area missile the reach of every weapon. A station under construction is no craft to the engine's search (read
    /// from the executables, static).
    #[allow(clippy::too_many_arguments)]
    pub(in crate::combat) fn area_candidates<'a>(&'a self, db: &'a ContentDb, units: &'a Entities, u: &'a Entity,
        w: &'a sta_content::WeaponDef, range: Fixed, condition: u32, teams: crate::relations::Diplomacy<'a>, specials: &'a Specials) -> impl Iterator<Item = &'a Entity> + 'a
    {
        let radius = move |e: &Entity| db.unit(e.def).map_or(Fixed::ZERO, sta_content::UnitDef::class_radius);
        let from = object_centre(db, u);
        units.iter().filter(move |t| {
            if t.id == u.id || !matches!(t.kind, EntityKind::Craft | EntityKind::Station) || t.hull[0] <= Fixed::ZERO
                || t.flags.contains(UnitFlags::DYING) || t.is_unfinished()
            {
                return false;
            }
            let relation = teams.view(u.owner, t.owner);
            if super::hit_condition::hit_condition(db, w, condition, relation, t) == super::hit_condition::Condition::Skip
                || super::hit_condition::passes_over(db.profile(), w, condition, relation, specials.cloak_state(t.id), self.invalid_for(t.id, u.owner))
                || !super::hit_roll::valid_target(db, w, t)
            {
                return false;
            }
            if w.is_area_missile() {
                return in_fire_reach(db, u, t, range);
            }
            let at = object_centre(db, t);
            let (dx, dy, dz) = (at.x - from.x, at.y - from.y, at.z - from.z);
            dx.abs() <= range && dz.abs() <= range && probe_reach((dx, dy, dz), radius(t) + radius(u), range)
        })
    }
}

/// Where an area cannon shoots with nobody in reach: a point `range` away, in a direction drawn from the sim's RNG on
/// the ground plane (INTERIM: the original's draw is not traced).
pub(in crate::combat) fn random_point(from: Vec3, range: Fixed, rng: &mut Rng) -> Vec3 {
    let (x, z) = (draw(rng) * Fixed::from_int(2) - Fixed::ONE, draw(rng) * Fixed::from_int(2) - Fixed::ONE);
    let length = (x * x + z * z).sqrt();
    let (x, z) = if length > Fixed::ZERO { (x / length, z / length) } else { (Fixed::ONE, Fixed::ZERO) };
    Vec3 { x: from.x + x * range, y: from.y, z: from.z + z * range }
}
