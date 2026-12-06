//! Stock anti-matter mine arming, detection and flight (static executable).

use serde::{Deserialize, Serialize};
use sta_content::def::ShieldGeometry;
use sta_content::{A2Effect, ContentDb, Profile, WeaponDef};
use sta_content::stock_special::StockSpecial;
use sta_core::{ContentKey, Fixed, TICK_HZ, Tick, Vec3};

use crate::Sim;
use crate::relations::Diplomacy;
use crate::view::UnitFlags;
use crate::world::{Entity, EntityKind, Fnv};

use super::{Flight, Kind, State, eligible};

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

pub(super) fn stock_mine(db: &ContentDb, weapon: &WeaponDef) -> bool {
    matches!(db.profile(), Profile::Sta1Classic | Profile::Sta2Classic)
        && (weapon.class.0 == "antimine" && weapon.a1_special.is_some_and(|data| data.kind == Kind::Mines)
            || stock_gravity_mine(db, weapon))
}

pub(in crate::specials) fn stock_gravity_mine(db: &ContentDb, weapon: &WeaponDef) -> bool {
    matches!(db.profile(), Profile::Sta1Classic | Profile::Sta2Classic)
        && weapon.class.0 == "gravmine" && gravity(weapon).is_some()
}

fn gravity(weapon: &WeaponDef) -> Option<(Fixed, Fixed)> {
    match weapon.a2_special?.effect {
        A2Effect::Stock(StockSpecial::GravityMine { fraction, radius }) => Some((fraction, radius)),
        _ => None,
    }
}

fn difference(to: Vec3, from: Vec3) -> Vec3 {
    let sub = |a: Fixed, b: Fixed| Fixed::from_bits(a.to_bits().saturating_sub(b.to_bits()));
    Vec3 { x: sub(to.x, from.x), y: sub(to.y, from.y), z: sub(to.z, from.z) }
}

fn length(v: Vec3) -> Fixed {
    let sum = [v.x, v.y, v.z].into_iter()
        .map(|axis| u128::from(axis.to_bits().unsigned_abs()).pow(2))
        .fold(0, u128::saturating_add);
    Fixed::from_bits(i64::try_from(sum.isqrt()).unwrap_or(i64::MAX))
}

fn direction(v: Vec3, len: Fixed) -> Vec3 {
    Vec3 { x: v.x / len, y: v.y / len, z: v.z / len }
}

fn dot(a: Vec3, b: Vec3) -> Fixed {
    a.x * b.x + a.y * b.y + a.z * b.z
}

/// Apply the steering limit to the total angle toward the aim in three dimensions.
fn steer(heading: Vec3, aim: Vec3, limit: Fixed) -> Vec3 {
    let (cos, sin) = crate::kinematics::rotate_by((Fixed::ONE, Fixed::ZERO), limit);
    let alignment = dot(heading, aim).clamp(-Fixed::ONE, Fixed::ONE);
    if alignment >= cos {
        return aim;
    }
    let side = Vec3 {
        x: aim.x - heading.x * alignment,
        y: aim.y - heading.y * alignment,
        z: aim.z - heading.z * alignment,
    };
    let sideways = length(side);
    let perpendicular = if sideways > Fixed::ZERO {
        direction(side, sideways)
    } else {
        let side = if heading.x.abs() < Fixed::from_f64(0.9) {
            Vec3 { x: Fixed::ZERO, y: heading.z, z: -heading.y }
        } else {
            Vec3 { x: -heading.z, y: Fixed::ZERO, z: heading.x }
        };
        direction(side, length(side))
    };
    let turned = Vec3 {
        x: heading.x * cos + perpendicular.x * sin,
        y: heading.y * cos + perpendicular.y * sin,
        z: heading.z * cos + perpendicular.z * sin,
    };
    direction(turned, length(turned))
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
    pub(super) fn step_stock_mine(&mut self, db: &ContentDb, flight: &mut Flight, weapon: &WeaponDef, motion: &mut MineMotion) -> bool {
        if self.clock < motion.arm_at {
            return true;
        }
        let armada_one = db.profile() == Profile::Sta1Classic;
        let gravity = gravity(weapon);
        let Some(id) = flight.target else {
            let dip = Diplomacy::new(&self.players, &self.relations);
            let detect = weapon.base.detect_radius
                .or_else(|| gravity.map(|(_, radius)| radius))
                .or_else(|| weapon.a1_special.map(|data| data.radius).filter(|r| *r > Fixed::ZERO))
                .unwrap_or(Fixed::from_int(50));
            flight.target = self.units.iter().filter(|target| {
                let valid = if armada_one {
                    matches!(target.kind, EntityKind::Craft | EntityKind::Station)
                        && !target.flags.contains(UnitFlags::DYING) && !target.is_unfinished()
                        && !db.unit(target.def).is_some_and(|def| def.invalid_as_target)
                } else {
                    eligible(target, db)
                };
                if target.id == flight.caster || !valid || self.wormhole_transit.is_stuffed(target.id) {
                    return false;
                }
                if armada_one {
                    !dip.confirmed_ally(flight.owner, target.owner)
                } else {
                    dip.is_enemy(flight.owner, target.owner)
                        && !target.flags.contains(UnitFlags::CLOAKED)
                        && !self.subsystems.get(target.id).is_some_and(|row| row.derelict)
                        && (target.kind == EntityKind::Craft || weapon.base.can_attack_stations != Some(false))
                }
            }).filter_map(|target| {
                let radius = if armada_one {
                    Fixed::ZERO
                } else {
                    db.unit(target.def).and_then(|def| def.shield_geometry)
                        .map_or_else(|| self.full_radius(target.def), |shield| max_axis(shield.axes))
                };
                let gap = length(difference(target.pos, flight.at));
                (gap <= detect + radius).then_some((gap, target.id))
            }).min().map(|(_, id)| id);
            return true;
        };
        let Some(target) = self.units.get(id) else { return false };
        let centre = difference(target.pos, flight.at);
        let offset = if armada_one {
            centre
        } else {
            let aim = db.unit(target.def).and_then(|def| def.mine_aim).unwrap_or(Vec3::ZERO);
            let local = crate::group::rotate_offset(aim, target.heading);
            Vec3 { x: centre.x + local.x, y: centre.y + local.y, z: centre.z + local.z }
        };
        let distance = length(offset);
        let hz = Fixed::from_int(TICK_HZ as i32);
        let max_speed = weapon.shot_speed.max(Fixed::ZERO);
        let (step, next_speed) = if armada_one {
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
        let shielded = weapon.base.ignore_shield != Some(true) && if armada_one {
            target.hull[0] > crate::combat::casualty::A1_HEALTH_ZERO
        } else {
            target.shields.now[0] > Fixed::ZERO
        };
        let shield_contact = shielded.then(|| {
            if let Some(shield) = db.unit(target.def).and_then(|def| def.shield_geometry) {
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
        if shield_contact.is_some() || distance < step || (!armada_one && distance == step) {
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

fn max_axis(axes: Vec3) -> Fixed {
    axes.x.max(axes.y).max(axes.z)
}

fn shield_entry(at: Vec3, shift: Vec3, target: &Entity, shield: ShieldGeometry) -> Option<Vec3> {
    let (x, z) = target.heading;
    let local = crate::group::rotate_offset(difference(at, target.pos), (-x, z));
    let start = difference(local, shield.centre);
    let ray = crate::group::rotate_offset(shift, (-x, z));
    let end = Vec3 { x: start.x + ray.x, y: start.y + ray.y, z: start.z + ray.z };
    let part = segment_ellipsoid_entry(start, end, shield.axes)?;
    let hit = travel(shift, part);
    Some(Vec3 { x: at.x + hit.x, y: at.y + hit.y, z: at.z + hit.z })
}

/// Intersect a segment with the entering surface. Clip to the axis-aligned
/// box first so fixed-point sphere coordinates stay within [-1, 1].
fn segment_ellipsoid_entry(start: Vec3, end: Vec3, axes: Vec3) -> Option<Fixed> {
    if start == end {
        return None;
    }
    let spans = [(start.x, end.x, axes.x), (start.y, end.y, axes.y), (start.z, end.z, axes.z)]
        .map(|(a, b, r)| [a, b, r].map(|v| i128::from(v.to_bits())));
    let mut lo = 0i128;
    let mut hi = i128::from(Fixed::ONE.to_bits());
    for [a, b, r] in spans {
        if r <= 0 || a.min(b) > r || a.max(b) < -r {
            return None;
        }
        if a.abs() > r {
            lo = lo.max(((a.clamp(-r, r) - a) << 32) / (b - a));
        }
        if b.abs() > r {
            hi = hi.min(((b.clamp(-r, r) - a) << 32) / (b - a));
        }
    }
    if lo > hi {
        return None;
    }
    let normalize = |part: i128| {
        let [x, y, z] = spans.map(|[a, b, r]| {
            let v = a + (((b - a) * part) >> 32);
            Fixed::from_bits(((v.clamp(-r, r) << 32) / r) as i64)
        });
        Vec3 { x, y, z }
    };
    let a = normalize(lo);
    let delta = difference(normalize(hi), a);
    let span = length(delta);
    let origin_sq = dot(a, a);
    if span == Fixed::ZERO {
        return (lo == hi && origin_sq == Fixed::ONE).then(|| Fixed::from_bits(lo as i64));
    }
    let approach = -dot(a, direction(delta, span));
    let discriminant = Fixed::ONE - origin_sq + approach * approach;
    if discriminant < Fixed::ZERO {
        return None;
    }
    let entry = approach - discriminant.sqrt();
    if entry < Fixed::ZERO || entry > span {
        return None;
    }
    let lo = Fixed::from_bits(lo as i64);
    let hi = Fixed::from_bits(hi as i64);
    Some(lo + (hi - lo) * (entry / span))
}

fn travel(heading: Vec3, distance: Fixed) -> Vec3 {
    Vec3 { x: heading.x * distance, y: heading.y * distance, z: heading.z * distance }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sta_content::{A1SpecialDef, DefRef, Hardpoint, MapDef, UnitDef, WeaponKind};
    use sta_core::{EntityId, PlayerId, TeamId};

    use super::*;
    use crate::WorldSource;
    use crate::command::{Command, CommandKind, Order, Target};
    use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};

    fn fixture(profile: Profile) -> (Sim, Arc<ContentDb>, EntityId) {
        let mut weapon = WeaponDef::new("mine", "antimine", WeaponKind::Projectile);
        weapon.damage = Fixed::from_int(40);
        weapon.shot_speed = Fixed::from_int(60);
        weapon.base.omega_turn = Some(Fixed::ONE);
        weapon.base.shot_accel = Some(Fixed::from_int(120));
        weapon.base.detect_radius = Some(Fixed::from_int(100));
        weapon.a1_special = Some(A1SpecialDef { flight_ticks: 150, ..A1SpecialDef::new(Kind::Mines) });
        let mut ship = UnitDef::new("minelayer", "craft");
        ship.hull = Fixed::from_int(250);
        ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("mine"), node: "hp01".into(), arc: None }];
        let mut target = UnitDef::new("target", "craft");
        target.hull = ship.hull;
        target.radius = Fixed::from_int(20);
        target.mine_aim = Some(Vec3::from_f32([0.0, 10.0, 20.0]));
        let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
            .weapon(weapon).unit(ship).unit(target).build().unwrap());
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

    #[test]
    fn mine_intersects_the_yawed_shield_surface_from_outside() {
        let (mut sim, db, _) = fixture(Profile::Sta2Classic);
        let target = sim.spawn_def(db.key("target").unwrap(), PlayerId(2),
            Vec3::from_f32([100.0, 0.0, 50.0]), (Fixed::ONE, Fixed::ZERO)).unwrap();
        let unit = sim.units.get(target).unwrap();
        let shape = ShieldGeometry {
            centre: Vec3::from_f32([2.0, 0.0, 8.0]),
            axes: Vec3::from_f32([4.0, 2.0, 10.0]),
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
