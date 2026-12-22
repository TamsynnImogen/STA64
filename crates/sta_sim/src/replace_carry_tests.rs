//! What the Fleet Operations hooks' replace weapon hands the new unit whatever `transferStats`
//! says: the cloak state, the motion and a freighter's load (read from the hooks, static).
//! Every case here fires with `transferStats = 0`. Invented names and values.

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, Hardpoint, Profile, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId};

use super::script_replace_tests::{content_with, spawn, world_of};
use crate::command::{Command, CommandKind, Edit, FreighterHold, Order, Target};
use crate::specials::CloakState;
use crate::view::UnitFlags;
use crate::{Sim, WorldSource};

const PROFILES: [Profile; 4] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native];

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

/// A game where `from` carries a replace weapon (last hardpoint) that builds `to` with
/// `transferStats = 0`.
fn swap_world(profile: Profile, from: &str, to: &str) -> (Sim, Arc<ContentDb>) {
    let mut weapon = WeaponDef::new("rx_swap", "replaceweapon", WeaponKind::Beam);
    let raw = sta_odf::resolve("rx_swap", &mut |_| Some(format!(
        "classLabel = replaceweapon\nreplacement0Class0 = {to}\ntransferStats = 0\n"
    ))).unwrap();
    weapon.replace = sta_content::lifecycle::replace_def(&raw);
    weapon.refire = 60;
    let from = from.to_owned();
    world_of(content_with(profile, vec![weapon], move |u| {
        if u.odf == from {
            u.hardpoints.push(Hardpoint { weapon: DefRef::new("rx_swap"), node: "hp09".into(), arc: None });
        }
    }))
}

/// Fire `id`'s replace weapon; the new unit.
fn fire(sim: &mut Sim, db: &ContentDb, id: EntityId) -> EntityId {
    let def = db.unit(sim.units.get(id).unwrap().def).unwrap();
    let index = def.hardpoints.len() - 1;
    let weapon = db.weapon(def.hardpoints[index].weapon.key).unwrap().clone();
    assert!(sim.execute_replacement(db, id, index, &weapon, Target::None, true), "the replace weapon fires");
    sim.units.iter().map(|u| u.id).max().unwrap()
}

#[test]
fn the_replace_weapon_keeps_a_cloaked_source_cloaked_without_transfer_stats() {
    for profile in PROFILES {
        let hooked = profile.has_fo_hook();
        let (mut sim, db) = swap_world(profile, "fx_cloaker_plain", "fx_cloaker_phase");
        let old = spawn(&mut sim, &db, "fx_cloaker_plain", 1, 0);
        sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![old], on: true }) }]);
        for _ in 0..60 {
            sim.step(&[]);
        }
        assert_eq!(sim.specials.cloak_state(old), Some(CloakState::Cloaked), "{profile:?}");
        let new = fire(&mut sim, &db, old);
        assert_eq!(sim.specials.cloak_state(new) == Some(CloakState::Cloaked), hooked, "{profile:?}");
        assert_eq!(sim.units.get(new).unwrap().flags.contains(UnitFlags::CLOAKED), hooked, "{profile:?}");
    }
}

#[test]
fn the_replace_weapon_carries_a_freighters_load_capped_without_transfer_stats() {
    for profile in PROFILES {
        let hooked = profile.has_fo_hook();
        let (mut sim, db) = swap_world(profile, "fx_miner", "rx_hauler");
        let old = spawn(&mut sim, &db, "fx_miner", 1, 0);
        sim.step(&[Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::FreighterHold(old, FreighterHold::Amount(n(50)))) }]);
        let resource = sim.view().mission_objects.freighter(old).unwrap().resource;
        let new = fire(&mut sim, &db, old);
        let load = sim.view().mission_objects.freighter(new).map(|row| (row.resource, row.amount));
        if hooked {
            assert_eq!(load, Some((resource, n(30))), "{profile:?}: capped at the new hold");
        } else {
            assert!(load.is_none_or(|(_, amount)| amount == Fixed::ZERO), "{profile:?}: {load:?}");
        }
    }
}

#[test]
fn the_replace_weapon_carries_motion_when_the_new_craft_has_engines() {
    for profile in PROFILES {
        let hooked = profile.has_fo_hook();
        for (to, engines) in [("fx_cruiser", true), ("rx_hulk", false)] {
            let (mut sim, db) = swap_world(profile, "fx_frigate", to);
            let old = spawn(&mut sim, &db, "fx_frigate", 1, 0);
            {
                let u = sim.units.get_mut(old).unwrap();
                u.speed = n(40);
                u.omega = Fixed::from_f64(0.25);
            }
            let new = fire(&mut sim, &db, old);
            let motion = sim.units.get(new).map(|u| (u.speed, u.omega)).unwrap();
            let want = if hooked && engines { (n(40), Fixed::from_f64(0.25)) } else { (Fixed::ZERO, Fixed::ZERO) };
            assert_eq!(motion, want, "{profile:?} {to}");
        }
    }
}

/// An effect the source cast on another unit is neither moved nor ended when the source is
/// replaced: it runs its time on its target (read from the hooks, static).
#[test]
fn an_effect_the_source_cast_on_another_unit_runs_on() {
    for profile in PROFILES {
        let (mut sim, db) = swap_world(profile, "fx_frigate", "fx_cruiser");
        let old = spawn(&mut sim, &db, "fx_frigate", 1, 0);
        let victim = spawn(&mut sim, &db, "fx_frigate", 2, 400);
        let until = sim.clock + 900;
        sim.specials.hold_effect_for_test(victim, "drain", until);
        sim.specials.retag_effect_source_for_test(victim, old);
        let new = fire(&mut sim, &db, old);
        let now = sim.clock;
        assert_eq!(sim.specials.effect_left_for_test(victim, "drain", now), Some(until - now), "{profile:?}");
        assert_eq!(sim.specials.effect_left_for_test(new, "drain", now), None, "{profile:?}");
    }
}
