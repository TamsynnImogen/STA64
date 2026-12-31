//! Stock anti-matter mine arming, detection and flight (static executable).

use serde::{Deserialize, Serialize};
use sta_content::{A2Effect, ContentDb, WeaponDef};
use sta_content::stock_special::StockSpecial;
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use crate::Sim;
use crate::combat::ordnance_motion::{difference, direction, dot, length, max_axis, shield_entry, steer, travel};
use crate::relations::Diplomacy;
use crate::specials::rules;
use crate::specials::weapon_rules::MineFlight;
use crate::view::UnitFlags;
use crate::world::{Entity, EntityKind, Fnv};

use super::{Flight, Kind, State};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct MineMotion {
    arm_at: Tick,
    heading: Vec3,
    speed: Fixed,
}

impl MineMotion {
    pub(super) fn launched(craft: &Entity, tick: Tick) -> Self {
        Self::restored_without_motion(Some(craft), tick.saturating_add(1))
    }

    pub(super) fn restored_without_motion(craft: Option<&Entity>, tick: Tick) -> Self {
        let (x, z) = craft.map_or((Fixed::ZERO, Fixed::ONE), |unit| unit.heading);
        Self { arm_at: tick, heading: Vec3 { x, y: Fixed::ZERO, z }, speed: Fixed::ZERO }
    }
}

/// Where a mine that aims at a hit location steers on `target`, as an offset from its centre in world
/// axes: the mine rolls a hit location as a hit would, without a shooter (so no facing
/// share), and takes the node of that location's aim list nearest the target's centre
/// (static executable; `sta_content::target_hardpoints`). The roll is drawn from the mine
/// and its target, not the sim's stream, so it stays put while neither changes. INTERIM:
/// whether the original rolls once or on every step, and whether the hit then lands on the
/// rolled location, are not determined (the sim's hit rolls its own location). A system on at
/// zero hit points weighs unless a timed disable holds it, as in the hit's own roll (`holds`,
/// [`crate::combat::casualty::zero_weighs`]).
pub(super) fn aim_offset(db: &ContentDb, mine: u64, target: &Entity, subsystems: &crate::combat::damage::Subsystems, holds: Option<crate::system_holds::SystemHolds<'_>>) -> Vec3 {
    let Some((def, aims)) = db.unit(target.def).and_then(|def| def.mine_aim.map(|aims| (def, aims))) else {
        return Vec3::ZERO;
    };
    let mut draw = Fnv::new();
    draw.u64(mine);
    draw.u64(u64::from(target.id.0));
    let row = subsystems.get(target.id).unwrap_or_default();
    let location = crate::combat::casualty::aim_location(target, def, &row, crate::combat::casualty::zero_weighs(db, holds, target.id), draw.0);
    crate::group::rotate_offset(aims.at(location), target.heading)
}

pub(super) fn stock_mine(db: &ContentDb, weapon: &WeaponDef) -> bool {
    MineFlight::of(db.profile()).is_an_engines()
        && (weapon.class.0 == "antimine" && weapon.a1_special.is_some_and(|data| data.kind == Kind::Mines)
            || stock_gravity_mine(db, weapon))
}

pub(in crate::specials) fn stock_gravity_mine(db: &ContentDb, weapon: &WeaponDef) -> bool {
    MineFlight::of(db.profile()).is_an_engines()
        && weapon.class.0 == "gravmine" && gravity(weapon).is_some()
}

fn gravity(weapon: &WeaponDef) -> Option<(Fixed, Fixed)> {
    match weapon.a2_special?.effect {
        A2Effect::Stock(StockSpecial::GravityMine { fraction, radius }) => Some((fraction, radius)),
        _ => None,
    }
}

impl State {
    pub(in crate::specials) fn launch_mine(&mut self, caster: &Entity, weapon: ContentKey, now: Tick, until: Tick) {
        self.launch(Flight {
            id: 0, caster: caster.id, owner: caster.owner, weapon,
            at: caster.pos, target: None, until, visited: Vec::new(),
        });
        self.mines.insert(self.next_effect, MineMotion::launched(caster, now));
    }

    pub(crate) fn mine_rows(&self) -> Vec<(u64, MineMotion)> {
        self.mines.iter().map(|(&id, &motion)| (id, motion)).collect()
    }

    pub(crate) fn restore_mines(&mut self, rows: Vec<(u64, MineMotion)>, db: Option<&ContentDb>, now: Tick) -> Option<()> {
        if rows.is_empty() {
            return Some(());
        }
        let db = db?;
        if rows.windows(2).any(|pair| pair[0].0 >= pair[1].0)
            || !rows.iter().all(|&(id, motion)| {
                let Some(flight) = self.ordnance.iter().find(|flight| flight.id == id) else { return false };
                let Some(weapon) = db.weapon(flight.weapon).filter(|w| stock_mine(db, w)) else { return false };
                let max = weapon.shot_speed.max(Fixed::ZERO);
                motion.arm_at > 0 && motion.arm_at <= now.saturating_add(1) && motion.arm_at <= flight.until
                    && (length(motion.heading) - Fixed::ONE).abs() <= Fixed::from_f64(0.001)
                    && motion.speed >= Fixed::ZERO && motion.speed <= max
            })
        {
            return None;
        }
        self.mines = rows.into_iter().collect();
        Some(())
    }

    pub(super) fn hash_mines(&self, hash: &mut Fnv) {
        if self.mines.is_empty() {
            return;
        }
        hash.str("stock-mine-flight-v1");
        hash.u64(self.mines.len() as u64);
        for (&id, motion) in &self.mines {
            hash.u64(id);
            hash.u64(motion.arm_at);
            for axis in [motion.heading.x, motion.heading.y, motion.heading.z, motion.speed] {
                hash.fixed(axis);
            }
        }
    }
}

impl Sim {
    /// The nearest unit a mine of the Armada II family at `at` takes. `invalidAsTarget` does not spare a unit: the
    /// search has no such test and the hooks leave it alone (read from the executables and the hooks, static).
    pub(in crate::specials) fn mine_takes(
        &self,
        db: &ContentDb,
        weapon: &WeaponDef,
        (layer, owner): (EntityId, PlayerId),
        at: Vec3,
        detect: Fixed,
    ) -> Option<EntityId> {
        let dip = Diplomacy::new(&self.players, &self.relations);
        self.units.iter().filter(|target| {
            target.id != layer
                && matches!(target.kind, EntityKind::Craft | EntityKind::Station)
                && target.hull[0] > Fixed::ZERO
                && !target.is_unfinished()
                && !self.wormhole_transit.is_stuffed(target.id)
                // The unit is asked whether the mine is its enemy, not the other way round.
                // One disguised by a hologram answers as the team it shows, and takes its own side for enemies.
                && match self.specials.holographic_team(target.id, self.clock) {
                    Some(shown) if shown == owner => false,
                    Some(_) if target.owner == owner => true,
                    _ => dip.is_enemy(target.owner, owner),
                }
                && !self.specials.hidden_from_mines(db, target)
                && !self.subsystems.get(target.id).is_some_and(|row| row.derelict)
                && (weapon.base.can_attack_stations != Some(false) || !db.unit(target.def).is_some_and(|def| def.is_starbase))
        }).filter_map(|target| {
            let radius = crate::combat::ordnance_motion::shield_hit_shape(db, target.def)
                .map_or_else(|| self.full_radius(target.def), |shape| max_axis(shape.test().axes));
            let gap = length(difference(target.pos, at));
            (gap <= detect + radius).then_some((gap, target.id))
        }).min().map(|(_, id)| id)
    }

    pub(super) fn step_stock_mine(&mut self, db: &ContentDb, flight: &mut Flight, weapon: &WeaponDef, motion: &mut MineMotion) -> bool {
        if self.clock < motion.arm_at {
            return true;
        }
        let turning = MineFlight::of(db.profile()) == MineFlight::Turning;
        let gravity = gravity(weapon);
        let Some(id) = flight.target else {
            let detect = weapon.base.detect_radius
                .or_else(|| gravity.map(|(_, radius)| radius))
                .or_else(|| weapon.a1_special.map(|data| data.radius).filter(|r| *r > Fixed::ZERO))
                .unwrap_or(Fixed::from_int(50));
            if rules::mine_picks_enemies(db.profile()) {
                flight.target = self.mine_takes(db, weapon, (flight.caster, flight.owner), flight.at, detect);
                return true;
            }
            let dip = Diplomacy::new(&self.players, &self.relations);
            flight.target = self.units.iter().filter(|target| {
                target.id != flight.caster
                    && matches!(target.kind, EntityKind::Craft | EntityKind::Station)
                    && !target.flags.contains(UnitFlags::DYING) && !target.is_unfinished()
                    && !db.unit(target.def).is_some_and(|def| def.invalid_as_target)
                    && !self.wormhole_transit.is_stuffed(target.id)
                    && !dip.confirmed_ally(flight.owner, target.owner)
            }).filter_map(|target| {
                let gap = length(difference(target.pos, flight.at));
                (gap <= detect).then_some((gap, target.id))
            }).min().map(|(_, id)| id);
            return true;
        };
        let Some(target) = self.units.get(id) else { return false };
        let centre = difference(target.pos, flight.at);
        let offset = if turning {
            centre
        } else {
            let local = aim_offset(db, flight.id, target, &self.subsystems, Some(self.system_holds()));
            Vec3 { x: centre.x + local.x, y: centre.y + local.y, z: centre.z + local.z }
        };
        let distance = length(offset);
        let hz = Fixed::from_int(TICK_HZ as i32);
        let max_speed = weapon.shot_speed.max(Fixed::ZERO);
        let (step, next_speed) = if turning {
            let limit = (weapon.base.omega_turn.unwrap_or(Fixed::ONE) / hz).clamp(Fixed::ZERO, crate::kinematics::pi());
            if distance > Fixed::ZERO {
                motion.heading = steer(motion.heading, direction(offset, distance), limit);
            }
            (max_speed / hz, max_speed)
        } else {
            let accel = weapon.base.shot_accel.unwrap_or(Fixed::from_int(100)).max(Fixed::ZERO) / hz;
            motion.heading = if distance > Fixed::ZERO { direction(offset, distance) } else { motion.heading };
            ((motion.speed + accel / Fixed::from_int(2)) / hz, (motion.speed + accel).min(max_speed))
        };
        motion.speed = next_speed;
        let shift = travel(motion.heading, step);
        let shielded = weapon.base.ignore_shield != Some(true) && if turning {
            target.hull[0] > crate::combat::casualty::A1_HEALTH_ZERO
        } else {
            target.shields.now[0] > Fixed::ZERO
        };
        let shield_contact = shielded.then(|| {
            if let Some(shield) = crate::combat::ordnance_motion::shield_hit_shape(db, target.def) {
                return shield_entry(flight.at, shift, target, shield);
            }
            // Content without a readable model keeps the implicit sphere.
            let radius = self.full_radius(target.def);
            if radius <= Fixed::ZERO || length(centre) > radius + step {
                return None;
            }
            let along = dot(motion.heading, centre).clamp(Fixed::ZERO, step);
            (length(difference(centre, travel(motion.heading, along))) <= radius).then_some(target.pos)
        }).flatten();
        if shield_contact.is_some() || distance < step || (!turning && distance == step) {
            let damage = if let Some((fraction, _)) = gravity {
                if !self.is_dying(id) {
                    self.apply_gravity_mine(id, flight.caster, weapon.key, fraction);
                }
                Fixed::ZERO
            } else {
                weapon.damage
            };
            self.a1_hit(weapon.key, id, flight.caster, flight.at, damage, shield_contact);
            return false;
        }
        flight.at = Vec3 { x: flight.at.x + shift.x, y: flight.at.y + shift.y, z: flight.at.z + shift.z };
        true
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sta_content::def::ShieldGeometry;
    use sta_content::{A1SpecialDef, DefRef, Hardpoint, MapDef, Profile, UnitDef, WeaponKind};
    use sta_core::{EntityId, PlayerId, TeamId};

    use super::*;
    use crate::WorldSource;
    use crate::command::{Command, CommandKind, Order, Target};
    use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};

    fn fixture(profile: Profile) -> (Sim, Arc<ContentDb>, EntityId) {
        fixture_with(profile, |_| {})
    }

    fn fixture_with(profile: Profile, edit: impl FnOnce(&mut UnitDef)) -> (Sim, Arc<ContentDb>, EntityId) {
        fixture_weapon(profile, |_| {}, edit)
    }

    fn fixture_weapon(profile: Profile, arm: impl FnOnce(&mut WeaponDef), edit: impl FnOnce(&mut UnitDef)) -> (Sim, Arc<ContentDb>, EntityId) {
        let mut weapon = WeaponDef::new("mine", "antimine", WeaponKind::Projectile);
        weapon.damage = Fixed::from_int(40);
        weapon.shot_speed = Fixed::from_int(60);
        weapon.base.omega_turn = Some(Fixed::ONE);
        weapon.base.shot_accel = Some(Fixed::from_int(120));
        weapon.base.detect_radius = Some(Fixed::from_int(100));
        weapon.a1_special = Some(A1SpecialDef { flight_ticks: 150, radius: Fixed::from_int(100), ..A1SpecialDef::new(Kind::Mines) });
        arm(&mut weapon);
        // A device the target may carry; no unit has it unless `edit` mounts it.
        let cloak = crate::specials::fixture::stock_defs().1.into_iter().find(|w| w.odf == "fx_cloak_plain").unwrap();
        let mut ship = UnitDef::new("minelayer", "craft");
        ship.hull = Fixed::from_int(250);
        ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("mine"), node: "hp01".into(), arc: None }];
        let mut target = UnitDef::new("target", "craft");
        target.hull = ship.hull;
        target.radius = Fixed::from_int(20);
        target.mine_aim = Some(sta_content::target_hardpoints::LocationAims { hull: Vec3::from_f32([0.0, 10.0, 20.0]), ..Default::default() });
        edit(&mut target);
        let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
            .weapon(weapon).weapon(cloak).unit(ship).unit(target).build().unwrap());
        let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "test".into(), control: Control::Human };
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 7, map: Arc::new(MapDef::empty()), content: db.clone(),
            players: vec![seat(1), seat(2)], options: GameOptions::default(),
        });
        let caster = sim.spawn_def(db.key("minelayer").unwrap(), PlayerId(1), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        (sim, db, caster)
    }

    fn launch(caster: EntityId) -> Command {
        Command {
            player: PlayerId(1), seq: 0,
            kind: CommandKind::Order(Order::Special { units: vec![caster], slot: 0, target: Target::None }),
        }
    }

    #[test]
    fn armada_one_mine_arms_then_turns_toward_the_target_in_three_dimensions() {
        let (mut sim, db, caster) = fixture(Profile::Sta1Classic);
        let target = sim.spawn_def(db.key("target").unwrap(), PlayerId(2), Vec3::from_f32([50.0, 50.0, 0.0]),
            (Fixed::ZERO, Fixed::ONE)).unwrap();
        let laid = sim.step(&[launch(caster)]).view.a1_specials.effects[0];
        assert_eq!(laid.target, None);
        let acquire = sim.step(&[]).view.a1_specials.effects[0];
        assert_eq!((acquire.target, acquire.at), (Some(target), laid.at));
        let moving = sim.step(&[]).view.a1_specials.effects[0];
        let course = difference(moving.at, laid.at);
        assert!(
            course.x > Fixed::ZERO && course.y > Fixed::ZERO && course.z > Fixed::ZERO
                && (length(course) - Fixed::from_int(2)).abs() < Fixed::from_f64(0.001)
                && course.x < Fixed::from_f64(0.05) && course.y < Fixed::from_f64(0.05),
            "mine movement {:?} from {:?} toward {:?}", course.to_f32(), laid.at.to_f32(), sim.unit(target).unwrap().pos.to_f32()
        );
        let bytes = sim.snapshot();
        let mut restored = Sim::from_snapshot(&bytes, Some(db.clone())).unwrap();
        let legacy = crate::snapshot::chain::legacy(&bytes, crate::snapshot::chain::STOCK_MINE_FLIGHT, 94);
        Sim::from_snapshot(&legacy, Some(db)).expect("format 94 loads without its old mine's heading");
        for _ in 0..12 {
            assert_eq!(sim.step(&[]).view.digest, restored.step(&[]).view.digest);
        }
    }

    #[test]
    fn armada_two_mine_detects_the_hulls_edge_and_accelerates_from_rest() {
        let (mut sim, db, caster) = fixture(Profile::Sta2Classic);
        let target = sim.spawn_def(db.key("target").unwrap(), PlayerId(2), Vec3::from_f32([110.0, 0.0, 0.0]),
            (Fixed::ONE, Fixed::ZERO)).unwrap();
        assert_eq!(sim.step(&[launch(caster)]).view.a1_specials.effects[0].target, None);
        let acquire = sim.step(&[]).view.a1_specials.effects[0];
        assert_eq!(acquire.target, Some(target));
        let advance = difference(sim.step(&[]).view.a1_specials.effects[0].at, acquire.at);
        let first = advance.x;
        assert!(advance.y > Fixed::ZERO);
        assert_eq!(advance.z, Fixed::ZERO, "the forward hardpoint rotates with the hull");
        let second = sim.step(&[]).view.a1_specials.effects[0].at.x - acquire.at.x - first;
        assert!(first > Fixed::ZERO && first < Fixed::ONE);
        assert!(second > first * Fixed::from_int(2));
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        for _ in 0..20 {
            assert_eq!(sim.step(&[]).view.digest, restored.step(&[]).view.digest);
        }
    }

    /// An engines hit is rolled (all weight on engines), so the mine steers to the engines
    /// node, level with the target's centre, not to the hull location's raised node.
    fn engines_aimed(target: &mut UnitDef) {
        target.casualty.system_hit_percent[0] = Fixed::from_int(100);
        target.system_hit_points[0] = Fixed::from_int(100);
        target.mine_aim = Some(sta_content::target_hardpoints::LocationAims {
            systems: [Vec3::from_f32([0.0, 0.0, 20.0]), Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO],
            hull: Vec3::from_f32([0.0, 10.0, 0.0]),
            ..Default::default()
        });
    }

    /// The aim roll weighs a weapons system on at zero hit points, as the hit's own roll does,
    /// and leaves it out while a timed disable holds it: the mine then aims at the hull's node.
    #[test]
    fn a_mine_aim_roll_leaves_out_a_system_on_at_zero_under_a_timed_disable() {
        let (mut sim, db, _) = fixture_with(Profile::Sta2Classic, |t| {
            t.casualty.system_hit_percent[1] = Fixed::from_int(100);
            t.system_hit_points[1] = Fixed::from_int(100);
            t.mine_aim = Some(sta_content::target_hardpoints::LocationAims {
                systems: [Vec3::ZERO, Vec3::from_f32([0.0, 0.0, 20.0]), Vec3::ZERO, Vec3::ZERO, Vec3::ZERO],
                hull: Vec3::from_f32([0.0, 10.0, 0.0]),
                ..Default::default()
            });
        });
        let target = sim.spawn_def(db.key("target").unwrap(), PlayerId(2), Vec3::from_f32([110.0, 0.0, 0.0]), (Fixed::ONE, Fixed::ZERO)).unwrap();
        sim.subsystems.edit(target, |r| r.damage[1] = Fixed::from_int(100).to_bits());
        let t = sim.units.get(target).unwrap().clone();
        let aim = |sim: &Sim| aim_offset(&db, 1, &t, &sim.subsystems, Some(sim.system_holds()));
        assert_eq!(aim(&sim).y, Fixed::ZERO, "on at zero: the weapons node");
        sim.specials.hold_a2_for_test(target, crate::command::Subsystem::Weapons, sim.clock + 100);
        assert!(aim(&sim).y > Fixed::ZERO, "held: the hull's node");
    }

    #[test]
    fn armada_two_mine_steers_to_the_node_of_the_location_it_rolls() {
        let (mut sim, db, caster) = fixture_with(Profile::Sta2Classic, engines_aimed);
        let target = sim.spawn_def(db.key("target").unwrap(), PlayerId(2), Vec3::from_f32([110.0, 0.0, 0.0]),
            (Fixed::ONE, Fixed::ZERO)).unwrap();
        sim.step(&[launch(caster)]);
        let acquire = sim.step(&[]).view.a1_specials.effects[0];
        assert_eq!(acquire.target, Some(target));
        let advance = difference(sim.step(&[]).view.a1_specials.effects[0].at, acquire.at);
        assert!(advance.x > Fixed::ZERO);
        assert_eq!(advance.y, Fixed::ZERO, "the engines node, not the hull location's raised node");
        // The same target with the weight on the hull: the hull location's node.
        let (mut sim, db, caster) = fixture_with(Profile::Sta2Classic, |t| {
            engines_aimed(t);
            t.casualty.system_hit_percent[0] = Fixed::ZERO;
        });
        sim.spawn_def(db.key("target").unwrap(), PlayerId(2), Vec3::from_f32([110.0, 0.0, 0.0]), (Fixed::ONE, Fixed::ZERO)).unwrap();
        sim.step(&[launch(caster)]);
        let acquire = sim.step(&[]).view.a1_specials.effects[0];
        let advance = difference(sim.step(&[]).view.a1_specials.effects[0].at, acquire.at);
        assert!(advance.y > Fixed::ZERO, "{advance:?}");
    }

    #[test]
    fn fleet_operations_mine_steers_to_the_node_of_the_location_it_rolls() {
        let sideways = |t: &mut UnitDef| {
            t.casualty.system_hit_percent[0] = Fixed::from_int(100);
            t.system_hit_points[0] = Fixed::from_int(100);
            t.mine_aim = Some(sta_content::target_hardpoints::LocationAims {
                systems: [Vec3::from_f32([0.0, 0.0, 40.0]), Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO],
                ..Default::default()
            });
        };
        let course = |profile, edit: &dyn Fn(&mut UnitDef)| {
            let (mut sim, db, caster) = fixture_with(profile, |t| edit(t));
            let weapon = db.key("mine").unwrap();
            assert!(!stock_mine(&db, db.weapon(weapon).unwrap()), "{profile:?} flies the generic mine");
            sim.spawn_def(db.key("target").unwrap(), PlayerId(2), Vec3::from_f32([60.0, 0.0, 0.0]), (Fixed::ZERO, Fixed::ONE)).unwrap();
            sim.step(&[launch(caster)]);
            let laid = sim.step(&[]).view.a1_specials.effects[0];
            let moved = sim.step(&[]).view.a1_specials.effects[0];
            difference(moved.at, laid.at)
        };
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let aimed = course(profile, &sideways);
            assert_ne!(aimed.z, Fixed::ZERO, "{profile:?}: toward the engines node beside the centre, {aimed:?}");
        }
        let native = course(Profile::Native, &sideways);
        assert_eq!(native.z, Fixed::ZERO, "the native profile keeps the centre: {native:?}");
    }

    /// What a unit beside a waiting mine is, apart from an ordinary enemy craft.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Beside {
        Enemy,
        /// Its hull reaches into the mine's radius, its centre does not.
        HullInReach,
        Neutral,
        Derelict,
        Engaging,
        /// It counts the layer as an ally, and the layer counts it as an enemy.
        Friendly,
        /// It counts the layer as an enemy, and the layer counts it as an ally.
        Hostile,
        /// Its class sets `invalidAsTarget`.
        Invalid,
        /// In stasis.
        Stasis,
        /// Under a hologram that shows the layer's team.
        ShownAsLayers,
        /// The layer's own, under a hologram that shows the other team.
        OwnShownAsEnemy,
        /// The layer's own.
        Own,
        Starbase,
        /// A station without `is_starbase`.
        Outpost,
    }

    /// Whether a mine takes the unit; `stations` is the mine's `canAttackStations`.
    fn takes(profile: Profile, gravity: bool, beside: Beside, stations: Option<bool>) -> bool {
        let (mut sim, db, caster) = fixture_weapon(profile, |w| {
            w.base.can_attack_stations = stations;
            if gravity {
                w.class.0 = "gravmine".into();
                w.a1_special = None;
                w.base.special = Some(true);
                w.a2_special = Some(sta_content::A2SpecialDef {
                    effect: A2Effect::Stock(StockSpecial::GravityMine { fraction: Fixed::from_f64(0.5), radius: Fixed::from_int(100) }),
                    target: sta_content::A2Target::Immediate, duration: 7, flight: 150, max_targets: 1, hit_condition: 0, projectile: true,
                });
            }
        }, |t| {
            t.invalid_as_target = beside == Beside::Invalid;
            if beside == Beside::Engaging {
                t.hardpoints = vec![Hardpoint { weapon: DefRef::new("fx_cloak_plain"), node: "hp01".into(), arc: None }];
            }
            if matches!(beside, Beside::Starbase | Beside::Outpost) {
                t.class.0 = "starbase".into();
                t.is_starbase = beside == Beside::Starbase;
            }
        });
        // The first special of a new ship waits.
        for _ in 0..60 {
            sim.step(&[]);
        }
        let owner = PlayerId(match beside {
            Beside::Neutral => 7,
            Beside::Own | Beside::OwnShownAsEnemy => 1,
            _ => 2,
        });
        let x = if beside == Beside::HullInReach { 110.0 } else { 60.0 };
        let target = sim.spawn_def(db.key("target").unwrap(), owner, Vec3::from_f32([x, 0.0, 0.0]), (Fixed::ONE, Fixed::ZERO)).unwrap();
        let ally = |sim: &mut Sim, a, b| sim.relations.set(PlayerId(a), PlayerId(b), crate::view::Relation::Ally, crate::view::Relation::Enemy);
        match beside {
            Beside::Derelict => sim.subsystems.edit(target, |row| row.derelict = true),
            Beside::Friendly => ally(&mut sim, 2, 1),
            Beside::Hostile => ally(&mut sim, 1, 2),
            Beside::Stasis => sim.specials.a1.edit_hold(target, |hold| hold.stasis = 10_000),
            Beside::ShownAsLayers => sim.specials.disguise_for_test(target, PlayerId(1)),
            Beside::OwnShownAsEnemy => sim.specials.disguise_for_test(target, PlayerId(2)),
            _ => {}
        }
        let mut commands = vec![launch(caster)];
        (0..140).any(|_| {
            if beside == Beside::Engaging {
                sim.specials.cloak.insert(target, crate::specials::CloakState::Engaging(100));
            }
            let out = sim.step(&commands);
            commands.clear();
            assert!(!out.events.iter().any(|e| matches!(e, crate::SimEvent::Rejected { .. })), "{profile:?}: laid");
            sim.specials.gravity_slow(target, sim.clock).is_some()
                || out.events.iter().any(|e| matches!(e, crate::SimEvent::Hit { target: hit, .. } if *hit == target))
        })
    }

    #[test]
    fn a_mine_of_the_armada_two_family_takes_enemies_only() {
        use Beside::*;
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            for gravity in [false, true] {
                for (beside, stations, taken) in [
                    (Enemy, None, true), (HullInReach, None, true), (Hostile, None, true),
                    (Neutral, None, false), (Derelict, None, false), (Engaging, None, false), (Friendly, None, false),
                    (Invalid, None, true), (Stasis, None, true), (ShownAsLayers, None, false), (OwnShownAsEnemy, None, true), (Own, None, false),
                    (Starbase, None, true), (Starbase, Some(true), true), (Starbase, Some(false), false),
                    (Outpost, Some(false), true),
                ] {
                    assert_eq!(takes(profile, gravity, beside, stations), taken, "{profile:?}, gravity {gravity}: {beside:?}, canAttackStations {stations:?}");
                }
            }
        }
    }

    #[test]
    fn a_native_mine_keeps_its_own_choice() {
        use Beside::*;
        for beside in [Enemy, Neutral, Derelict, Engaging, Friendly, Hostile, Starbase] {
            assert!(takes(Profile::Native, false, beside, None), "{beside:?}");
        }
        assert!(!takes(Profile::Native, false, HullInReach, None));
        assert!(takes(Profile::Native, true, Derelict, None));
        assert!(!takes(Profile::Native, true, Starbase, None), "a native gravity mine wants the key set");
        assert!(takes(Profile::Native, true, Starbase, Some(true)));
    }

    #[test]
    fn mine_intersects_the_yawed_shield_surface_from_outside() {
        let (mut sim, db, _) = fixture(Profile::Sta2Classic);
        let target = sim.spawn_def(db.key("target").unwrap(), PlayerId(2),
            Vec3::from_f32([100.0, 0.0, 50.0]), (Fixed::ONE, Fixed::ZERO)).unwrap();
        let unit = sim.units.get(target).unwrap();
        let shape = crate::combat::ordnance_motion::ShieldHitShape {
            shield: ShieldGeometry { centre: Vec3::from_f32([2.0, 0.0, 8.0]), axes: Vec3::from_f32([4.0, 2.0, 10.0]) },
            scale: None,
        };
        let at = Vec3::from_f32([60.0, 0.0, 48.0]);
        let shift = Vec3::from_f32([60.0, 0.0, 0.0]);
        let hit = shield_entry(at, shift, unit, shape).unwrap();
        assert!((hit.x - Fixed::from_int(98)).abs() < Fixed::from_f64(0.001), "{hit:?}");
        assert_eq!(hit.z, at.z);
        let above = Vec3::from_f32([60.0, 3.0, 48.0]);
        assert_eq!(shield_entry(above, shift, unit, shape), None);
        let inside = Vec3::from_f32([108.0, 0.0, 48.0]);
        assert_eq!(shield_entry(inside, shift, unit, shape), None);
    }

    #[test]
    fn installed_stock_mines_arm_acquire_and_hit() {
        for (variable, profile) in [
            ("STA64_TEST_A1_INSTALL", Profile::Sta1Classic),
            ("STA64_TEST_A2_STOCK_INSTALL", Profile::Sta2Classic),
        ] {
            let Ok(root) = std::env::var(variable) else { continue };
            let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), None).unwrap();
            let (index, _) = sta_content::OdfIndex::build(&vfs);
            let (db, _) = ContentDb::load(&vfs, &index).unwrap();
            assert_eq!(db.profile(), profile);
            let db = Arc::new(db);
            for (weapon_name, layer, research) in [
                ("gamine", "fdestroy", "fedpod4"),
                ("ggrvmine", "kdestroy", "klipod4"),
            ] {
                let weapon = db.weapon(db.key(weapon_name).unwrap()).unwrap();
                assert!(stock_mine(&db, weapon));
                let ship = db.unit(db.key(layer).unwrap()).unwrap();
                assert!(ship.shield_geometry.is_some(), "{profile:?} {layer} shield geometry");
                let slot = crate::specials::specials_indexed(&db, ship).position(|(_, _, w)| w.key == weapon.key).unwrap();
                let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: ship.race.clone(), control: Control::Idle };
                let mut sim = Sim::from_setup(&GameSetup {
                    seed: 17, map: Arc::new(MapDef::empty()), content: db.clone(),
                    players: vec![seat(1), seat(2)], options: GameOptions::default(),
                });
                let ahead = (Fixed::ZERO, Fixed::ONE);
                let caster = sim.spawn_def(ship.key, PlayerId(1), Vec3::ZERO, ahead).unwrap();
                sim.spawn_def(db.key(research).unwrap(), PlayerId(1), Vec3::from_f32([0.0, 0.0, -3000.0]), ahead).unwrap();
                let range = weapon.base.detect_radius.expect("installed mine sensor radius");
                assert!(range > Fixed::ZERO);
                // In the Armada II family a new ship's special weapon starts on its first wait, at most one `shotDelay`.
                for _ in 0..=weapon.refire {
                    sim.step(&[]);
                }
                let target = sim.spawn_def(ship.key, PlayerId(2), Vec3 {
                    z: range / Fixed::from_int(2), ..Vec3::ZERO
                }, ahead).unwrap();
                let fired = sim.step(&[Command {
                    player: PlayerId(1), seq: 0,
                    kind: CommandKind::Order(Order::Special { units: vec![caster], slot: slot as u8, target: Target::None }),
                }]);
                assert!(fired.view.a1_specials.effects.iter().any(|e| e.weapon == weapon.key && e.target.is_none()), "{profile:?} {weapon_name}");
                let acquired = sim.step(&[]);
                assert!(acquired.view.a1_specials.effects.iter().any(|e| e.weapon == weapon.key && e.target == Some(target)),
                    "{profile:?} {weapon_name}, radius {range:?}, target at {:?}, effects {:?}", sim.unit(target).unwrap().pos, acquired.view.a1_specials.effects);
                let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
                assert!((0..240).any(|_| {
                    let hit = sim.step(&[]);
                    assert_eq!(hit.view.digest, restored.step(&[]).view.digest);
                    hit.events.iter().any(|event| {
                        matches!(event, crate::event::SimEvent::Hit { target: who, weapon: which, .. } if *who == target && *which == weapon.key)
                    })
                }), "{profile:?} {weapon_name}");
                if let Some((fraction, _)) = gravity(weapon) {
                    assert_eq!(sim.specials.gravity_slow(target, sim.clock), Some(fraction));
                    if profile == Profile::Sta2Classic {
                        assert!(!sim.warp_gates_pass(sim.unit(target).unwrap(), &[]));
                        for _ in 0..12 {
                            sim.apply_gravity_mine(target, caster, weapon.key, fraction);
                        }
                        let floor = ship.movement.combat_speed / Fixed::from_int(2);
                        assert!(sim.impulse_overrides().contains(&(target, floor)));
                    }
                }
                eprintln!("{profile:?} {} laid {} and it struck the target", ship.odf, weapon.odf);
            }
        }
    }
}
