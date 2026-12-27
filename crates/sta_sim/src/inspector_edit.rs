//! Paused map-inspector edits. Validate the whole request before replacing the
//! simulation so a rejected field cannot leave a partly edited object.

use sta_core::{EntityId, Fixed};

use crate::Sim;
use crate::command::Subsystem;
use crate::source::Inspection;
use crate::view::UnitFlags;
use crate::world::{EntityKind, NEUTRAL};

const SYSTEMS: [Subsystem; 5] = [
    Subsystem::Engines,
    Subsystem::Weapons,
    Subsystem::Shields,
    Subsystem::LifeSupport,
    Subsystem::Sensors,
];

const MAX_VALUE: Fixed = Fixed::from_int(1_000_000_000);

pub(crate) fn checked_capacity(caps: [Fixed; 4]) -> Option<Fixed> {
    let total = caps.into_iter().try_fold(0_i64, |sum, cap| {
        (cap >= Fixed::ZERO).then_some(())?;
        sum.checked_add(cap.to_bits())
    })?;
    (total <= MAX_VALUE.to_bits()).then_some(Fixed::from_bits(total))
}

impl crate::world::Shields {
    pub(crate) fn edited_pools(self, kind: EntityKind, authored: Option<[Fixed; 4]>, shields: [[Fixed; 2]; 4]) -> Option<Self> {
        let mut shield_edit = self;
        if !matches!(kind, EntityKind::Craft | EntityKind::Station)
            || !shields.into_iter().all(|[now, max]| now >= Fixed::ZERO && now <= max && max <= MAX_VALUE)
        {
            return None;
        }
        let caps = shields.map(|pool| pool[1]);
        shield_edit.max = match shield_edit.facing_template {
            Some(_) => checked_capacity(caps)?,
            None => caps[0],
        };
        if kind == EntityKind::Craft && shield_edit.has_quad_template() {
            if caps.iter().any(|cap| *cap <= Fixed::ZERO) { return None; }
            // Retain an existing template through current-only edits after an upgrade.
            if caps != self.caps() {
                shield_edit.instance_facings = Some(caps) != authored;
                shield_edit.facing_template = Some(caps);
            }
        }
        if caps != shield_edit.caps()
            || (!shield_edit.directional && shields.iter().any(|&p| p != shields[0]))
        {
            return None;
        }
        shield_edit.now = if shield_edit.directional { shields.map(|p| p[0]) }
            else { [shields[0][0], Fixed::ZERO, Fixed::ZERO, Fixed::ZERO] };
        Some(shield_edit)
    }
}

impl Sim {
    /// Can this object represent the four imported [current, maximum] pairs?
    pub fn accepts_shield_pools(&self, id: EntityId, pools: [[Fixed; 2]; 4]) -> bool {
        let Some(unit) = self.units.get(id) else { return false };
        let Some(def) = self.content.as_ref().and_then(|db| db.unit(unit.def)) else { return false };
        unit.shields.edited_pools(unit.kind, def.shield_facings, pools).is_some()
    }

    pub(crate) fn inspect_placement(&mut self, inspection: Inspection) -> Option<EntityId> {
        let Inspection {
            id,
            owner,
            at,
            heading,
            label,
            name,
            properties,
        } = inspection;
        let db = self.content.as_deref()?;
        let unit = self.units.get(id)?;
        let def = db.unit(unit.def)?;
        if (owner != NEUTRAL && !owner.is_player())
            || unit.progress.is_some()
            || unit.flags.contains(UnitFlags::DYING)
            || unit.flags.contains(UnitFlags::DOCKED)
            || name
                .as_ref()
                .is_some_and(|name| name.len() > crate::switches::MAX_NAME_BYTES)
            || heading == (Fixed::ZERO, Fixed::ZERO)
            || heading.0 < -Fixed::ONE
            || heading.0 > Fixed::ONE
            || heading.1 < -Fixed::ONE
            || heading.1 > Fixed::ONE
        {
            return None;
        }
        let pair = |[now, max]: [Fixed; 2]| {
            now >= Fixed::ZERO && max >= Fixed::ZERO && now <= max && max <= MAX_VALUE
        };
        if properties.hull.is_some_and(|p| !pair(p))
            || properties
                .crew
                .is_some_and(|p| unit.crew.is_none() || !pair(p))
        {
            return None;
        }
        let shield_edit = match properties.shields {
            Some(pools) => Some(unit.shields.edited_pools(unit.kind, def.shield_facings, pools)?),
            None => None,
        };
        if let Some(energy) = properties.energy {
            let cap = self.specials.pool(id, def)?.max;
            if energy < Fixed::ZERO
                || energy > cap
                || properties.hull.unwrap_or(unit.hull)[0] <= Fixed::ZERO
            {
                return None;
            }
        }
        if let Some(health) = properties.systems
            && (!matches!(unit.kind, EntityKind::Craft | EntityKind::Station)
                || properties.hull.unwrap_or(unit.hull)[0] <= Fixed::ZERO
                || health.iter().enumerate().any(|(n, &f)| {
                    f < Fixed::ZERO
                        || f > Fixed::ONE
                        || (def.system_hit_points[n] <= Fixed::ZERO && f != Fixed::ONE)
                }))
        {
            return None;
        }
        if properties
            .perceived_owner
            .is_some_and(|owner| !crate::perception::representable(owner))
            || properties
                .systems_enabled
                .iter()
                .enumerate()
                .any(|(n, value)| {
                    value.is_some()
                        && (def.system_hit_points[n] <= Fixed::ZERO
                            || !matches!(unit.kind, EntityKind::Craft | EntityKind::Station))
                })
        {
            return None;
        }
        if let Some(amount) = properties.resource {
            let node = self.node_view().into_iter().find(|row| row.entity == id)?;
            if amount < Fixed::ZERO
                || amount > node.start
                || (node.infinite && amount != node.start)
            {
                return None;
            }
        }
        if let Some(population) = properties.population
            && (def.planet_role != Some(sta_content::PlanetRole::Producer)
                || properties.hull.unwrap_or(unit.hull)[0] <= Fixed::ZERO
                || population < Fixed::ZERO
                || population > MAX_VALUE)
        {
            return None;
        }

        // Editor-only ownership deliberately admits inactive authored seats.
        // All other failures were checked above, and this clone makes the
        // transaction indivisible if a module setter still declines it.
        let mut next = self.clone();
        let actor = next.units.get_mut(id)?;
        let transfer = actor.owner != owner;
        if transfer || actor.pos != at || actor.heading != heading {
            actor.owner = owner;
            actor.pos = at;
            actor.heading = crate::world::unit_heading(heading);
            actor.target = None;
            actor.speed = Fixed::ZERO;
            actor.omega = Fixed::ZERO;
            next.movement.clear(id);
        }
        if transfer {
            if next.perception.get(id) == Some(&owner) {
                next.perception.remove(id);
            }
            // Not `transfer_owner`: the editor also hands over what a match does not (props, resources,
            // wrecks), to authored seats that are not in play, and keeps the class it was asked for.
            next.part_with_old_side(id, owner);
            next.refresh_ship_upgrades();
        }
        if let Some(race) = properties.race.as_deref() {
            if race.is_empty() {
                next.attrs.remove(id);
            } else {
                let race = next
                    .known_race(race)
                    .filter(|race| race.len() <= crate::attrs::MAX_RACE_BYTES)?;
                next.attrs.set_race(id, &race);
            }
        }
        // Map authors can set an identity for an authored seat that is inactive in test play.
        if let Some(perceived) = properties.perceived_owner {
            if perceived == owner {
                next.perception.remove(id);
            } else {
                next.perception.insert(id, perceived);
            }
        }
        if let Some(on) = properties.immortal {
            let actor = next.units.get_mut(id)?;
            actor.flags = actor.flags.with(UnitFlags::IMMORTAL, on);
        }
        if let Some(label) = label {
            if label.is_empty() {
                next.labels.remove(id);
            } else {
                next.labels.insert(id, label);
            }
        }
        if let Some(name) = name {
            next.switches
                .edit(id, |row| row.name = (!name.is_empty()).then_some(name));
        }
        if let Some(hull) = properties.hull {
            next.units.get_mut(id)?.hull = hull;
        }
        if let Some(crew) = properties.crew {
            next.units.get_mut(id)?.crew = Some(crew);
        }
        // A shield switch may clear the pools. Set switches before applying
        // explicit pool values so loading a map reproduces its authored state.
        for (sub, enabled) in SYSTEMS.into_iter().zip(properties.systems_enabled) {
            if let Some(enabled) = enabled
                && !next.edit_subsystem_switch(id, sub, enabled)
            {
                return None;
            }
        }
        if let Some(shields) = shield_edit {
            next.units.get_mut(id)?.shields = shields;
            for pool in 0..4 {
                next.zero_shield_holds.clear_pool(id, pool);
            }
        }
        if let Some(energy) = properties.energy {
            let db = next.content.as_deref()?;
            if !next.specials.set_energy(&next.units, db, id, energy) {
                return None;
            }
        }
        if let Some(health) = properties.systems {
            for (n, sub) in SYSTEMS.into_iter().enumerate() {
                let cap = def.system_hit_points[n];
                if cap <= Fixed::ZERO {
                    continue;
                }
                let (_, old) = next.subsystem_state(id, sub)?;
                let desired = cap * (Fixed::ONE - health[n]);
                if !next.edit_subsystem_damage(id, sub, desired - old) {
                    return None;
                }
            }
        }
        if let Some(amount) = properties.resource {
            next.economy.edit_node_amount(id, amount);
        }
        if let Some(population) = properties.population
            && !next.edit_planet_population(id, population)
        {
            return None;
        }
        *self = next;
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sta_content::MapDef;

    use crate::WorldSource;
    use crate::setup::{GameOptions, GameSetup};
    use crate::source::{ObjectProperties, PlacementEdit};
    use sta_core::{PlayerId, Vec3};

    use super::*;

    #[test]
    fn map_quad_capacities_survive_edits_healing_and_snapshot() {
        let n = Fixed::from_int;
        let mut craft = sta_content::UnitDef::new("quad", "craft");
        craft.hull = n(100);
        craft.shield_facings = Some([n(25); 4]);
        craft.shields.max = n(100);
        let mut features = sta_content::Features::default();
        features.directional_shields = true;
        let db = Arc::new(sta_content::ContentDb::builder().features(features).unit(craft).build().unwrap());
        let mut map = MapDef::empty();
        let placement = sta_content::MapObject { odf: "quad".into(), owner: Some(0), pos: Vec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE), label: None, initial: None };
        map.objects.extend([placement.clone(), placement]);
        let pools = [[3, 10], [2, 20], [1, 30], [0, 40]].map(|p| p.map(n));
        map.quad_shields.insert(0, pools);
        let setup = GameSetup { seed: 42, content: db.clone(), map: Arc::new(map), players: vec![], options: Default::default() };
        let log = crate::replay::Replay::new(&setup);
        let reopened = crate::replay::Replay::decode(&log.encode()).unwrap();
        assert_eq!(reopened.map.quad_shields, setup.map.quad_shields);
        let mut sim = Sim::from_setup(&setup);
        let ids: Vec<_> = sim.units.iter().map(|u| u.id).collect();
        let id = ids[0];
        assert_eq!(sim.unit(id).unwrap().shields.view(), pools);
        assert_eq!(sim.unit(ids[1]).unwrap().shields.view(), [[n(25); 2]; 4]);
        let edit = |sim: &mut Sim, pools| sim.edit_placement(PlacementEdit::Inspect(Box::new(Inspection {
            id, at: Vec3::ZERO, owner: PlayerId(0), heading: (Fixed::ZERO, Fixed::ONE),
            label: None, name: None, properties: ObjectProperties { shields: Some(pools), ..Default::default() },
        })));
        let before = sim.digest();
        for invalid in [
            [[n(0), n(0)]; 4], [[n(3), n(2)]; 4], [[n(0), MAX_VALUE]; 4],
        ] {
            assert_eq!(edit(&mut sim, invalid), None);
            assert_eq!(sim.digest(), before);
        }
        let mut changed = pools;
        changed[1][1] = n(30);
        changed[2][1] = n(20);
        assert_eq!(edit(&mut sim, changed), Some(id));
        assert_ne!(sim.digest(), before, "equal total, different sector limits");
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        assert_eq!(restored.snapshot(), sim.snapshot());
        assert_eq!(restored.unit(id).unwrap().shields.view(), changed);
        for actor in [&mut restored, &mut sim] {
            assert!(actor.apply_edit(PlayerId::SCRIPT, &crate::command::Edit::Heal(id)));
            assert_eq!(actor.unit(id).unwrap().shields.view(), changed.map(|p| [p[1]; 2]));
            actor.step(&[]);
        }
        assert_eq!(sim.digest(), restored.digest());
    }

    #[test]
    fn invalid_inspector_field_leaves_all_simulation_state_untouched() {
        let content = Arc::new(sta_content::fake::db());
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 1,
            map: Arc::new(MapDef::empty()),
            content: content.clone(),
            players: Vec::new(),
            options: GameOptions::default(),
        });
        let id = sim
            .spawn_def(
                content.key("fx_cruiser").unwrap(),
                PlayerId(0),
                Vec3::ZERO,
                (Fixed::ZERO, Fixed::ONE),
            )
            .unwrap();
        let before = sim.digest();
        let mut properties = ObjectProperties {
            hull: Some([Fixed::from_int(50), Fixed::from_int(100)]),
            ..ObjectProperties::default()
        };
        properties.shields = Some([
            [Fixed::from_int(10), Fixed::from_int(20)],
            [Fixed::from_int(10), Fixed::from_int(21)],
            [Fixed::from_int(10), Fixed::from_int(20)],
            [Fixed::from_int(10), Fixed::from_int(20)],
        ]);
        assert_eq!(
            sim.edit_placement(PlacementEdit::Inspect(Box::new(Inspection {
                id,
                owner: PlayerId(7),
                at: Vec3::from_f32([10.0, 0.0, 0.0]),
                heading: (Fixed::ONE, Fixed::ZERO),
                label: Some("new label".into()),
                name: Some("New name".into()),
                properties,
            }))),
            None
        );
        assert_eq!(sim.digest(), before);
        assert_eq!(sim.tick, 0);
        assert_eq!(sim.units.get(id).unwrap().owner, PlayerId(0));
        assert!(sim.labels.get(id).is_none());

        sim.labels.insert(id, "existing label".into());
        assert_eq!(
            sim.edit_placement(PlacementEdit::Inspect(Box::new(Inspection {
                id,
                owner: PlayerId(7),
                at: Vec3::from_f32([10.0, 0.0, 0.0]),
                heading: (Fixed::ONE, Fixed::ZERO),
                label: None,
                name: None,
                properties: ObjectProperties::default(),
            }))),
            Some(id)
        );
        assert_eq!(sim.tick, 0);
        assert_eq!(sim.units.get(id).unwrap().owner, PlayerId(7));
        assert_eq!(
            sim.labels.get(id).map(String::as_str),
            Some("existing label")
        );
    }
}
