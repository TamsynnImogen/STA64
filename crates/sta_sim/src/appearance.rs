//! Read-only presentation data (RND-33). Faction labels do not change rules or
//! digests. Subsystem health is derived from the existing saved damage state.

use serde::{Deserialize, Serialize};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, Tick};

use crate::{Sim, command::Subsystem, world::EntityKind};

/// Engines, weapons, shields, life support, sensors; no inferred hull state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemAppearance {
    pub enabled: bool,
    pub health: [Fixed; 2],
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppearanceView {
    /// Hull-local yaw and pitch for locally simulated mount models, in radians.
    #[serde(skip)]
    pub turret_angles: Vec<((EntityId, u8), [Fixed; 2])>,
    /// Owning-seat faction from the resolved setup. Missing means unknown.
    pub factions: Vec<(PlayerId, String)>,
    /// Only definition-backed live craft/stations. A zero-HP system is unknown.
    pub systems: Vec<(EntityId, [Option<SystemAppearance>; 5])>,
    /// The switched-off systems whose class gives them no hit points
    /// ([`sta_content::UnitDef::systems_absent`]), one bit each in the order of `systems`, in entity order;
    /// units with none are not listed, nor is one under construction (INTERIM: what the original draws of
    /// them during the build is not measured).
    #[serde(default)]
    pub absent_off: Vec<(EntityId, u8)>,
    /// Active Holo-Generator models and team colours, sorted by caster.
    #[serde(default)]
    pub projections: Vec<(EntityId, ContentKey, PlayerId)>,
    /// Temporary model scale overrides, in entity order.
    #[serde(default)]
    pub model_scales: Vec<(EntityId, Fixed)>,
    /// Computer overrides whose takeover runs, for their visual, in target order.
    #[serde(default)]
    pub overrides: Vec<OverrideRow>,
    /// Black hole creators and flux waves at work, for their model: in launch order.
    #[serde(default)]
    pub scaled_shots: Vec<ScaledShotRow>,
    /// Nebula creators whose cloud stands, for their light: in launch order; drawing only.
    #[serde(default)]
    pub nebula_creators: Vec<ScaledShotRow>,
    /// Pitch (nose up) and bank (right wing up) in radians, in entity order: Director’s Cut
    /// craft and Armada II smooth-control craft that are not level.
    #[serde(default)]
    pub attitudes: Vec<(EntityId, [Fixed; 2])>,
    /// Landing colony ships' drawn scales, in entity order ([`crate::colony`]): drawing only.
    #[serde(default)]
    pub landing_scales: Vec<(EntityId, Fixed)>,
    /// The colonizer pods in flight, by ship, then oldest first ([`crate::colony`]): drawing only.
    #[serde(default)]
    pub colony_pods: Vec<ColonyPodRow>,
    /// Draw scales missions wrote (`entity.scale`), in entity order ([`crate::script_draw`]).
    #[serde(default)]
    pub script_scales: Vec<(EntityId, [Fixed; 3])>,
    /// Team and minimap colours missions wrote (`player.color`), unclamped, in seat order
    /// ([`crate::script_draw`]).
    #[serde(default)]
    pub seat_colours: Vec<(PlayerId, [Fixed; 3])>,
    /// The live probe torpedoes' scanners, in launch order: what each lets its owner's team see, for the fog
    /// ([`crate::specials::probe`]).
    #[serde(default)]
    pub probe_scans: Vec<ProbeScanRow>,
    /// The live probe torpedoes to draw, in launch order, those without a scanner too.
    #[serde(default)]
    pub probes: Vec<ProbeRow>,
}

/// A live probe torpedo as it is drawn: a streak from where it is back towards where it started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeRow {
    pub owner: PlayerId,
    /// The launcher weapon, whose ordnance keys give the looks.
    pub weapon: sta_core::ContentKey,
    pub at: sta_core::Vec3,
    pub from: sta_core::Vec3,
    /// What it flies in a tick; zero once it has stopped.
    pub step: sta_core::Vec3,
}

/// A live probe torpedo's scanner: its owner, where it is and how far it sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeScanRow {
    pub owner: PlayerId,
    pub at: sta_core::Vec3,
    pub range: Fixed,
}

/// A colonizer pod on its way to a planet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColonyPodRow {
    /// The colony ship it left.
    pub ship: EntityId,
    pub weapon: ContentKey,
    pub owner: PlayerId,
    pub at: sta_core::Vec3,
    /// The planet's centre: it flies straight there.
    pub toward: sta_core::Vec3,
    /// Units per second in open space; over the planet it is `scale` times that.
    pub speed: Fixed,
    /// Its drawn scale, 1 until it is within `orbitRange` of the surface.
    pub scale: Fixed,
}

/// A computer override that has hit: the firer, the target, the weapon and the tick of the hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverrideRow {
    pub target: EntityId,
    pub source: EntityId,
    pub weapon: ContentKey,
    pub hit: Tick,
}

/// A black hole creator, flux wave or nebula creator at work: its weapon, where it is, and the ticks it opened and ends
/// (a black hole's or flux wave's scale over that span is the weapon's, [`sta_content::stock_special::ModelScale`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScaledShotRow {
    pub weapon: ContentKey,
    pub owner: PlayerId,
    pub at: sta_core::Vec3,
    pub opened: Tick,
    pub ends: Tick,
}

impl AppearanceView {
    pub fn faction(&self, owner: PlayerId) -> Option<&str> {
        self.factions
            .binary_search_by_key(&owner, |r| r.0)
            .ok()
            .map(|i| self.factions[i].1.as_str())
    }

    pub fn projected_model(&self, id: EntityId) -> Option<ContentKey> {
        self.projections.binary_search_by_key(&id, |r| r.0).ok().map(|i| self.projections[i].1)
    }

    pub fn projected_owner(&self, id: EntityId) -> Option<PlayerId> {
        self.projections.binary_search_by_key(&id, |r| r.0).ok().map(|i| self.projections[i].2)
    }

    pub fn systems(&self, id: EntityId) -> Option<&[Option<SystemAppearance>; 5]> {
        self.systems
            .binary_search_by_key(&id, |r| r.0)
            .ok()
            .map(|i| &self.systems[i].1)
    }

    /// The bits of `absent_off` for `id`, 0 when not listed.
    pub fn absent_off(&self, id: EntityId) -> u8 {
        self.absent_off.binary_search_by_key(&id, |r| r.0).map_or(0, |i| self.absent_off[i].1)
    }

    pub fn model_scale(&self, id: EntityId) -> Option<Fixed> {
        self.model_scales.binary_search_by_key(&id, |row| row.0).ok().map(|i| self.model_scales[i].1)
    }

    pub fn landing_scale(&self, id: EntityId) -> Option<Fixed> {
        self.landing_scales.binary_search_by_key(&id, |row| row.0).ok().map(|i| self.landing_scales[i].1)
    }

    pub fn script_scale(&self, id: EntityId) -> Option<[Fixed; 3]> {
        self.script_scales.binary_search_by_key(&id, |row| row.0).ok().map(|i| self.script_scales[i].1)
    }

    pub fn seat_colour(&self, seat: PlayerId) -> Option<[Fixed; 3]> {
        self.seat_colours.binary_search_by_key(&seat, |row| row.0).ok().map(|i| self.seat_colours[i].1)
    }

    pub fn attitude(&self, id: EntityId) -> Option<[Fixed; 2]> {
        self.attitudes.binary_search_by_key(&id, |row| row.0).ok().map(|i| self.attitudes[i].1)
    }
}

impl Sim {
    pub(crate) fn appearance_view(&self) -> AppearanceView {
        const ORDER: [Subsystem; 5] =
            [Subsystem::Engines, Subsystem::Weapons, Subsystem::Shields, Subsystem::LifeSupport, Subsystem::Sensors];
        let absent_off = self
            .units
            .iter()
            .filter(|u| matches!(u.kind, EntityKind::Craft | EntityKind::Station) && !u.is_unfinished())
            .filter_map(|u| {
                let absent = self.content.as_ref()?.unit(u.def)?.systems_absent;
                let off = (0..5)
                    .filter(|&i| absent & (1 << i) != 0 && self.subsystem_state(u.id, ORDER[i]).is_some_and(|(on, _)| !on))
                    .fold(0u8, |bits, i| bits | (1 << i));
                (off != 0).then_some((u.id, off))
            })
            .collect();
        let systems = self
            .units
            .iter()
            .filter_map(|u| {
                if !matches!(u.kind, EntityKind::Craft | EntityKind::Station) {
                    return None;
                }
                let def = self.content.as_ref()?.unit(u.def)?;
                let health = std::array::from_fn(|i| {
                    let max = def.system_hit_points[i];
                    if max <= Fixed::ZERO {
                        return None;
                    }
                    let (enabled, damage) = self.subsystem_state(u.id, ORDER[i])?;
                    Some(SystemAppearance {
                        enabled,
                        health: [(max - damage).max(Fixed::ZERO), max],
                    })
                });
                Some((u.id, health))
            })
            .collect();
        AppearanceView {
            turret_angles: self.weapons.turret_angles(),
            factions: self.appearance_factions.clone(),
            systems,
            absent_off,
            projections: self.specials.a2.federation.projections(),
            model_scales: self.content.as_deref().map_or_else(Vec::new, |db| self.field_scales(db)),
            overrides: self.content.as_deref().map_or_else(Vec::new, |db| self.specials.override_visuals(db)),
            scaled_shots: self.content.as_deref().map_or_else(Vec::new, |db| self.specials.scaled_shots(db)),
            nebula_creators: self.content.as_deref().map_or_else(Vec::new, |db| self.specials.nebula_creators(db, &self.units, self.clock)),
            // A scripted spin of a craft not under power turns on top of the attitude it had.
            attitudes: self.units.iter().filter_map(|unit| {
                let flown = unit.a1_flight.map(|flight| [flight.pitch, flight.bank])
                    .or_else(|| unit.attitude.map(|a| [a.pitch, a.roll]))
                    .or_else(|| crate::kinematics::borg::tilt(unit));
                let spun = unit.tumble.map(|t| [t.pitch, t.roll]);
                match (flown, spun) {
                    (None, None) => None,
                    (flown, spun) => {
                        let (f, s) = (flown.unwrap_or_default(), spun.unwrap_or_default());
                        Some((unit.id, [f[0] + s[0], f[1] + s[1]]))
                    }
                }
            }).collect(),
            probe_scans: self.specials.probe_eyes(self.content.as_deref()).into_iter()
                .map(|eye| ProbeScanRow { owner: eye.owner, at: eye.pos, range: eye.range }).collect(),
            probes: self.content.as_deref().map_or_else(Vec::new, |db| self.specials.drawn_probes(db)),
            landing_scales: self.colonies.landing_scales(),
            colony_pods: self.content.as_deref().map_or_else(Vec::new, |db| self.colonies.pod_rows(db, &self.units)),
            script_scales: self.script_draw.scale_rows(),
            seat_colours: self.script_draw.colour_rows(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        WorldSource,
        command::{Command, CommandKind, Edit, Order},
        setup::{Control, GameSetup, PlayerSetup},
    };
    use sta_content::{ContentDb, MapDef, MoveStats, UnitDef};
    use sta_core::{TeamId, Vec3};
    use std::sync::Arc;

    fn setup(faction: &str) -> GameSetup {
        let mut def = UnitDef::new("visual_test", "craft");
        def.hull = Fixed::from_int(100);
        def.system_hit_points = [Fixed::from_int(20); 5];
        GameSetup {
            seed: 7,
            map: Arc::new(MapDef::empty()),
            content: Arc::new(ContentDb::builder().unit(def).build().unwrap()),
            players: vec![PlayerSetup {
                id: PlayerId(0),
                team: TeamId(0),
                race: faction.into(),
                control: Control::Human,
            }],
            options: Default::default(),
        }
    }

    #[test]
    fn labels_are_cosmetic_and_survive_snapshot_and_view_log() {
        let setup = setup("Klingon");
        let mut sim = Sim::from_setup(&setup);
        assert_eq!(sim.view().appearance.faction(PlayerId(0)), Some("klingon"));
        assert_eq!(
            sim.digest(),
            Sim::from_setup(&self::setup("federation")).digest()
        );
        let restored = Sim::from_snapshot(&sim.snapshot(), Some(setup.content.clone())).unwrap();
        assert_eq!(sim.view().appearance, restored.view().appearance);
        let log = crate::fake::ViewLog::record(&mut sim, [Vec::new()]);
        assert_eq!(
            crate::fake::ViewLog::from_bytes(&log.to_bytes())
                .unwrap()
                .view()
                .appearance
                .faction(PlayerId(0)),
            Some("klingon")
        );
    }

    #[test]
    fn actual_subsystem_health_repairs_and_transfers_without_guessing() {
        let setup = setup("federation");
        let mut sim = Sim::from_setup(&setup);
        let id = sim
            .spawn_def(
                setup.content.key("visual_test").unwrap(),
                PlayerId(0),
                Vec3::ZERO,
                (Fixed::ZERO, Fixed::ONE),
            )
            .unwrap();
        let state = |sim: &Sim| sim.view().appearance.systems(id).unwrap()[0].unwrap();
        assert_eq!(state(&sim).health, [Fixed::from_int(20); 2]);
        assert!(sim.apply_edit(
            PlayerId::SCRIPT,
            &Edit::SubsystemDamage(id, Subsystem::Engines, Fixed::from_int(20))
        ));
        assert_eq!(state(&sim).health[0], Fixed::ZERO);
        assert!(sim.apply_edit(
            PlayerId::SCRIPT,
            &Edit::SubsystemDamage(id, Subsystem::Engines, Fixed::from_int(-5))
        ));
        assert_eq!(state(&sim).health[0], Fixed::from_int(5));
        let restored = Sim::from_snapshot(&sim.snapshot(), Some(setup.content.clone())).unwrap();
        assert_eq!(state(&sim), state(&restored));
        sim.players.push((PlayerId(1), TeamId(1)));
        assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Team(id, PlayerId(1))));
        assert_eq!(sim.view().unit(id).unwrap().owner, PlayerId(1));
        assert_eq!(sim.view().appearance.faction(PlayerId(1)), None);
        sim.despawn(id, None);
        assert!(sim.view().appearance.systems(id).is_none());
    }

    #[test]
    fn scripted_warp_exposes_live_entry_and_exit_phases() {
        let mut setup = setup("federation");
        let mut def = UnitDef::new("motion_test", "craft");
        def.hull = Fixed::from_int(100);
        def.movement = MoveStats::from_f32(20.0, 1.0, 1.0, 1.0, 1.0);
        def.movement.warp_speed = Fixed::from_int(100);
        setup.content = Arc::new(ContentDb::builder().unit(def).build().unwrap());
        let mut sim = Sim::from_setup(&setup);
        let id = sim.spawn_def(
            setup.content.key("motion_test").unwrap(), PlayerId(0), Vec3::ZERO,
            (Fixed::ZERO, Fixed::ONE),
        ).unwrap();
        assert_eq!(sim.impulse_caps(), vec![(id, Fixed::from_int(20))]);
        let goal = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(1200) };
        sim.step(&[Command { player: PlayerId(0), seq: 0,
            kind: CommandKind::Order(Order::Move { units: vec![id], to: goal, queue: false, mode: None }),
        }]);
        for _ in 0..10 { sim.step(&[]); }
        assert!(sim.unit(id).unwrap().speed > Fixed::ZERO, "plain move is at impulse");
        assert!(sim.view().warp_rows.is_empty(), "plain move has no warp phase");
        sim.step(&[Command { player: PlayerId(0), seq: 1,
            kind: CommandKind::Order(Order::MoveWarp { units: vec![id], to: goal, queue: false, mode: None }),
        }]);
        assert!(sim.view().warp_rows.is_empty(), "accelerating at impulse before warp entry");
        let mut seen = Vec::new();
        for _ in 0..1500 {
            sim.step(&[]);
            let view = sim.view();
            match view.warp_rows.as_slice() {
                [row] => {
                    assert_eq!(row.id, id);
                    assert!(row.ramp_len > 0 && row.ramp_start <= view.tick);
                    if seen.last() != Some(&row.phase) {
                        seen.push(row.phase);
                    }
                    if row.phase == crate::view::WarpPhase::Leaving { break; }
                }
                [] => {}
                rows => panic!("one craft, one row: {rows:?}"),
            }
        }
        use crate::view::WarpPhase::{AtWarp, Entering, Leaving};
        assert_eq!(seen, [Entering, AtWarp, Leaving], "scripted move: entry, warp, warp-out");
    }
}
