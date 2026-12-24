//! Whom an area launcher's `hitCondition` takes (`areacannon` and `areamissile` weapons).

use sta_content::{ContentDb, Profile, WeaponDef};
use sta_core::Fixed;

use crate::specials::CloakState;
use crate::view::{Relation, UnitFlags};
use crate::world::Entity;

/// What the condition says of one craft or station.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Condition {
    Skip,
    /// Whatever the weapon's target masks and the target's cloak.
    Take,
    /// The condition does not name this relation: the target masks and the cloak decide.
    Open,
}

/// What the launchers' search asks. Values from 3 up filter nothing where the class has no table for them.
struct SearchRules {
    /// A target that `hitCondition` lets through must still pass the weapon's target masks and be uncloaked.
    asks_masks: bool,
    cannon: bool,
    missile: bool,
    /// The cannon's 3 to 5 also pass over a craft whose cloak engages or disengages, not only a full cloak.
    any_cloak_state: bool,
}

fn search_rules(profile: Profile) -> SearchRules {
    match profile {
        // Ours, not chosen.
        Profile::Native => SearchRules { asks_masks: true, cannon: false, missile: false, any_cloak_state: false },
        // The values read from the executable, static; masks and cloak as before, not compared here (its area cannon
        // has a search of its own).
        Profile::Sta1Classic => SearchRules { asks_masks: true, cannon: false, missile: false, any_cloak_state: false },
        // Neither launcher's search reads a side mask or a cloak (read from the executable, static).
        Profile::Sta2Classic => SearchRules { asks_masks: false, cannon: false, missile: false, any_cloak_state: false },
        // The hooks change the cannon's `hitCondition` only (read from the hooks, static).
        Profile::Fo3 | Profile::FleetOps4 => SearchRules { asks_masks: false, cannon: true, missile: false, any_cloak_state: true },
        // Roots' engine adds the missile's (both measured, the masks and the cloak states of 3 to 5 too).
        Profile::Fo4 => SearchRules { asks_masks: false, cannon: true, missile: true, any_cloak_state: false },
    }
}

/// What `weapon`'s `hitCondition` `mode` says of a target its owner sees as `relation` (its own craft: an ally),
/// whatever its state. 1 skips enemies and 2 allies in every game. The special's shot asks this again when it
/// arrives; damage, cloak and mark are asked at the launch only.
pub(crate) fn wanted_side(profile: Profile, weapon: &WeaponDef, mode: u32, relation: Relation) -> Condition {
    use Relation::*;
    let missile = weapon.class.0 == "areamissile";
    let rules = search_rules(profile);
    let passes = if rules.asks_masks { Condition::Open } else { Condition::Take };
    let takes = |yes| if yes { Condition::Take } else { Condition::Skip };
    match mode {
        1 if relation == Enemy => Condition::Skip,
        2 if relation == Ally => Condition::Skip,
        0..=2 => passes,
        // The missile knows no enemies.
        _ if missile && rules.missile => takes(relation == Ally),
        // The cannon goes by relation (measured in Roots); a value it does not know takes nobody.
        _ if !missile && rules.cannon => takes(match mode {
            3 | 6 => relation != Neutral,
            4 | 7 => relation == Ally,
            5 | 8 => relation == Enemy,
            _ => false,
        }),
        _ => passes,
    }
}

/// [`wanted_side`], and what the condition asks of the target itself at the launch. [`passes_over`] has the rest.
pub(crate) fn hit_condition(db: &ContentDb, weapon: &WeaponDef, mode: u32, relation: Relation, target: &Entity) -> Condition {
    let (rules, missile) = (search_rules(db.profile()), weapon.class.0 == "areamissile");
    let wants = match mode {
        3.. if missile && rules.missile => missile_wants(mode, target),
        3..=5 if !missile && rules.cannon => !fully_cloaked(db, target),
        _ => true,
    };
    if wants { wanted_side(db.profile(), weapon, mode, relation) } else { Condition::Skip }
}

/// Whether the cannon's `mode`, where it decides alone, passes over a target for what other tables keep: 3 to 5 one
/// whose cloak engages or disengages (a full cloak is [`hit_condition`]'s), every value an enemy marked invalid for
/// the owner's team ([`super::invalid_target`]; read from the hook, static).
pub(crate) fn passes_over(profile: Profile, weapon: &WeaponDef, mode: u32, relation: Relation, cloak: Option<CloakState>, marked: bool) -> bool {
    let rules = search_rules(profile);
    weapon.class.0 != "areamissile" && rules.cannon && mode >= 3
        && (marked && relation == Relation::Enemy
            || mode <= 5 && rules.any_cloak_state && matches!(cloak, Some(CloakState::Engaging(_) | CloakState::Disengaging(_))))
}

/// The missile looks for damage: 3 for shields that are up but not full, 4 for those on a damaged hull too, any
/// higher value for a damaged hull whatever the shields (measured in Roots).
fn missile_wants(mode: u32, target: &Entity) -> bool {
    let shields = target.shields.now.iter().fold(Fixed::ZERO, |sum, s| sum + *s);
    let shields_worn = shields > Fixed::ZERO && shields < target.shields.max;
    let hull_worn = target.hull[0] < target.hull[1];
    match mode {
        3 => shields_worn,
        4 => shields_worn && hull_worn,
        _ => hull_worn,
    }
}

/// The cannon's 3 to 5 pass over a full cloak (measured in Roots on own craft; the rest read from the hook, static).
fn fully_cloaked(db: &ContentDb, target: &Entity) -> bool {
    target.flags.contains(UnitFlags::CLOAKED)
        && !db.unit(target.def).is_some_and(|def| crate::specials::fires_from_full_cloak(db, def))
}
