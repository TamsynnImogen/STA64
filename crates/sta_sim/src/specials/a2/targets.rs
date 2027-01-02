//! Whom a special may be used on: relation, target masks, reach.

use super::*;
use crate::view::UnitView;

pub(super) fn terrain_artillery(weapon: &WeaponDef, rule: A2SpecialDef) -> bool {
    weapon.fleet_policy.terrain_only && matches!(rule.effect, A2Effect::FleetOps(ability)
        if ability.kind == sta_content::def::FleetSpecialKind::TerrainArtillery)
}

/// A CannonImp terrain weapon accepts either an aim point or a live entity.
pub fn a2_special_can_snap_to_entity(view: &WorldView, db: &ContentDb, unit: EntityId, slot: u8) -> bool {
    view.unit(unit).and_then(|u| db.unit(u.def))
        .and_then(|def| weapon_at_with(db, def, slot, view.a1_specials.assimilated_for(unit)))
        .is_some_and(|(_, weapon, rule)| terrain_artillery(weapon, rule))
}

/// Whether the special takes a target of `def` seen as `relation`, after an area launcher's `hitCondition` said
/// `condition` of it (`None` for any other weapon, and for the unit clicked to start one).
/// `caster` is the class of the craft that uses it, `None` once that is gone.
#[allow(clippy::too_many_arguments)]
pub(super) fn allowed(
    db: &ContentDb, w: &WeaponDef, rule: A2SpecialDef, caster: Option<&UnitDef>, def: &UnitDef, relation: Relation, condition: Option<Condition>,
) -> bool {
    use sta_content::stock_special::Beam;
    if let A2Effect::Stock(StockSpecial::Beam { effect, .. }) = rule.effect {
        match effect {
            Beam::PlasmaCannon { .. } => return def.planet_role == Some(sta_content::PlanetRole::Producer) && relation == Relation::Enemy,
            Beam::Colony { .. } => return def.planet_role == Some(sta_content::PlanetRole::Producer) && relation == Relation::Ally,
            _ => {}
        }
    }
    if rule.effect == A2Effect::HoloGenerator {
        return relation == Relation::Enemy && EntityKind::of_def(def) == EntityKind::Craft;
    }
    if matches!(rule.effect, A2Effect::TractorBeam(_)) {
        return if matches!(w.federation, Some(sta_content::FederationWeaponDef::OmegaTractor)) {
            def.odf.eq_ignore_ascii_case("momega")
        } else {
            !def.odf.eq_ignore_ascii_case("momega") && EntityKind::of_def(def) == EntityKind::Craft
                && match relation {
                    Relation::Enemy => w.base.targets.enemy_craft.unwrap_or(true),
                    Relation::Ally => w.base.targets.allied_craft.unwrap_or(true),
                    Relation::Neutral => false,
                }
        };
    }
    let mask = &w.base.targets;
    let defaults_ally = matches!(
        rule.effect,
        A2Effect::RestoreShields(_)
            | A2Effect::RestoreEnergy(_)
            | A2Effect::Remodulate
            | A2Effect::DeathChant { .. }
            | A2Effect::ShieldProjector(_)
    );
    if condition == Some(Condition::Skip) {
        return false;
    }
    let decided = condition == Some(Condition::Take);
    let cannon = !w.is_area_missile();
    if def.planet_role.is_some() {
        // The area cannon takes a planet only with both planet keys, and then no ship (read from the executable, static).
        if decided && cannon {
            return mask.enemy_planets == Some(true) && mask.enemy_planets_only == Some(true);
        }
        // An area launcher's search is the automatic choice's: it asks the weapon's planet keys.
        return relation == Relation::Enemy
            && if condition.is_none() && rules::planet_order_asks_the_craft(db.profile()) {
                caster.is_none_or(|caster| caster.stats.can_attack_planets == Some(true)) && mask.enemy_craft.unwrap_or(!defaults_ally)
            } else {
                picks_planets(w)
            };
    }
    if mask.enemy_planets_only == Some(true) && !(decided && !cannon) {
        return false;
    }
    if decided {
        return matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station);
    }
    match (relation, EntityKind::of_def(def)) {
        (Relation::Enemy, EntityKind::Craft) => mask.enemy_craft.unwrap_or(!defaults_ally),
        (Relation::Enemy, EntityKind::Station) => mask.enemy_buildings.unwrap_or(!defaults_ally),
        (Relation::Ally, EntityKind::Craft) => mask.allied_craft.unwrap_or(defaults_ally),
        (Relation::Ally, EntityKind::Station) => mask.allied_buildings.unwrap_or(defaults_ally),
        // Neutrals pass an area launcher that leaves them open (read from the executables, static).
        (Relation::Neutral, EntityKind::Craft | EntityKind::Station) => condition.is_some(),
        _ => false,
    }
}

/// Whether the automatic choice of a target takes planets for `w` (`targetEnemyPlanets`, `targetEnemyPlanetsOnly`).
pub(in crate::specials) fn picks_planets(w: &WeaponDef) -> bool {
    w.base.targets.enemy_planets == Some(true) || w.base.targets.enemy_planets_only == Some(true)
}

/// A converted Mine attack's special (`economy::ships`) also takes a neutral craft or station:
/// the engine's generic fire test checks allies and enemies only, so a target that is neither
/// passes on to the weapon's own test (the stock extraction beam: a craft that is no planet; read
/// from the executables, static). Every other special order keeps [`allowed`].
fn neutral_passes(def: &UnitDef, relation: Relation) -> bool {
    relation == Relation::Neutral && def.planet_role.is_none()
        && matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station)
}

pub(super) fn valid_def(w: &WeaponDef, def: &UnitDef) -> bool {
    !def.hidden && (!def.invalid_as_target || w.base.ignore_valid_as_target == Some(true)
        || matches!(w.federation, Some(sta_content::FederationWeaponDef::OmegaTractor)))
}

#[allow(clippy::too_many_arguments)]
pub(in crate::specials) fn target_ok(
    db: &ContentDb,
    w: &WeaponDef,
    rule: A2SpecialDef,
    caster: &Entity,
    target: &Entity,
    dip: Diplomacy<'_>,
    reach: Option<Fixed>,
    // The owner the target of a converted Mine attack shows: the engine asks that one.
    mine: Option<PlayerId>,
) -> bool {
    let relation = dip.view(caster.owner, mine.unwrap_or(target.owner));
    // The unit clicked to start an area launcher is judged by the weapon's target masks.
    let condition = (w.area_launcher && rule.target == A2Target::Immediate)
        .then(|| hit_condition(db, w, rule.hit_condition, relation, target));
    judged(db, w, rule, caster, target, relation, condition, mine.is_some())
        && (rule.effect.is_ram() || reach.is_none_or(|reach| a1::in_range(caster.pos, target.pos, reach)))
}

/// [`target_ok`] but for the reach, after `condition` ([`allowed`]).
#[allow(clippy::too_many_arguments)]
pub(super) fn judged(
    db: &ContentDb, w: &WeaponDef, rule: A2SpecialDef, caster: &Entity, target: &Entity, relation: Relation,
    condition: Option<Condition>, mine: bool,
) -> bool {
    target.hull[0] > Fixed::ZERO
        && !target.is_unfinished()
        && db.unit(target.def).is_some_and(|def| {
            valid_def(w, def) && (allowed(db, w, rule, db.unit(caster.def), def, relation, condition) || mine && neutral_passes(def, relation)
                || (matches!(rule.effect, A2Effect::TractorBeam(_)) && target.kind == EntityKind::Craft
                    && crate::ferengi::has_role(db, caster, sta_content::def::FerengiRole::Scavenger)))
        })
        // A condition that decides alone has asked for the cloak where it matters.
        && (condition == Some(Condition::Take) || target.owner == caster.owner || !target.flags.contains(UnitFlags::CLOAKED))
}

/// [`target_ok`] with the reach of [`special_in_reach`] (a ram needs none): the test for an
/// ordered special, the automatic picks and the units a special's area takes.
pub(crate) fn target_in_reach(db: &ContentDb, w: &WeaponDef, rule: A2SpecialDef, caster: &Entity, t: &Entity, dip: Diplomacy<'_>, range: Fixed) -> bool {
    target_ok(db, w, rule, caster, t, dip, None, None) && (rule.effect.is_ram() || special_in_reach(db, caster, t, range))
}

/// Whether unit `t` is within the special's `range` of `caster` for an order to take: the
/// weapons' reach under `fire_reach_radii` (the engine's special shot runs the same test,
/// read from the executables, static; acceptance beyond bare range seen on the stock Armada II
/// bench), otherwise centre to centre on the map plane.
pub(crate) fn special_in_reach(db: &ContentDb, caster: &Entity, t: &Entity, range: Fixed) -> bool {
    if db.features().fire_reach_radii {
        crate::combat::weapons::in_fire_reach(db, caster, t, range)
    } else {
        a1::in_range(caster.pos, t.pos, range)
    }
}

/// `special_order_approach`: whether the craft closes in on a target out of reach of its special of `range`, as far as the
/// view shows it. A weapon without a range is never held for it ([`Sim::a2_special_hold_valid`]).
pub(in crate::specials) fn closes_in(db: &ContentDb, u: &UnitView, range: Fixed) -> bool {
    db.features().special_order_approach && range > Fixed::ZERO
        && db.unit(u.def).is_some_and(|def| EntityKind::of_def(def) == EntityKind::Craft && def.movement.max_speed > Fixed::ZERO)
        && !u.flags.contains(UnitFlags::ENGINES_OFF)
}

/// [`special_in_reach`] as far as the view shows it.
pub(in crate::specials) fn view_in_reach(db: &ContentDb, u: &UnitView, t: &UnitView, range: Fixed) -> bool {
    if db.features().fire_reach_radii {
        let centre = |v: &UnitView| (v.def, crate::avoid::centre_at(db, v.def, v.pos, v.heading));
        crate::combat::weapons::in_radii_reach(db, centre(u), centre(t), range)
    } else {
        a1::in_range(u.pos, t.pos, range)
    }
}

/// Check the local cursor pick against the same target masks and range as the sim.
pub fn a2_special_target_ok(
    view: &WorldView,
    db: &ContentDb,
    unit: EntityId,
    slot: u8,
    target: Target,
) -> bool {
    let Some(u) = view.unit(unit) else {
        return false;
    };
    let Some((mount, w, rule)) = db.unit(u.def).and_then(|def| weapon_at_with(db, def, slot, view.a1_specials.assimilated_for(unit))) else {
        return false;
    };
    let reaches = |at, from_centre: &dyn Fn() -> bool| nodes::reaches_in_view(db, u, mount, w, at, from_centre);
    let target = if terrain_artillery(w, rule) && let Target::Entity(id) = target {
        let Some(target) = view.unit(id).filter(|t| t.hull[0] > Fixed::ZERO && !t.flags.contains(UnitFlags::DYING)) else {
            return false;
        };
        if !view.visibility.is_empty() && !view.visible_to(u.owner).iter().any(|t| t.id == id) {
            return false;
        }
        Target::Point(target.pos)
    } else {
        target
    };
    let closes_in = closes_in(db, u, w.range);
    match (rule.target, target) {
        (A2Target::Immediate, Target::None) => true,
        (A2Target::Point, Target::Point(at)) => closes_in || reaches(at, &|| a1::in_range(u.pos, at, w.range)),
        (A2Target::Entity, Target::Entity(id)) => view.unit(id).is_some_and(|t| {
            let relation = if u.owner == t.owner {
                Relation::Ally
            } else {
                view.player(u.owner)
                    .and_then(|p| p.relations.iter().find(|r| r.0 == t.owner))
                    .map_or(Relation::Neutral, |r| r.1)
            };
            t.hull[0] > Fixed::ZERO
                && t.progress.is_none_or(|p| p >= Fixed::ONE)
                && (!matches!(rule.effect, A2Effect::TractorBeam(_)) || (u.id != id
                    && (matches!(w.federation, Some(sta_content::FederationWeaponDef::OmegaTractor))
                        || t.flags.contains(UnitFlags::ENGINES_OFF)
                        || view.appearance.systems(id).and_then(|systems| systems[0]).is_some_and(|engines| !engines.enabled))))
                && !(is_tech_assimilation(rule) && view.script_reads.no_decommission.binary_search(&id).is_ok())
                && (t.owner == u.owner || !t.flags.contains(UnitFlags::CLOAKED))
                && (view.visibility.is_empty()
                    || view
                        .visibility
                        .binary_search_by_key(&u.owner, |row| row.0)
                        .is_ok_and(|i| view.visibility[i].1.binary_search(&id).is_ok()))
                && db
                    .unit(t.def)
                    .is_some_and(|def| valid_def(w, def) && allowed(db, w, rule, db.unit(u.def), def, relation, None))
                && (rule.effect.is_ram() || closes_in || reaches(t.pos, &|| view_in_reach(db, u, t, w.range)))
        }),
        _ => false,
    }
}

fn is_tech_assimilation(rule: A2SpecialDef) -> bool {
    matches!(rule.effect, A2Effect::Stock(StockSpecial::Beam { effect: sta_content::stock_special::Beam::TechAssimilation { .. }, .. }))
}

impl Sim {
    /// Whether `target` is within the reach of `id`'s special in `slot` (see [`special_in_reach`]).
    pub(crate) fn a2_special_in_reach(&self, db: &ContentDb, id: EntityId, slot: u8, target: Target) -> bool {
        let Some(caster) = self.units.get(id) else { return false };
        let Some((_, w, rule)) = db.unit(caster.def).and_then(|def| ordered_at(db, def, slot, self.specials.assimilated(id))) else { return false };
        match target {
            // The artillery fires at the unit's place, as at any point.
            Target::Entity(t) if rule.own().is_some_and(|rule| terrain_artillery(w, rule)) => self.units.get(t).is_some_and(|t| a1::in_range(caster.pos, t.pos, w.range)),
            Target::Entity(t) => self.units.get(t).is_some_and(|t| special_in_reach(db, caster, t, w.range)),
            Target::Point(at) => a1::in_range(caster.pos, at, w.range),
            Target::None => true,
        }
    }

    /// Whether the `validTargets` of `id`'s special in `slot` keeps it from firing at `target`. The engine's
    /// special shot asks it first and leaves the order standing: the order is accepted, the craft closes in and
    /// does not fire until another order or the target's loss ends it (read from the hooks and the executable,
    /// static).
    pub(crate) fn a2_special_refuses(&self, db: &ContentDb, id: EntityId, slot: u8, target: Target) -> bool {
        let Target::Entity(target) = target else { return false };
        let weapon = self.units.get(id).and_then(|u| db.unit(u.def))
            .and_then(|def| ordered_at(db, def, slot, self.specials.assimilated(id)));
        let Some(((_, w, _), t)) = weapon.zip(self.units.get(target)) else { return false };
        !crate::combat::hit_roll::valid_target(db, w, t)
    }

    /// The tech assimilation weapon's `CanAttack` refuses a target that may not be
    /// decommissioned (read from the executable, static).
    pub(in crate::specials) fn assimilation_refused(&self, rule: A2SpecialDef, target: EntityId) -> bool {
        is_tech_assimilation(rule) && self.switches.get(target).no_decommission
    }

    pub(super) fn tractor_target_disabled(&self, db: &ContentDb, w: &WeaponDef, caster: &Entity, target: EntityId) -> bool {
        if crate::ferengi::has_role(db, caster, sta_content::def::FerengiRole::Scavenger) {
            return self.is_derelict(target) == Some(true);
        }
        self.is_match_flag(target)
            || matches!(w.federation, Some(sta_content::FederationWeaponDef::OmegaTractor))
            || self.subsystem_state(target, Subsystem::Engines).is_some_and(|(online, _)| !online)
    }
}
