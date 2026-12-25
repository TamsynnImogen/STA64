//! The computer's warning of a pause ([`SimEvent::PauseLanded`](sta_sim::event::SimEvent::PauseLanded)), Armada II
//! family: which event of the events table it is, and who gets it. The event itself says what the player hears, reads
//! and sees on the minimap. Read from the executables, static.

use sta_content::{Profile, WeaponDef};
use sta_sim::{PlayerId, WorldView};

use super::EventShow;

/// The computer's events by number (lookup names into the install's events table; read from the executables, static).
const COMPUTER_EVENTS: [&str; 94] = [
    "ShipConstructionBegin", "ShipConstructionComplete", "FacilityConstructionBegin", "FacilityConstructionComplete",
    "ResearchBegin", "ResearchComplete", "ConstructionCancelled", "ResearchCancelled", "BaseUnderAttack",
    "InsufficientDilithium", "InsufficientCrew", "InsufficientFedOfficers", "InsufficientBorgOfficers",
    "InsufficientRomOfficers", "InsufficientKlingOfficers", "InsufficientCardOfficers", "InsufficientSpeciesOfficers",
    "InsufficientSpace", "CantBuildThere", "ShipDecommission", "StationDecommission", "MoonDepleted",
    "LatinumNebulaDepleted", "PlanetDepleted", "ComputerRedAlert", "ComputerYellowAlert", "ComputerGreenAlert",
    "InsufficientSpecialEnergy", "MetalTransferred", "LatinumTransferred", "BiomatterTransferred", "CrewTransferred",
    "DilithiumTransferred", "UnitsTransferred", "EnemyDetected", "EnemyEngaged", "InvalidAction", "SelfDestructBegun",
    "SelfDestructCancel", "UnableToTransport", "ComputerAcknowledge", "StationRecrewing", "CannotRepair",
    "MassTranswarpWarning", "TemporalDisplacementWarning", "BlackHoleCreatorWarning", "SubspaceRippleWarning",
    "FerengiArrives", "PlanetaryShields", "VTuneOn", "VTuneOff", "InsufficientLatinumToBuy",
    "InsufficientDilithiumToBuy", "InsufficientMetalToBuy", "InsufficientLatinum", "InsufficientMetal",
    "InsufficientBiomatter", "ColonizeStarted", "PlanetColonized", "ColonyLost", "PlanetConquered", "PlanetAttack",
    "EnteringDangerousNebula", "NebulaDeathImminent", "LocalVictorious", "LocalVanquished", "LocalEliminated",
    "OtherEliminated", "GameTied", "CTFLocalTaken", "CTFLocalDropped", "CTFLocalReturned", "CTFLocalCaptured",
    "CTFTaken", "CTFDropped", "CTFReturned", "CTFCaptured", "CTFEnemyTakenLocal", "CTFEnemyDroppedLocal",
    "CTFEnemyCapturedLocal", "DefendPlanetLocalFailure", "ColonizePlanetsLocalSuccess",
    "AssaultLocalDefenderBaseHeld", "AssaultLocalAttackerBaseHeld", "LatinumLocalCollectedEnough",
    "LatinumEnemyCollectedEnough", "LatinumCollectionMilestone", "CeaseFireOneMinuteWarning", "CeaseFireOver",
    "AlliancesChangedNotification", "PlayerDepartureNotification", "ShipUpgradeBegin", "ShipUpgradeComplete",
    "ShipUpgradeCancelled",
];

/// The number of the pause's own warning.
const PAUSE: usize = 44;

/// Roots: a `Global` event whose `Marker` has this `shrink` is for the allies of the team that triggers it.
const ALLIES_ONLY: f32 = 0.023;
/// Roots: the same for its enemies.
const ENEMIES_ONLY: f32 = 0.024;

/// The event a pause launched by `weapon` triggers. In Roots the launcher's `hitChanceMod` is its number, when the low
/// byte of that, as a signed number, is above zero. `None`: no such event, silence.
pub(super) fn event(profile: Profile, weapon: Option<&WeaponDef>) -> Option<&'static str> {
    let number = match profile {
        Profile::Fo4 => weapon.map(|w| w.base.hit_chance_mode).filter(|mode| *mode as i8 > 0),
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Native => None,
    };
    let number = number.map_or(Some(PAUSE), |mode| usize::try_from(mode).ok())?;
    COMPUTER_EVENTS.get(number).copied()
}

/// Whether the player `me` gets an event the team `by` triggered: its own team's, and a `Global` one of any team, which
/// Roots can keep to that team's allies or enemies. Both teams' relations count, the lower one.
pub(super) fn reaches(profile: Profile, global: bool, show: &EventShow, view: &WorldView, me: PlayerId, by: PlayerId) -> bool {
    if !global {
        return by == me;
    }
    let only = match profile {
        Profile::Fo4 => show.marker.map(|marker| marker.shrink),
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Native => None,
    };
    if only == Some(ALLIES_ONLY) {
        sta_sim::context::is_friend(view, me, by) && sta_sim::context::is_friend(view, by, me)
    } else if only == Some(ENEMIES_ONLY) {
        sta_sim::context::is_enemy(view, me, by) || sta_sim::context::is_enemy(view, by, me)
    } else {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim_link::EventMarker;
    use sta_core::Fixed;
    use sta_sim::TeamId;
    use sta_sim::view::{PlayerView, Relation};

    const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

    #[test]
    fn the_launchers_number_picks_the_event_in_roots_only() {
        let name = |profile, mode| {
            let mut launcher = WeaponDef::new("gun", "areamissile", sta_content::WeaponKind::Projectile);
            launcher.base.hit_chance_mode = mode;
            event(profile, Some(&launcher))
        };
        let own = Some(COMPUTER_EVENTS[PAUSE]);
        for profile in FAMILY {
            let roots = |want| if profile == Profile::Fo4 { want } else { own };
            assert_eq!(event(profile, None), own, "{profile:?}");
            assert_eq!(name(profile, 0), own, "{profile:?}");
            assert_eq!(name(profile, 8), roots(Some("BaseUnderAttack")), "{profile:?}");
            assert_eq!(name(profile, 93), roots(Some("ShipUpgradeCancelled")), "{profile:?}: the last one");
            assert_eq!(name(profile, 94), roots(None), "{profile:?}: past the last one");
            assert_eq!(name(profile, 0x101), roots(None), "{profile:?}: a low byte above zero, the whole number counts");
            for low_byte_not_above_zero in [-1, 0x80, 0x100] {
                assert_eq!(name(profile, low_byte_not_above_zero), own, "{profile:?} {low_byte_not_above_zero}");
            }
        }
    }

    /// Teams 0 and 1 are allies, 0 and 2 enemies, 0 and 3 neutral; 4 calls 0 an ally, but 0 is neutral to it.
    #[test]
    fn a_global_event_can_keep_to_allies_or_enemies_in_roots_only() {
        let player = |id: u8, relations: &[(u8, Relation)]| PlayerView {
            id: PlayerId(id), team: TeamId(id), resources: vec![], officers: [Fixed::ZERO; 2], eliminated: false, crew: None,
            relations: relations.iter().map(|(other, relation)| (PlayerId(*other), *relation)).collect(),
        };
        let view = WorldView {
            players: vec![
                player(0, &[(1, Relation::Ally), (2, Relation::Enemy), (3, Relation::Neutral), (4, Relation::Neutral)]),
                player(1, &[(0, Relation::Ally)]),
                player(2, &[(0, Relation::Enemy)]),
                player(3, &[(0, Relation::Neutral)]),
                player(4, &[(0, Relation::Ally)]),
            ],
            ..Default::default()
        };
        let show = |shrink| EventShow { text: None, marker: Some(EventMarker { radius: 10, shrink, time: 0.0, color: [1.0; 3] }) };
        for profile in FAMILY {
            let heard = |global, show: &EventShow| [0, 1, 2, 3, 4].map(|me| reaches(profile, global, show, &view, PlayerId(me), PlayerId(0)));
            let roots = |want| if profile == Profile::Fo4 { want } else { [true; 5] };
            assert_eq!(heard(false, &show(ALLIES_ONLY)), [true, false, false, false, false], "{profile:?}: its own team's");
            assert_eq!(heard(true, &EventShow::default()), [true; 5], "{profile:?}");
            assert_eq!(heard(true, &show(0.025)), [true; 5], "{profile:?}");
            assert_eq!(heard(true, &show(ALLIES_ONLY)), roots([true, true, false, false, false]), "{profile:?}");
            assert_eq!(heard(true, &show(ENEMIES_ONLY)), roots([false, false, true, false, false]), "{profile:?}");
        }
    }
}
