//! What differs between the games when a craft gets its weapons, when a script writes its energy, and what a craft
//! asks before it switches a special on.

use sta_content::{ContentDb, Profile};

/// What the ring of an explosion does with a craft it reaches.
pub(crate) struct RingHits {
    /// An artillery round's ring names its shooter, so the craft hit registers an attack.
    pub artillery_names_shooter: bool,
    /// So does the ring of a self-destruct, a latinum load or a mine array.
    pub others_name_exploder: bool,
    /// It passes a phase-cloaked craft over: neither hurt nor told of the hit.
    pub skips_phased: bool,
}

pub(crate) fn ring_hits(profile: Profile) -> RingHits {
    match profile {
        // Read from the executables, static; the hooks leave the ring alone.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {
            RingHits { artillery_names_shooter: true, others_name_exploder: false, skips_phased: true }
        }
        // Read from the executable, static: a ring registers only when something gave it a team. That the artillery
        // round is what does is inferred from the likeness to Armada II's code.
        Profile::Sta1Classic => RingHits { artillery_names_shooter: true, others_name_exploder: false, skips_phased: true },
        // Ours: as the originals.
        Profile::Native => RingHits { artillery_names_shooter: true, others_name_exploder: false, skips_phased: true },
    }
}

/// A repulsion field that reaches a station does its ordnance damage there. It never pushes or holds one.
pub(crate) fn repulsion_field_damages_stations(profile: Profile) -> bool {
    match profile {
        // Its hit is over at once on a station: read from the executable, static; the hooks leave it alone.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false,
        // Not read; STA64's rule for every other weapon.
        Profile::Sta1Classic => true,
        // Ours: as every other weapon.
        Profile::Native => true,
    }
}

/// How a craft without engines loses the speed a repulsion wave or field gave it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Coasting {
    /// The same amount every second.
    FixedAmount,
    /// A share of what it has.
    Share,
}

pub(crate) fn coasting(profile: Profile) -> Coasting {
    match profile {
        // Both read from the executables, static; the hooks leave it alone.
        Profile::Sta1Classic => Coasting::FixedAmount,
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Coasting::Share,
        // Ours: as Armada II.
        Profile::Native => Coasting::Share,
    }
}

/// Whether an order to use a special on an enemy planet asks the craft (`canAttackPlanets`) and the weapon's
/// `targetEnemyCraft`, and leaves `targetEnemyPlanets` to the automatic choice of a target.
pub(crate) fn planet_order_asks_the_craft(profile: Profile) -> bool {
    match profile {
        // Read from the executables, static; the hooks leave it alone.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Armada I has no such key; ours: the key counts for both.
        Profile::Sta1Classic | Profile::Native => false,
    }
}

pub(crate) struct WeaponStart {
    /// A special or replacement weapon of a new craft starts on the initial reload of its mount.
    pub specials_wait: bool,
    /// A cannon with a numbered cycle fires its first shot after the cycle's first delay, not after `shotDelay`.
    pub cycle_times_first_shot: bool,
    /// A script's special energy is stored as written, not held within the pool.
    pub energy_as_written: bool,
}

/// The Armada II family: read from the executables and the hooks, static; the first shot measured in Roots.
pub(crate) fn weapon_start(profile: Profile) -> WeaponStart {
    match profile {
        Profile::Native => WeaponStart { specials_wait: false, cycle_times_first_shot: true, energy_as_written: false },
        Profile::Sta1Classic => WeaponStart { specials_wait: false, cycle_times_first_shot: false, energy_as_written: false },
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {
            WeaponStart { specials_wait: true, cycle_times_first_shot: false, energy_as_written: true }
        }
    }
}

/// A mine waits for an enemy it may take ([`crate::Sim::mine_takes`]) and measures to the unit's hull, not its centre.
pub(crate) fn mine_picks_enemies(profile: Profile) -> bool {
    match profile {
        Profile::Native => false,
        // Every owner but a mutual ally: read from the executable, static; measured.
        Profile::Sta1Classic => false,
        // Read from the executables, static; the hooks leave the search alone.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}

pub(crate) struct SpecialGate {
    /// Every special passes one trigger test: the hold of the craft's own cloak does not count, a full cloak wants
    /// `cloakEnable`, a cloak enhancer or a Fleet Operations cloak that leaves the weapons on. The computer's own
    /// choice wants `cloakEnable` in every cloak state.
    pub one_trigger: bool,
    /// Switching a point defence on takes its full `specialEnergyCost`.
    pub point_defence_full_cost: bool,
}

/// The Armada II family: read from the executables and the hooks, static. Armada I: the cost read from the
/// executable, static; the trigger test not compared here.
pub(crate) fn special_gate(profile: Profile) -> SpecialGate {
    match profile {
        Profile::Native => SpecialGate { one_trigger: false, point_defence_full_cost: false },
        Profile::Sta1Classic => SpecialGate { one_trigger: false, point_defence_full_cost: true },
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {
            SpecialGate { one_trigger: true, point_defence_full_cost: true }
        }
    }
}

/// The press of a special's button is a command to every craft that may use the weapon: it clears the ordered target,
/// a waiting special and the warp, also of craft whose weapon it leaves as it is (`orders::special_press`).
pub fn a_special_press_is_a_command(profile: Profile) -> bool {
    match profile {
        // Ours: the press is only the weapon's.
        Profile::Native => false,
        // Not compared here.
        Profile::Sta1Classic => false,
        // Read from the executable, static; no hook changes it.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}

/// The tech tree is asked where a special is chosen (the buttons, the automatic use, the repair of others), not where a
/// commanded special fires, whoever owns the craft: the order of a behaviour controller or a mission script, or an
/// order held until the craft is in reach.
pub(crate) fn a_commanded_special_asks_research(profile: Profile) -> bool {
    match profile {
        // Ours, not chosen.
        Profile::Native => true,
        // Its executable is not read for this.
        Profile::Sta1Classic => true,
        // Read from the executables and the hooks, static.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false,
    }
}

/// Whether a commanded special (see [`a_commanded_special_asks_research`]) aimed at a unit asks that the owner sees it
/// as it fires. The engine's shot tests range and obstacles only: an order given stands when its target is not seen.
pub(crate) fn a_commanded_special_asks_sight(profile: Profile) -> bool {
    match profile {
        // Ours, not chosen.
        Profile::Native => true,
        // Its executable is not read for this.
        Profile::Sta1Classic => true,
        // Read from the executable and the hooks, static: the hooks' cannon class uses the stock hit tests.
        Profile::Sta2Classic | Profile::FleetOps4 | Profile::Fo4 => false,
        // Its hook's cannon class is not read; taken as the others.
        Profile::Fo3 => false,
    }
}

/// A mission's weapon switch and the hold a cloak has on the weapons are two things: weapons a script
/// switched off under a cloak stay off when it lifts. Else the end of the cloak switches them on.
pub(crate) fn script_switch_is_not_the_cloaks(db: &ContentDb) -> bool {
    match db.profile() {
        // Read from the executables and the hooks, static: no cloak writes the weapon switch.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // The same, but recordings of the earlier rule replay with it.
        Profile::Sta1Classic => !db.rules().legacy_a1_cloaked_specials(),
        // Ours, not chosen.
        Profile::Native => false,
    }
}

/// An area launcher searches around its own craft whatever was clicked (the click only starts it), and pays and
/// reloads before the search, also when it finds nobody.
pub(crate) fn area_launcher_searches_itself(profile: Profile) -> bool {
    match profile {
        // Ours, not chosen.
        Profile::Native => false,
        // Its area cannon has a search of its own (`combat::a1_area_cannon`); the area missile was not compared.
        Profile::Sta1Classic => false,
        // Read from the executables, static; the area missile measured in Roots.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}

/// A hologram emitter disguises stations as well as ships, but no unit of its own team and no `is_starbase` class.
/// Otherwise it disguises ships only, its own too.
pub(crate) fn hologram_takes_stations(profile: Profile) -> bool {
    match profile {
        // Ours, not chosen.
        Profile::Native => false,
        // Not compared.
        Profile::Sta1Classic => false,
        // Read from the executables, static; no hook changes it.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}

/// A hologram emitter gives each unit it disguises a stop order.
pub(crate) fn hologram_stops_its_target(profile: Profile) -> bool {
    match profile {
        // Ours, not chosen.
        Profile::Native => false,
        // Not compared.
        Profile::Sta1Classic => false,
        // Read from the executables, static; no hook changes it.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}

/// A unit the hologram emitter reaches but does not disguise does not count as hit.
pub(crate) fn hologram_hits_only_whom_it_disguises(profile: Profile) -> bool {
    match profile {
        // Ours, not chosen.
        Profile::Native => false,
        // Not compared.
        Profile::Sta1Classic => false,
        // Read from the executables, static; no hook changes it.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}

/// The automatic choice scores a special that needs no target only while the nearest assessed enemy is within its
/// `range`, unless it targets allied craft. Every launcher class inherits this; a class with a score of its own, as
/// the regeneration, does not ask.
pub(crate) fn untargeted_special_asks_reach(profile: Profile) -> bool {
    match profile {
        // The automatic choice does not run here.
        Profile::Native => false,
        // Not compared.
        Profile::Sta1Classic => false,
        // Read from the executables, static; no hook changes it. Measured in stock Armada II with a mine layer: none
        // with nobody near nor with an enemy just outside its range, one after the other with an enemy inside.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}

/// A paused craft's whole update is skipped: it neither moves nor turns and keeps its speed, and its special energy, its
/// cloaking device, its repairs, its crew and its own work stand still ([`super::Specials::update_skipped`]).
pub(crate) fn pause_skips_update(profile: Profile) -> bool {
    match profile {
        // Ours, not chosen: the craft stops, and the rest runs on.
        Profile::Native => false,
        // INTERIM: the craft stops, and the rest runs on. The original skips the whole update here too (read from the
        // executable, static).
        Profile::Sta1Classic => false,
        // Read from the executables, static; Fleet Operations 3.x derived.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}

/// An ion storm that no weapon made (a map's, a script's, a replacement's) grows, harms, shrinks and goes as a
/// weapon's does, instead of standing unchanged and harmless.
pub(crate) fn every_storm_runs_its_life(profile: Profile) -> bool {
    match profile {
        // The storm runs its life itself: read from the executable, static; the hooks leave it alone.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Not read.
        Profile::Sta1Classic => false,
        // Ours: as Armada II.
        Profile::Native => true,
    }
}

/// A new ion storm makes every other one whose centre it covers shrink at once.
pub(crate) fn a_new_storm_closes_others(profile: Profile) -> bool {
    match profile {
        // Read from the executable, static; the hooks leave it alone.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Not read.
        Profile::Sta1Classic => false,
        // Ours: as Armada II.
        Profile::Native => true,
    }
}

/// What a special used without a target asks of its weapon's listed nodes, by its launcher class, where the nodes ask the
/// reach ([`super::nodes`]; Armada I alone, read from the executable, static).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LaunchNode {
    /// Nothing leaves a node of the list: it works whatever the list holds. A gate opens at a node of its own.
    NotAsked,
    /// It goes off all the same, and launches at each target one of its nodes reaches.
    PerTarget,
    /// It is switched on and paid all the same; only the object it makes needs the node nearest the unit's centre.
    ForItsObject,
    /// It leaves from the node nearest a point just behind the unit; without one it is not used.
    Needed,
}

impl LaunchNode {
    pub(crate) fn of(weapon: &sta_content::WeaponDef) -> Self {
        match weapon.launcher.0.as_str() {
            "cloakingdevice" | "phasecloakdevice" | "detectcloak" | "reflectweapon" | "regeneration" | "selfdestruct" | "wormholegen" => Self::NotAsked,
            "areacannon" | "areamissile" => Self::PerTarget,
            "toggleweapon" => Self::ForItsObject,
            _ => Self::Needed,
        }
    }
}
