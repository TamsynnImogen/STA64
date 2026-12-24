//! Fleet Operations 4 CannonImp target count, eligibility and loop memory.

use sta_content::{ContentDb, WeaponDef};
use sta_core::{EntityId, Fixed, Tick};

use crate::{Rng, relations::Diplomacy, view::{Relation, UnitFlags}, world::{Entities, Entity, EntityKind}};

use super::weapons::{ArcGate, Weapons, flat};

pub(crate) type Record = Vec<((EntityId, u8), Vec<EntityId>)>;

impl Weapons {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn cannon_targets<'a>(&mut self, tick: Tick, db: &ContentDb, units: &'a Entities, owner: &'a Entity,
        weapon: &WeaponDef, mount: u8, arc: ArcGate, primary: Option<&'a Entity>,
        // Whether a node of the mount can fire at the candidate (`validTargets` and the line of fire): one it cannot
        // fire at takes no place in the count (read from the hooks, static).
        clear: &dyn Fn(&Entity) -> bool,
        diplomacy: Diplomacy<'_>, perception: &crate::world::Table<sta_core::PlayerId>, seen: Option<&[EntityId]>, range: Fixed, affordable: usize, rng: &mut Rng) -> Vec<&'a Entity> {
        let Some(rule) = weapon.cannon_targets else { return primary.into_iter().collect(); };
        let primary = if rule.self_target { Some(owner) } else { primary };
        if rule.primary && primary.is_none() { return Vec::new(); }
        let key = (owner.id, mount);
        if self.cannon_cycles.get(&key).and_then(|progress| progress.reset_at).is_some_and(|reset| tick >= reset) {
            self.cannon_history.remove(&key);
        }
        let extra = if rule.extra == 0 { 0 } else { rng.next_u64() % (u64::from(rule.extra) + 1) };
        let count = ((i64::from(rule.base) + extra as i64).max(0) as usize).min(affordable);
        if count == 0 { return Vec::new(); }
        let mut selected: Vec<_> = primary.filter(|_| rule.primary).into_iter().collect();
        if selected.len() >= count { return selected; }
        let quota = count - selected.len();
        let radius = db.unit(owner.def).map_or(Fixed::ZERO, |def| def.radius);
        let mut candidates: Vec<_> = units.iter().filter_map(|candidate| {
            if candidate.id == owner.id || selected.iter().any(|unit| unit.id == candidate.id)
                || !matches!(candidate.kind, EntityKind::Craft | EntityKind::Station) || candidate.hull[0] <= Fixed::ZERO
                || candidate.flags.contains(UnitFlags::DYING) || candidate.is_unfinished() || self.screened(owner.id, candidate.id)
                || !arc.allows(owner, candidate.pos)
            { return None; }
            let def = db.unit(candidate.def)?;
            if def.hidden || def.fleet_policy.ignored_target { return None; }
            let perceived = perception.get(candidate.id).copied().unwrap_or(candidate.owner);
            let relation = diplomacy.view(owner.owner, perceived);
            let relation_ok = match rule.relation {
                1 => true,
                2 => relation != Relation::Ally,
                3 => relation != Relation::Enemy,
                5 => relation == Relation::Ally,
                6 => candidate.owner == owner.owner && relation == Relation::Ally,
                _ => relation == Relation::Enemy,
            };
            let cloaked = candidate.flags.contains(UnitFlags::CLOAKED);
            let valid = !def.invalid_as_target && (cloaked && rule.cloaked != 0
                || seen.is_none_or(|keys| keys.binary_search(&candidate.id).is_ok()));
            let invalid_ok = match rule.invalid { 1 => true, 2 => !valid, _ => valid };
            let cloak_ok = match rule.cloaked { 1 => true, 2 => cloaked, _ => !cloaked };
            let distance = flat(owner.pos, candidate.pos).1;
            (relation_ok && invalid_ok && cloak_ok && distance <= range + radius + def.radius && clear(candidate)).then_some((candidate, distance))
        }).collect();
        if rule.closest { candidates.sort_unstable_by_key(|(entity, distance)| (*distance, entity.id)); }
        if !rule.repeat_targets {
            selected.extend(candidates.into_iter().take(quota).map(|(target, _)| target));
            return selected;
        }
        let history = self.cannon_history.entry(key).or_default();
        let available: Vec<_> = candidates.iter().filter(|(target, _)| history.binary_search(&target.id).is_err())
            .take(quota).map(|(target, _)| *target).collect();
        let primary_count = selected.len();
        selected.extend(available);
        if selected.len() < count && selected.len() - primary_count < candidates.len() {
            history.clear();
            for (target, _) in candidates {
                if !selected.iter().any(|unit| unit.id == target.id) { selected.push(target); }
                if selected.len() == count { break; }
            }
        }
        history.extend(selected[primary_count..].iter().map(|target| target.id));
        history.sort_unstable();
        history.dedup();
        if history.is_empty() { self.cannon_history.remove(&key); }
        selected
    }

    pub(crate) fn cannon_history_rec(&self) -> Record {
        self.cannon_history.iter().map(|(&mount, targets)| (mount, targets.clone())).collect()
    }

    pub(crate) fn restore_cannon_history(&mut self, rows: Record, units: &Entities, db: Option<&ContentDb>) -> Option<()> {
        if !rows.windows(2).all(|rows| rows[0].0 < rows[1].0) { return None; }
        for ((id, mount), targets) in rows {
            let db = db?;
            let def = db.unit(units.get(id)?.def)?;
            let weapon = db.weapon(def.hardpoints.get(usize::from(mount))?.weapon.key)?;
            if !weapon.cannon_targets.is_some_and(|rule| rule.repeat_targets) || targets.is_empty()
                || !targets.windows(2).all(|targets| targets[0] < targets[1]) || !targets.iter().all(|&id| units.contains(id))
            { return None; }
            self.cannon_history.insert((id, mount), targets);
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_content::{DefRef, Hardpoint, Profile, UnitDef, WeaponKind, def::CannonTargets};
    use sta_core::{PlayerId, TeamId, Vec3};

    /// The target rule is read in every profile that has the Fleet Operations hook, so a snapshot
    /// taken in any of them carries history rows and restores them (#1866: only one profile did).
    #[test]
    fn area_cannon_chooses_the_closest_unvisited_enemies_then_retries() {
        for profile in [Profile::FleetOps4, Profile::Fo4, Profile::Fo3] {
            area_cannon_round_trip(profile);
        }
    }

    fn area_cannon_round_trip(profile: Profile) {
        let mut armament = WeaponDef::new("fixture_burst", "cannonimp", WeaponKind::Beam);
        armament.cannon_targets = Some(CannonTargets { base: 1, extra: 0, primary: false, repeat_targets: true,
            self_target: false, closest: true, relation: 4, invalid: 0, cloaked: 0 });
        let mut craft = UnitDef::new("fighter_fixture", "craft");
        craft.hull = Fixed::from_int(40);
        craft.hardpoints.push(Hardpoint { weapon: DefRef::new("fixture_burst"), node: String::new(), arc: None });
        let db = ContentDb::builder().profile(profile).features(profile.features()).weapon(armament).unit(craft).build().unwrap();
        let craft = db.unit(db.key("fighter_fixture").unwrap()).unwrap();
        let armament = db.weapon(db.key("fixture_burst").unwrap()).unwrap();
        let mut units = Entities::default();
        let mut spawn = |player, z| units.spawn(Entity::from_def(craft, db.features(), PlayerId(player),
            Vec3 { z: Fixed::from_int(z), ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)));
        let source = spawn(0, 0);
        let distant = spawn(1, 20);
        let near = spawn(1, 10);
        spawn(0, 3);
        let seats = [(PlayerId(0), TeamId(0)), (PlayerId(1), TeamId(1))];
        let relations = Default::default();
        let diplomacy = Diplomacy::new(&seats, &relations);
        let mut weapons = Weapons::default();
        let mut rng = Rng::new(3);
        let mut fire = |weapons: &mut Weapons, tick| weapons.cannon_targets(tick, &db, &units, units.get(source).unwrap(), armament, 0,
            Default::default(), None, &|_| true, diplomacy, &Default::default(), None, Fixed::from_int(30), usize::MAX, &mut rng).iter().map(|u| u.id).collect::<Vec<_>>();
        assert_eq!(fire(&mut weapons, 0), [near]);
        assert_eq!(fire(&mut weapons, 1), [distant]);
        // Visited near first, then distant: the rows are kept sorted by id, which is the reverse.
        let mut midway = Weapons::default();
        midway.restore_cannon_history(weapons.cannon_history_rec(), &units, Some(&db)).unwrap();
        assert_eq!(weapons.cannon_history_rec(), [((source, 0), vec![distant, near])]);
        assert_eq!(midway.cannon_history_rec(), weapons.cannon_history_rec());
        assert_eq!(fire(&mut weapons, 2), [near]);
        let mut restored = Weapons::default();
        restored.restore_cannon_history(weapons.cannon_history_rec(), &units, Some(&db)).unwrap();
        assert_eq!(weapons.cannon_history_rec(), restored.cannon_history_rec());
    }

    /// A candidate the mount cannot fire at takes no place in the count: the next one gets the shot.
    #[test]
    fn a_candidate_without_a_shot_leaves_its_place_to_the_next() {
        let mut armament = WeaponDef::new("fixture_burst", "cannonimp", WeaponKind::Beam);
        armament.cannon_targets = Some(CannonTargets { base: 1, extra: 0, primary: false, repeat_targets: false,
            self_target: false, closest: true, relation: 4, invalid: 0, cloaked: 0 });
        let craft = |name: &str| {
            let mut craft = UnitDef::new(name, "craft");
            craft.hull = Fixed::from_int(40);
            craft.hardpoints.push(Hardpoint { weapon: DefRef::new("fixture_burst"), node: String::new(), arc: None });
            craft
        };
        let db = ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features()).weapon(armament)
            .unit(craft("fighter_fixture")).build().unwrap();
        let def = db.unit(db.key("fighter_fixture").unwrap()).unwrap();
        let armament = db.weapon(db.key("fixture_burst").unwrap()).unwrap();
        let mut units = Entities::default();
        let mut spawn = |player, z| units.spawn(Entity::from_def(def, db.features(), PlayerId(player),
            Vec3 { z: Fixed::from_int(z), ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)));
        let (source, near, distant) = (spawn(0, 0), spawn(1, 10), spawn(1, 20));
        let seats = [(PlayerId(0), TeamId(0)), (PlayerId(1), TeamId(1))];
        let relations = Default::default();
        let pick = |clear: &dyn Fn(&Entity) -> bool| Weapons::default().cannon_targets(0, &db, &units, units.get(source).unwrap(), armament, 0,
            Default::default(), None, clear, Diplomacy::new(&seats, &relations), &Default::default(), None, Fixed::from_int(30), usize::MAX, &mut Rng::new(3))
            .iter().map(|u| u.id).collect::<Vec<_>>();
        assert_eq!(pick(&|_| true), [near]);
        assert_eq!(pick(&|unit| unit.id != near), [distant]);
    }
}
