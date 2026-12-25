//! Armada I's AIP support forces. The general planner supplies spare ships
//! and the tactical guard and scout orders carry out the assignments.

use super::{BTreeSet, Command, DEFEND_RADIUS, EntityId, Fixed, Foe, Order, OrderKey, Own, Role, SkirmishController, Tick, dist};
use super::a1_goals::Geography;
use super::rules::Planner;

impl SkirmishController {
    pub(super) fn assign_a1_support(
        &mut self, tick: Tick, own: &[Own], foes: &[Foe], spare: &[Own], geography: &Geography, out: &mut Vec<Command>,
    ) -> BTreeSet<EntityId> {
        let mut assigned = BTreeSet::new();
        if Planner::of(self.cfg.content.profile()) != Planner::ArmadaOne || spare.is_empty() {
            return assigned;
        }
        let (explore, escort) = (self.cfg.params.exploration, self.cfg.params.escorts);
        // Evaluate the higher priority first when these two roles compete for ships.
        for scouting in [explore.priority >= escort.priority, explore.priority < escort.priority] {
            if scouting && explore.priority > 0 && explore.limit > 0 && explore.max > 0 {
                let scouts: Vec<_> = spare.iter().filter(|ship| {
                    ship.finished && !assigned.contains(&ship.id) && self.cfg.content.unit(ship.def)
                        .is_some_and(|def| def.raw.bool("scout") == Some(true))
                }).map(|ship| ship.id).take(explore.limit.saturating_mul(explore.max.max(explore.min))).collect();
                if scouts.len() >= explore.min.max(1) {
                    let units: Vec<_> = scouts.iter().copied().filter(|id| self.orders.get(id) != Some(&OrderKey::Scout)).collect();
                    if !units.is_empty() {
                        self.issue(tick, out, units.clone(), Order::Scout { units }, Some(OrderKey::Scout), None);
                    }
                    assigned.extend(scouts);
                }
            } else if !scouting && escort.limit > 0 {
                // Construction rigs and freighters supply escort goals in Armada I
                // (read from the executable, static). The native escort goal uses
                // the ward's current sector and both empire distances.
                let rules = self.cfg.params.army_goals;
                let mut wards: Vec<_> = own.iter().filter(|unit| unit.finished && matches!(unit.role, Role::Rig | Role::Miner))
                    .map(|ward| {
                        let priority = i128::from(escort.priority) + geography.priority(ward.pos, rules);
                        let threats = foes.iter().filter(|foe| foe.armed && dist(ward.pos, foe.pos) <= Fixed::from_int(DEFEND_RADIUS)).count();
                        (ward, priority, threats)
                    })
                    .filter(|&(_, priority, _)| priority > 0)
                    .collect();
                wards.sort_unstable_by_key(|(ward, priority, threats)| (std::cmp::Reverse(*priority), std::cmp::Reverse(*threats), ward.id));
                for (ward, _, _) in wards.into_iter().take(escort.limit) {
                    let needed = escort.min.max(1);
                    let mut candidates: Vec<_> = spare.iter().filter(|ship| ship.finished && !assigned.contains(&ship.id)).collect();
                    candidates.sort_unstable_by_key(|ship| (dist(ship.pos, ward.pos), ship.id));
                    let ships: Vec<_> = candidates.into_iter().take(needed).map(|ship| ship.id).collect();
                    if ships.is_empty() || ships.len() < escort.min {
                        continue;
                    }
                    let key = OrderKey::Escort(ward.id);
                    let units: Vec<_> = ships.iter().copied().filter(|id| self.orders.get(id) != Some(&key)).collect();
                    if !units.is_empty() {
                        self.issue(tick, out, units.clone(), Order::Guard { units, ward: ward.id }, Some(key), None);
                    }
                    assigned.extend(ships);
                }
            }
        }
        assigned
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sta_content::{Aip, ContentDb, Profile, UnitDef};
    use sta_core::{PlayerId, Vec3};

    use super::*;
    use crate::skirmish::{Params, SkirmishConfig};

    #[test]
    fn the_aip_limits_support_goals_and_reserves_ships_from_waves() {
        let (defs, _) = sta_content::odf::load_with(
            Profile::Sta1Classic, &Default::default(), &["scout".into()],
            &mut |_, layer| (layer == 0).then(|| "classLabel = \"wingman\"\nunitName = \"Scout\"\nscout = 1".into()),
        ).unwrap();
        let scout = defs.units().next().unwrap().clone();
        let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic)
            .unit(scout).unit(UnitDef::new("ship", "craft")).build().unwrap());
        let (aip, warnings) = Aip::parse("support.aip", "
            int exploration_priority = 500;
            int MAX_EXEC_EXPLORE = 1;
            int escort_priority = 200;
            int MAX_EXEC_ESCORT = 1;
            int min_escort_force = 1;
            int max_escort_force = 2;
        ");
        assert!(warnings.is_empty());
        let cfg = SkirmishConfig {
            player: PlayerId(1), race: "test".into(), home: Vec3::ZERO,
            enemy_starts: Vec::new(), nodes: Vec::new(), map: None, seed: 8,
            content: db.clone(), params: Params::from_aip(&aip),
        };
        let point = |x| Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO };
        let unit = |id, name, x, role| Own {
            id: EntityId(id), def: db.key(name).unwrap(), pos: point(x),
            role, finished: true, welding: false,
        };
        let ships = [
            unit(1, "scout", 0, Role::Warship),
            unit(2, "ship", 100, Role::Warship),
            unit(3, "ship", 800, Role::Warship),
        ];
        let wards = [unit(4, "ship", 80, Role::Miner), unit(5, "ship", 5000, Role::Rig)];
        let threat = Foe { id: EntityId(10), pos: point(4900), armed: true, base: false,
            intrinsic_value: Fixed::ZERO, strength: Fixed::ZERO };
        let foes = [threat, Foe { id: EntityId(11), ..threat }];
        let mut ai = SkirmishController::new(cfg);
        let mut orders = Vec::new();
        let selected = ai.assign_a1_support(1, &wards, &foes, &ships, &Geography::default(), &mut orders);
        assert_eq!(selected, BTreeSet::from([EntityId(1), EntityId(3)]));
        assert!(matches!(orders.as_slice(), [
            Command { kind: sta_sim::command::CommandKind::Order(Order::Scout { units: scouts }), .. },
            Command { kind: sta_sim::command::CommandKind::Order(Order::Guard { units: guards, ward: EntityId(5) }), .. },
        ] if scouts == &[EntityId(1)] && guards == &[EntityId(3)]));
        orders.clear();
        assert_eq!(ai.assign_a1_support(2, &wards, &foes, &ships, &Geography::default(), &mut orders), selected);
        assert!(orders.is_empty());
    }
}
