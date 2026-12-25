//! Armada I Director's Cut attack paths and pursuit steering.

use std::{collections::BTreeMap, sync::Arc};

use serde::{Deserialize, Serialize};
use sta_content::{A1CombatArea, A1DogfightRules, ContentDb, Profile};
use sta_core::{EntityId, Fixed, Vec3};

use crate::{Rng, Sim};
use crate::combat::ordnance_motion::{difference, length};
use crate::kinematics::{self, Dogfight};
use crate::world::{Entities, Entity, EntityKind, Fnv};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(crate) struct Maneuver {
    target: EntityId,
    path: u32,
    point: u32,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Maneuvers(BTreeMap<EntityId, Maneuver>);

impl Maneuvers {
    pub(crate) fn remove(&mut self, id: EntityId) {
        self.0.remove(&id);
    }

    pub(crate) fn forget(&mut self, id: EntityId) {
        self.0.retain(|&actor, row| actor != id && row.target != id);
    }

    pub(super) fn retain_attacks(&mut self, attack_of: impl Fn(EntityId) -> Option<EntityId>) {
        self.0.retain(|&actor, row| attack_of(actor) == Some(row.target));
    }

    pub(crate) fn rows(&self) -> Vec<(EntityId, Maneuver)> {
        let Maneuvers(rows) = self;
        rows.iter().map(|(&actor, &row)| (actor, row)).collect()
    }

    pub(crate) fn from_rows(rows: Vec<(EntityId, Maneuver)>, enabled: bool, units: &Entities, db: Option<&ContentDb>) -> Option<Self> {
        if rows.is_empty() {
            return Some(Self::default());
        }
        let db = db.filter(|db| enabled && db.profile() == Profile::Sta1Classic)?;
        if rows.windows(2).any(|pair| pair[0].0 >= pair[1].0) || rows.iter().any(|&(actor, row)| {
            actor == row.target || units.get(row.target).is_none_or(|target| target.kind != EntityKind::Craft)
                || units.get(actor).filter(|craft| craft.kind == EntityKind::Craft)
                    .and_then(|craft| db.unit(craft.def))
                    .and_then(|def| def.a1_attack_paths.get(row.path as usize))
                    .is_none_or(|points| points.is_empty() || row.point as usize > points.len())
        }) {
            return None;
        }
        Some(Self(rows.into_iter().collect()))
    }

    /// Once a craft has started a path it can follow it past the initial attack range.
    #[allow(clippy::too_many_arguments, reason = "path selection borrows the participants, content rules and seeded RNG separately")]
    pub(super) fn steer(&mut self, craft: &Entity, target: &Entity, paths: &[Arc<[Vec3]>], within_range: bool, area: A1CombatArea, three_dimensional: bool, rng: &mut Rng) -> Option<Dogfight> {
        if paths.is_empty() || target.kind != EntityKind::Craft {
            self.remove(craft.id);
            return None;
        }
        if self.0.get(&craft.id).is_some_and(|row| row.target != target.id || row.path as usize >= paths.len()) {
            self.remove(craft.id);
        }
        if within_range {
            self.0.entry(craft.id).or_insert_with(|| Maneuver {
                target: target.id,
                path: (rng.next_u64() % paths.len() as u64) as u32,
                point: 0,
            });
        }
        let row = self.0.get_mut(&craft.id)?;
        let path = &paths[row.path as usize];
        let aim = |point: Vec3| {
            let offset = if three_dimensional {
                kinematics::a1::flight::path_offset(target, point)
            } else {
                crate::group::rotate_offset(point, target.heading)
            };
            let height = target.pos.y + offset.y;
            Vec3 {
                x: target.pos.x + offset.x,
                y: if three_dimensional { height } else { height.clamp(area.floor.min(area.ceiling), area.floor.max(area.ceiling)) },
                z: target.pos.z + offset.z,
            }
        };
        if let Some(&point) = path.get(row.point as usize)
            && length(difference(aim(point), craft.pos)) < Fixed::from_int(20)
        {
            row.point += 1;
        }
        match path.get(row.point as usize) {
            // Armada.exe opens the next leg at three times impulse throttle.
            Some(&point) => Some(Dogfight { aim: aim(point), throttle: Fixed::from_int(3),
                combat_area: three_dimensional.then_some(area) }),
            None => {
                if !within_range {
                    self.remove(craft.id);
                }
                None
            }
        }
    }
}

impl Sim {
    pub(crate) fn hash_directors_cut(&self, hash: &mut Fnv) {
        if self.directors_cut {
            hash.str("a1-directors-cut");
            if !self.a1_maneuvers.0.is_empty() {
                hash.u64(self.a1_maneuvers.0.len() as u64);
                for (&actor, row) in &self.a1_maneuvers.0 {
                    hash.u64(u64::from(actor.0));
                    hash.u64(u64::from(row.target.0));
                    hash.u64(u64::from(row.path));
                    hash.u64(u64::from(row.point));
                }
            }
        }
    }
}

pub(super) fn pursuit_point(
    craft: &Entity,
    enemy: &Entity,
    distance: Fixed,
    clearance: Fixed,
    turn_radius: Fixed,
    rules: A1DogfightRules,
) -> Vec3 {
    let radial = if distance > Fixed::ZERO {
        (
            (craft.pos.x - enemy.pos.x) / distance,
            (craft.pos.z - enemy.pos.z) / distance,
        )
    } else {
        (-craft.heading.0, -craft.heading.1)
    };
    let angle = rules
        .pursuit_angle
        .clamp(-kinematics::pi(), kinematics::pi());
    let offset = kinematics::rotate_by(radial, -angle);
    let radius = rules
        .anchor_radius
        .max(clearance + kinematics::arrive_distance())
        .max(turn_radius * Fixed::from_int(2));
    Vec3 {
        x: enemy.pos.x + offset.0 * radius,
        y: enemy.pos.y,
        z: enemy.pos.z + offset.1 * radius,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sta_content::{
        ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile, UnitDef, WeaponDef, WeaponKind,
    };
    use sta_core::{EntityId, PlayerId, TeamId};

    use super::*;
    use crate::WorldSource;
    use crate::command::{Command, CommandKind, Order};
    use crate::replay::{Recorder, Replay};
    use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};

    fn setup(profile: Profile, enabled: bool) -> GameSetup {
        setup_with_paths(profile, enabled, Vec::new())
    }

    fn setup_with_paths(profile: Profile, enabled: bool, paths: Vec<Arc<[Vec3]>>) -> GameSetup {
        setup_with_physics(profile, enabled, paths, None)
    }

    fn setup_with_physics(profile: Profile, enabled: bool, paths: Vec<Arc<[Vec3]>>, attitude: Option<sta_content::A1AttitudeDynamics>) -> GameSetup {
        let play = sta_content::A1Dynamics { attitude, ..crate::kinematics::a1_tests::play() };
        let mut weapon = WeaponDef::new("beam", "phaser", WeaponKind::Beam);
        weapon.range = Fixed::from_int(300);
        weapon.damage = Fixed::ONE;
        weapon.refire = 30;
        let mut ship = UnitDef::new("ship", "craft");
        ship.hull = Fixed::from_int(10_000);
        ship.radius = Fixed::from_int(4);
        ship.sensor = Fixed::from_int(600);
        ship.movement = MoveStats::from_f32(24.0, 1.0, 3.0, 1.0, 2.0);
        ship.a1_combat_dynamics = Some(sta_content::A1Dynamics {
            turn_radius: Fixed::from_int(13),
            ..play
        });
        ship.a1_attack_paths = paths.into();
        ship.hardpoints = vec![Hardpoint {
            weapon: DefRef::new("beam"),
            node: "hp01".into(),
            arc: None,
        }];
        let mut station = UnitDef::new("station", "starbase");
        station.radius = Fixed::from_int(12);
        station.hull = Fixed::from_int(10_000);
        let db = ContentDb::builder()
            .profile(profile)
            .a1_play_physics(Some(play))
            .weapon(weapon)
            .unit(ship)
            .unit(station)
            .build()
            .unwrap();
        GameSetup {
            seed: 68,
            map: Arc::new(MapDef::empty()),
            content: Arc::new(db),
            players: [0, 1]
                .into_iter()
                .map(|seat| PlayerSetup {
                    id: PlayerId(seat),
                    team: TeamId(seat),
                    race: "test".into(),
                    // Human seats: a computer seat's idle craft takes attack orders of its own
                    // under Armada I (#1483).
                    control: if seat == 0 { Control::Human } else { Control::Remote },
                })
                .collect(),
            options: GameOptions {
                directors_cut: enabled,
                ..GameOptions::default()
            },
        }
    }

    #[test]
    fn combat_banks_and_climbs_and_a_legacy_save_keeps_planar_steering() {
        use crate::snapshot::{PRE_A1_FLIGHT_FORMAT, chain};

        let params = sta_content::A1AttitudeDynamics {
            pitch_rotation_speed: Fixed::from_f64(3.5), max_pitch: Fixed::from_int(70), max_roll: Fixed::from_int(30),
            yaw_roll_rate: Fixed::from_f64(1.221), yaw_roll_angle: Fixed::from_f64(0.174),
            pitch_rate: Fixed::from_int(2), pitch_angle: Fixed::from_f64(-1.774),
            pitch_velocity_angle: Fixed::from_f64(-2.566), up_down_inertia: Fixed::from_f64(0.5),
            left_right_inertia: Fixed::from_f64(0.5),
        };
        let path = Arc::from([Vec3::from_f32([-160.0, 150.0, 240.0])]);
        let old = setup_with_paths(Profile::Sta1Classic, true, vec![Arc::clone(&path)]);
        let new = setup_with_physics(Profile::Sta1Classic, true, vec![path], Some(params));
        let mut planar = Sim::from_setup(&old);
        let mut live = Sim::from_setup(&new);
        let key = new.content.key("ship").unwrap();
        let pair = |sim: &mut Sim| {
            let heading = (Fixed::ZERO, Fixed::ONE);
            let a = sim.spawn_def(key, PlayerId(0), Vec3::from_f32([0.0, 0.0, -100.0]), heading).unwrap();
            let b = sim.spawn_def(key, PlayerId(1), Vec3::ZERO, heading).unwrap();
            (a, b)
        };
        let (ship, enemy) = pair(&mut live);
        assert_eq!(pair(&mut planar), (ship, enemy));
        let attack = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![ship], target: enemy }) };
        live.step(std::slice::from_ref(&attack));
        planar.step(&[attack]);
        for _ in 0..15 {
            live.step(&[]);
            planar.step(&[]);
        }
        let view = live.view();
        let [pitch, bank] = view.appearance.attitude(ship).unwrap();
        assert!(pitch > Fixed::from_f64(0.02), "{pitch:?}");
        assert!(bank > Fixed::from_f64(0.02), "{bank:?}");
        assert!(view.unit(ship).unwrap().pos.y > Fixed::ZERO);
        let muzzle = Vec3::from_f32([0.0, 0.0, 12.0]);
        assert!(crate::kinematics::a1::flight::model_offset(live.unit(ship).unwrap(), muzzle).y > Fixed::ZERO);

        let mut copy = Sim::from_snapshot(&live.snapshot(), Some(new.content.clone())).unwrap();
        let legacy = chain::legacy(&planar.snapshot(), chain::A1_FLIGHT, PRE_A1_FLIGHT_FORMAT);
        let mut continued = Sim::from_snapshot(&legacy, Some(new.content.clone())).unwrap();
        assert_eq!(continued.digest(), planar.digest());
        assert_eq!(Replay::new(&old).setup(new.content.clone()).unwrap().content.hash(), old.content.hash());
        for _ in 0..60 {
            assert_eq!(live.step(&[]).view.digest, copy.step(&[]).view.digest);
            assert_eq!(planar.step(&[]).view.digest, continued.step(&[]).view.digest);
        }
        let resaved = Sim::from_snapshot(&continued.snapshot(), Some(new.content.clone())).unwrap();
        assert_eq!(resaved.digest(), continued.digest());
    }

    #[test]
    fn directors_cut_follows_three_dimensional_points_past_firing_range_and_through_restore() {
        let path = Arc::from([Vec3::from_f32([40.0, 30.0, 310.0]), Vec3::from_f32([190.0, 60.0, 200.0])]);
        let config = setup_with_paths(Profile::Sta1Classic, true, vec![path]);
        let key = config.content.key("ship").unwrap();
        let mut sim = Sim::from_setup(&config);
        let ship = sim.spawn_def(key, PlayerId(0), Vec3::from_f32([0.0, 0.0, -100.0]), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let target = sim.spawn_def(key, PlayerId(1), Vec3::from_f32([0.0, 10.0, 0.0]), (Fixed::ONE, Fixed::ZERO)).unwrap();
        let attack = Order::Attack { units: vec![ship], target };
        sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(attack) }]);
        assert_eq!(sim.a1_maneuvers.0[&ship].point, 0);

        let world_point = Vec3::from_f32([310.0, 40.0, -40.0]);
        let heading = (Fixed::ONE, Fixed::ZERO);
        let victim = sim.units.get_mut(target).unwrap();
        victim.pos = Vec3::from_f32([0.0, 10.0, 0.0]);
        victim.heading = heading;
        // The first waypoint is beyond the nominal weapon range, in the rotated frame.
        sim.units.get_mut(ship).unwrap().pos = world_point;
        sim.step(&[]);
        assert_eq!(sim.a1_maneuvers.0[&ship].point, 1);

        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(config.content.clone())).unwrap();
        for _ in 0..15 {
            assert_eq!(sim.step(&[]).view.digest, restored.step(&[]).view.digest);
        }
        assert!(sim.unit(ship).unwrap().pos.y > world_point.y);
    }

    #[test]
    fn snapshots_without_attack_paths_load_from_the_previous_content_digest() {
        use crate::snapshot::{PRE_A1_MANEUVER_FORMAT, chain};

        let old = setup(Profile::Sta1Classic, false);
        let path = Arc::from([Vec3::from_f32([10.0, 10.0, 100.0])]);
        let new = setup_with_paths(Profile::Sta1Classic, false, vec![path]);
        assert_ne!(old.content.hash(), new.content.hash());
        let before = Sim::from_setup(&old);
        let bytes = chain::legacy(&before.snapshot(), chain::A1_MANEUVERS, PRE_A1_MANEUVER_FORMAT);
        let restored = Sim::from_snapshot(&bytes, Some(new.content.clone())).unwrap();
        assert_eq!(restored.digest(), Sim::from_setup(&new).digest());
        assert!(restored.a1_maneuvers.0.is_empty());
    }

    fn spawn(sim: &mut Sim) -> (EntityId, EntityId) {
        let db = sim.content.clone().unwrap();
        let heading = (Fixed::ZERO, Fixed::ONE);
        let ship = sim
            .spawn_def(
                db.key("ship").unwrap(),
                PlayerId(0),
                Vec3::from_f32([0.0, 0.0, -100.0]),
                heading,
            )
            .unwrap();
        let enemy = sim
            .spawn_def(db.key("station").unwrap(), PlayerId(1), Vec3::ZERO, heading)
            .unwrap();
        (ship, enemy)
    }

    #[test]
    fn directors_cut_moves_the_attacker_and_snapshot_keeps_the_same_flight() {
        let profiles = |enabled| setup(Profile::Sta1Classic, enabled);
        let mut dogfight = Sim::from_setup(&profiles(true));
        let mut normal = Sim::from_setup(&profiles(false));
        assert_ne!(dogfight.digest(), normal.digest());
        assert_ne!(
            dogfight.section_digests().movement,
            normal.section_digests().movement
        );
        let (ship, enemy) = spawn(&mut dogfight);
        assert_eq!(spawn(&mut normal), (ship, enemy));
        let initial = dogfight.unit(ship).unwrap().pos;
        let order = Order::Attack {
            units: vec![ship],
            target: enemy,
        };
        let attack = Command {
            player: PlayerId(0),
            seq: 0,
            kind: CommandKind::Order(order),
        };
        dogfight.step(std::slice::from_ref(&attack));
        normal.step(&[attack]);
        for _ in 0..240 {
            dogfight.step(&[]);
            normal.step(&[]);
        }
        assert_eq!(normal.unit(ship).unwrap().pos, initial);
        assert_ne!(dogfight.unit(ship).unwrap().pos.x, initial.x);
        assert!(dogfight.unit(ship).unwrap().speed > Fixed::ZERO);
        assert_eq!(dogfight.unit(enemy).unwrap().pos, Vec3::ZERO);

        let mut restored =
            Sim::from_snapshot(&dogfight.snapshot(), dogfight.content.clone()).unwrap();
        for _ in 0..240 {
            dogfight.step(&[]);
            restored.step(&[]);
        }
        assert_eq!(dogfight.digest(), restored.digest());
        assert!(dogfight.unit(enemy).unwrap().hull[0] < Fixed::from_int(10_000));
        restored.step(&[Command {
            player: PlayerId(0),
            seq: 1,
            kind: CommandKind::Order(Order::Stop { units: vec![ship] }),
        }]);
        assert!(restored.weapons.attack_of(ship).is_none());
        assert!(restored.unit(ship).unwrap().target.is_none());
    }

    #[test]
    fn old_a1_saves_and_replay_digests_ignore_only_the_new_rules() {
        let setup = setup(Profile::Sta1Classic, false);
        let sim = Sim::from_setup(&setup);
        let entries = setup.content.digest().entries();
        assert!(entries.iter().any(|e| e.key == "a1-dogfight:ship"));
        let old_hash = sta_content::ContentDigest::from_entries(
            entries
                .iter()
                .filter(|e| e.key != "a1-dogfight:ship")
                .cloned()
                .collect(),
        )
        .hash64();
        assert_ne!(old_hash, setup.content.hash());

        use crate::snapshot::{PRE_DIRECTORS_CUT_FORMAT, chain};
        let mut old_save = chain::legacy(&sim.snapshot(), chain::DIRECTORS_CUT, PRE_DIRECTORS_CUT_FORMAT);
        old_save[10..18].copy_from_slice(&old_hash.to_le_bytes());
        let restored = Sim::from_snapshot(&old_save, Some(setup.content.clone())).unwrap();
        assert_eq!(restored.digest(), sim.digest());

        let mut old_replay = Recorder::with_interval(&setup, 1).finish();
        old_replay.content_hash = old_hash;
        old_replay.digests = vec![(0, sim.digest_with_content_hash(old_hash))];
        assert_eq!(
            old_replay.play(setup.content.clone()).unwrap().digest(),
            sim.digest()
        );
        old_replay.options.directors_cut = true;
        assert!(matches!(
            old_replay.play(setup.content),
            Err(crate::replay::ReplayError::ContentMismatch { .. })
        ));
    }

    #[test]
    fn directors_cut_is_a1_only_and_is_recorded_in_replays() {
        for profile in [
            Profile::Sta2Classic,
            Profile::Fo4,
            Profile::Fo3,
            Profile::Native,
        ] {
            assert_eq!(
                Sim::from_setup(&setup(profile, false)).digest(),
                Sim::from_setup(&setup(profile, true)).digest(),
            );
        }
        let setup = setup(Profile::Sta1Classic, true);
        let rec = Recorder::with_interval(&setup, 1);
        let digest = rec.sim().digest();
        let replay = Replay::decode(&rec.finish().encode()).unwrap();
        assert!(replay.options.directors_cut);
        assert_eq!(replay.play(setup.content).unwrap().digest(), digest);
    }
}
