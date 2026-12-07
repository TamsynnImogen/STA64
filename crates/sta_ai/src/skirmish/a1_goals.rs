//! Armada I strategic goal selection on the shipped tactical grid.

use std::cmp::Reverse;

use sta_content::{Aip, ContentDb, UnitDef};

use super::{BTreeMap, Fixed, Foe, Own, Vec3, dist};

// The stock strategic AI configuration uses 400 world units per goal cell.
const CELL: i128 = Fixed::from_int(400).to_bits() as i128;
const RELAXATION_CYCLES: usize = 2;
const MIN_SPREAD: Fixed = Fixed::from_int(25);
const RELAXATION: Fixed = Fixed::from_bits(3_435_973_837); // 0.8
const DIAGONAL: Fixed = Fixed::from_bits(6_055_903_887); // 1.41

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArmyGoals {
    pub troop_limit: usize,
    pub base_limit: usize,
    pub defence_limit: usize,
    pub troop_priority: i64,
    pub base_priority: i64,
    pub defence_priority: i64,
    pub intrinsic_value_bonus: i64,
    pub resource_priority: i64,
    pub distance_from_home: i64,
    pub distance_from_enemy: i64,
    pub perimeter_priority: i64,
    pub max_matching_force_ratio: Fixed,
    pub distance_match_modifier: Fixed,
}

impl Default for ArmyGoals {
    fn default() -> Self {
        Self { troop_limit: 1000, base_limit: 1000, defence_limit: 1000,
            troop_priority: 1000, base_priority: 1500, defence_priority: 50,
            intrinsic_value_bonus: 500, resource_priority: 600,
            distance_from_home: 0, distance_from_enemy: 0, perimeter_priority: 0,
            max_matching_force_ratio: Fixed::from_f64(1.5), distance_match_modifier: Fixed::from_f64(-0.01) }
    }
}

impl ArmyGoals {
    pub(super) fn overlay(&mut self, aip: &Aip) {
        for (key, limit) in [
            ("MAX_EXEC_ATTACK", &mut self.troop_limit),
            ("MAX_EXEC_ATTACK_BASE", &mut self.base_limit),
            ("MAX_EXEC_DEFEND", &mut self.defence_limit),
        ] {
            if let Some(value) = aip.int(key).filter(|value| (0..=100_000).contains(value)) {
                *limit = value as usize;
            }
        }
        for (key, priority) in [
            ("attack_troops_priority", &mut self.troop_priority),
            ("attack_enemy_base_priority", &mut self.base_priority),
            ("defend_priority", &mut self.defence_priority),
            ("intrinsic_value_bonus", &mut self.intrinsic_value_bonus),
            ("resource_priority", &mut self.resource_priority),
            ("distance_from_home_priority_modifier", &mut self.distance_from_home),
            ("distance_from_enemy_priority_modifier", &mut self.distance_from_enemy),
            ("perimeter_priority", &mut self.perimeter_priority),
        ] {
            if let Some(value) = aip.int(key) {
                *priority = value;
            }
        }
        for (key, value) in [
            ("max_matching_force_ratio", &mut self.max_matching_force_ratio),
            ("distance_from_goal_match_modifier", &mut self.distance_match_modifier),
        ] {
            if let Some(authored) = aip.fixed(key) {
                *value = authored;
            }
        }
    }

    pub(super) fn attack_enabled(self) -> bool {
        self.troop_limit > 0 || self.base_limit > 0
    }
}

fn cell(pos: Vec3, origin: Vec3) -> (i64, i64) {
    let index = |at: Fixed, start: Fixed| {
        ((i128::from(at.to_bits()) - i128::from(start.to_bits())).div_euclid(CELL)) as i64
    };
    (index(origin.z, pos.z), index(pos.x, origin.x))
}

fn centre((row, col): (i64, i64), origin: Vec3) -> Vec3 {
    let offset = |index: i64| Fixed::from_bits((i128::from(index) * CELL + CELL / 2)
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64);
    Vec3 { x: origin.x + offset(col), y: origin.y, z: origin.z - offset(row) }
}

/// Both native empire maps count eight-neighbour steps from their starbase
/// sectors. An empire with no known base uses the largest distance on the map.
#[derive(Default)]
pub(super) struct Geography {
    pub origin: Vec3,
    home: Vec<(i64, i64)>,
    enemy: Vec<(i64, i64)>,
    no_base_distance: i128,
}

impl Geography {
    pub(super) fn new(bounds: (Vec3, Vec3), bases: impl Iterator<Item = Vec3>, foes: &[Foe]) -> Self {
        let (min, max) = bounds;
        let origin = Vec3 { z: max.z, ..min };
        let width = (i128::from(max.x.to_bits()) - i128::from(min.x.to_bits())).max(0);
        let height = (i128::from(max.z.to_bits()) - i128::from(min.z.to_bits())).max(0);
        Self {
            origin,
            home: bases.map(|at| cell(at, origin)).collect(),
            enemy: foes.iter().filter(|foe| foe.base).map(|foe| cell(foe.pos, origin)).collect(),
            no_base_distance: (width.max(height) + CELL - 1) / CELL,
        }
    }

    pub(super) fn priority(&self, at: Vec3, rules: ArmyGoals) -> i128 {
        let (row, col) = cell(at, self.origin);
        let distance_to = |empire: &[(i64, i64)]| empire.iter().map(|&(y, x)| {
            i128::from(row.abs_diff(y).max(col.abs_diff(x)))
        }).min().unwrap_or(self.no_base_distance);
        let home = distance_to(&self.home);
        let enemy = distance_to(&self.enemy);
        home * i128::from(rules.distance_from_home) + enemy * i128::from(rules.distance_from_enemy)
            + i128::from(if home == 1 { rules.perimeter_priority } else { 0 })
    }
}

/// The template's default applies when the ODF and its parents omit attackPower.
pub(super) fn combat_strength(def: &UnitDef, max_hull: Fixed) -> Fixed {
    def.attack_power.unwrap_or(Fixed::from_f64(0.5)) * max_hull
}

/// Armada I sums hostile strength per cell, then propagates the strongest nearby
/// signal. The two passes and their falloff come from the stock strategic AI data.
fn threat_map(foes: &[Foe], origin: Vec3) -> BTreeMap<(i64, i64), Fixed> {
    let mut strength = BTreeMap::new();
    for foe in foes {
        let total = strength.entry(cell(foe.pos, origin)).or_insert(Fixed::ZERO);
        *total = *total + foe.strength;
    }
    for _ in 0..RELAXATION_CYCLES {
        let mut next = strength.clone();
        for (&(row, col), &power) in strength.iter().filter(|&(_, power)| *power > MIN_SPREAD) {
            let adjacent = power * RELAXATION;
            let diagonal = adjacent / DIAGONAL;
            for (dy, dx, spread) in [(-1, 0, adjacent), (1, 0, adjacent), (0, -1, adjacent), (0, 1, adjacent),
                (-1, -1, diagonal), (-1, 1, diagonal), (1, -1, diagonal), (1, 1, diagonal)]
            {
                let pos = (row + dy, col + dx);
                let current = next.get(&pos).copied().unwrap_or(Fixed::ZERO);
                let strongest = current.max(spread);
                if strongest >= MIN_SPREAD {
                    next.insert(pos, strongest);
                } else {
                    next.remove(&pos);
                }
            }
        }
        strength = next;
    }
    strength
}

/// An occupied enemy sector has at most one goal. The `is_starbase` flag
/// determines which quota it uses (read from the executable, static).
pub(super) struct AttackGoal {
    score: i128,
    cell: (i64, i64),
    base: bool,
    foes: Vec<Foe>,
    centre: Vec3,
    required_force: Fixed,
}

impl AttackGoal {
    pub(super) fn target(&self, from: Vec3) -> Foe {
        *self.foes.iter().min_by_key(|foe| (!foe.base && self.base, !foe.armed, dist(from, foe.pos), foe.id))
            .expect("an occupied sector has a target")
    }

    pub(super) fn take_force(&self, ships: &mut Vec<Own>, db: &ContentDb, minimum: usize, modifier: Fixed) -> Vec<Own> {
        ships.sort_unstable_by_key(|ship| (Reverse(dist(ship.pos, self.centre) * modifier), ship.id));
        let mut force = Fixed::ZERO;
        for (index, ship) in ships.iter().enumerate() {
            if let Some(def) = db.unit(ship.def) {
                force = force + combat_strength(def, def.hull);
            }
            let count = index + 1;
            if count >= minimum && force >= self.required_force {
                return ships.drain(..count).collect();
            }
        }
        Vec::new()
    }
}

pub(super) fn attacks(foes: &[Foe], resources: &[Vec3], geography: &Geography, rules: ArmyGoals) -> Vec<AttackGoal> {
    if !rules.attack_enabled() {
        return Vec::new();
    }
    let origin = geography.origin;
    let threat = threat_map(foes, origin);
    let mut sectors = BTreeMap::<_, (Vec<Foe>, i128)>::new();
    for &foe in foes {
        sectors.entry(cell(foe.pos, origin)).or_default().0.push(foe);
    }
    for &at in resources {
        if let Some((_, count)) = sectors.get_mut(&cell(at, origin)) {
            *count += 1;
        }
    }
    let mut goals: Vec<_> = sectors.into_iter().filter_map(|(cell, (foes, resources))| {
        let bases = foes.iter().filter(|foe| foe.base).count() as i128;
        let base = bases > 0;
        let troops = foes.len() as i128 - bases;
        // Base goals discount their defenders. Both goal types sum the ODF
        // intrinsic values and resource sites in the sector (static reading).
        let troop_score = troops * i128::from(rules.troop_priority);
        let troop_score = if base { -troop_score } else { troop_score };
        let centre = centre(cell, origin);
        let whole = troop_score + bases * i128::from(rules.base_priority) + resources * i128::from(rules.resource_priority)
            + geography.priority(centre, rules);
        let value: i128 = foes.iter().map(|foe| i128::from(foe.intrinsic_value.to_bits())).sum();
        let scale = i128::from(Fixed::ONE.to_bits());
        let score = whole.saturating_mul(scale)
            .saturating_add(value.saturating_mul(i128::from(rules.intrinsic_value_bonus))) / scale;
        let required_force = threat.get(&cell).copied().unwrap_or(Fixed::ZERO) * rules.max_matching_force_ratio;
        (score > 0).then_some(AttackGoal { score, cell, base, foes, centre, required_force })
    }).collect();
    goals.sort_unstable_by_key(|goal| (Reverse(goal.score), goal.cell));
    let (mut base_left, mut troop_left) = (rules.base_limit, rules.troop_limit);
    goals.retain(|goal| {
        let remaining = if goal.base { &mut base_left } else { &mut troop_left };
        let enabled = *remaining > 0;
        *remaining = remaining.saturating_sub(1);
        enabled
    });
    goals
}

/// Keep the highest priority occupied home sectors that may request defence.
pub(super) fn defend(stations: &[Vec3], foes: &[Foe], radius: Fixed, geography: &Geography, rules: ArmyGoals) -> Vec<Vec3> {
    if rules.defence_limit == 0 || stations.is_empty() {
        return Vec::new();
    }
    let origin = geography.origin;
    let mut sectors = BTreeMap::<_, Vec<Vec3>>::new();
    for &station in stations {
        sectors.entry(cell(station, origin)).or_default().push(station);
    }
    let mut goals: Vec<_> = sectors.into_iter().filter_map(|(cell, stations)| {
        let threats = foes.iter().filter(|foe| foe.armed && stations.iter().any(|&station| dist(foe.pos, station) <= radius)).count();
        let score = threats as i128 * i128::from(rules.troop_priority)
            + stations.len() as i128 * i128::from(rules.defence_priority)
            + geography.priority(centre(cell, origin), rules);
        (threats > 0 && score > 0).then_some((Reverse(score), cell, stations))
    }).collect();
    goals.sort_unstable_by_key(|goal| (goal.0, goal.1));
    goals.into_iter().take(rules.defence_limit).flat_map(|goal| goal.2).collect()
}

#[cfg(test)]
mod tests {
    use sta_core::EntityId;

    use super::*;

    fn at(x: i32) -> Vec3 {
        Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }
    }

    fn foe(id: u32, x: i32, armed: bool, base: bool) -> Foe {
        Foe { id: EntityId(id), pos: at(x), armed, base, intrinsic_value: Fixed::ZERO, strength: Fixed::ZERO }
    }

    #[test]
    fn attack_limits_apply_to_different_kinds_of_occupied_sectors() {
        let (aip, warnings) = Aip::parse("defend.aip", "\
            int MAX_EXEC_ATTACK = 1;\n\
            int MAX_EXEC_ATTACK_BASE = 0;\n\
            int attack_troops_priority = 100;\n\
        ");
        assert!(warnings.is_empty());
        let mut rules = ArmyGoals::default();
        rules.overlay(&aip);
        let foes = [foe(1, 550, true, false), foe(2, 730, true, false), foe(3, 100, false, true),
            foe(4, 150, true, false), foe(5, 850, true, false), foe(6, 1150, true, false)];
        let wanted = |targets: Vec<AttackGoal>| {
            targets.iter().map(|goal| goal.target(Vec3::ZERO).id).collect::<Vec<_>>()
        };
        let geography = Geography::default();
        assert_eq!(wanted(attacks(&foes, &[], &geography, rules)), [EntityId(1)]);
        rules.base_limit = 1;
        assert_eq!(wanted(attacks(&foes, &[], &geography, rules)), [EntityId(3), EntityId(1)]);
        rules.troop_limit = 0;
        assert_eq!(wanted(attacks(&foes, &[], &geography, rules)), [EntityId(3)]);
    }

    #[test]
    fn base_defenders_reduce_priority_and_troop_goals_count_unarmed_craft() {
        let mut valuable = foe(6, 850, false, false);
        valuable.intrinsic_value = Fixed::from_f64(1.5);
        let foes = [foe(1, 50, false, true), foe(2, 70, true, false), foe(3, 90, false, false),
            foe(4, 450, false, true), foe(5, 1270, false, false), valuable];
        let rules = ArmyGoals { troop_limit: 2, base_limit: 1, ..ArmyGoals::default() };
        let goals = attacks(&foes, &[at(1280), at(1300)], &Geography::default(), rules);
        let ordered: Vec<_> = goals.iter().map(|g| (g.target(Vec3::ZERO).id, g.score)).collect();
        assert_eq!(ordered, [(EntityId(5), 2200), (EntityId(6), 1750), (EntityId(4), 1500)]);
    }

    #[test]
    fn strength_spreads_to_adjacent_goals_and_only_a_sufficient_force_is_committed() {
        use sta_content::Profile;

        let mut near = foe(1, 580, true, false);
        near.strength = Fixed::from_int(200);
        let weak = foe(2, 1010, true, false);
        let foes = [near, weak];
        let spread = threat_map(&foes, Vec3::ZERO);
        let expected = [(1, 160.0), (2, 128.0)];
        for (offset, power) in expected {
            assert!((spread[&(0, 1 + offset)].to_f32() - power).abs() < 0.01);
        }
        assert!((spread[&(1, 3)].to_f32() - 128.0 / 1.41).abs() < 0.01);
        assert!(!spread.contains_key(&(0, 4)));

        let def = UnitDef { hull: Fixed::from_int(100), attack_power: Some(Fixed::ONE), ..UnitDef::new("patrol", "craft") };
        let db = ContentDb::builder().profile(Profile::Sta1Classic).unit(def).build().unwrap();
        let key = db.key("patrol").unwrap();
        let mut ships: Vec<_> = [(10, 50), (11, 950), (12, 600)].into_iter().map(|(id, x)| Own {
            id: EntityId(id), def: key, pos: at(x), role: super::super::Role::Warship, finished: true, welding: false,
        }).collect();
        let (aip, _) = Aip::parse("strength.aip", "double max_matching_force_ratio = 1.75;\n");
        let mut rules = ArmyGoals::default();
        rules.overlay(&aip);
        let goals = attacks(&foes, &[], &Geography::default(), rules);
        assert!(goals[0].take_force(&mut ships, &db, 1, rules.distance_match_modifier).is_empty());
        let chosen = goals[1].take_force(&mut ships, &db, 1, rules.distance_match_modifier);
        assert_eq!(chosen.iter().map(|ship| ship.id).collect::<Vec<_>>(), [EntityId(11), EntityId(12), EntityId(10)]);
    }

    #[test]
    fn defence_limit_keeps_the_highest_priority_occupied_home_sector() {
        let stations = [at(10), at(50), at(620)];
        let foes = [foe(1, 200, true, false), foe(2, 580, true, false)];
        let rules = ArmyGoals { defence_limit: 1, ..ArmyGoals::default() };
        let radius = Fixed::from_int(200);
        let geography = Geography::default();
        assert_eq!(defend(&stations, &foes, radius, &geography, rules), [at(10), at(50)]);
        assert!(defend(&stations, &foes, radius, &geography, ArmyGoals { defence_limit: 0, ..rules }).is_empty());
    }

    #[test]
    fn attack_priority_uses_both_empire_distances_and_the_first_ring() {
        let (aip, warnings) = Aip::parse("priority.aip", "\
            int distance_from_home_priority_modifier = -70;\n\
            int distance_from_enemy_priority_modifier = 20;\n\
            int perimeter_priority = 300;\n\
            int MAX_EXEC_ATTACK_BASE = 0;\n\
        ");
        assert!(warnings.is_empty());
        let mut rules = ArmyGoals::default();
        rules.overlay(&aip);
        let foes = [foe(1, 510, true, false), foe(2, 1000, true, false), foe(3, 1700, false, true)];
        let bounds = (Vec3 { z: Fixed::from_int(-2000), ..Vec3::ZERO }, at(2000));
        let geography = Geography::new(bounds, std::iter::once(at(50)), &foes);
        assert_eq!(geography.priority(at(510), rules), -70 + 3 * 20 + 300);
        assert_eq!(geography.priority(Vec3 { z: Fixed::from_int(-500), ..at(510) }, rules), -70 + 3 * 20 + 300);
        assert_eq!(geography.priority(at(1000), rules), -2 * 70 + 2 * 20);
        assert_eq!(Geography::new(bounds, std::iter::empty(), &[]).priority(at(510), rules), 5 * (-70 + 20));
        let ordered: Vec<_> = attacks(&foes, &[], &geography, rules).iter().map(|g| (g.target(Vec3::ZERO).id, g.score)).collect();
        assert_eq!(ordered, [(EntityId(1), 1290), (EntityId(2), 900)]);
    }

    #[test]
    fn the_controller_applies_base_limits_and_releases_an_existing_wave_on_plan_change() {
        use std::sync::Arc;

        use sta_content::{ContentDb, Profile, UnitDef};
        use sta_core::PlayerId;
        use sta_sim::command::{CommandKind, Order};

        use crate::skirmish::{Own, Params, Role, SkirmishConfig, SkirmishController};

        let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic)
            .unit(UnitDef::new("patrol", "craft")).build().unwrap());
        let own = [Own { id: EntityId(1), def: db.key("patrol").unwrap(), pos: Vec3::ZERO,
            role: Role::Warship, finished: true, welding: false }];
        let foes = [foe(2, -20, true, false), foe(3, 50, false, true)];
        let initial = ArmyGoals { troop_limit: 0, base_limit: 1, defence_limit: 0, ..ArmyGoals::default() };
        let params = Params { defence: 0, min_attack: 1, army_goals: initial, ..Params::default() };
        let mut ai = SkirmishController::new(SkirmishConfig { player: PlayerId(1), race: "test".into(), home: Vec3::ZERO,
            enemy_starts: Vec::new(), nodes: Vec::new(), seed: 3, content: db, map: None, params });
        let mut orders = Vec::new();
        ai.military(1, &own, &foes, &[], Vec3::ZERO, &mut orders);
        assert_eq!(ai.waves.len(), 1);
        assert!(orders.iter().any(|command| matches!(command.kind, CommandKind::Order(Order::Attack { target: EntityId(3), .. }))));

        let (aip, warnings) = Aip::parse("hold.aip", "int MAX_EXEC_ATTACK_BASE = 0;\n");
        assert!(warnings.is_empty());
        let mut updated = ai.params().clone();
        updated.overlay(&aip);
        ai.set_params(updated);
        orders.clear();
        ai.military(2, &own, &foes, &[], Vec3::ZERO, &mut orders);
        assert!(ai.waves.is_empty());
        assert!(matches!(orders.as_slice(), [command] if matches!(command.kind, CommandKind::Order(Order::Move { .. }))));
    }
}
