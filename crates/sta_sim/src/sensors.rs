//! Sensors and per-player visibility (SIM-12), behind
//! `WorldView::visible_to` (S3).
//!
//! Visibility is a pure function of the entities, the content (for sensor
//! ranges) and the seats, recomputed at the end of every tick. Nothing here is
//! stored in `Sim`, so it is not in the digest and snapshots need no change.
//!
//! Rules:
//!
//! - A player sees every entity of its own team (allies share vision).
//! - A player also sees every other entity that is within the sensor range of
//!   any non-projectile entity of its team, measured in the XZ plane. Exactly
//!   at the range is not seen (the grid's overlap test is strict).
//! - Cloaked entities require a researched Armada I tachyon detector or shared allied sight.
//! - Neutral entities (owner not seated) see nothing and are seen like any
//!   other non-allied entity.
//!
//! Sensor range is `UnitDef::sensor` (zero means blind). Entities not made
//! from content (the legacy `Sim::spawn`), or whose definition is gone, use
//! [`DEFAULT_SENSOR`].

use sta_content::ContentDb;
use sta_core::{EntityId, Fixed, PlayerId, Tick};

use crate::combat::damage::Subsystems;
use crate::command::Subsystem;
use crate::relations::Diplomacy;
use crate::specials::Specials;
use crate::spatial::{Body, Grid};
use crate::view::UnitFlags;
use crate::world::{Entities, Entity, EntityKind};

/// Sensor range, in world units, of entities with no definition.
pub const DEFAULT_SENSOR: i32 = 800;

/// Grid cells are 2^9 = 512 units wide, about half a typical sensor range.
const CELL_LOG2: u32 = 9;

/// Sensor range of `e`.
pub fn range(e: &Entity, content: Option<&ContentDb>) -> Fixed {
    if e.kind == EntityKind::Projectile {
        return Fixed::ZERO;
    }
    match content.and_then(|c| c.unit(e.def)) {
        Some(def) => def.sensor,
        None => Fixed::from_int(DEFAULT_SENSOR),
    }
}

/// Armada II uses `damagedScan` both when sensors fail and during timed
/// disables such as the Positronic Jammer.
pub(crate) fn range_override(
    e: &Entity,
    content: Option<&ContentDb>,
    subsystems: &Subsystems,
    specials: &Specials,
    tick: Tick,
) -> Option<Fixed> {
    let held = specials.a2_held(e.id, Subsystem::Sensors, tick);
    let Some(def) = content.filter(|db| db.profile().is_armada2()).and_then(|db| db.unit(e.def)) else {
        return held.then_some(Fixed::ZERO);
    };
    let n = crate::combat::damage::system(Subsystem::Sensors);
    let hp = def.system_hit_points[n];
    let failed = subsystems.get(e.id).is_some_and(|row| {
        row.off & (1 << n) != 0 || hp > Fixed::ZERO && row.damage[n] >= hp.to_bits()
    });
    (held || failed).then_some(def.stats.damaged_scan.unwrap_or(Fixed::ZERO))
}

/// What each seat sees: `(player, entity ids ascending)`, ascending player.
/// Seats with no mission override share sight with their team; a mission
/// relation shares it only between mutual allies (SIM-63, read from the
/// executable: confirmed Ally).
pub fn compute(
    units: &Entities,
    content: Option<&ContentDb>,
    dip: Diplomacy<'_>,
    specials: &Specials,
    subsystems: &Subsystems,
    tick: Tick,
) -> Vec<(PlayerId, Vec<EntityId>)> {
    let players = dip.players;
    if players.is_empty() {
        return Vec::new();
    }
    let upgrades = content.map(|db| crate::ship_upgrades::ShipUpgrades::collect(db, units));
    let bodies: Vec<Body> = units
        .iter()
        .map(|e| Body {
            id: e.id,
            pos: e.pos,
            radius: Fixed::ZERO,
            movable: false,
        })
        .collect();
    let grid = Grid::build(&bodies, CELL_LOG2);
    let cloaked: Vec<_> = units
        .iter()
        .map(|u| {
            u.flags.contains(UnitFlags::CLOAKED)
                || u.kind == EntityKind::Craft && content.is_some_and(|db| {
                    specials.auras(db, units, tick, u, dip)
                        .any(|aura| aura == sta_content::stock_special::Aura::Cloak)
                })
        })
        .collect();

    // Both the grid and the entities are in ID order. Mark by position in
    // that order so overlapping sensors don't allocate or collect duplicates.
    let own: Vec<_> = players
        .iter()
        .map(|&(owner, _)| {
            let mut seen = vec![false; units.len()];
            let mut scout_ids = Vec::new();
            for (target, fleet) in specials.intel(owner, tick) {
                if let Some(target) = units.get(target) {
                    if fleet {
                        scout_ids.extend(units.iter().filter(|e| e.owner == target.owner).map(|e| e.id));
                    } else {
                        scout_ids.push(target.id);
                    }
                }
            }
            scout_ids.sort_unstable();
            scout_ids.dedup();
            for (i, e) in units.iter().enumerate().filter(|(_, e)| {
                e.owner == owner || scout_ids.binary_search(&e.id).is_ok()
            }) {
                seen[i] = true;
                let base = range_override(e, content, subsystems, specials, tick).unwrap_or_else(|| range(e, content));
                let r = base * upgrades.as_ref().map_or(Fixed::ONE, |u| u.sensor_multiplier(e.owner));
                if r > Fixed::ZERO {
                    let detector = content.is_some_and(|db| crate::specials::Specials::a1_detector(db, units, dip, e));
                    for j in grid.overlapping_indices(e.pos, r) {
                        seen[j] |= detector || !cloaked[j];
                    }
                }
            }
            (owner, seen)
        })
        .collect();

    let mut visible = vec![false; units.len()];
    own.iter()
        .map(|(p, seen)| {
            visible.copy_from_slice(seen);
            for (q, allied_seen) in &own {
                if p != q && dip.confirmed_ally(*p, *q) {
                    for (out, &input) in visible.iter_mut().zip(allied_seen) {
                        *out |= input;
                    }
                }
            }
            let ids = units.iter()
                .zip(&visible)
                .filter_map(|(e, &seen)| seen.then_some(e.id))
                .collect();
            (*p, ids)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_core::{TeamId, Vec3};
    use crate::WorldSource;
    use crate::command::{Command, CommandKind, Order};
    use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use crate::{Sim, WorldView};
    use std::sync::Arc;

    fn at(x: i32, z: i32) -> Vec3 {
        Vec3 {
            x: Fixed::from_int(x),
            y: Fixed::ZERO,
            z: Fixed::from_int(z),
        }
    }

    fn seat(id: u8, team: u8) -> PlayerSetup {
        PlayerSetup {
            id: PlayerId(id),
            team: TeamId(team),
            race: "fx".into(),
            control: Control::Idle,
        }
    }

    /// Players 0 and 1 are allies (team 0), player 2 is the enemy (team 1).
    /// The map's own objects are far from the test area.
    fn sim() -> Sim {
        let setup = GameSetup {
            seed: 3,
            map: Arc::new(sta_content::fake::two_bases()),
            content: Arc::new(sta_content::fake::db()),
            players: vec![seat(0, 0), seat(1, 0), seat(2, 1)],
            options: GameOptions::default(),
        };
        Sim::from_setup(&setup)
    }

    fn sees(v: &WorldView, p: u8, id: EntityId) -> bool {
        v.visible_to(PlayerId(p)).iter().any(|u| u.id == id)
    }

    fn within(a: Vec3, b: Vec3, r: i32) -> bool {
        let (dx, dz) = (a.x - b.x, a.z - b.z);
        dx * dx + dz * dz < Fixed::from_int(r) * Fixed::from_int(r)
    }

    /// The visibility scenario: an enemy cruiser flies past a station, and
    /// the station's owner (and its ally) sees it exactly while it is inside
    /// the range.
    #[test]
    fn enemy_enters_and_leaves_sensor_range() {
        let mut sim = sim();
        let content = sim.content().unwrap().clone();
        let key = |n: &str| content.key(n).unwrap();
        // Far off the map's own objects.
        let home = at(90_000, 90_000);
        let station = sim
            .spawn_def(
                key("fx_station"),
                PlayerId(0),
                home,
                (Fixed::ZERO, Fixed::ONE),
            )
            .unwrap();
        let ally = sim
            .spawn_def(
                key("fx_miner"),
                PlayerId(1),
                at(90_000, 80_000),
                (Fixed::ZERO, Fixed::ONE),
            )
            .unwrap();
        let cruiser = sim
            .spawn_def(
                key("fx_cruiser"),
                PlayerId(2),
                at(88_000, 90_000),
                (Fixed::ONE, Fixed::ZERO),
            )
            .unwrap();
        assert_eq!(
            content.unit(key("fx_station")).unwrap().sensor,
            Fixed::from_int(1500)
        );
        assert_eq!(
            content.unit(key("fx_cruiser")).unwrap().sensor,
            Fixed::from_int(1000)
        );

        let go = Command {
            player: PlayerId(2),
            seq: 0,
            kind: CommandKind::Order(Order::Move {
                units: vec![cruiser],
                to: at(92_000, 90_000),
                queue: false,
            }),
        };
        let mut cmds = vec![go];
        let (mut entered, mut left) = (None, None);
        let mut digest = 0xcbf2_9ce4_8422_2325u64;
        for _ in 0..60 * 120 {
            let v = sim.step(&cmds).view;
            cmds.clear();
            let p = v.unit(cruiser).unwrap().pos;
            let inside = within(p, home, 1500);
            assert_eq!(sees(&v, 0, cruiser), inside, "tick {}", v.tick);
            assert_eq!(
                sees(&v, 1, cruiser),
                inside,
                "ally shares vision, tick {}",
                v.tick
            );
            // The cruiser's own 1000 reaches the station only when closer.
            assert_eq!(sees(&v, 2, station), within(p, home, 1000));
            assert!(sees(&v, 2, cruiser));
            // Allies always see each other; the enemy never sees the far miner.
            assert!(sees(&v, 0, ally) && sees(&v, 1, station));
            assert!(!sees(&v, 2, ally));
            if inside && entered.is_none() {
                entered = Some(v.tick);
            }
            if !inside && entered.is_some() && left.is_none() {
                left = Some(v.tick);
            }
            for id in &v.visibility.iter().find(|x| x.0 == PlayerId(0)).unwrap().1 {
                digest = (digest ^ id.0 as u64 ^ (v.tick << 32)).wrapping_mul(0x100_0000_01b3);
            }
        }
        println!("entered {entered:?} left {left:?} digest {digest:#x}");
        assert_eq!((entered, left), EXPECTED_TICKS);
        assert_eq!(digest, EXPECTED_DIGEST);
    }

    #[test]
    fn cloaked_is_hidden_from_enemies_only() {
        let mut sim = sim();
        let content = sim.content().unwrap().clone();
        let key = |n: &str| content.key(n).unwrap();
        let a = sim
            .spawn_def(
                key("fx_cruiser"),
                PlayerId(0),
                at(90_000, 90_000),
                (Fixed::ZERO, Fixed::ONE),
            )
            .unwrap();
        let c = sim
            .spawn_def(
                key("fx_cruiser"),
                PlayerId(2),
                at(90_100, 90_000),
                (Fixed::ZERO, Fixed::ONE),
            )
            .unwrap();
        assert!(sees(&sim.view(), 0, c));
        let e = sim.units.get_mut(c).unwrap();
        e.flags = e.flags | UnitFlags::CLOAKED;
        let v = sim.view();
        assert!(!sees(&v, 0, c) && !sees(&v, 1, c));
        assert!(sees(&v, 2, c) && sees(&v, 2, a));
    }

    #[test]
    fn shared_sight_stays_sorted_with_gaps_in_entity_ids() {
        let db = sta_content::fake::db();
        let def = db.unit(db.key("fx_cruiser").unwrap()).unwrap();
        let mut units = Entities::new();
        let mut spawn = |player, x| {
            units.spawn(Entity::from_def(
                def, db.features(), PlayerId(player), at(x, 0), (Fixed::ZERO, Fixed::ONE),
            ))
        };
        let far = spawn(0, 5_000);
        let removed = spawn(2, 25);
        let enemy = spawn(2, 50);
        let ally = spawn(1, 0);
        units.remove(removed).unwrap();

        let seats = [(PlayerId(0), TeamId(0)), (PlayerId(1), TeamId(0)), (PlayerId(2), TeamId(1))];
        let seen = compute(&units, Some(&db), Diplomacy::plain(&seats), &Specials::default(), &Subsystems::default(), 0);
        assert_eq!(seen, vec![
            (PlayerId(0), vec![far, enemy, ally]),
            (PlayerId(1), vec![far, enemy, ally]),
            (PlayerId(2), vec![enemy, ally]),
        ]);
    }

    #[test]
    fn views_without_visibility_data_are_omniscient() {
        let v = WorldView {
            units: sim().view().units.clone(),
            ..Default::default()
        };
        assert_eq!(v.visible_to(PlayerId(9)).len(), v.units.len());
    }

    #[test]
    fn sensors_are_deterministic() {
        assert_eq!(sim().view().visibility, sim().view().visibility);
    }

    const EXPECTED_TICKS: (Option<u64>, Option<u64>) = (Some(122), Some(765));
    const EXPECTED_DIGEST: u64 = 0xeb35_965c_18a5_09b9;
}
