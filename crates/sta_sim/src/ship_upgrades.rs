//! Ship research effects derive from live completed pods. The stock shield
//! and weapon tiers feed different stats: a level-2 shield pod raises shield
//! absorption and a level-3 one capacity, a level-2 weapon pod raises damage
//! and a level-3 one the reload rate. In Fo3 the Dominion War hook redirects
//! both: shield pods of any level raise capacity and weapon pods of any level
//! raise damage (read from the hook, static). The Evolution and Roots hooks and
//! engines keep the stock split. Extended tiers replace the tier-3 value for
//! that system, using the highest live level; [`latest_pod_decides`] names the
//! systems where the level does not count.

use std::collections::{BTreeMap, BTreeSet};

use sta_content::{ContentDb, Profile, UpgradeSystem};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId};

use crate::event::SimEvent;
use crate::view::UnitFlags;
use crate::world::{Entities, Entity, EntityKind};
use crate::Sim;

#[derive(Clone, Copy)]
pub(crate) enum Effect {
    ShieldAbsorption,
    ShieldCapacity,
    Engines,
    WeaponDamage,
    WeaponReload,
    LifeSupport,
    Sensors,
}

/// Whether the newest completed pod of `system` sets the team's modifier, also after a pod of a higher level: every
/// level writes the same field there. Else the highest level holds.
fn latest_pod_decides(profile: Profile, system: UpgradeSystem) -> bool {
    match profile {
        // The engine modifier is one field (read from the executable, static).
        Profile::Sta2Classic => system == UpgradeSystem::Engines,
        // The redirect of the module comment leaves one field for each (read from the hook, static).
        Profile::Fo3 => matches!(system, UpgradeSystem::Shields | UpgradeSystem::Weapons),
        // INTERIM: the engine pods of the Fleet Operations games write one field as well and are not followed here.
        Profile::FleetOps4 | Profile::Fo4 | Profile::Sta1Classic | Profile::Native => false,
    }
}

#[derive(Default, Debug, Clone)]
pub struct ShipUpgrades(BTreeMap<PlayerId, [Option<(u32, Fixed)>; 7]>);

impl ShipUpgrades {
    pub(crate) fn collect(db: &ContentDb, units: &Entities) -> Self {
        Self::from_defs(db, units.iter().filter(|u| u.hull[0] > Fixed::ZERO
            && !u.flags.contains(UnitFlags::DYING) && !u.is_unfinished()).map(|u| (u.owner, u.def)))
    }

    pub fn from_defs(db: &ContentDb, units: impl Iterator<Item = (PlayerId, ContentKey)>) -> Self {
        let mut upgrades = Self::default();
        let max = db.rules().upgrade_pod_maximum_tier();
        // The Dominion War hook's redirect (see the module comment).
        let dominion_war_redirect = db.profile() == Profile::Fo3;
        for (owner, def) in units {
            let Some(pod) = db.unit(def).and_then(|d| d.system_upgrade) else { continue };
            let tier = if pod.tier > max { 3 } else { pod.tier };
            let effect = match pod.system {
                UpgradeSystem::Shields if tier == 2 && !dominion_war_redirect => Effect::ShieldAbsorption,
                UpgradeSystem::Shields => Effect::ShieldCapacity,
                UpgradeSystem::Engines => Effect::Engines,
                UpgradeSystem::Weapons if tier == 2 || dominion_war_redirect => Effect::WeaponDamage,
                UpgradeSystem::Weapons => Effect::WeaponReload,
                UpgradeSystem::LifeSupport => Effect::LifeSupport,
                UpgradeSystem::Sensors => Effect::Sensors,
            };
            if latest_pod_decides(db.profile(), pod.system) {
                // Completed pods arrive in entity order.
                upgrades.0.entry(owner).or_default()[effect as usize] = Some((tier, pod.multiplier));
            } else {
                upgrades.set(owner, effect, tier, pod.multiplier);
            }
            // The native replacement keeps the first shield/weapon upgrade's
            // separate stat while the later pod in that chain remains held.
            let earlier_effect = match effect {
                Effect::ShieldCapacity if !dominion_war_redirect => Some(Effect::ShieldAbsorption),
                Effect::WeaponReload => Some(Effect::WeaponDamage),
                _ => None,
            };
            if let Some(effect) = earlier_effect && let Some(primary) = db.research_primary(def) {
                upgrades.set(owner, effect, primary.tier, primary.multiplier);
            }
        }
        upgrades
    }

    #[cfg(test)]
    pub(crate) fn of_team(owner: PlayerId, effect: Effect, multiplier: Fixed) -> Self {
        let mut upgrades = Self::default();
        upgrades.set(owner, effect, 1, multiplier);
        upgrades
    }

    fn set(&mut self, owner: PlayerId, effect: Effect, tier: u32, multiplier: Fixed) {
        let value = &mut self.0.entry(owner).or_default()[effect as usize];
        // Stock applies the latest constructed pod at a tier. Some Fleet
        // Ops chains intentionally improve a modifier without changing tier.
        if value.is_none_or(|(current, _)| tier >= current) {
            *value = Some((tier, multiplier));
        }
    }

    pub(crate) fn multiplier(&self, owner: PlayerId, effect: Effect) -> Fixed {
        self.0.get(&owner).and_then(|row| row[effect as usize]).map_or(Fixed::ONE, |(_, factor)| factor)
    }

    pub fn sensor_multiplier(&self, owner: PlayerId) -> Fixed {
        self.multiplier(owner, Effect::Sensors)
    }

    fn ship_stats(&self, owner: PlayerId) -> Stats {
        Stats {
            shields: self.multiplier(owner, Effect::ShieldCapacity),
            engines: self.multiplier(owner, Effect::Engines),
        }
    }
}

/// Multipliers already reflected in the live ship stats. The snapshot stores
/// the stats themselves and the pod entities, so this memo is derived on load.
#[derive(Default, Debug, Clone)]
pub(crate) struct Applied(BTreeMap<EntityId, Stats>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stats {
    shields: Fixed,
    engines: Fixed,
}

impl Default for Stats {
    fn default() -> Self {
        Self { shields: Fixed::ONE, engines: Fixed::ONE }
    }
}

fn apply_shield_capacity(ship: &mut Entity, max: Fixed, fill: bool) {
    let old = ship.shields.caps();
    ship.shields.max = max;
    let caps = ship.shields.caps();
    let pools = if ship.shields.directional { 4 } else { 1 };
    for (i, now) in ship.shields.now[..pools].iter_mut().enumerate() {
        *now = if fill && *now == old[i] { caps[i] } else { (*now).min(caps[i]) };
    }
}

impl Sim {
    /// A replacement is built with its owner's shield-capacity upgrade already
    /// in its maximum, before current shields are carried over as a fraction
    /// of that maximum. The memo then matches, so the refresh leaves them be.
    pub(crate) fn apply_owner_shield_upgrade(&mut self, db: &ContentDb, id: EntityId) {
        let Some(ship) = self.units.get(id) else { return };
        let Some(def) = db.unit(ship.def) else { return };
        let shields = ShipUpgrades::collect(db, &self.units).ship_stats(ship.owner).shields;
        if shields == Fixed::ONE { return; }
        let ship = self.units.get_mut(id).expect("replacement exists");
        ship.shields.max = def.shields.max * shields;
        // Only the carried-over fractions matter after this, so charge fully.
        ship.shields.set_fraction(Fixed::ONE);
        self.ship_upgrades.0.insert(id, Stats { shields, engines: Fixed::ONE });
    }

    pub(crate) fn refresh_ship_upgrades(&mut self) {
        let Some(db) = self.content.as_deref() else { return };
        let upgrades = ShipUpgrades::collect(db, &self.units);
        if upgrades.0.is_empty() && self.ship_upgrades.0.is_empty() {
            return;
        }
        let spawned: BTreeSet<_> = self.events.iter().filter_map(|e| match e {
            SimEvent::Spawned { id } => Some(*id),
            _ => None,
        }).collect();
        self.ship_upgrades.0.retain(|id, _| self.units.contains(*id));
        for ship in self.units.iter_mut().filter(|u| matches!(u.kind, EntityKind::Craft | EntityKind::Station)) {
            let Some(def) = db.unit(ship.def) else { continue };
            let old = self.ship_upgrades.0.get(&ship.id).copied().unwrap_or_default();
            let new = upgrades.ship_stats(ship.owner);
            if old.engines != new.engines && ship.kind == EntityKind::Craft {
                let stock_mobile = db.profile().is_armada2() && def.movement.combat_speed * new.engines > Fixed::ZERO;
                if stock_mobile || ship.stats.max_speed == def.movement.max_speed * old.engines {
                    ship.stats.max_speed = def.movement.max_speed * new.engines;
                }
                if stock_mobile {
                    ship.stats.warp_speed = def.movement.warp_speed;
                }
                ship.stats.combat_speed = def.movement.combat_speed * new.engines;
            }
            if old.shields != new.shields {
                let initial = spawned.contains(&ship.id) && def.initial_shields.is_none() && old == Stats::default();
                let base = ship.shields.instance_template()
                    .and_then(crate::inspector_edit::checked_capacity).unwrap_or(def.shields.max);
                apply_shield_capacity(ship, base * new.shields, initial);
            }
            if new != Stats::default() {
                self.ship_upgrades.0.insert(ship.id, new);
            } else if old != Stats::default() {
                self.ship_upgrades.0.remove(&ship.id);
            }
        }
    }

    pub(crate) fn restore_ship_upgrade_memo(&mut self, legacy_shield_research: bool) {
        let Some(db) = self.content.as_deref() else { return };
        let upgrades = ShipUpgrades::collect(db, &self.units);
        self.ship_upgrades.0 = self.units.iter_mut()
            .filter(|u| matches!(u.kind, EntityKind::Craft | EntityKind::Station))
            .filter_map(|u| {
                let stats = upgrades.ship_stats(u.owner);
                if legacy_shield_research && stats.shields != Fixed::ONE
                    && upgrades.0.get(&u.owner).is_some_and(|row| {
                        matches!(row[Effect::ShieldCapacity as usize], Some((2, _)))
                    })
                    && let Some(def) = db.unit(u.def).filter(|def| u.shields.max == def.shields.max)
                {
                    apply_shield_capacity(u, def.shields.max * stats.shields, false);
                }
                (stats != Stats::default()).then_some((u.id, stats))
            })
            .collect();
    }

    pub(crate) fn engine_upgrade(&self, owner: PlayerId) -> Fixed {
        self.content.as_deref().map_or(Fixed::ONE, |db| ShipUpgrades::collect(db, &self.units).multiplier(owner, Effect::Engines))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{WorldSource, command::Subsystem, setup::{Control, GameOptions, GameSetup, PlayerSetup}};
    use sta_content::{DefRef, Hardpoint, MapDef, SystemUpgrade, UnitDef, WeaponDef, WeaponKind};
    use sta_core::{TeamId, Vec3};
    use std::sync::Arc;

    fn pod(name: &str, system: UpgradeSystem, tier: u32, factor: f64) -> UnitDef {
        let mut pod = UnitDef::new(name, "pod");
        pod.hull = Fixed::from_int(10);
        pod.system_upgrade = Some(SystemUpgrade { system, tier, multiplier: Fixed::from_f64(factor) });
        pod
    }

    fn stock_sim(content: Arc<ContentDb>) -> Sim {
        Sim::from_setup(&GameSetup {
            seed: 7,
            map: Arc::new(MapDef::empty()),
            content,
            players: (0..2).map(|p| PlayerSetup {
                id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Human,
            }).collect(),
            options: GameOptions::default(),
        })
    }

    fn spawn(sim: &mut Sim, name: &str, player: u8, x: i32) -> EntityId {
        let key = sim.content().unwrap().key(name).unwrap();
        sim.spawn_def(key, PlayerId(player), Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap()
    }

    #[test]
    fn stock_engine_slot_uses_the_latest_pod_even_when_its_tier_is_lower() {
        let db = ContentDb::builder().profile(Profile::Sta2Classic)
            .unit(pod("engine_two", UpgradeSystem::Engines, 2, 1.25))
            .unit(pod("engine_three", UpgradeSystem::Engines, 3, 1.5))
            .build().unwrap();
        let player = PlayerId(0);
        let two = db.key("engine_two").unwrap();
        let three = db.key("engine_three").unwrap();
        for (first, last, expected) in [(three, two, 1.25), (two, three, 1.5)] {
            let upgrades = ShipUpgrades::from_defs(&db, [(player, first), (player, last)].into_iter());
            assert_eq!(upgrades.multiplier(player, Effect::Engines), Fixed::from_f64(expected));
        }
    }

    #[test]
    fn weapon_damage_research_is_read_at_impact_and_legacy_shots_keep_launch_damage() {
        let n = Fixed::from_int;
        let mut gun = WeaponDef::new("gun", "photontorpedo", WeaponKind::Projectile);
        gun.range = n(450);
        gun.damage = n(10);
        gun.refire = 500;
        gun.initial_shot_delay_modifier = Some(Fixed::ZERO);
        gun.shot_speed = n(300);
        let mut features = Profile::Sta2Classic.features();
        // No reload jitter, so the refire tick is exact.
        features.weapon_shot_timing = false;
        features.weapon_hit_roll = false;
        features.crew_loss_on_hit = false;
        gun.features = Some(features);
        let mut shooter = UnitDef::new("shooter", "craft");
        shooter.hull = n(100);
        shooter.sensor = n(500);
        shooter.hardpoints.push(Hardpoint { weapon: DefRef::new("gun"), node: String::new(), arc: None });
        let mut target = UnitDef::new("target", "craft");
        target.hull = n(100);
        let db = Arc::new(ContentDb::builder().profile(Profile::Sta2Classic).weapon(gun)
            .unit(shooter).unit(target).unit(pod("damage", UpgradeSystem::Weapons, 2, 1.5))
            .unit(pod("reload", UpgradeSystem::Weapons, 3, 0.75)).build().unwrap());
        let mut sim = stock_sim(db.clone());
        let shooter = spawn(&mut sim, "shooter", 0, 0);
        let target = spawn(&mut sim, "target", 1, 300);
        spawn(&mut sim, "reload", 0, 800);
        assert!((0..150).any(|_| sim.step(&[]).events.iter().any(|e| matches!(e,
            SimEvent::Fired { shooter: id, .. } if *id == shooter
        ))));
        assert_eq!(sim.weapons.shots_in_flight(), 1);
        spawn(&mut sim, "damage", 0, 800);
        let bytes = sim.snapshot();
        let mut restored = Sim::from_snapshot(&bytes, Some(db.clone())).unwrap();
        use crate::snapshot::{PRE_STOCK_SPECIALS_FORMAT, chain};
        assert_eq!(chain::split(&bytes)[chain::UPGRADED_ORDNANCE], [0]);
        let old = chain::legacy(&bytes, chain::UPGRADED_ORDNANCE, PRE_STOCK_SPECIALS_FORMAT);
        let legacy = Sim::from_snapshot(&old, Some(db.clone())).unwrap();
        let mut legacy = Sim::from_snapshot(&legacy.snapshot(), Some(db)).unwrap();
        sim.despawn(shooter, None);
        for branch in [&mut restored, &mut legacy, &mut sim] {
            for _ in 0..40 { branch.step(&[]); }
        }
        assert_eq!(restored.unit(target).unwrap().hull[0], n(85));
        assert_eq!(legacy.unit(target).unwrap().hull[0], n(90));
        assert_eq!(sim.unit(target).unwrap().hull[0], n(90));
        let until_refire = (1..=500).find(|_| restored.step(&[]).events.iter().any(|e| matches!(e,
            SimEvent::Fired { shooter: id, .. } if *id == shooter
        )));
        assert_eq!(until_refire, Some(375 - 40));
    }

    /// The damage a beam of 40 with a spread of 10 does at the end of its life, once per seed; the
    /// weapon upgrade of 1.5 arrives while the beam is in the air.
    fn upgraded_beam_hits(profile: Profile, seeds: std::ops::Range<u64>) -> Vec<f64> {
        let n = Fixed::from_int;
        let mut gun = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
        gun.range = n(450);
        gun.damage = n(40);
        gun.damage_variance = n(10);
        gun.duration = 20;
        gun.refire = 100_000;
        gun.initial_shot_delay_modifier = Some(Fixed::ZERO);
        let mut shooter = UnitDef::new("shooter", "craft");
        shooter.hull = n(100);
        shooter.sensor = n(500);
        shooter.hardpoints.push(Hardpoint { weapon: DefRef::new("gun"), node: String::new(), arc: None });
        let mut target = UnitDef::new("target", "craft");
        target.hull = n(1000);
        let mut features = profile.features();
        features.start_fire_hold = false;
        features.weapon_hit_roll = false;
        let db = Arc::new(ContentDb::builder().profile(profile).features(features)
            .weapon(gun).unit(shooter).unit(target).unit(pod("damage", UpgradeSystem::Weapons, 2, 1.5)).build().unwrap());
        seeds.map(|seed| {
            let mut sim = stock_sim(db.clone());
            sim.rng = crate::Rng::new(seed);
            let shooter = spawn(&mut sim, "shooter", 0, 0);
            let target = spawn(&mut sim, "target", 1, 300);
            assert!((0..600).any(|_| sim.step(&[]).events.iter().any(|e| matches!(e,
                SimEvent::Fired { shooter: id, .. } if *id == shooter
            ))), "{profile:?}: fired");
            spawn(&mut sim, "damage", 0, 800);
            for _ in 0..25 { sim.step(&[]); }
            1000.0 - f64::from(sim.unit(target).unwrap().hull[0].to_f32())
        }).collect()
    }

    /// Armada II family (read from the executable, static): the team's weapon upgrade is applied
    /// when the beam lands, to its damage and its random part alike.
    #[test]
    fn a_weapon_upgrade_scales_a_beams_random_part_when_it_lands() {
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let hits = upgraded_beam_hits(profile, 0..60);
            // 40 +- 10, times 1.5: 45 to 75. Unscaled the spread would stay within 50 to 70.
            assert!(hits.iter().all(|h| (44.9..=75.1).contains(h)), "{profile:?}: {hits:?}");
            assert!(hits.iter().any(|h| *h < 49.0) && hits.iter().any(|h| *h > 71.0), "{profile:?}: {hits:?}");
        }
    }

    #[test]
    fn sensor_tiers_apply_to_the_working_and_failed_ranges_and_to_rendering() {
        let n = Fixed::from_int;
        let mut sensor = UnitDef::new("sensor", "craft");
        sensor.hull = n(100);
        sensor.sensor = n(100);
        sensor.stats.damaged_scan = Some(n(40));
        let mut target = UnitDef::new("target", "craft");
        target.hull = n(100);
        let db = Arc::new(ContentDb::builder().profile(Profile::Sta2Classic).unit(sensor).unit(target)
            .unit(pod("sensors2", UpgradeSystem::Sensors, 2, 1.25))
            .unit(pod("sensors3", UpgradeSystem::Sensors, 3, 1.5)).build().unwrap());
        let mut sim = stock_sim(db.clone());
        let observer = spawn(&mut sim, "sensor", 0, 0);
        let near = spawn(&mut sim, "target", 1, 55);
        let far = spawn(&mut sim, "target", 1, 120);
        let sees = |sim: &Sim, id| sim.view().visible_to(PlayerId(0)).iter().any(|u| u.id == id);
        assert!(!sees(&sim, far));
        spawn(&mut sim, "sensors2", 0, -500);
        assert!(sees(&sim, far));
        assert!(sim.edit_subsystem_switch(observer, Subsystem::Sensors, false));
        assert!(!sees(&sim, near));
        let high = spawn(&mut sim, "sensors3", 0, -500);
        assert!(sees(&sim, near));
        assert!(!sees(&sim, far));
        assert_eq!(sim.view().sensor_range_overrides, [(observer, n(40))]);
        sim.despawn(high, None);
        assert!(!sees(&sim, near));
        assert!(sim.edit_subsystem_switch(observer, Subsystem::Sensors, true));
        assert!(sees(&sim, far));

        use crate::snapshot::{PRE_STOCK_SPECIALS_FORMAT, chain};
        let mut legacy = chain::legacy(&sim.snapshot(), chain::UPGRADED_ORDNANCE, PRE_STOCK_SPECIALS_FORMAT);
        let old_hash = sta_content::ContentDigest::from_entries(db.digest().entries().iter()
            .filter(|entry| entry.key != "content:damaged-scan").cloned().collect()).hash64();
        legacy[10..18].copy_from_slice(&old_hash.to_le_bytes());
        assert!(Sim::from_snapshot(&legacy, Some(db)).is_ok());
    }

    #[test]
    fn life_support_tiers_reduce_the_percent_of_crew_lost_and_zero_rate_stops_drain() {
        let n = Fixed::from_int;
        let mut ship = UnitDef::new("ship", "craft");
        ship.hull = n(100);
        ship.crew = n(100);
        ship.casualty.life_support_loss = n(20);
        let db = Arc::new(ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features()).unit(ship)
            .unit(pod("life2", UpgradeSystem::LifeSupport, 2, 0.5))
            .unit(pod("life3", UpgradeSystem::LifeSupport, 3, 0.25))
            .unit(pod("life3_zero", UpgradeSystem::LifeSupport, 3, 0.0)).build().unwrap());
        for (upgrade, rate) in [(None, 21), (Some("life2"), 11), (Some("life3"), 6), (Some("life3_zero"), 0)] {
            let mut sim = stock_sim(db.clone());
            let ship = spawn(&mut sim, "ship", 0, 0);
            if let Some(upgrade) = upgrade { spawn(&mut sim, upgrade, 0, 100); }
            assert!(sim.edit_subsystem_switch(ship, Subsystem::LifeSupport, false));
            sim.step(&[]);
            let loss = n(100) - sim.unit(ship).unwrap().crew.unwrap()[0];
            let expected = n(rate) / n(sta_core::TICK_HZ as i32);
            assert!((loss - expected).abs() < Fixed::from_f64(0.00001), "{upgrade:?}: lost {loss:?}, expected {expected:?}");
        }
    }

    #[test]
    fn dominion_war_redirects_shield_pods_to_capacity_and_weapon_pods_to_damage() {
        let n = Fixed::from_int;
        let db = |profile| ContentDb::builder().profile(profile)
            .unit(pod("hull_ward_two", UpgradeSystem::Shields, 2, 1.25))
            .unit(pod("hull_ward_three", UpgradeSystem::Shields, 3, 1.5))
            .unit(pod("bolt_two", UpgradeSystem::Weapons, 2, 1.1))
            .unit(pod("bolt_three", UpgradeSystem::Weapons, 3, 1.3))
            .build().unwrap();
        let owner = PlayerId(0);
        let held = |db: &ContentDb, names: &[&str]| {
            ShipUpgrades::from_defs(db, names.iter().map(|name| (owner, db.key(name).unwrap())).collect::<Vec<_>>().into_iter())
        };
        let fo3 = db(Profile::Fo3);
        let two = held(&fo3, &["hull_ward_two", "bolt_two"]);
        assert_eq!(two.multiplier(owner, Effect::ShieldCapacity), Fixed::from_f64(1.25));
        assert_eq!(two.multiplier(owner, Effect::ShieldAbsorption), Fixed::ONE);
        assert_eq!(two.multiplier(owner, Effect::WeaponDamage), Fixed::from_f64(1.1));
        let three = held(&fo3, &["hull_ward_two", "hull_ward_three", "bolt_two", "bolt_three"]);
        assert_eq!(three.multiplier(owner, Effect::ShieldCapacity), Fixed::from_f64(1.5));
        assert_eq!(three.multiplier(owner, Effect::ShieldAbsorption), Fixed::ONE, "no earlier absorption stat in Fo3");
        assert_eq!(three.multiplier(owner, Effect::WeaponDamage), Fixed::from_f64(1.3));
        assert_eq!(three.multiplier(owner, Effect::WeaponReload), Fixed::ONE);

        // The newest pod sets the value, whatever its level; the later games keep the highest.
        let level_two_last = ["hull_ward_three", "hull_ward_two", "bolt_three", "bolt_two"];
        let last = held(&fo3, &level_two_last);
        assert_eq!(last.multiplier(owner, Effect::ShieldCapacity), Fixed::from_f64(1.25));
        assert_eq!(last.multiplier(owner, Effect::WeaponDamage), Fixed::from_f64(1.1));
        for profile in [Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(held(&db(profile), &level_two_last).multiplier(owner, Effect::ShieldCapacity), Fixed::from_f64(1.5), "{profile:?}");
        }

        // Evolution and Roots keep the stock split, whatever the shield protection header says.
        for profile in [Profile::Sta2Classic, Profile::FleetOps4, Profile::Fo4] {
            let stock = db(profile);
            let held = held(&stock, &["hull_ward_two", "hull_ward_three", "bolt_two", "bolt_three"]);
            assert_eq!(held.multiplier(owner, Effect::ShieldAbsorption), Fixed::from_f64(1.25), "{profile:?}");
            assert_eq!(held.multiplier(owner, Effect::ShieldCapacity), Fixed::from_f64(1.5), "{profile:?}");
            assert_eq!(held.multiplier(owner, Effect::WeaponDamage), Fixed::from_f64(1.1), "{profile:?}");
            assert_eq!(held.multiplier(owner, Effect::WeaponReload), Fixed::from_f64(1.3), "{profile:?}");
        }

        let mut ship = UnitDef::new("ship", "craft");
        ship.hull = n(100);
        ship.shields.max = n(100);
        let db = Arc::new(ContentDb::builder().profile(Profile::Fo3)
            .unit(ship)
            .unit(pod("hull_ward_two", UpgradeSystem::Shields, 2, 1.25))
            .unit(pod("hull_ward_three", UpgradeSystem::Shields, 3, 1.5))
            .build().unwrap());
        let mut sim = Sim::new(1);
        sim.content = Some(db.clone());
        let spawn = |sim: &mut Sim, name| {
            sim.spawn_def(db.key(name).unwrap(), owner, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap()
        };
        let ship = spawn(&mut sim, "ship");
        spawn(&mut sim, "hull_ward_two");
        assert_eq!(sim.unit(ship).unwrap().shields.max, n(125));
        let later = spawn(&mut sim, "hull_ward_three");
        assert_eq!(sim.unit(ship).unwrap().shields.max, n(150));
        sim.despawn(later, None);
        assert_eq!(sim.unit(ship).unwrap().shields.max, n(125));
    }

    #[test]
    fn later_pods_at_the_same_fleet_ops_tier_take_effect() {
        let pod = |name, multiplier| {
            let mut def = UnitDef::new(name, "pod");
            def.system_upgrade = Some(SystemUpgrade { system: UpgradeSystem::Weapons, tier: 2, multiplier });
            def
        };
        let first = Fixed::from_f64(1.1);
        let second = Fixed::from_f64(1.2);
        let db = ContentDb::builder().unit(pod("first", first)).unit(pod("second", second)).build().unwrap();
        let owner = PlayerId(0);
        let one = (owner, db.key("first").unwrap());
        let two = (owner, db.key("second").unwrap());
        assert_eq!(ShipUpgrades::from_defs(&db, [one, two].into_iter()).multiplier(owner, Effect::WeaponDamage), second);
        assert_eq!(ShipUpgrades::from_defs(&db, [one].into_iter()).multiplier(owner, Effect::WeaponDamage), first);
    }
}
