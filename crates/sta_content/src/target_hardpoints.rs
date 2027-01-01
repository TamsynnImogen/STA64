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
//!   gains in play fires from the key's whole list when it names nodes, else from the whole
//!   hardpoint list of the unit's first weapon slot, which is the stock rule for every such
//!   weapon.
//!   Armada I and stock Armada II do not read the key (ignored on purpose). INTERIM: with the
//!   key absent FO 3.x's hook hands the weapon no valid list (read from the hook, static; what
//!   the game then does is not measured): the gained weapon takes an empty list and never
//!   fires, the one rule below.
//!
//! - **Firing node (Armada I).** The listed node nearest the target's centre among those within
//!   the weapon's range of it, measured from each node in space; no planet is asked. The reach
//!   is not tested from the unit's centre at all. An empty list never fires, as in the Armada II
//!   family (read from the executable, static; `sta_sim::combat::fire_node`).
//! - **Firing node (Armada II family).** Each shot leaves from one node of the weapon's list:
//!   of the names the model has, the nodes whose line to the target's centre no planet blocks,
//!   the one nearest the target's centre, the first listed winning ties. Reach and arc are
//!   tested once for the weapon, from the unit's centre. A weapon with no such node does not
//!   fire: an absent or empty `weaponHardpoints#` and a list of names the model lacks give an
//!   empty list (no fallback to the model root), so that weapon never fires (read from the
//!   executable, static). That node is the shot's launch point and the shooter's firing node
//!   for the aim and the facing blend (`sta_sim::combat::fire_node`).
//! - **When the location is rolled (Armada II family).** When the shot is made, not when it
//!   lands: the location and the aim node are chosen at fire, the shot flies to that node and
//!   the hit is applied there.
//! - **Facing blend (Armada II family).** With `cfgFACING_WEIGHT` above 0 and a shooting
//!   craft, that share of each location's weight comes from how near the shooter's firing node
//!   is to the location's aim nodes (`cfgFACING_CONSTANT` the falloff); the rest from the
//!   `*HitPercent` keys. Only the five system lists and the hull location's list take part;
//!   the crew location's list never does (an engine bug every Armada II family game keeps).
//!   Armada I has no blend. The roll itself is in the simulation (`casualty` in `sta_sim`).
//!
//! Roots runs its own patched engine executable; every routine on this path is unchanged in
//! it (compared byte for byte, static), so its rules are the hook's on the stock routines.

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

impl AimLocation {
    /// The location's index in [`LocationAims::all`] order (five systems, crew, hull).
    pub fn index(self) -> u8 {
        match self {
            Self::System(n) => n.min(4) as u8,
            Self::Crew => 5,
            Self::Hull => 6,
        }
    }

    /// The location of [`AimLocation::index`]; `None` past the hull.
    pub fn from_index(index: u8) -> Option<Self> {
        match index {
            0..=4 => Some(Self::System(usize::from(index))),
            5 => Some(Self::Crew),
            6 => Some(Self::Hull),
            _ => None,
        }
    }
}

/// A unit's resolved nodes, in scaled model space: the firing nodes of each weapon mount and, in
/// the Armada II family, per hit location the aim nodes of its list (names the model lacks
/// dropped, `root` the origin). Filled when the content is loaded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HitHardpoints {
    /// Per authored weapon mount, its firing nodes in list order (every name of its
    /// `weaponHardpoints#` list the model has); a mount with none is left out (it never fires).
    pub origins: Vec<(usize, Vec<Vec3>)>,
    /// The firing nodes of a weapon the unit gains in play ([`extra_weapon_nodes`], the names
    /// the model has, in list order).
    pub extra_origins: Vec<Vec3>,
    /// Per location in [`LocationAims::all`] order, the aim nodes in list order.
    pub locations: [Vec<Vec3>; 7],
    /// The lists were resolved against the unit's model. Without a model (a test definition, a
    /// missing file) a weapon fires from the unit's centre.
    pub resolved: bool,
}

impl HitHardpoints {
    /// The firing nodes of mount `slot` (a slot past `authored` is a weapon gained in play);
    /// empty when it has none (with [`Self::resolved`] it never fires, else it fires from the
    /// unit's centre).
    pub fn firing_nodes(&self, slot: usize, authored: usize) -> &[Vec3] {
        if slot >= authored {
            return &self.extra_origins;
        }
        self.origins.binary_search_by_key(&slot, |(mount, _)| *mount).map_or(&[], |i| self.origins[i].1.as_slice())
    }

    /// The aim nodes of `location` (empty: the model root).
    pub fn aims(&self, location: AimLocation) -> &[Vec3] {
        &self.locations[usize::from(location.index())]
    }

    pub fn is_empty(&self) -> bool {
        !self.resolved && self.origins.is_empty() && self.extra_origins.is_empty() && self.locations.iter().all(Vec::is_empty)
    }
}

/// Whether the weapons of `profile` fire from the nodes their `weaponHardpoints#` lists name and
/// from nothing else: without one the model has, they never fire.
pub fn fires_from_listed_nodes(profile: Profile) -> bool {
    match profile {
        // Read from the executables, static.
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Ours: a slot without names falls back to the model root.
        Profile::Native => false,
    }
}

/// The node an attachment point named `name` is in a model with several nodes of that name: a
/// weapon, build, dock, repair or aim point.
pub fn attachment_node(sod: &a2fmt::sod::Sod, name: &str, profile: Profile) -> Option<usize> {
    if last_of_a_name(profile) { sod.find_last(name) } else { sod.find(name) }
}

/// Whether, of several nodes of one name in a model, the last in the file is the attachment
/// point (else the first). The rules and what is drawn at a point both follow it.
pub fn last_of_a_name(profile: Profile) -> bool {
    match profile {
        // The games search a model's nodes newest first (read from the executables, static).
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Ours: the first.
        Profile::Native => false,
    }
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

/// The node names a weapon `def` gains in play fires from: the whole `extraWeaponHardpoints`
/// list where the profile reads it and it names something, else the whole hardpoint list of
/// the unit's first weapon slot (the stock rule; the Fleet Operations hooks pass every listed
/// name, read from the hooks, static). Empty: the unit has neither, or FO 3.x without the key
/// (INTERIM, see the module notes).
pub fn extra_weapon_nodes(def: &UnitDef, profile: Profile) -> Vec<&str> {
    let listed: Vec<&str> = def.stats.extra_weapon_hardpoints.iter().map(String::as_str).filter(|n| !n.is_empty()).collect();
    if reads_extra_weapon_hardpoints(profile) && !listed.is_empty() {
        return listed;
    }
    if profile == Profile::Fo3 {
        return Vec::new();
    }
    if def.hardpoints.is_empty() { Vec::new() } else { mount_nodes(def, 0) }
}

/// The node names of authored mount `slot`, in list order: the whole `weaponHardpoints#`
/// list, or its one node. Empty past the authored mounts, and in the original games for a
/// slot without names (`UnitDef::mount_nodes` keeps its empty list).
fn mount_nodes(def: &UnitDef, slot: usize) -> Vec<&str> {
    let listed = def.mount_nodes.iter().find(|(index, _)| *index as usize == slot).map(|(_, names)| names);
    match (listed, def.hardpoints.get(slot)) {
        (Some(names), _) => names.iter().map(String::as_str).collect(),
        (_, Some(hp)) => vec![hp.node.as_str()],
        (_, None) => Vec::new(),
    }
}

/// Every node a weapon at mount `slot` of `def` may fire from, in list order: its own
/// hardpoint list, or for a slot past the authored ones (a weapon gained in play)
/// [`extra_weapon_nodes`]. The original fires each shot from one of them (see the module
/// notes).
pub fn weapon_nodes(def: &UnitDef, profile: Profile, slot: usize) -> Vec<&str> {
    if slot < def.hardpoints.len() { mount_nodes(def, slot) } else { extra_weapon_nodes(def, profile) }
}

/// The node a weapon at mount `slot` of `def` is drawn firing from: the first of
/// [`weapon_nodes`].
pub fn weapon_node(def: &UnitDef, profile: Profile, slot: usize) -> Option<&str> {
    weapon_nodes(def, profile, slot).first().copied()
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
/// nothing, the rest scaled to 100. The renderer's fallback for a shot the simulation rolled
/// no location for (a profile or target without the casualty model): Armada II family shots
/// at craft carry the simulation's roll, made when the shot is fired.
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
            // INTERIM (FO 3.x): its hook hands a gained weapon no list without the key.
            let gained = if profile == Profile::Fo3 { None } else { Some("slot_one") };
            assert_eq!(weapon_node(&def, profile, 2), gained, "{profile:?}");
        }
        assert_eq!(weapon_node(&UnitDef::new("bare", "cruiser"), Profile::Fo4, 0), None, "no weapon slot: the centre");
    }

    #[test]
    fn a_multi_node_slot_keeps_its_whole_list_for_its_own_and_gained_weapons() {
        let mut def = armed();
        def.mount_nodes = vec![(0, vec!["slot_one".into(), "slot_one_b".into()])];
        for profile in Profile::ALL {
            assert_eq!(weapon_nodes(&def, profile, 0), ["slot_one", "slot_one_b"], "{profile:?}");
            assert_eq!(weapon_nodes(&def, profile, 1), ["slot_two"], "{profile:?}");
            let gained: &[&str] = if profile == Profile::Fo3 { &[] } else { &["slot_one", "slot_one_b"] };
            assert_eq!(weapon_nodes(&def, profile, 2), gained, "{profile:?}: the first slot's whole list");
        }
    }

    #[test]
    fn an_armada_two_family_slot_without_names_has_no_node() {
        let mut def = armed();
        def.mount_nodes = vec![(1, Vec::new())];
        assert!(weapon_nodes(&def, Profile::Fo4, 1).is_empty(), "no fallback to the slot's node or the root");
        assert_eq!(weapon_nodes(&def, Profile::Fo4, 0), ["slot_one"]);
    }

    #[test]
    fn extra_weapon_hardpoints_is_read_by_fleet_operations_only() {
        let mut def = armed();
        def.stats.extra_weapon_hardpoints = vec!["root".into(), "spare".into()];
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(extra_weapon_nodes(&def, profile), ["root", "spare"], "{profile:?}");
            assert_eq!(weapon_node(&def, profile, 2), Some("root"), "{profile:?}");
            assert_eq!(weapon_nodes(&def, profile, 2), ["root", "spare"], "{profile:?}: every listed name");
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
