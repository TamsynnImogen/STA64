//! Fleet Operations CannonImp target count, eligibility and loop memory.
//!
//! **Which units an area weapon takes** (the hooks of Fleet Operations 3.x, 4.0 and Roots; read from
//! the hooks, static; not measured in a running game):
//!
//! - `hitMode` 0, or a number no mode has: the engine's valid-target test, as for an idle craft's own
//!   pick. It asks the owner's sight, the mission's target ban and the "not a target" mark
//!   (`super::invalid_target`; not when the weapon sets `ignoreValidAsTarget`), and passes over a
//!   target a hiding nebula screens. `hitInvalid` and `hitCloaked` are not asked.
//! - `hitMode` 1 to 6: the relation the mode names between the two units ([`has_relation`]), then the mark by `hitInvalid` (1 any unit, 2 only
//!   marked ones, else only unmarked ones) and the cloak by `hitCloaked`. The mission's ban,
//!   the owner's sight and a hiding nebula are not asked. Here the hooks count a mark for the owner's team or for any higher-numbered one
//!   ([`Weapons::area_marked`]).
//!
//! A class with `invalidAsTarget` carries the mark for every team. The reach is 3D and adds both radii.

use sta_content::{ContentDb, WeaponDef};
use sta_core::{EntityId, Fixed, PlayerId, Tick};

use crate::{Rng, view::UnitFlags, world::{Entities, Entity, EntityKind}};

use super::target_lists::{TargetLists, findable, has_relation, names_a_relation};
use super::weapons::{ArcGate, Weapons, in_fire_reach, squared_3d};

pub(crate) type Record = Vec<((EntityId, u8), Vec<EntityId>)>;

pub(super) fn is_unit(target: &Entity) -> bool {
    matches!(target.kind, EntityKind::Craft | EntityKind::Station)
}

/// Does the search of `weapon` take what is no craft or station too?
fn finds_any_object(db: &ContentDb, weapon: &WeaponDef) -> bool {
    weapon.cannon_targets.is_some() && weapon.shot_energy < Fixed::ZERO && super::rules::negative_cost_finds_any_object(db.profile())
}

/// Does a shot of `weapon` at `target` do no damage, whoever fires it? So with the moons and wrecks only a weapon that
/// gains energy finds: they are where the energy comes from. Whether the original damages them is not established.
pub(super) fn spares(db: &ContentDb, weapon: &WeaponDef, target: &Entity) -> bool {
    !is_unit(target) && finds_any_object(db, weapon)
}

impl Weapons {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn cannon_targets<'a>(&mut self, tick: Tick, db: &ContentDb, lists: &mut TargetLists<'a>, owner: &'a Entity,
        weapon: &WeaponDef,
        // The hardpoint, which `targetLoop` keeps its list under. A weapon without one (a granted weapon) has no such memory.
        mount: Option<u8>, arc: ArcGate, primary: Option<&'a Entity>,
        // Whether a node of the mount can fire at the candidate (`validTargets` and the line of fire): one it cannot
        // fire at takes no place in the count (read from the hooks, static).
        clear: &dyn Fn(&Entity) -> bool,
        derelicts: super::targeting::Derelicts<'_>, seen: Option<&[EntityId]>,
        // Whether a unit's cloak is engaging or disengaging.
        cloak_changes: &dyn Fn(EntityId) -> bool, range: Fixed, affordable: usize, rng: &mut Rng) -> Vec<&'a Entity> {
        let Some(rule) = weapon.cannon_targets else { return primary.into_iter().collect(); };
        let primary = if rule.self_target { Some(owner) } else { primary };
        if rule.primary && primary.is_none() { return Vec::new(); }
        let key = mount.map(|mount| (owner.id, mount));
        if let Some(key) = key && self.cannon_cycles.get(&key).and_then(|progress| progress.reset_at).is_some_and(|reset| tick >= reset) {
            self.cannon_history.remove(&key);
        }
        let extra = if rule.extra == 0 { 0 } else { rng.next_u64() % (u64::from(rule.extra) + 1) };
        let count = ((i64::from(rule.base) + extra as i64).max(0) as usize).min(affordable);
        if count == 0 { return Vec::new(); }
        let mut selected: Vec<_> = primary.filter(|_| rule.primary).into_iter().collect();
        if selected.len() >= count { return selected; }
        let quota = count - selected.len();
        let changing_counts = super::rules::cannon_counts_a_changing_cloak(db.profile());
        let any_object = finds_any_object(db, weapon);
        let (units, teams, perception) = (lists.units, lists.teams, lists.perception);
        let owners_decide = teams.owners_decide_enemies();
        // What the owner decides about each unit is asked in the lists, the rest here: every test is a pure read, so
        // the order only sets the cost.
        let everything: Vec<&'a Entity>;
        let found: &[&'a Entity] = if any_object {
            everything = units.iter().filter(|candidate| findable(db, candidate, rule.relation, true) && if names_a_relation(rule.relation) {
                lists.owner_may_name(owner.owner, candidate, rule.relation)
            } else {
                super::targeting::owner_may_pick(db, owner.owner, candidate, teams, perception, seen, Some(lists.switches))
            }).collect();
            &everything
        } else {
            lists.for_cannon(owner.owner, rule.relation, seen)
        };
        let mut candidates: Vec<_> = found.iter().copied().filter_map(|candidate| {
            if candidate.id == owner.id || selected.iter().any(|unit| unit.id == candidate.id) || !in_fire_reach(db, owner, candidate, range) {
                return None;
            }
            let def = db.unit(candidate.def)?;
            let takes = if names_a_relation(rule.relation) {
                let marked = def.invalid_as_target || self.area_marked(candidate.id, owner.owner);
                let invalid_ok = match rule.invalid { 1 => true, 2 => marked, _ => !marked };
                let cloaked = candidate.flags.contains(UnitFlags::CLOAKED) && !crate::specials::fires_from_full_cloak(db, def)
                    || changing_counts && cloak_changes(candidate.id);
                (owners_decide || has_relation(teams, perception, owner, candidate, rule.relation))
                    && invalid_ok && match rule.cloaked { 1 => true, 2 => cloaked, _ => !cloaked }
            } else {
                super::targeting::unit_may_pick(db, owner, candidate, teams, perception, derelicts)
                    && !self.screened(owner.id, candidate.id)
                    && (weapon.base.ignore_valid_as_target == Some(true) || !def.invalid_as_target && !self.invalid_for(candidate.id, owner.owner))
            };
            (takes && arc.allows(owner, candidate.pos) && clear(candidate)).then(|| (candidate, squared_3d(owner.pos, candidate.pos)))
        }).collect();
        if rule.closest { candidates.sort_unstable_by_key(|(entity, distance)| (*distance, entity.id)); }
        let Some(key) = key.filter(|_| rule.repeat_targets) else {
            selected.extend(candidates.into_iter().take(quota).map(|(target, _)| target));
            return selected;
        };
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

    /// Is `target` marked "not a target" for an area weapon of `team` that names its own `hitMode`? The
    /// hooks shift the mark's team bits down to the team's own and test what is left, not one bit, so a
    /// mark for a higher-numbered team counts as well (Fleet Operations 3.x, 4.0 and Roots; read from
    /// the hooks, static). Every other reader asks the one bit (`invalid_for`).
    fn area_marked(&self, target: EntityId, team: PlayerId) -> bool {
        team.0 < 32 && self.invalid_teams(target) >> team.0 != 0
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
    use sta_core::{TeamId, Vec3};

    use crate::combat::{damage::Subsystems, targeting::Derelicts};
    use crate::relations::Diplomacy;
    use crate::switches::SwitchTable;

    /// Every profile with the Fleet Operations hooks.
    const HOOKS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

    fn no_derelicts(rows: &Subsystems) -> Derelicts<'_> {
        Derelicts::of(rows, Box::leak(Box::default()), &[], &[])
    }

    /// What an area weapon's target test meets in [`takes`]: one enemy unit of seat 1 in range of a
    /// unit of seat 0.
    #[derive(Default)]
    struct Meets {
        mode: u8,
        invalid: u8,
        cloaked: u8,
        /// The weapon's `ignoreValidAsTarget`.
        ignores: bool,
        /// The seat the target is marked for.
        marked: Option<u8>,
        /// The mission told seat 0's units to leave the target alone.
        barred: bool,
        /// The target is fully cloaked, and seat 0 does not see it.
        hidden: bool,
        /// The target is in the open, and seat 0 does not see it.
        unseen: bool,
        /// A hiding nebula screens the target.
        screened: bool,
        /// The target's cloak engages or disengages.
        changing: bool,
        /// Seat 0 sees the target although it is cloaked.
        detected: bool,
        /// The target's `avoidanceClass`.
        class: Option<i32>,
        /// The target's class sets `invalidAsTarget`.
        invalid_class: bool,
        /// The target's class sets `hidden`.
        hidden_class: bool,
        /// The target's class sets `ignoredAsTarget`.
        ignored_class: bool,
        /// The target is everyone's enemy (the enemy-of-all-unlike flag), and seat 0's own unless it is `alike`.
        everyones_enemy: bool,
        /// The same for the shooter instead of the target.
        shooter_everyones_enemy: bool,
        /// The target is of the shooter's class.
        alike: bool,
    }

    fn takes(profile: Profile, meets: &Meets) -> bool {
        let mut armament = WeaponDef::new("fixture_burst", "cannonimp", WeaponKind::Beam);
        armament.base.ignore_valid_as_target = Some(meets.ignores);
        armament.cannon_targets = Some(CannonTargets { base: 1, extra: 0, primary: false, repeat_targets: false,
            self_target: false, closest: true, relation: meets.mode, invalid: meets.invalid, cloaked: meets.cloaked });
        let mut shooter = UnitDef::new("fighter_fixture", "craft");
        shooter.hull = Fixed::from_int(40);
        shooter.hardpoints.push(Hardpoint { weapon: DefRef::new("fixture_burst"), node: String::new(), arc: None });
        let mut victim = UnitDef::new("victim_fixture", "craft");
        victim.hull = Fixed::from_int(40);
        victim.invalid_as_target = meets.invalid_class;
        victim.hidden = meets.hidden_class;
        victim.fleet_policy.ignored_target = meets.ignored_class;
        victim.stats.avoidance_class = meets.class;
        let db = ContentDb::builder().profile(profile).features(profile.features()).weapon(armament).unit(shooter).unit(victim).build().unwrap();
        let mut units = Entities::default();
        let mut spawn = |odf: &str, player, z| units.spawn(Entity::from_def(db.unit(db.key(odf).unwrap()).unwrap(), db.features(), PlayerId(player),
            Vec3 { z: Fixed::from_int(z), ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)));
        let (source, target) = (spawn("fighter_fixture", 0, 0), spawn(
            if meets.alike { "fighter_fixture" } else { "victim_fixture" },
            u8::from(meets.alike || !(meets.everyones_enemy || meets.shooter_everyones_enemy)), 10));
        let mut unlike = crate::relations::EnemyOfAll::default();
        if meets.everyones_enemy {
            unlike.insert(target);
        }
        if meets.shooter_everyones_enemy {
            unlike.insert(source);
        }
        if meets.hidden {
            let unit = units.get_mut(target).unwrap();
            unit.flags = unit.flags.with(UnitFlags::CLOAKED, true);
        }
        let seen = if meets.unseen || meets.hidden && !meets.detected { vec![source] } else { vec![source, target] };
        let mut switches = SwitchTable::default();
        if meets.barred {
            switches.edit(target, |row| row.not_target_of = 1);
        }
        let mut weapons = Weapons::default();
        weapons.set_hidden(if meets.screened { vec![target] } else { Vec::new() });
        weapons.set_invalid_marks(meets.marked.map(|seat| (target, 1 << seat)).into_iter().collect());
        let seats = [(PlayerId(0), TeamId(0)), (PlayerId(1), TeamId(1))];
        let (relations, rows) = (Default::default(), Subsystems::default());
        let armament = db.weapon(db.key("fixture_burst").unwrap()).unwrap();
        let perception = Default::default();
        let mut lists = TargetLists::new(&db, &units, Diplomacy::new(&seats, &relations).with_unlike(&unlike), &perception, &switches);
        let hit = weapons.cannon_targets(0, &db, &mut lists, units.get(source).unwrap(), armament, Some(0), Default::default(), None, &|_| true,
            no_derelicts(&rows), Some(&seen), &|_| meets.changing,
            Fixed::from_int(30), usize::MAX, &mut Rng::new(3));
        !hit.is_empty()
    }

    /// `hitMode` 0 is the engine's valid-target test: the mark for the owner's own team, the class
    /// mark, the mission's ban and the owner's sight, whatever `hitInvalid` and `hitCloaked` say.
    #[test]
    fn hit_mode_zero_asks_the_mark_the_ban_and_the_sight() {
        for profile in HOOKS {
            for invalid in 0..=2 {
                let base = || Meets { invalid, ..Meets::default() };
                assert!(takes(profile, &base()), "{profile:?} {invalid}: a plain enemy");
                assert!(!takes(profile, &Meets { marked: Some(0), ..base() }), "{profile:?} {invalid}: marked");
                assert!(takes(profile, &Meets { marked: Some(1), ..base() }), "{profile:?} {invalid}: another team's mark");
                assert!(takes(profile, &Meets { marked: Some(0), ignores: true, ..base() }), "{profile:?} {invalid}: the weapon ignores the mark");
                assert!(!takes(profile, &Meets { invalid_class: true, ..base() }), "{profile:?} {invalid}: class mark");
                assert!(takes(profile, &Meets { invalid_class: true, ignores: true, ..base() }), "{profile:?} {invalid}: the weapon ignores the class mark");
                assert!(!takes(profile, &Meets { barred: true, ..base() }), "{profile:?} {invalid}: barred by the mission");
                assert!(!takes(profile, &Meets { unseen: true, ..base() }), "{profile:?} {invalid}: out of sight");
                assert!(!takes(profile, &Meets { screened: true, ..base() }), "{profile:?} {invalid}: in a hiding nebula");
            }
            for cloaked in 0..=2 {
                let base = || Meets { cloaked, hidden: true, ..Meets::default() };
                assert!(!takes(profile, &base()), "{profile:?} {cloaked}: cloaked and unseen");
                assert!(takes(profile, &Meets { detected: true, ..base() }), "{profile:?} {cloaked}: cloaked and detected");
            }
        }
    }

    /// Every `hitMode` asks the two units, so the owner's own unit that is everyone's enemy counts as an enemy (0, 4) and no
    /// longer as "not an enemy" (3). It stays an ally (2, 5, 6): the engine asks that of the shooter's flag alone.
    #[test]
    fn a_unit_that_is_everyones_enemy_counts_as_an_enemy() {
        for profile in HOOKS {
            for (mode, taken) in [(0, true), (1, true), (2, false), (3, false), (4, true), (5, true), (6, true)] {
                assert_eq!(takes(profile, &Meets { mode, everyones_enemy: true, ..Meets::default() }), taken, "{profile:?} hitMode {mode}");
            }
            // Seat 0's own target of another class is no ally of a shooter that carries the flag.
            for (mode, taken) in [(2, true), (3, false), (4, true), (5, false), (6, false)] {
                let meets = Meets { mode, shooter_everyones_enemy: true, ..Meets::default() };
                assert_eq!(takes(profile, &meets), taken, "{profile:?} hitMode {mode}, flagged shooter");
            }
            // The other seat's unit of the shooter's class is no enemy, and the ally of a flagged shooter.
            for (mode, target_flagged, shooter_flagged) in [(2, true, false), (3, true, true), (4, false, false), (5, false, true), (6, false, false)] {
                let alike = |target, shooter| Meets { mode, alike: true, everyones_enemy: target, shooter_everyones_enemy: shooter, ..Meets::default() };
                assert_eq!(takes(profile, &alike(true, false)), target_flagged, "{profile:?} hitMode {mode}, alike");
                assert_eq!(takes(profile, &alike(false, true)), shooter_flagged, "{profile:?} hitMode {mode}, alike, flagged shooter");
            }
        }
    }

    /// `hitMode` 1 to 6 ask only the mark, by `hitInvalid`; the mission's ban does not count.
    #[test]
    fn a_named_hit_mode_asks_only_the_mark_by_hit_invalid() {
        for profile in HOOKS {
            for mode in [1, 2, 4] {
                let base = |invalid| Meets { mode, invalid, ..Meets::default() };
                for (invalid, plain, marked) in [(0, true, false), (1, true, true), (2, false, true)] {
                    let label = format!("{profile:?} hitMode {mode} hitInvalid {invalid}");
                    assert_eq!(takes(profile, &base(invalid)), plain, "{label}: unmarked");
                    assert_eq!(takes(profile, &Meets { marked: Some(0), ..base(invalid) }), marked, "{label}: marked");
                    assert_eq!(takes(profile, &Meets { invalid_class: true, ..base(invalid) }), marked, "{label}: class mark");
                    assert_eq!(takes(profile, &Meets { barred: true, ..base(invalid) }), plain, "{label}: barred");
                    // The hooks' test counts a higher-numbered team's mark too.
                    assert_eq!(takes(profile, &Meets { marked: Some(1), ..base(invalid) }), marked, "{label}: a higher team's mark");
                }
            }
        }
        // A lower-numbered team's mark does not count.
        let mut weapons = Weapons::default();
        weapons.set_invalid_marks(vec![(EntityId(4), 1 << 2)]);
        assert_eq!([1, 2, 3].map(|team| weapons.area_marked(EntityId(4), PlayerId(team))), [true, true, false]);
    }

    /// `hitMode` 1 to 6 ask neither the owner's sight nor a hiding nebula, whatever `hitInvalid` says.
    #[test]
    fn a_named_hit_mode_needs_no_sight() {
        for profile in HOOKS {
            for (invalid, marked) in [(0, None), (1, None), (2, Some(0))] {
                let base = || Meets { mode: 4, invalid, marked, ..Meets::default() };
                assert!(takes(profile, &Meets { unseen: true, ..base() }), "{profile:?} hitInvalid {invalid}: out of sight");
                assert!(takes(profile, &Meets { screened: true, ..base() }), "{profile:?} hitInvalid {invalid}: in a hiding nebula");
            }
        }
    }

    /// `hitMode` 0 passes over a class that is `hidden` or `ignoredAsTarget`, 1 to 6 ask neither; a ship's cannon searches as
    /// an object's does.
    #[test]
    fn only_a_named_hit_mode_finds_a_hidden_or_ignored_class() {
        for profile in HOOKS {
            for mode in [0, 1, 2, 4] {
                for (hidden_class, ignored_class) in [(true, false), (false, true)] {
                    let meets = Meets { mode, hidden_class, ignored_class, ..Meets::default() };
                    assert_eq!(takes(profile, &meets), mode != 0, "{profile:?} hitMode {mode} hidden {hidden_class}");
                }
            }
        }
    }

    /// `hitCloaked` counts a cloak that engages or disengages in 3.x and 4.0, and only the full one in Roots.
    #[test]
    fn a_changing_cloak_counts_as_cloaked_in_fleet_operations_but_not_in_roots() {
        for (profile, counts) in [(Profile::Fo3, true), (Profile::FleetOps4, true), (Profile::Fo4, false)] {
            for (cloaked, takes_it) in [(0, !counts), (1, true), (2, counts)] {
                let meets = Meets { mode: 4, cloaked, changing: true, ..Meets::default() };
                assert_eq!(takes(profile, &meets), takes_it, "{profile:?} hitCloaked {cloaked}");
            }
            assert!(takes(profile, &Meets { changing: true, ..Meets::default() }), "{profile:?}: hitMode 0 does not ask the key");
        }
    }

    /// The same through whole steps of the sim: the ship is ordered onto a decoy, and the unit beside it engages and
    /// later disengages its real cloak.
    #[test]
    fn the_weapons_step_sees_a_real_cloak_change() {
        use crate::command::{Command, CommandKind, Order};
        use crate::event::{SimEvent, Target};
        use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
        use crate::{Sim, WorldSource, specials::CloakState};
        let n = Fixed::from_int;
        for (profile, counts) in [(Profile::Fo3, true), (Profile::FleetOps4, true), (Profile::Fo4, false)] {
            for cloaked in [0, 2] {
                let mut gun = WeaponDef::new("fx_gun", "cannonimp", WeaponKind::Beam);
                (gun.range, gun.damage, gun.refire, gun.duration) = (n(500), n(1), 5, 2);
                gun.cannon_targets = Some(CannonTargets { base: 2, extra: 0, primary: false, repeat_targets: false,
                    self_target: false, closest: true, relation: 4, invalid: 0, cloaked });
                let mut device = WeaponDef::new("fx_cloak", "cloakingdevice", WeaponKind::Beam);
                device.effect_ticks = 60;
                let craft = |name: &str, mount: Option<&str>| {
                    let mut unit = UnitDef::new(name, "craft");
                    (unit.hull, unit.crew, unit.sensor, unit.special_energy_max) = (n(100_000), n(40), n(2000), n(200));
                    unit.system_hit_points = [n(100); 5];
                    unit.hardpoints = mount.map(|m| Hardpoint { weapon: DefRef::new(m), node: "hp01".into(), arc: None }).into_iter().collect();
                    unit
                };
                let db = std::sync::Arc::new(ContentDb::builder().profile(profile).features(profile.features()).weapon(gun).weapon(device)
                    .unit(craft("fx_ship", Some("fx_gun"))).unit(craft("fx_decoy", None)).unit(craft("fx_cloaker", Some("fx_cloak"))).build().unwrap());
                let seat = |p: u8| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "fx".into(), control: Control::Idle };
                let mut sim = Sim::from_setup(&GameSetup { seed: 3, content: db.clone(), map: std::sync::Arc::new(sta_content::MapDef::empty()),
                    options: GameOptions::default(), players: vec![seat(0), seat(1)] });
                let mut spawn = |odf: &str, player, x, z| sim.spawn_def(db.key(odf).unwrap(), PlayerId(player),
                    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }, (Fixed::ZERO, Fixed::ONE)).unwrap();
                let (ship, decoy, cloaker) = (spawn("fx_ship", 0, 2000, 2000), spawn("fx_decoy", 1, 2000, 2150), spawn("fx_cloaker", 1, 2060, 2150));
                sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![ship], target: decoy }) }]);
                // Nobody fires in the first moments of a match.
                for _ in 0..crate::combat::weapons::START_HOLD_TICKS {
                    sim.step(&[]);
                }
                for on in [true, false] {
                    sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![cloaker], on }) }]);
                    // Well inside the change, whatever the order of the systems in a tick.
                    for _ in 0..5 {
                        sim.step(&[]);
                    }
                    let hit = (0..40).filter(|_| sim.step(&[]).events.iter().any(|e|
                        matches!(e, SimEvent::Fired { shooter, target: Target::Entity(t), .. } if *shooter == ship && *t == cloaker))).count();
                    let state = sim.specials.cloak_state(cloaker);
                    assert!(if on { matches!(state, Some(CloakState::Engaging(_))) } else { matches!(state, Some(CloakState::Disengaging(_))) }, "{profile:?}: {state:?}");
                    assert_eq!(hit > 0, (cloaked == 2) == counts, "{profile:?} hitCloaked {cloaked}, cloaking {on}");
                    for _ in 0..30 {
                        sim.step(&[]);
                    }
                }
            }
        }
    }

    /// The reach and the order go by the distance in 3D: height counts, and a unit across a wide map neither
    /// wraps into reach nor in front of a near one.
    #[test]
    fn the_reach_and_the_nearest_first_order_are_three_dimensional() {
        for profile in HOOKS {
            let mut armament = WeaponDef::new("fixture_burst", "cannonimp", WeaponKind::Beam);
            armament.cannon_targets = Some(CannonTargets { base: 2, extra: 0, primary: false, repeat_targets: false,
                self_target: false, closest: true, relation: 4, invalid: 0, cloaked: 0 });
            let mut craft = UnitDef::new("fighter_fixture", "craft");
            craft.hull = Fixed::from_int(40);
            craft.radius = Fixed::from_int(2);
            craft.hardpoints.push(Hardpoint { weapon: DefRef::new("fixture_burst"), node: String::new(), arc: None });
            let db = ContentDb::builder().profile(profile).features(profile.features()).weapon(armament).unit(craft).build().unwrap();
            let craft = db.unit(db.key("fighter_fixture").unwrap()).unwrap();
            let armament = db.weapon(db.key("fixture_burst").unwrap()).unwrap();
            let mut units = Entities::default();
            let mut spawn = |player, x, y, z| units.spawn(Entity::from_def(craft, db.features(), PlayerId(player),
                Vec3 { x: Fixed::from_int(x), y: Fixed::from_int(y), z: Fixed::from_int(z) }, (Fixed::ZERO, Fixed::ONE)));
            let source = spawn(0, 0, 0, 0);
            let above = spawn(1, 0, 25, 5);
            let edge = spawn(1, 0, 0, 34);
            // Within the plane's range, not in space.
            spawn(1, 0, 40, 5);
            // A square of 2^16 units a side does not fit the fixed-point type.
            spawn(1, 65_536, 0, 0);
            let seats = [(PlayerId(0), TeamId(0)), (PlayerId(1), TeamId(1))];
            let relations = Default::default();
            let hit: Vec<_> = Weapons::default().cannon_targets(0, &db, &mut TargetLists::new(&db, &units, Diplomacy::new(&seats, &relations), &Default::default(), &Default::default()), units.get(source).unwrap(), armament, Some(0), Default::default(), None, &|_| true,
                no_derelicts(&Default::default()), None, &|_| false,
                Fixed::from_int(30), usize::MAX, &mut Rng::new(3)).iter().map(|u| u.id).collect();
            assert_eq!(hit, [above, edge], "{profile:?}");
        }
    }

    /// Roots' fully-cloaked test reads false for the class that fires from its cloak.
    #[test]
    fn roots_fire_from_cloak_class_does_not_count_as_cloaked() {
        let class = Some(crate::specials::cloak_rules::ROOTS_FIRE_FROM_CLOAK_CLASS);
        for profile in HOOKS {
            let roots = profile == Profile::Fo4;
            for (cloaked, ordinary, exempt) in [(0, false, true), (1, true, true), (2, true, false)] {
                let base = |class| Meets { mode: 4, cloaked, hidden: true, class, ..Meets::default() };
                assert_eq!(takes(profile, &base(None)), ordinary, "{profile:?} hitCloaked {cloaked}");
                assert_eq!(takes(profile, &base(class)), if roots { exempt } else { ordinary }, "{profile:?} hitCloaked {cloaked}: the class");
            }
        }
    }

    /// A weapon without a hardpoint of its own (a granted one) searches by the same rules, without `targetLoop`'s memory,
    /// which a save keeps by hardpoint.
    #[test]
    fn a_weapon_without_a_hardpoint_searches_without_a_memory() {
        for profile in HOOKS {
            let mut armament = WeaponDef::new("fixture_burst", "cannonimp", WeaponKind::Beam);
            armament.cannon_targets = Some(CannonTargets { base: 1, extra: 0, primary: false, repeat_targets: true,
                self_target: false, closest: true, relation: 4, invalid: 0, cloaked: 0 });
            let mut craft = UnitDef::new("fighter_fixture", "craft");
            craft.hull = Fixed::from_int(40);
            let db = ContentDb::builder().profile(profile).features(profile.features()).weapon(armament).unit(craft).build().unwrap();
            let craft = db.unit(db.key("fighter_fixture").unwrap()).unwrap();
            let armament = db.weapon(db.key("fixture_burst").unwrap()).unwrap();
            let mut units = Entities::default();
            let mut spawn = |player, z| units.spawn(Entity::from_def(craft, db.features(), PlayerId(player),
                Vec3 { z: Fixed::from_int(z), ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)));
            let (source, near) = (spawn(0, 0), spawn(1, 10));
            spawn(1, 20);
            let seats = [(PlayerId(0), TeamId(0)), (PlayerId(1), TeamId(1))];
            let relations = Default::default();
            let mut weapons = Weapons::default();
            for _ in 0..2 {
                let hit: Vec<_> = weapons.cannon_targets(0, &db, &mut TargetLists::new(&db, &units, Diplomacy::new(&seats, &relations), &Default::default(), &Default::default()), units.get(source).unwrap(), armament, None, Default::default(), None, &|_| true,
                    no_derelicts(&Default::default()), None, &|_| false,
                    Fixed::from_int(30), usize::MAX, &mut Rng::new(3)).iter().map(|u| u.id).collect();
                assert_eq!(hit, [near], "{profile:?}");
            }
            assert!(weapons.cannon_history_rec().is_empty(), "{profile:?}");
        }
    }

    /// The target rule is read in every profile that has the Fleet Operations hook, so a snapshot
    /// taken in any of them carries history rows and restores them (#1866: only one profile did).
    #[test]
    fn area_cannon_chooses_the_closest_unvisited_enemies_then_retries() {
        for profile in HOOKS {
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
        let mut fire = |weapons: &mut Weapons, tick| weapons.cannon_targets(tick, &db, &mut TargetLists::new(&db, &units, diplomacy, &Default::default(), &Default::default()), units.get(source).unwrap(), armament, Some(0),
            Default::default(), None, &|_| true, no_derelicts(&Default::default()), None, &|_| false, Fixed::from_int(30), usize::MAX, &mut rng).iter().map(|u| u.id).collect::<Vec<_>>();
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
        let pick = |clear: &dyn Fn(&Entity) -> bool| Weapons::default().cannon_targets(0, &db, &mut TargetLists::new(&db, &units, Diplomacy::new(&seats, &relations), &Default::default(), &Default::default()), units.get(source).unwrap(), armament, Some(0),
            Default::default(), None, clear, no_derelicts(&Default::default()), None, &|_| false, Fixed::from_int(30), usize::MAX, &mut Rng::new(3))
            .iter().map(|u| u.id).collect::<Vec<_>>();
        assert_eq!(pick(&|_| true), [near]);
        assert_eq!(pick(&|unit| unit.id != near), [distant]);
    }

    /// An owner without any enemy has no target of its own, but its cannons still find own and allied ships.
    #[test]
    fn a_seat_without_an_enemy_still_finds_its_friends() {
        for profile in HOOKS {
            let cannon = |mode| {
                let mut armament = WeaponDef::new(&format!("fixture_mode{mode}"), "cannonimp", WeaponKind::Beam);
                armament.cannon_targets = Some(CannonTargets { base: 9, extra: 0, primary: false, repeat_targets: false,
                    self_target: false, closest: false, relation: mode, invalid: 0, cloaked: 0 });
                armament
            };
            let mut craft = UnitDef::new("fighter_fixture", "craft");
            craft.hull = Fixed::from_int(40);
            let db = (0..=7).fold(ContentDb::builder(), |db, mode| db.weapon(cannon(mode)))
                .profile(profile).features(profile.features()).unit(craft).build().unwrap();
            let craft = db.unit(db.key("fighter_fixture").unwrap()).unwrap();
            let mut units = Entities::default();
            let mut spawn = |owner, x| units.spawn(Entity::from_def(craft, db.features(), owner,
                Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO }, (Fixed::ZERO, Fixed::ONE)));
            let source = spawn(PlayerId(0), 0);
            let (own, ally, nobody) = (spawn(PlayerId(0), 5), spawn(PlayerId(1), 10), spawn(crate::world::NEUTRAL, 15));
            let seats = [(PlayerId(0), TeamId(0)), (PlayerId(1), TeamId(0))];
            let (relations, perception, switches, rows) = (Default::default(), Default::default(), Default::default(), Subsystems::default());
            let mut lists = TargetLists::new(&db, &units, Diplomacy::new(&seats, &relations), &perception, &switches);
            assert!(lists.enemies(PlayerId(0), None).is_empty());
            let expected: [(u8, &[EntityId]); 8] = [(0, &[]), (1, &[own, ally, nobody]), (2, &[nobody]), (3, &[own, ally, nobody]), (4, &[]),
                (5, &[own, ally]), (6, &[own]), (7, &[])];
            for (mode, expected) in expected {
                let armament = db.weapon(db.key(&format!("fixture_mode{mode}")).unwrap()).unwrap();
                let hit: Vec<_> = Weapons::default().cannon_targets(0, &db, &mut lists, units.get(source).unwrap(), armament, Some(0), Default::default(), None, &|_| true,
                    no_derelicts(&rows), None, &|_| false, Fixed::from_int(30), usize::MAX, &mut Rng::new(3)).iter().map(|u| u.id).collect();
                assert_eq!(hit, expected, "{profile:?} hitMode {mode}");
            }
        }
    }
}
