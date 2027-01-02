//! What each game does in combat, one rule per question. The combat code asks these rules and never the game; a
//! lone difference that one place asks for is a full `match` there.
//!
//! A value without its evidence in words carries a grade: **S** read from the game's executable or hook, static;
//! **?** kept from before these rules, not established; **ours** STA64's own choice, not chosen from an original.

use sta_content::Profile;

/// Which of its weapons an effect object triggers by itself ([`super::effect_objects`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ObjectTriggers {
    Nothing,
    /// All but the `special` ones.
    NoSpecials,
    /// All, `special` ones too, but the replacement weapons, which have a trigger of their own.
    NoReplacements,
}

pub(crate) fn object_triggers(profile: Profile) -> ObjectTriggers {
    match profile {
        // Ours, not chosen.
        Profile::Native => ObjectTriggers::Nothing,
        // Its area cannon fires in `a1_area_cannon`.
        Profile::Sta1Classic => ObjectTriggers::Nothing,
        // Read from the executables, static; the hooks change nothing here.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => ObjectTriggers::NoSpecials,
        // Read from the executable, static.
        Profile::Fo4 => ObjectTriggers::NoReplacements,
    }
}

/// Whether an ultritium burst does its damage by its ball's own weapon, and not by an area around the ball.
pub(crate) fn ultritium_ball_fires(profile: Profile) -> bool {
    match profile {
        // Ours: its objects fire nothing, so the area stands in.
        Profile::Native => false,
        // Read from the executables, static.
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}

/// Whether the level of a single-player campaign mission scales the damage the human player's units take
/// ([`super::difficulty`]).
pub(crate) fn campaign_level_scales_damage(profile: Profile) -> bool {
    match profile {
        // S; the Fleet Operations hooks and Roots keep the routine.
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // ours, not chosen
        Profile::Native => false,
    }
}

/// Whether a regular shot needs and takes special energy from its owner's pool
/// ([`sta_content::WeaponDef::shot_energy`]).
pub(crate) fn shots_cost_energy(profile: Profile) -> bool {
    match profile {
        // Ours, not chosen.
        Profile::Native => false,
        // Not compared.
        Profile::Sta1Classic => false,
        // Read from the executables and the hooks, static.
        Profile::Sta2Classic | Profile::Fo3 => true,
        // Measured.
        Profile::FleetOps4 | Profile::Fo4 => true,
    }
}

/// Whose own picks leave derelicts alone. An attack order on a derelict is not a pick and always fires.
pub(crate) struct DerelictPicks {
    pub humans_leave: bool,
    pub computers_leave: bool,
    /// A unit on search and destroy takes them all the same.
    pub searching_takes: bool,
    /// The units of this race take them too.
    pub race_takes: Option<&'static str>,
    /// The enemy slots of an automatic special follow the same rule.
    pub specials_leave: bool,
}

/// The race the Armada II family's target choice exempts, by the engine's fixed lookup name (read from the
/// executable, static).
const DERELICT_HUNTERS: &str = "species8472";

pub(crate) fn derelict_picks(profile: Profile) -> DerelictPicks {
    match profile {
        // Ours, not chosen.
        Profile::Native => DerelictPicks { humans_leave: false, computers_leave: false, searching_takes: false, race_takes: None, specials_leave: false },
        // Read from the executable, static; humans measured. Search and destroy and the specials were not compared.
        Profile::Sta1Classic => DerelictPicks { humans_leave: true, computers_leave: false, searching_takes: false, race_takes: None, specials_leave: false },
        // Read from the executable, static; measured in Roots, but for the exempt race and a computer's units.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {
            DerelictPicks { humans_leave: true, computers_leave: true, searching_takes: true, race_takes: Some(DERELICT_HUNTERS), specials_leave: true }
        }
    }
}

/// Whether an attack that is under way, ordered or picked, ends when its target loses the last of its crew: the
/// attacks of a human's units. A computer's go on, and so do those that [`DerelictPicks`] exempts.
pub(crate) fn a_lost_crew_ends_a_humans_attack(profile: Profile) -> bool {
    match profile {
        // Measured, both kinds of seat; the exempt race and search and destroy read from the executable, static.
        Profile::Fo4 => true,
        // Read from the executable, static: the Fleet Operations hooks leave the test alone.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => true,
        // Every attack ends there, a computer's too (`Sim::a1_drop_attacks_on`).
        Profile::Sta1Classic => false,
        // Ours, not chosen.
        Profile::Native => false,
    }
}

/// Whether an attack whose target dies, loses its crew or comes to be seen otherwise goes on without a target
/// ([`crate::orders::Job::AttackAny`]) while the craft finds another enemy, and what the alert level then allows:
/// at green such an attack ends, at yellow it fires only as opportunity fire does and takes no enemy that scores
/// nothing.
pub(crate) fn an_attack_outlives_its_target(profile: Profile) -> bool {
    match profile {
        // Measured, on a human's seat at all three alert levels and on a computer's at red.
        Profile::Fo4 => true,
        // Read from the executable, static; the Fleet Operations hooks leave the routine alone.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => true,
        // Not compared.
        Profile::Sta1Classic => false,
        // Ours, not chosen.
        Profile::Native => false,
    }
}

/// Whether every own pick of a target (assist, guard, attack without a target, search and destroy) leaves out a
/// unit inside a hiding nebula the picker is outside of, not only the idle one.
pub(crate) fn every_pick_asks_the_nebula(profile: Profile) -> bool {
    match profile {
        // Ours, not chosen.
        Profile::Native => false,
        // Not compared.
        Profile::Sta1Classic => false,
        // Read from the executable, static.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}

/// Whether a multi-target cannon's `hitCloaked` also counts a craft as cloaked while its cloak engages or
/// disengages; else only the full cloak.
pub(crate) fn cannon_counts_a_changing_cloak(profile: Profile) -> bool {
    match profile {
        // Read from the hooks, static.
        Profile::Fo3 | Profile::FleetOps4 => true,
        Profile::Fo4 => false,
        // No game without the hooks has the key.
        Profile::Native | Profile::Sta1Classic | Profile::Sta2Classic => false,
    }
}

/// A craft or station that cannot die (`CraftCannotDie`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CannotDieRules {
    /// Its hull stays at a tenth of the maximum, and any hull damage lifts a lower one there; else at one point.
    pub keeps_a_tenth_of_its_hull: bool,
    /// Hits and a script's system damage pass its engines over, unless it may become derelict.
    pub engines_take_no_damage: bool,
    /// A timed effect does not switch its engines off, whether or not it may become derelict.
    pub engines_ignore_timed_effects: bool,
}

impl CannotDieRules {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            // S; the Fleet Operations hooks and Roots keep the routines.
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self {
                keeps_a_tenth_of_its_hull: true,
                engines_take_no_damage: true,
                engines_ignore_timed_effects: true,
            },
            Profile::Sta1Classic => Self {
                keeps_a_tenth_of_its_hull: false, // ?
                // ? for a script's system damage; a weapon hit has its own path, which spares them (S).
                engines_take_no_damage: false,
                engines_ignore_timed_effects: false, // ?
            },
            // ours
            Profile::Native => Self {
                keeps_a_tenth_of_its_hull: false,
                engines_take_no_damage: false,
                engines_ignore_timed_effects: false,
            },
        }
    }
}

/// Whether a hit on a craft with shield sectors of its own that comes from no known side (a blast, a shot whose shooter
/// is gone) is taken from the whole charge, so that every sector loses its share; else from the sector it lands on.
pub(crate) fn an_unplaced_hit_drains_every_sector(profile: Profile) -> bool {
    match profile {
        // Read from the source of the extension that adds the sectors, static.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // The extension does not run there.
        Profile::Sta1Classic => false,
        // ours
        Profile::Native => false,
    }
}

/// Switching the shield generator off takes the shields with it; else only their regeneration stops and
/// the shields left keep absorbing.
pub(crate) fn generator_off_empties_shields(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false,
        // ours
        Profile::Native => true,
    }
}

/// A large object is seen by its edge, not only by its middle ([`crate::sensors::edge_limit`]); a weapon with
/// `targetLocation` still asks the middle alone before it fires.
pub(crate) fn large_objects_are_seen_by_their_edge(profile: Profile) -> bool {
    match profile {
        // S (the Fleet Operations hooks and Roots leave it as Armada II has it)
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // S: Armada I asks the middle of every object
        Profile::Sta1Classic => false,
        // ours
        Profile::Native => true,
    }
}

/// Where a shot leaves its unit. One enum for the start and the planets, because the engine's node pick asks for
/// both at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShotOrigin {
    /// The unit's centre; planets do not stop it.
    Centre,
    /// The weapon's listed node nearest the target that no planet blocks; without one the weapon holds its fire.
    ClearNode,
    /// The weapon's listed node nearest the target among those within the weapon's range of it, which is the only
    /// reach the weapon asks; planets do not stop it. Without one nothing is launched.
    NodeInReach,
}

impl ShotOrigin {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            // S; the Fleet Operations hooks and Roots keep the routines.
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::ClearNode,
            Profile::Sta1Classic => Self::NodeInReach, // S
            Profile::Native => Self::Centre, // ours
        }
    }
}

/// How the chance to hit is made up. It counts only where a weapon rolls at all (`weapon_hit_roll`), which neither
/// Armada I nor Native switches on by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HitRollRules {
    pub speed: SpeedShare,
    /// The weapon key `hitChanceMod` counts.
    pub reads_hit_chance_mod: bool,
    /// The launcher classes whose special shot at an object rolls too. The other special classes have an update of their
    /// own that asks no roll, or lose nothing by a miss.
    pub special_launchers: &'static [&'static str],
}

/// How a unit that picks a target by itself rates the enemies ([`super::targeting`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TargetChoice {
    pub score: ScoreAgainst,
    /// An enemy whose score is -1 or less is never the best one.
    pub has_a_score_floor: bool,
    /// Its scan distance is measured in space; else on the map plane.
    pub scans_in_space: bool,
    /// What an attack without a target does when no enemy is the best one.
    pub without_a_best: WithoutABest,
}

/// What an enemy's attack power is divided by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScoreAgainst {
    /// Its shields; below one point of them its power alone counts.
    Shields,
    HullAndShields,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WithoutABest {
    /// It ends.
    Ends,
    /// It takes the nearest enemy at red alert, and waits for one that is only marked invalid for its team. One value
    /// for both, because the engine keeps the command and picks again every update.
    TakesTheNearestOrWaits,
}

impl TargetChoice {
    const ARMADA_2: TargetChoice = TargetChoice {
        score: ScoreAgainst::Shields, // S
        has_a_score_floor: true, // S
        scans_in_space: true, // S
        without_a_best: WithoutABest::TakesTheNearestOrWaits, // S
    };

    /// The Fleet Operations hooks and Roots.
    const HOOKS: TargetChoice = TargetChoice {
        score: ScoreAgainst::HullAndShields, // S
        ..TargetChoice::ARMADA_2
    };

    const ARMADA_1: TargetChoice = TargetChoice {
        score: ScoreAgainst::Shields, // ?
        has_a_score_floor: false, // ?
        scans_in_space: false, // ?
        without_a_best: WithoutABest::Ends, // ?
    };

    /// All ours.
    const NATIVE: TargetChoice = TargetChoice {
        score: ScoreAgainst::Shields,
        has_a_score_floor: false,
        scans_in_space: false,
        without_a_best: WithoutABest::Ends,
    };

    pub(crate) fn of(profile: Profile) -> &'static TargetChoice {
        match profile {
            Profile::Sta1Classic => &Self::ARMADA_1,
            Profile::Sta2Classic => &Self::ARMADA_2,
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => &Self::HOOKS,
            Profile::Native => &Self::NATIVE,
        }
    }
}

/// How an ordnance defence (the hooks' weapon class `ordnancedefenseweapon`) looks for shots, where the point defence runs on energy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OrdnanceDefence {
    /// As any other point defence.
    AsPointDefence,
    /// By the hook's own scan of the shots around the unit.
    OwnScan,
    /// The same, and without a numbered delay cycle it waits its `shotDelay` after each attempt, hit or missed.
    OwnScanWithATimer,
}

impl OrdnanceDefence {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            Profile::Fo3 | Profile::FleetOps4 => Self::OwnScan, // S
            Profile::Fo4 => Self::OwnScanWithATimer, // S
            Profile::Sta1Classic | Profile::Sta2Classic => Self::AsPointDefence, // no such class
            Profile::Native => Self::AsPointDefence, // ours, not chosen
        }
    }
}

/// When a beam that lasts does its damage, and what stops it on the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BeamRules {
    /// A regular beam lands at the end of its life, whatever `beam_damage_at_end` says.
    pub regular_always_lands_at_its_end: bool,
    /// The hooks' own beam class lands as the regular one does.
    pub hook_class_lands_as_the_regular: bool,
    /// The distance that breaks it is measured in space; else on the map plane.
    pub breaks_by_distance_in_space: bool,
    /// A hiding nebula's screen or a planet across it cancels it.
    pub needs_a_clear_line: bool,
    /// The random part of its damage and the place it hits are rolled when it starts, and the team's upgrade counts
    /// when it lands ([`super::a1_beam`]).
    pub rolled_at_its_start: bool,
}

impl BeamRules {
    const ARMADA_1: BeamRules = BeamRules {
        regular_always_lands_at_its_end: true, // S
        hook_class_lands_as_the_regular: false, // no such class
        breaks_by_distance_in_space: true, // S
        needs_a_clear_line: false, // ?
        rolled_at_its_start: true, // ?
    };

    const ARMADA_2: BeamRules = BeamRules {
        regular_always_lands_at_its_end: false, // the switch is on
        hook_class_lands_as_the_regular: false, // no such class
        breaks_by_distance_in_space: true, // S
        needs_a_clear_line: true, // S
        rolled_at_its_start: false, // S for shots, inferred for beams
    };

    /// The Fleet Operations hooks and Roots.
    const HOOKS: BeamRules = BeamRules {
        hook_class_lands_as_the_regular: true, // S
        ..BeamRules::ARMADA_2
    };

    /// All ours; that nothing cancels a beam was not chosen.
    const NATIVE: BeamRules = BeamRules {
        regular_always_lands_at_its_end: false,
        hook_class_lands_as_the_regular: false,
        breaks_by_distance_in_space: false,
        needs_a_clear_line: false,
        rolled_at_its_start: false,
    };

    pub(crate) fn of(profile: Profile) -> &'static BeamRules {
        match profile {
            Profile::Sta1Classic => &Self::ARMADA_1,
            Profile::Sta2Classic => &Self::ARMADA_2,
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => &Self::HOOKS,
            Profile::Native => &Self::NATIVE,
        }
    }
}

/// When the parts of a shot's damage are settled. One enum for the team's damage upgrade and the hit location,
/// because an engine carries both with the shot or neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShotDamage {
    /// The upgrade counts at the launch and leaves the random part of the damage alone; the hit rolls its location.
    UpgradedAtLaunch,
    /// The upgrade counts when the shot lands and scales the random part too; a craft's shot rolls its location when
    /// it is launched.
    UpgradedAtHit,
}

impl ShotDamage {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            // S for projectiles, inferred for beams.
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::UpgradedAtHit,
            Profile::Sta1Classic => Self::UpgradedAtLaunch, // ?; its beams: `BeamRules::rolled_at_its_start`
            Profile::Native => Self::UpgradedAtLaunch, // ours
        }
    }
}

/// Where a unit that scores its targets looks for the one it fires at by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IdleFire {
    /// Within its longest weapon range. An ordered target out of reach is left out.
    WithinWeaponRange,
    /// Within its scan radius: the best one is kept even out of reach, and the fire held for it, the ordered target
    /// included.
    WithinScanRadius,
}

impl IdleFire {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            // S
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::WithinScanRadius,
            Profile::Sta1Classic => Self::WithinWeaponRange, // ?
            Profile::Native => Self::WithinWeaponRange, // ours; reached only where a mod switches `target_score` on
        }
    }
}

/// Whether a craft that still closes in to use an ordered special fires its regular weapons at its own best target
/// instead of the special's.
pub(crate) fn closing_in_for_a_special_fires_at_the_own_pick(profile: Profile) -> bool {
    match profile {
        Profile::Fo4 => true, // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => false, // S
        Profile::Sta1Classic => false, // ?; not asked there
        Profile::Native => false, // ours
    }
}

/// Whether the depth of a cannon's shot bank (`saveFire`) is cut to the whole seconds of its `shotDelay`, the team's
/// upgrade included; else it is the plain delay, no upgrade asked.
pub(crate) fn a_bank_counts_whole_seconds(profile: Profile) -> bool {
    match profile {
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true, // S
        Profile::Sta1Classic => false, // S
        Profile::Native => false, // ours
    }
}

/// Whether a unit remembers one fire target, as long as it could still pick it. Return fire and the guards read it; the
/// unit's other weapons may fire elsewhere.
pub(crate) fn a_unit_remembers_its_fire_target(profile: Profile) -> bool {
    match profile {
        // ?
        Profile::Sta1Classic => true,
        // ?
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false,
        // ours
        Profile::Native => false,
    }
}

/// Whether an attack order at a point silences every weapon but artillery until it ends.
pub(crate) fn a_point_order_silences_other_weapons(profile: Profile) -> bool {
    match profile {
        // Measured; the hooks and Roots were not compared.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // S
        Profile::Sta1Classic => false,
        // ours
        Profile::Native => true,
    }
}

/// What a unit's speed is measured against in the hit roll, and what happens without such a measure. One enum,
/// because the engine's roll does it all in one routine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpeedShare {
    /// Its impulse speed. Any shooter adds its terms; one without a top speed adds none.
    OfImpulse,
    /// Its combat speed, if the engine gives it a movement control. Only a craft or station adds terms as the
    /// shooter, and one that stands still without a control always hits.
    OfCombatSpeed,
}

impl HitRollRules {
    const ARMADA_2: HitRollRules = HitRollRules {
        speed: SpeedShare::OfCombatSpeed, // S
        reads_hit_chance_mod: false, // S
        special_launchers: &["cannon", "launcher"], // S
    };

    /// Fleet Operations 3.x and 4.
    const HOOKS: HitRollRules = HitRollRules {
        special_launchers: &["cannon", "launcher", "cannonimp"], // S
        ..HitRollRules::ARMADA_2
    };

    const ROOTS: HitRollRules = HitRollRules {
        reads_hit_chance_mod: true, // S
        ..HitRollRules::HOOKS
    };

    const ARMADA_1: HitRollRules = HitRollRules {
        speed: SpeedShare::OfImpulse, // ?
        reads_hit_chance_mod: false, // ?
        special_launchers: &[], // ?
    };

    /// All ours.
    const NATIVE: HitRollRules = HitRollRules {
        speed: SpeedShare::OfImpulse,
        reads_hit_chance_mod: false,
        special_launchers: &[],
    };

    pub(crate) fn of(profile: Profile) -> &'static HitRollRules {
        match profile {
            Profile::Sta1Classic => &Self::ARMADA_1,
            Profile::Sta2Classic => &Self::ARMADA_2,
            Profile::Fo3 | Profile::FleetOps4 => &Self::HOOKS,
            Profile::Fo4 => &Self::ROOTS,
            Profile::Native => &Self::NATIVE,
        }
    }
}

/// What a transport and a boarding fight go by. One enum for several parts, because an engine does them together or
/// not at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Transporter {
    /// The races' strengths alone, no key of the unit:
    /// - every crewed craft or station may transport and be boarded, except a gemini duplicate;
    /// - both sides of the fight count by their race's strength only;
    /// - the range is centre to centre, and an enemy is open to boarders when its health pool is down;
    /// - the carrier keeps its shields;
    /// - the transport runs beside the carrier's orders: starting one ends nothing, and no other order ends it.
    RacesOnly,
    /// The keys of unit and race:
    /// - a unit whose crew falls with its hits (`crew_loss_on_hit`) may transport, as `canCommandeer` and
    ///   `canBeCommandeered` allow;
    /// - each side counts by its unit's strength too, the defender with a factor on top;
    /// - the range is surface to surface, and an enemy is open to boarders when its shields are down;
    /// - the carrier's shields drop, if its class says so;
    /// - the transport is an order: it ends the carrier's others, and another one ends it.
    UnitAndRace,
}

impl Transporter {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            // S; that move, stop and attack do not end it is measured.
            Profile::Sta1Classic => Self::RacesOnly,
            // Measured in Armada II, but for the keys of the race: S. The hooks and Roots keep the routines: S.
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::UnitAndRace,
            Profile::Native => Self::UnitAndRace, // ours; reached only where a mod switches `crew_loss_on_hit` on
        }
    }
}

/// How the transport attack goes: an attack that boards its target as soon as that can be boarded
/// ([`super::boarding`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TransportAttack {
    /// Only a class with `ASSAULT` takes the order.
    pub order_needs_assault: bool,
    /// A plain attack order of a human's craft with `ASSAULT` becomes one, unless its special weapon autonomy is low.
    pub humans_convert: bool,
    /// One of a computer's craft becomes one at low special weapon autonomy too, and not only above it.
    pub computers_convert_at_low: bool,
    /// Whether the crews are compared before a boarding: a computer boards a crew of under half its own maximum only,
    /// a human's craft that chose the target itself one of under its whole maximum.
    pub compares_crews: bool,
}

impl TransportAttack {
    /// `None` for a game without a transport attack.
    pub(crate) fn of(profile: Profile) -> Option<Self> {
        match profile {
            // S
            Profile::Sta2Classic => Some(Self { order_needs_assault: true, humans_convert: true, computers_convert_at_low: true, compares_crews: false }),
            // S: the executable's conversion, the hooks' comparison.
            Profile::Fo3 | Profile::FleetOps4 => Some(Self { order_needs_assault: true, humans_convert: true, computers_convert_at_low: true, compares_crews: true }),
            // S
            Profile::Fo4 => Some(Self { order_needs_assault: false, humans_convert: false, computers_convert_at_low: false, compares_crews: true }),
            // S: it has no such command.
            Profile::Sta1Classic => None,
            // ours, not chosen
            Profile::Native => None,
        }
    }

    /// Whether a plain attack order of a craft with `ASSAULT` becomes a transport attack.
    pub(crate) fn converts(&self, computer: bool, special_autonomy: u8) -> bool {
        if computer { self.computers_convert_at_low || special_autonomy > 0 } else { self.humans_convert && special_autonomy > 0 }
    }
}

/// Whether a starbase taken by fighting boarders shows its new owner for a while what its old one sees.
pub(crate) fn captured_starbase_shares_its_sight(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // ?
        Profile::Sta1Classic => false,
        // ours
        Profile::Native => false,
    }
}

/// What becomes of an order to an object without a controller (`aiName`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OrdersWithoutController {
    Taken,
    Refused,
    /// A mission script's cloak writes the object directly.
    OnlyAScriptsCloak,
}

impl OrdersWithoutController {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            // S
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::OnlyAScriptsCloak,
            Profile::Sta1Classic => Self::Refused, // S; for a script's cloak: ?
            Profile::Native => Self::Taken, // ours
        }
    }
}

/// Who the kills of explosions are credited to.
pub(crate) struct ExplosionCredit {
    /// The kill goes to whom the explosion blames, else to nobody at first, and a kill whose damage names no source is
    /// the victim's last attacker's. One answer, because the engine's routines do both together. The ring of a
    /// `selfDestruct` explosion blames the exploding craft or that craft's last attacker
    /// ([`crate::Sim::blast_credit`]). Without it a ring's kill is the exploding craft's, and a kill without a source
    /// nobody's.
    pub goes_by_blame: bool,
}

pub(crate) fn explosion_credit(profile: Profile) -> ExplosionCredit {
    match profile {
        // S; the Fleet Operations hooks and Roots keep the routines.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => ExplosionCredit { goes_by_blame: true },
        Profile::Sta1Classic => ExplosionCredit { goes_by_blame: false }, // ?
        Profile::Native => ExplosionCredit { goes_by_blame: false }, // ours
    }
}

/// How a dying craft moves on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DyingDrift {
    /// It keeps its speed at first and coasts as a craft without power does.
    KeepsSpeed,
    /// It keeps the speed it has, its warp speed too, which then decays.
    Decays,
    /// Its speed is cut to its impulse speed at once and then decays.
    CutAndDecays,
}

impl DyingDrift {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            Profile::Sta1Classic => Self::KeepsSpeed, // S
            // The decay is measured at impulse speeds; that nothing cuts a warp speed is S.
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::Decays,
            Profile::Native => Self::CutAndDecays, // ours, not chosen
        }
    }
}

/// How shields a nebula, a cloak or a transporter's pulse took away come back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShieldReturn {
    /// The one health pool, on the first tick outside.
    HealthPoolAtOnce,
    /// After a short off-time and the craft's `shieldDelay`, or at once where that is zero
    /// ([`crate::nebula::shields`]).
    AfterShieldDelay,
}

impl ShieldReturn {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            Profile::Sta1Classic => Self::HealthPoolAtOnce, // measured, and S
            Profile::Sta2Classic => Self::AfterShieldDelay, // the wait and the points measured, the rest S
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::AfterShieldDelay, // S
            Profile::Native => Self::AfterShieldDelay, // STA64's own choice
        }
    }
}

/// Does a cannon whose ordnance has a negative `specialEnergyCost`, which gives the shooter energy, find every object
/// (moons, wrecks, wormholes) and not only craft and stations? Roots (read from the hook, static; the hooks of Fleet
/// Operations 3.x and 4 have no such branch).
pub(super) fn negative_cost_finds_any_object(profile: Profile) -> bool {
    match profile {
        Profile::Fo4 => true,
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Native => false,
    }
}
