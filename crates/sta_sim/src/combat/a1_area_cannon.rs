//! Armada I's area cannon selects individual targets in craft-grid order.

use std::cmp::Reverse;

use sta_content::{ContentDb, Profile, UnitDef, def::{A1AreaCannon, A1AreaRelation}};
use sta_core::{Fixed, PlayerId, Vec3};

use crate::{relations::Diplomacy, view::{Relation, UnitFlags}, world::{Entities, Entity, EntityKind, Table}};

use super::ordnance_motion::{difference, length};

// The engine's craft grid covers the map in 200-unit cells (static).
const CELL: i128 = Fixed::from_int(200).to_bits() as i128;

/// Whether an area cannon fires by the grid of this file.
pub(super) fn area_cannons_search_the_grid(profile: Profile) -> bool {
    match profile {
        // Read from the executable, static.
        Profile::Sta1Classic => true,
        // Their area launchers and effect objects are others (`effect_objects`).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false,
        // Ours, not chosen.
        Profile::Native => false,
    }
}

/// Armada I Utritium Balls repeatedly activate their area launchers even
/// without a fire target or a hull health pool (read from the executable, static).
pub(crate) fn is_area_hazard(db: &ContentDb, def: &UnitDef) -> bool {
    area_cannons_search_the_grid(db.profile()) && def.class.0 == "u_ball_obj" && def.hardpoints.iter()
        .any(|point| db.weapon(point.weapon.key).is_some_and(|weapon|
            weapon.base.special != Some(true) && weapon.a1_area_cannon.is_some()))
}

#[derive(Clone, Copy)]
struct Axis {
    origin: i128,
    last: Option<i128>,
}

impl Axis {
    fn new(extent: Option<(Fixed, Fixed)>) -> Self {
        extent.map_or(Self { origin: 0, last: None }, |(lo, hi)| {
            let origin = i128::from(lo.to_bits());
            let last = (i128::from(hi.to_bits()) - origin).max(0) / CELL;
            Self { origin, last: Some(last) }
        })
    }

    fn cell(self, raw: i128) -> i128 {
        (raw - self.origin).div_euclid(CELL)
    }

    fn locate(self, at: Fixed) -> i128 {
        let index = self.cell(i128::from(at.to_bits()));
        self.last.map_or(index, |last| index.clamp(0, last))
    }

    fn query(self, at: Fixed, margin: i128) -> (i128, i128) {
        let raw = i128::from(at.to_bits());
        (self.cell(raw - margin), self.cell(raw + margin))
    }
}

pub(crate) struct A1AreaGrid<'a> {
    x: Axis,
    z: Axis,
    widest: Fixed,
    cells: Vec<(i128, i128, &'a Entity)>,
    db: &'a ContentDb,
    diplomacy: Diplomacy<'a>,
    perception: &'a Table<PlayerId>,
}

impl<'a> A1AreaGrid<'a> {
    pub(crate) fn new(units: &'a Entities, db: &'a ContentDb, bounds: Option<(Vec3, Vec3)>,
        diplomacy: Diplomacy<'a>, perception: &'a Table<PlayerId>,
    ) -> Self {
        let x = Axis::new(bounds.map(|(lo, hi)| (lo.x, hi.x)));
        let z = Axis::new(bounds.map(|(lo, hi)| (lo.z, hi.z)));
        let mut widest = Fixed::ZERO;
        let mut cells: Vec<_> = units.iter().filter(|unit| matches!(unit.kind, EntityKind::Craft | EntityKind::Station))
            .map(|unit| {
                widest = widest.max(db.unit(unit.def).map_or(Fixed::ZERO, |def| def.radius));
                (z.locate(unit.pos.z), x.locate(unit.pos.x), unit)
            }).collect();
        // The native row walk is z then x, with newly inserted craft at the
        // head of each cell. STA64's ids preserve the spawn order.
        cells.sort_unstable_by_key(|&(row, col, unit)| (row, col, Reverse(unit.id)));
        Self { x, z, widest, cells, db, diplomacy, perception }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn targets(&self, source: &Entity, rule: A1AreaCannon, range: Fixed,
        disguise: Option<PlayerId>, affordable: usize, allows: impl Fn(&Entity) -> bool,
    ) -> Vec<&'a Entity> {
        let source_radius = self.db.unit(source.def).map_or(Fixed::ZERO, |def| def.radius);
        let margin = i128::from(range.to_bits()) + i128::from(self.widest.to_bits());
        let (left, right) = self.x.query(source.pos.x, margin);
        let (near, far) = self.z.query(source.pos.z, margin);
        let range_bits = i128::from(range.to_bits());
        // After the planar query the original compares 3D hull-surface
        // distance with squared weapon range (read from the executable, static).
        let reach = range_bits * range_bits / i128::from(Fixed::ONE.to_bits());
        let start = self.cells.partition_point(|&(row, _, _)| row < near);
        self.cells[start..].iter().take_while(|&&(row, _, _)| row <= far).filter_map(|&(_, col, target)| {
            if col < left || col > right || target.id == source.id || target.hull[0] <= Fixed::ZERO
                || target.is_unfinished() || target.flags.contains(UnitFlags::DYING) || !allows(target)
            {
                return None;
            }
            let perceived = self.perception.get(target.id).copied().unwrap_or(target.owner);
            let relation = match disguise {
                Some(team) if target.owner == team => Relation::Ally,
                Some(_) if target.owner == source.owner => Relation::Enemy,
                _ => self.diplomacy.view(source.owner, perceived),
            };
            if (rule.relation == A1AreaRelation::NonEnemies && relation == Relation::Enemy)
                || (rule.relation == A1AreaRelation::NonAllies && relation == Relation::Ally)
            {
                return None;
            }
            let def = self.db.unit(target.def)?;
            let span = i128::from(length(difference(target.pos, source.pos)).to_bits());
            let surface = span - i128::from(def.radius.to_bits()) - i128::from(source_radius.to_bits());
            (surface <= reach).then_some(target)
        }).take((rule.max_targets as usize).min(affordable)).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sta_content::{DefRef, Hardpoint, MapDef, WeaponDef, WeaponKind};
    use sta_core::{EntityId, TeamId};

    use crate::command::{AlertState, Command, CommandKind, Edit, Order, Target};
    use crate::replay::Recorder;
    use crate::setup::{Control, GameSetup, PlayerSetup};
    use crate::{SimEvent, WorldSource};

    use super::*;

    fn point(x: i32, y: i32, z: i32) -> Vec3 {
        Vec3 { x: Fixed::from_int(x), y: Fixed::from_int(y), z: Fixed::from_int(z) }
    }

    #[test]
    fn an_armada_one_attack_fires_the_area_cannon_in_cell_order_and_keeps_old_replays() {
        let mut beam = WeaponDef::new("burst", "phaser", WeaponKind::Beam);
        beam.range = Fixed::from_int(120);
        beam.damage = Fixed::from_int(5);
        beam.duration = 2;
        beam.refire = 30;
        beam.a1_area_cannon = Some(A1AreaCannon { max_targets: 2, relation: A1AreaRelation::NonAllies });
        let mut ship = UnitDef::new("target", "craft");
        ship.hull = Fixed::from_int(100);
        ship.radius = Fixed::from_int(5);
        ship.sensor = Fixed::from_int(500);
        let mut caster = ship.clone();
        caster.odf = "caster".into();
        caster.hardpoints.push(Hardpoint { weapon: DefRef::new("burst"), node: String::new(), arc: None });
        let build = |weapon| Arc::new(ContentDb::builder().profile(Profile::Sta1Classic)
            .unit(ship.clone()).unit(caster.clone()).weapon(weapon).build().unwrap());
        let db = build(beam.clone());
        beam.a1_area_cannon = None;
        let legacy_db = build(beam);
        assert_ne!(db.hash(), legacy_db.hash());

        let map = MapDef { bounds: (point(0, -20000, 0), point(2500, 20000, 2500)), ..MapDef::empty() };
        let mut setup = GameSetup {
            seed: 71, map: Arc::new(map), content: db.clone(), options: Default::default(),
            players: [0, 1, 2, 0].into_iter().enumerate().map(|(i, team)| PlayerSetup {
                id: PlayerId(i as u8), team: TeamId(team), race: String::new(), control: Control::Human,
            }).collect(),
        };
        let edit = |seq, edit| Command { player: PlayerId::SCRIPT, seq, kind: CommandKind::Edit(edit) };
        let spawn = |seq, odf, player, pos| edit(seq, Edit::Spawn {
            odf: db.key(odf).unwrap(), player: PlayerId(player), pos, heading: (Fixed::ZERO, Fixed::ONE),
        });
        let seed = [
            spawn(0, "caster", 0, point(650, 0, 650)),
            spawn(1, "target", 1, point(650, 0, 560)),
            spawn(2, "target", 2, point(663, 0, 571)),
            spawn(3, "target", 3, point(657, 0, 570)),
            spawn(4, "target", 1, point(650, 18000, 581)),
            spawn(5, "target", 1, point(650, 0, 730)),
            edit(6, Edit::SetRelation { from: PlayerId(0), to: PlayerId(2), relation: Relation::Neutral }),
            edit(7, Edit::Alert(EntityId(1), AlertState::Green)),
        ];
        let cast = Command { player: PlayerId(0), seq: 0,
            kind: CommandKind::Order(Order::Attack { units: vec![EntityId(1)], target: EntityId(6) }) };
        let fired = |events: &[SimEvent]| events.iter().filter_map(|e| match e {
            SimEvent::Fired { shooter: EntityId(1), target: Target::Entity(id), .. } => Some(*id),
            _ => None,
        }).collect::<Vec<_>>();
        let mut current = Recorder::with_interval(&setup, 1);
        let starting = current.step(&seed);
        let attack = current.step(std::slice::from_ref(&cast));
        assert_eq!(fired(&attack.events), [EntityId(3), EntityId(2)], "opening {:?}; attack {:?}", starting.events, attack.events);
        assert_eq!(current.sim().view().beam_rows.len(), 2);

        setup.content = legacy_db;
        let mut legacy = Recorder::with_interval(&setup, 1);
        legacy.step(&seed);
        assert_eq!(fired(&legacy.step(&[cast]).events), [EntityId(6)]);
        let snapshot = crate::snapshot::chain::legacy(&legacy.sim().snapshot(), crate::snapshot::chain::A1_HERO_FLAGS,
            crate::snapshot::PRE_A1_AREA_CANNON_FORMAT);
        assert_eq!(crate::Sim::from_snapshot(&snapshot, Some(db.clone())).unwrap().view().beam_rows.len(), 1);
        let expected = legacy.sim().view();
        assert_eq!(legacy.finish().play(db).unwrap().view(), expected);
    }

    #[test]
    fn an_installed_utritium_ball_fires_without_an_order_and_expires() {
        let Ok(root) = std::env::var("STA64_TEST_A1_INSTALL") else { return };
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), None).unwrap();
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        let db = Arc::new(db);
        let ball = db.units().find(|def| is_area_hazard(&db, def)).expect("installed area hazard");
        let weapon = ball.hardpoints.iter().filter_map(|point| db.weapon(point.weapon.key))
            .find(|w| w.a1_area_cannon.is_some()).unwrap();
        let limit = weapon.a1_area_cannon.unwrap().max_targets as usize;
        let victim = db.units().filter(|u| EntityKind::of_def(u) == EntityKind::Craft && !u.hidden
            && u.hull > Fixed::ZERO && u.hardpoints.is_empty()).min_by_key(|u| u.radius).unwrap();
        let setup = GameSetup {
            seed: 19, content: db.clone(), map: Arc::new(MapDef::empty()), options: Default::default(),
            players: [0, 1].map(|n| PlayerSetup { id: PlayerId(n), team: TeamId(n),
                race: String::new(), control: Control::Human }).into(),
        };
        let mut sim = crate::Sim::from_setup(&setup);
        let ahead = (Fixed::ZERO, Fixed::ONE);
        let hazard = sim.spawn_def(ball.key, PlayerId(0), Vec3::ZERO, ahead).unwrap();
        let spacing = weapon.range / Fixed::from_int((limit + 2) as i32);
        for i in 0..=limit {
            let x = spacing * Fixed::from_int(i as i32 - (limit / 2) as i32);
            let pos = Vec3 { x, z: weapon.range / Fixed::from_int(3), ..Vec3::ZERO };
            sim.spawn_def(victim.key, PlayerId(1), pos, ahead).unwrap();
        }
        let first = sim.step(&[]);
        assert_eq!(first.events.iter().filter(|event| matches!(event,
            SimEvent::Fired { shooter, weapon: key, .. } if *shooter == hazard && *key == weapon.key
        )).count(), limit);
        let mut restored = crate::Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        let mut hit = false;
        for _ in 0..=ball.life.expect("authored lifetime") {
            let out = sim.step(&[]);
            assert_eq!(out.view.digest, restored.step(&[]).view.digest);
            hit |= out.events.iter().any(|event| matches!(event,
                SimEvent::Hit { by, weapon: key, .. } if *by == hazard && *key == weapon.key
            ));
        }
        assert!(hit);
        assert!(sim.unit(hazard).is_none());
    }

    #[test]
    fn an_installed_utritium_beam_sets_the_ball_scale_and_uses_its_area_cannon_for_damage() {
        use sta_content::{A2Effect, TechTree};
        use sta_content::stock_special::{FieldKind, StockSpecial};

        let Ok(root) = std::env::var("STA64_TEST_A1_INSTALL") else { return };
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), None).unwrap();
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        let beam = db.weapons().find(|weapon| weapon.a2_special.is_some_and(|rule| matches!(rule.effect,
            A2Effect::Stock(StockSpecial::Field { kind: FieldKind::Ultritium, .. })))).unwrap();
        let (beam_key, range, scale) = (beam.key, beam.range, beam.a1_utritium_scale.unwrap());
        let (tree, warnings) = TechTree::parse("fixture.tt", &format!("{}.odf 0\n", beam.odf));
        assert!(warnings.is_empty());
        let db = Arc::new(db.with_tech_tree(tree));
        let (caster, slot) = db.units().find_map(|unit| {
            crate::specials::specials_indexed(&db, unit).position(|(_, _, weapon)| weapon.key == beam_key)
                .and_then(|slot| u8::try_from(slot).ok()).map(|slot| (unit, slot))
        }).expect("mounted field launcher");
        let ball = db.units().find(|def| is_area_hazard(&db, def)).unwrap();
        let collision_damage = ball.special_hazard.unwrap().damage;
        assert!(collision_damage > Fixed::ZERO, "the old parallel aura would cause damage in this fixture");
        let victim = db.units().filter(|u| EntityKind::of_def(u) == EntityKind::Craft && !u.hidden
            && u.hull > Fixed::ZERO && u.hardpoints.is_empty()).min_by_key(|u| u.radius).unwrap();
        let mut sim = crate::Sim::from_setup(&GameSetup {
            seed: 7, content: db.clone(), map: Arc::new(MapDef::empty()), options: Default::default(),
            players: [0, 1].map(|n| PlayerSetup { id: PlayerId(n), team: TeamId(n),
                race: String::new(), control: Control::Human }).into(),
        });
        let ahead = (Fixed::ZERO, Fixed::ONE);
        let centre = Vec3 { z: range * Fixed::from_f64(0.75), ..Vec3::ZERO };
        let owner = PlayerId(0);
        let ship = sim.spawn_def(caster.key, owner, Vec3::ZERO, ahead).unwrap();
        let enemy = sim.spawn_def(victim.key, PlayerId(1), Vec3 { x: Fixed::from_int(5), ..centre }, ahead).unwrap();
        let quiet = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Alert(ship, AlertState::Green)) };
        let cast = Command { player: owner, seq: 0, kind: CommandKind::Order(Order::Special { units: vec![ship], slot, target: Target::Point(centre) }) };
        let out = sim.step(&[quiet, cast]);
        let hazard = out.view.units.iter().find(|u| u.def == ball.key).expect("the cast created the ball");
        let id = hazard.id;
        assert_eq!(hazard.pos, centre);
        assert_eq!(out.view.appearance.model_scale(id), Some(scale));
        let mut restored = crate::Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        assert_eq!(restored.view().appearance.model_scale(id), Some(scale));
        let mut landed = false;
        for _ in 0..ball.life.unwrap() {
            let tick = sim.step(&[]);
            restored.step(&[]);
            assert_eq!(sim.digest(), restored.digest());
            for event in tick.events.iter() {
                if let SimEvent::Hit { target, by, weapon, .. } = event && *target == enemy {
                    assert_ne!(*by, ship, "the spawning beam must not cause a second hit");
                    landed |= *by == id && *weapon != beam_key;
                }
            }
        }
        assert!(landed, "only the ball's cannon dealt damage");
    }
}
