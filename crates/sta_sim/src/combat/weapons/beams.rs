//! Beams in flight: which beams do their damage at the end of their life, and what breaks one.

use super::*;

/// A beam in flight is lost when its target is farther from its shooter than this many
/// times the weapon's range (`beam_damage_at_end`; a constant of the rule, not a data key).
/// Measured, repeated, with controls, on stock Armada II; also read from the executable,
/// static.
/// Public so the client's drawing breaks a beam at the same distance (one source).
pub const BEAM_BREAK_RANGE_FACTOR: i32 = 2;

/// The ordnance class of the regular beam, the one class the measurement of
/// `beam_damage_at_end` covers (a data key value, as in `sta_content::weapon::BEAM_CLASSES`).
pub(crate) const REGULAR_BEAM_CLASS: &str = "phaser";

/// The Fleet Operations hooks' own beam class, which keeps the engine's beam update (read from the hooks, static).
const HOOK_BEAM_CLASS: &str = "unibeam";

/// Regular phasers with a lifetime land at expiry in Armada I and under
/// `beam_damage_at_end`, and so do the hooks' own beams in their profiles. Beams with no lifetime and other beam classes hit on firing.
pub fn lands_at_end(profile: sta_content::Profile, features: &sta_content::Features, w: &sta_content::WeaponDef) -> bool {
    let rules = BeamRules::of(profile);
    (rules.regular_always_lands_at_its_end || features.beam_damage_at_end)
        && w.kind == WeaponKind::Beam && w.duration > 0
        && (w.class.0 == REGULAR_BEAM_CLASS || rules.hook_class_lands_as_the_regular && w.class.0 == HOOK_BEAM_CLASS)
}

/// Whether a beam in flight still holds on this tick, and between what: its shooter and its
/// target as they are now. `None`: the beam is lost and never applies its damage.
///
/// - The shooter or the target is gone, or the shooter has started to die (`dying_phase`,
///   #1100; a shooter that dies during the life: measured, repeated). A dying target still
///   takes the hit (measured, repeated). An effect object has no hull and counts as there until
///   its life ends; its beams end with it then, as any shooter's (read from the executables, static).
/// - The target is farther than [`BEAM_BREAK_RANGE_FACTOR`] times the weapon's range.
///   Both stock games check distance in three dimensions (read from the executables, static).
///   Armada I uses the current muzzle and selected target nodes if available.
/// - The target is phased (`Specials::phased`, the state in which `damage` applies no
///   hit): a target that phases during the beam's life and comes back before its end
///   takes nothing. The same for a unit ordnance passes through (`Specials::passes_ordnance`).
///
/// Deliberately not tested, the beam still lands (measured, once each): the shooter's
/// weapons switched off since, a move order to it, the start of its cloak; the target
/// cloaking (a phase cloak is the case above) or changing side. INTERIM, not staged: a
/// new attack target for the shooter, an upgrade or a difficulty factor that completes
/// during the life, a target replaced by an upgrade (STA64 follows the replacement).
/// Armada II cancels a beam when a hiding nebula screens the target or a planet
/// overlaps the beam segment.
pub(super) fn beam_holds<'a>(db: &ContentDb, units: &'a Entities, specials: &Specials, b: &Beam) -> Option<(&'a Entity, &'a Entity)> {
    let alive = |id: EntityId| units.get(id).filter(|u| u.hull[1] > Fixed::ZERO);
    let s = units.get(b.shooter).filter(|s| !s.flags.contains(UnitFlags::DYING) && (s.hull[1] > Fixed::ZERO
        || db.unit(s.def).is_some_and(|def| super::a1_area_cannon::is_area_hazard(db, def)
            || super::effect_objects::is_effect_object(db.profile(), def))))?;
    let t = alive(b.target)?;
    let (start, end) = b.endpoints(s, t);
    // Both games and the FO engines (stock beam routine; read from the executable and the
    // hook, static) measure the break in 3D.
    let distance = if BeamRules::of(db.profile()).breaks_by_distance_in_space {
        super::ordnance_motion::length(super::ordnance_motion::difference(end, start))
    } else {
        flat(start, end).1
    };
    (distance <= b.range * Fixed::from_int(BEAM_BREAK_RANGE_FACTOR) && !specials.phased(db, t) && !specials.passes_ordnance(t.id)).then_some((s, t))
}

/// A beam in flight under `beam_damage_at_end`: fired, its damage not yet applied.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Beam {
    pub(in crate::combat) shooter: EntityId,
    pub(in crate::combat) weapon: ContentKey,
    pub(in crate::combat) target: EntityId,
    /// The tick the beam's life ends and its hit is sent: the fire tick plus `duration`
    /// (measured, repeated, no spread; a beam with no `duration` hits on the fire tick and
    /// is never kept).
    pub(in crate::combat) ends: u64,
    /// Armada I rolls the base damage at launch. There and in the Armada II family the team's
    /// upgrade applies at impact and is not in here.
    pub(in crate::combat) damage: Fixed,
    /// The weapon's range. INTERIM: as it was at fire (when it is read is not settled).
    pub(in crate::combat) range: Fixed,
    /// The extra snapshot record preserves geometry without changing the legacy row.
    #[serde(skip)]
    pub(in crate::combat) a1_aim: Option<super::a1_beam::BeamAim>,
    /// As [`Shot::location`].
    #[serde(skip)]
    pub(in crate::combat) location: Option<AimLocation>,
}

impl Beam {
    pub(super) fn endpoints(&self, shooter: &Entity, target: &Entity) -> (Vec3, Vec3) {
        self.a1_aim.map_or((shooter.pos, target.pos), |aim| aim.endpoints(shooter, target))
    }
}

impl Weapons {
    /// SIM-74: the reload multipliers for the next step, `(unit, factor)` (sorted here).
    /// The beams in flight, as the snapshot stores them (its own record, after [`WeaponsRec`]).
    pub(crate) fn beams_rec(&self) -> Vec<Beam> {
        self.beams.clone()
    }

    pub(crate) fn launch_cleansing_beam(&mut self, shooter: EntityId, target: EntityId, weapon: &WeaponDef, tick: u64) {
        self.beams.push(Beam {
            shooter, weapon: weapon.key, target,
            ends: tick.saturating_add(weapon.duration.max(1)),
            damage: weapon.damage,
            range: weapon.range,
            a1_aim: None,
            location: None,
        });
    }

    /// Puts back the beams a snapshot held; `false` (a corrupt record) when one names a
    /// weapon `db` does not have. The order is the order they fired in (weapons differ in
    /// `duration`, so end ticks need not ascend). A beam that names a unit that does not
    /// exist is accepted, unlike such a row in other records: a unit destroyed after the
    /// weapons step is removed in the same tick, so a snapshot taken at the end of that
    /// tick holds its beams until the next step drops them.
    pub(crate) fn set_beams(&mut self, db: Option<&ContentDb>, beams: Vec<Beam>) -> bool {
        if db.is_some_and(|db| beams.iter().any(|b| db.weapon(b.weapon).is_none())) {
            return false;
        }
        self.beams = beams;
        true
    }

    pub(crate) fn beam_aims(&self) -> Vec<(usize, super::a1_beam::BeamAim)> {
        self.beams.iter().enumerate().filter_map(|(index, beam)| beam.a1_aim.map(|aim| (index, aim))).collect()
    }

    pub(crate) fn restore_beam_aims(&mut self, db: Option<&ContentDb>, aims: Vec<(usize, super::a1_beam::BeamAim)>) -> bool {
        if aims.is_empty() {
            return true;
        }
        let Some(db) = db.filter(|db| BeamRules::of(db.profile()).rolled_at_its_start) else { return false };
        if aims.windows(2).any(|pair| pair[0].0 >= pair[1].0) || aims.iter().any(|&(i, aim)| {
            !aim.valid() || self.beams.get(i).and_then(|b| db.weapon(b.weapon))
                .is_none_or(|w| !lands_at_end(db.profile(), db.weapon_features(w), w))
        }) {
            return false;
        }
        for (i, aim) in aims {
            self.beams[i].a1_aim = Some(aim);
        }
        true
    }

    /// Beams in flight.
    pub fn beams_in_flight(&self) -> usize {
        self.beams.len()
    }

    /// The beams in flight as the view shows them, sorted (derived, not state).
    pub(crate) fn beam_rows(&self) -> Vec<crate::view::BeamRow> {
        let mut rows: Vec<_> = self.beams.iter().map(|b| crate::view::BeamRow {
            shooter: b.shooter,
            weapon: b.weapon,
            target: b.target,
            ends: b.ends,
            attachment: b.a1_aim.map(|aim| aim.attachment),
        }).collect();
        rows.sort_by_key(|r| (r.shooter, r.weapon, r.target, r.ends));
        rows
    }
}
