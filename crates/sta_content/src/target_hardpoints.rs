//! Hardpoint-aimed hits: the `*TargetHardpoints` list each hit location aims at, per
//! profile, and the hardpoints of weapons a unit gains in play (`extraWeaponHardpoints`).
//!
//! Rules, read from the executable (static) of Armada I, stock Armada II and both Fleet
//! Operations hook builds:
//!
//! - **Aim.** A shot whose hit is rolled to a location ends at the node of that location's
//!   list nearest the shooter's firing node (with no shooter, nearest the target's centre);
//!   the first listed node wins ties. A name the model lacks is dropped; an empty list aims
//!   at the model root.
//! - **Systems.** `enginesTargetHardpoints`, `weaponsTargetHardpoints`,
//!   `shieldGeneratorTargetHardpoints`, `lifeSupportTargetHardpoints` and
//!   `sensorsTargetHardpoints` are the lists of hits on that system in every profile.
//! - **`hullTargetHardpoints`, `criticalTargetHardpoints`.** Armada I and stock Armada II
//!   read both and never use them: ignored on purpose (no effect in those games). Their hull
//!   and critical (Armada I) or crew and hull (Armada II) hits aim at the root. The Fleet
//!   Operations hook (FO 3.x, FO 4 and Roots) fills the crew location's list from
//!   `hullTargetHardpoints` and the hull location's from `criticalTargetHardpoints`, and
//!   drops unknown names without a warning. The native profile takes the Fleet Operations
//!   meaning (STA64's choice: the meaning the Fleet Operations modding guide documents).
//! - **`extraWeaponHardpoints`.** Read only by the Fleet Operations hook. A weapon a unit
//!   gains in play fires from the key's list when it names nodes, else from the hardpoint
//!   list of the unit's first weapon slot, which is the stock rule for every such weapon.
//!   Armada I and stock Armada II do not read the key (ignored on purpose). INTERIM: with the
//!   key absent FO 3.x's hook takes no valid list, and what it then does is not measured; the
//!   stock fallback stands in.
//!
//! INTERIM for Fo4 (Roots): Roots runs its own patched engine executable; the Roots rules
//! above come from its hook on the stock routines, and the Roots engine's own hardpoint
//! routines are not yet compared.

use sta_core::Vec3;

use crate::def::{UnitDef, UnitStatsDef};
use crate::Profile;

/// An Armada II family hit location, in the engine's roll order of
/// [`UnitDef::system_hit_points`] slots, then crew, then hull.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AimLocation {
    /// A system slot of [`UnitDef::system_hit_points`] (engines, weapons, shield generator,
    /// life support, sensors).
    System(usize),
    Crew,
    Hull,
}

/// Whether `hullTargetHardpoints` and `criticalTargetHardpoints` aim anything in `profile`.
pub fn hull_keys_aim(profile: Profile) -> bool {
    matches!(profile, Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Native)
}

/// Whether `profile` reads `extraWeaponHardpoints`.
pub fn reads_extra_weapon_hardpoints(profile: Profile) -> bool {
    matches!(profile, Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Native)
}

/// The node names a hit rolled to `location` aims at, as written (an empty slice aims at the root).
pub fn aim_names(stats: &UnitStatsDef, profile: Profile, location: AimLocation) -> &[String] {
    match location {
        AimLocation::System(n) => stats.system_target_hardpoints.get(n).map_or(&[], Vec::as_slice),
        AimLocation::Crew if hull_keys_aim(profile) => &stats.hull_target_hardpoints,
        AimLocation::Hull if hull_keys_aim(profile) => &stats.critical_target_hardpoints,
        AimLocation::Crew | AimLocation::Hull => &[],
    }
}

/// The node names a weapon `def` gains in play fires from: the `extraWeaponHardpoints` list
/// where the profile reads it and it names something, else the first weapon slot's node.
/// Empty: the unit has neither (the unit's centre).
pub fn extra_weapon_nodes(def: &UnitDef, profile: Profile) -> Vec<&str> {
    let listed: Vec<&str> = def.stats.extra_weapon_hardpoints.iter().map(String::as_str).filter(|n| !n.is_empty()).collect();
    if reads_extra_weapon_hardpoints(profile) && !listed.is_empty() {
        return listed;
    }
    def.hardpoints.first().map(|hp| vec![hp.node.as_str()]).unwrap_or_default()
}

/// The node a weapon at mount `slot` of `def` fires from: its own hardpoint's node, or for a
/// slot past the authored ones (a weapon gained in play) the first of [`extra_weapon_nodes`].
pub fn weapon_node(def: &UnitDef, profile: Profile, slot: usize) -> Option<&str> {
    match def.hardpoints.get(slot) {
        Some(hp) => Some(hp.node.as_str()),
        None => extra_weapon_nodes(def, profile).first().copied(),
    }
}

/// Per hit location, the scaled model offset of the aim node nearest the model origin (zero:
/// the root). What a mine steers to: it has no shooter, so it measures from the target's centre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LocationAims {
    pub systems: [Vec3; 5],
    pub crew: Vec3,
    pub hull: Vec3,
}

impl LocationAims {
    pub fn at(&self, location: AimLocation) -> Vec3 {
        match location {
            AimLocation::System(n) => self.systems.get(n).copied().unwrap_or(Vec3::ZERO),
            AimLocation::Crew => self.crew,
            AimLocation::Hull => self.hull,
        }
    }

    /// The offsets in roll order (five systems, crew, hull), for digests.
    pub fn all(&self) -> [Vec3; 7] {
        let [a, b, c, d, e] = self.systems;
        [a, b, c, d, e, self.crew, self.hull]
    }
}

/// The location a hit lands on by the unit's `*HitPercent` weights alone, for `roll` in 0 to
/// 100: the engine's roll order (engines, life support, weapons, shield generator, sensors,
/// crew, else hull), a system with no hit points and crew on a unit without crew weighing
/// nothing, the rest scaled to 100. INTERIM for the renderer, which has no rolled location of
/// the sim's hit to draw a beam to (the original rolls when the shot is made and aims there).
pub fn location_by_weights(def: &UnitDef, roll: f64) -> AimLocation {
    const ROLL_ORDER: [usize; 5] = [0, 3, 1, 2, 4];
    let k = &def.casualty;
    let mut w = [0.0f64; 6];
    let mut total = 0.0;
    #[allow(clippy::needless_range_loop)] // `n` also indexes the definition
    for n in 0..5 {
        let p = f64::from(k.system_hit_percent[n].to_f32()).max(0.0);
        total += p;
        if def.system_hit_points[n] > sta_core::Fixed::ZERO {
            w[n] = p;
        }
    }
    let crew = f64::from(k.crew_hit_percent.to_f32()).max(0.0);
    total += crew;
    if def.maximum_crew.unwrap_or(def.crew) > sta_core::Fixed::ZERO {
        w[5] = crew;
    }
    let hull = k.hull_hit_percent.map_or((100.0 - total).max(0.0), |h| f64::from(h.to_f32()).max(0.0));
    let live: f64 = w.iter().sum();
    if live <= 0.0 {
        return AimLocation::Hull;
    }
    let scale = 100.0 / (live + hull);
    let mut cum = 0.0;
    for n in ROLL_ORDER {
        cum += w[n] * scale;
        if roll < cum {
            return AimLocation::System(n);
        }
    }
    cum += w[5] * scale;
    if roll < cum { AimLocation::Crew } else { AimLocation::Hull }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::def::Hardpoint;
    use crate::DefRef;
    use sta_core::Fixed;

    fn unit() -> UnitDef {
        let mut def = UnitDef::new("u", "cruiser");
        def.stats.hull_target_hardpoints = vec!["crew_node".into()];
        def.stats.critical_target_hardpoints = vec!["hull_node".into()];
        def.stats.system_target_hardpoints[0] = vec!["engine_node".into()];
        def
    }

    #[test]
    fn system_lists_aim_their_hits_in_every_profile() {
        let def = unit();
        for profile in Profile::ALL {
            assert_eq!(aim_names(&def.stats, profile, AimLocation::System(0)), ["engine_node"], "{profile:?}");
            assert!(aim_names(&def.stats, profile, AimLocation::System(1)).is_empty());
        }
    }

    #[test]
    fn hull_and_critical_keys_have_no_effect_in_armada_one_and_stock_armada_two() {
        let def = unit();
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
            assert!(aim_names(&def.stats, profile, AimLocation::Crew).is_empty(), "{profile:?}");
            assert!(aim_names(&def.stats, profile, AimLocation::Hull).is_empty(), "{profile:?}");
        }
    }

    #[test]
    fn fleet_operations_aims_crew_hits_at_the_hull_key_and_hull_hits_at_the_critical_key() {
        let def = unit();
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(aim_names(&def.stats, profile, AimLocation::Crew), ["crew_node"], "{profile:?}");
            assert_eq!(aim_names(&def.stats, profile, AimLocation::Hull), ["hull_node"], "{profile:?}");
        }
    }

    fn armed() -> UnitDef {
        let mut def = unit();
        def.hardpoints = vec![
            Hardpoint { weapon: DefRef::new("w1"), node: "slot_one".into(), arc: None },
            Hardpoint { weapon: DefRef::new("w2"), node: "slot_two".into(), arc: None },
        ];
        def
    }

    #[test]
    fn a_weapon_gained_in_play_fires_from_the_first_weapon_slot_without_the_key() {
        let def = armed();
        for profile in Profile::ALL {
            assert_eq!(weapon_node(&def, profile, 1), Some("slot_two"), "an authored slot keeps its own node");
            assert_eq!(weapon_node(&def, profile, 2), Some("slot_one"), "{profile:?}");
        }
        assert_eq!(weapon_node(&UnitDef::new("bare", "cruiser"), Profile::Fo4, 0), None, "no weapon slot: the centre");
    }

    #[test]
    fn extra_weapon_hardpoints_is_read_by_fleet_operations_only() {
        let mut def = armed();
        def.stats.extra_weapon_hardpoints = vec!["root".into(), "spare".into()];
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(extra_weapon_nodes(&def, profile), ["root", "spare"], "{profile:?}");
            assert_eq!(weapon_node(&def, profile, 2), Some("root"), "{profile:?}");
        }
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
            assert_eq!(weapon_node(&def, profile, 2), Some("slot_one"), "ignored on purpose in {profile:?}");
        }
    }

    #[test]
    fn the_weights_roll_in_the_engines_order_and_skip_systems_without_hit_points() {
        let mut def = unit();
        def.casualty.system_hit_percent = [20, 10, 10, 10, 10].map(Fixed::from_int);
        def.casualty.crew_hit_percent = Fixed::from_int(10);
        def.crew = Fixed::from_int(100);
        def.system_hit_points = [Fixed::from_int(50); 5];
        assert_eq!(location_by_weights(&def, 19.9), AimLocation::System(0));
        assert_eq!(location_by_weights(&def, 25.0), AimLocation::System(3), "life support rolls second");
        assert_eq!(location_by_weights(&def, 65.0), AimLocation::Crew);
        assert_eq!(location_by_weights(&def, 75.0), AimLocation::Hull);
        def.system_hit_points[0] = Fixed::ZERO;
        assert_eq!(location_by_weights(&def, 5.0), AimLocation::System(3), "engines without hit points are no target");
        assert_eq!(location_by_weights(&UnitDef::new("plain", "cruiser"), 5.0), AimLocation::Hull);
    }
}
