//! The recharge fill of a special weapon's button (Fleet Operations 4 and Roots).
//!
//! Rules (read from the Roots hook, static; the Evolution hook carries the same patch, inferred; the Fleet
//! Operations 3.x hook has no such patch and stock Armada II draws none):
//!
//! - **When.** Exactly one object is selected, it carries the engine's craft flag (ships and stations alike) and the
//!   button's weapon, and the button is enabled (the active state included). No option turns it off.
//! - **Fraction.** The need is the weapon's own special energy cost plus its ordnance's
//!   ([`sta_content::WeaponDef::recharge_need`]). With less special energy than the need, the fraction is energy
//!   over need. Otherwise it is the reload: one less the time left over the weapon class's `shotDelay` (a delay of
//!   zero or less gives a full button), held to one; point defence and ram weapons always read full. A fraction
//!   below zero reads full, so a wait stretched past the class delay (a slower reload) shows a full face until it
//!   drops under it.
//! - **Draw.** A full fraction draws the face as ever. Otherwise the whole face is drawn at half its state colour,
//!   then a sweep at the full state colour over the fraction of a turn, from the top centre round towards the left
//!   (counterclockwise on screen), in the face's own proportions ([`crate::render::gui_sprites::RechargeFill`]).
//!
//! The button of an unready weapon is enabled in the whole Armada II family as long as the weapon is researched: the
//! original's button test checks research but not energy or reload (read from the executable and the Roots hook,
//! static; [`super::commands::special_givers`]).

use bevy::prelude::*;
use sta_core::{Fixed, Tick};

use super::model::{Act, HudFeed};
use super::panels::GridCell;
use crate::render::gui_sprites::RechargeFill;

/// Where the hooks read a special weapon's reload from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reload {
    /// Point defence and ram weapons: always full once the energy is there.
    Full,
    /// The weapon's wait: ticks `left` of the class's `delay`.
    Wait { left: Tick, delay: Tick },
}

/// Weapon classes whose reload the hooks always read full: the stock point-defence laser and the hooks' ordnance
/// defence and ram weapons (lookup names of the original's; read from the Roots hook, static).
const FULL_RELOAD_CLASSES: &[&str] = &["pointdefenselaser", "ordnancedefenseweapon", "ramweapon"];

/// The recharge fraction the hooks fill a special weapon's button by: energy over need while the energy is short,
/// else the reload progress; never above one, and a negative result reads full.
pub(crate) fn fraction(energy: Fixed, need: Fixed, reload: Reload) -> f32 {
    let f = if energy < need {
        energy.to_f32() / need.to_f32()
    } else {
        match reload {
            Reload::Full | Reload::Wait { delay: 0, .. } => 1.0,
            Reload::Wait { left, delay } => (1.0 - left as f32 / delay as f32).min(1.0),
        }
    };
    if f >= 0.0 { f } else { 1.0 }
}

/// Whether `profile` runs the hooks' recharge fill.
pub(crate) fn applies(profile: sta_content::Profile) -> bool {
    profile.is_fleet_ops4_family()
}

/// The recharge fill of the palette special `key`, `None` where none is drawn (another profile, not exactly one
/// selected object, not a ship or station carrying the weapon, or a full fraction). The button's own enabled state is the
/// painter's test.
pub(crate) fn special_fill(feed: &HudFeed, key: u8) -> Option<f32> {
    let db = feed.content.as_deref()?;
    if !applies(db.profile()) {
        return None;
    }
    let [unit] = feed.selected_units()[..] else { return None };
    let def = feed.def(unit)?;
    // The engine's craft flag: stations carry it too (read from the Roots hook and the executable, static).
    if !def.class.is_craft() && !def.class.is_station() {
        return None;
    }
    let special = super::commands::palette_specials(feed).into_iter().find(|s| s.key == key)?;
    let &(_, slot) = special.members.iter().find(|(id, _)| *id == unit.id)?;
    let (mount, _, weapon) = sta_sim::specials::specials_indexed_in_view(db, def, &feed.view, unit.id).nth(usize::from(slot))?;
    let reload = if weapon.launcher_in(FULL_RELOAD_CLASSES) {
        Reload::Full
    } else {
        // The craft's own wait where the sim gives it: a replacement weapon's, and that of the hooks' own cannon class,
        // which is measured against the wait it set.
        let wait = feed.weapon_waits.iter().find(|wait| wait.unit == unit.id && usize::from(wait.mount) == mount);
        wait.map_or_else(
            || Reload::Wait { left: sta_sim::specials::a2_special_wait_left(&feed.view, unit.id, slot), delay: weapon.refire },
            |wait| Reload::Wait { left: wait.left, delay: wait.whole },
        )
    };
    let energy = unit.energy.map_or(def.special_energy_max, |e| e[0]);
    let f = fraction(energy, weapon.recharge_need, reload);
    (f < 1.0).then_some(f)
}

/// Give each special-weapon button of the grid its recharge fill.
pub(super) fn update(feed: Res<HudFeed>, mut cells: Query<(&GridCell, &mut RechargeFill)>) {
    for (cell, mut fill) in &mut cells {
        let next = match cell.0 {
            Act::Special(key) | Act::Target(super::model::TargetMode::Special(key)) => special_fill(&feed, key),
            _ => None,
        };
        if fill.0 != next {
            fill.0 = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(v: i32) -> Fixed {
        Fixed::from_int(v)
    }

    #[test]
    fn short_energy_fills_by_energy_over_the_need() {
        assert_eq!(fraction(n(25), n(100), Reload::Wait { left: 0, delay: 10 }), 0.25);
        // Short energy wins over the reload, whatever the class.
        assert_eq!(fraction(n(50), n(100), Reload::Full), 0.5);
        assert_eq!(fraction(n(0), n(100), Reload::Wait { left: 5, delay: 10 }), 0.0);
    }

    #[test]
    fn enough_energy_fills_by_the_reload_progress() {
        assert_eq!(fraction(n(100), n(100), Reload::Wait { left: 3, delay: 12 }), 0.75);
        assert_eq!(fraction(n(100), n(100), Reload::Wait { left: 0, delay: 12 }), 1.0);
        assert_eq!(fraction(n(100), n(0), Reload::Full), 1.0);
        // No delay: full.
        assert_eq!(fraction(n(100), n(0), Reload::Wait { left: 5, delay: 0 }), 1.0);
    }

    #[test]
    fn a_negative_fraction_reads_full() {
        // A wait longer than the class delay (a slower reload) shows a full face until it drops under the delay.
        assert_eq!(fraction(n(100), n(10), Reload::Wait { left: 15, delay: 10 }), 1.0);
        assert_eq!(fraction(n(-5), n(10), Reload::Full), 1.0);
    }

    #[test]
    fn only_fleet_operations_4_and_roots_fill() {
        use sta_content::Profile;
        assert!(applies(Profile::FleetOps4) && applies(Profile::Fo4));
        for p in [Profile::Sta2Classic, Profile::Fo3, Profile::Sta1Classic, Profile::Native] {
            assert!(!applies(p), "{p:?}");
        }
    }

    /// The button of a new ship's special shows its first wait: `initialShotDelayModifier` 0.5 starts it half full,
    /// 0 full. Invented names.
    #[test]
    fn a_new_ships_special_shows_its_first_wait() {
        use std::sync::Arc;

        use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, Profile, UnitDef, WeaponDef, WeaponKind};
        use sta_core::{PlayerId, TeamId, Vec3};
        use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
        use sta_sim::{Sim, WorldSource};

        let fill_of = |profile: Profile, modifier: f64, launcher: &str| {
            let mut ship = UnitDef::new("fx_carrier", "craft");
            ship.hull = n(100);
            ship.special_energy_max = n(10);
            let mut weapon = WeaponDef::new("fx_special", "fx_special", WeaponKind::Beam);
            weapon.launcher = sta_content::ClassLabel::new(launcher);
            weapon.a2_special = Some(A2SpecialDef {
                target: A2Target::Immediate, effect: A2Effect::RestoreShields(Fixed::ONE),
                duration: 0, flight: 0, max_targets: 1, hit_condition: 0, projectile: false,
            });
            weapon.base.special = Some(true);
            weapon.refire = 1000;
            weapon.initial_shot_delay_modifier = Some(Fixed::from_f64(modifier));
            weapon.raw = Arc::new(sta_odf::resolve("fx_special", &mut |_| Some("buttonSlot = 1\n".to_owned())).unwrap());
            ship.hardpoints.push(Hardpoint { weapon: DefRef::new("fx_special"), node: String::new(), arc: None });
            let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features()).weapon(weapon).unit(ship).build().unwrap());
            let mut sim = Sim::from_setup(&GameSetup {
                seed: 5,
                map: Arc::new(sta_content::MapDef::empty()),
                content: Arc::clone(&db),
                players: vec![PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle }],
                options: GameOptions::default(),
            });
            let id = sim.spawn_def(db.key("fx_carrier").unwrap(), PlayerId(1), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
            sim.step(&[]);
            let feed = HudFeed {
                view: sim.view(), player: PlayerId(1), selected: [id].into_iter().collect(), content: Some(db), ..Default::default()
            };
            // The craft's own row for the weapon comes first, with what it is measured against.
            let row = |whole| sta_sim::combat::weapons::WeaponWait { unit: id, mount: 0, left: 30, whole };
            let own = |whole| special_fill(&HudFeed { weapon_waits: vec![row(whole)], ..feed.clone() }, 1);
            if applies(profile) && launcher == "launcher" {
                assert_eq!([own(120), own(40)], [Some(0.75), Some(0.25)], "{profile:?}");
            }
            special_fill(&feed, 1)
        };
        let fill = |profile, modifier| fill_of(profile, modifier, "launcher");
        for profile in [Profile::FleetOps4, Profile::Fo4] {
            // The launcher's class counts, not its ordnance's.
            assert_eq!(fill_of(profile, 0.5, FULL_RELOAD_CLASSES[0]), None, "{profile:?}: always full");
            let half = fill(profile, 0.5).expect("part-filled");
            assert!((0.5..0.51).contains(&half), "{profile:?}: {half}");
            assert_eq!(fill(profile, 0.0), None, "{profile:?}: full");
        }
        assert_eq!(fill(Profile::Fo3, 0.5), None, "no fill in this game");
    }

    #[test]
    fn firing_two_specials_and_switching_ships_reads_each_simulated_wait() {
        use std::sync::Arc;
        use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, Profile, UnitDef, WeaponDef, WeaponKind};
        use sta_core::{PlayerId, TeamId, Vec3};
        use sta_sim::command::{Command, CommandKind, Order, Target};
        use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
        use sta_sim::{Sim, WorldSource};

        let profile = Profile::Fo4;
        let owner = PlayerId(1);
        let mut ship = UnitDef::new("carrier", "craft");
        ship.hull = n(100);
        ship.special_energy_max = n(100);
        let mut builder = ContentDb::builder().profile(profile).features(profile.features());
        for (name, button, delay) in [("quick", 1, 16), ("slow", 2, 40)] {
            let mut weapon = WeaponDef::new(name, name, WeaponKind::Beam);
            weapon.base.special = Some(true);
            weapon.range = n(1000);
            weapon.refire = delay;
            weapon.initial_shot_delay_modifier = Some(Fixed::ZERO);
            weapon.a2_special = Some(A2SpecialDef {
                target: A2Target::Entity, effect: A2Effect::Remodulate,
                duration: 1, flight: 0, max_targets: 1, hit_condition: 0, projectile: false,
            });
            weapon.raw = Arc::new(sta_odf::resolve(name, &mut |_| Some(format!("buttonSlot = {button}\n"))).unwrap());
            builder = builder.weapon(weapon);
            ship.hardpoints.push(Hardpoint { weapon: DefRef::new(name), node: String::new(), arc: None });
        }
        let db = Arc::new(builder.unit(ship).build().unwrap());
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 5, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&db),
            players: vec![PlayerSetup { id: owner, team: TeamId(1), race: "fx".into(), control: Control::Idle }],
            options: GameOptions::default(),
        });
        let key = db.key("carrier").unwrap();
        let active = sim.spawn_def(key, owner, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let idle = sim.spawn_def(key, owner, Vec3 { x: n(50), ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)).unwrap();
        sim.step(&[]);
        let mut feed = HudFeed { view: sim.view(), player: owner, selected: [active].into_iter().collect(), content: Some(db), ..Default::default() };
        assert_eq!([special_fill(&feed, 1), special_fill(&feed, 2)], [None, None]);
        for slot in [0, 1] {
            sim.step(&[Command { player: owner, seq: slot.into(), kind: CommandKind::Order(Order::Special {
                units: vec![active], slot, target: Target::Entity(idle),
            }) }]);
        }
        for _ in 0..4 { sim.step(&[]); }
        feed.view = sim.view();
        for (button, slot, delay) in [(1, 0, 16), (2, 1, 40)] {
            let left = sta_sim::specials::a2_special_wait_left(&feed.view, active, slot);
            assert!(left > 0 && left < delay, "slot {slot} fired and is recharging: {left}/{delay}");
            assert_eq!(special_fill(&feed, button), Some(1.0 - left as f32 / delay as f32));
        }
        feed.selected = vec![active, idle];
        assert_eq!(special_fill(&feed, 1), None);
        feed.selected = vec![idle];
        assert_eq!(special_fill(&feed, 2), None);
        feed.selected = vec![active];
        for _ in 0..16 { sim.step(&[]); }
        feed.view = sim.view();
        assert_eq!(special_fill(&feed, 1), None);
        assert!(special_fill(&feed, 2).is_some());
        for _ in 0..40 { sim.step(&[]); }
        feed.view = sim.view();
        assert_eq!(special_fill(&feed, 2), None);
    }

    /// The button of a Fleet Operations cloak sweeps from the start of a decloak until the ship may cloak again; a
    /// plain cloak's never does (measured in Roots). Invented names.
    #[test]
    fn only_a_fleet_operations_cloak_sweeps_and_only_after_a_decloak() {
        use std::sync::Arc;

        use sta_content::{ContentDb, DefRef, Hardpoint, Profile, UnitDef, WeaponDef, WeaponKind};
        use sta_core::{PlayerId, TeamId, Vec3};
        use sta_sim::command::{Command, CommandKind, Order, Target};
        use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
        use sta_sim::{Sim, WorldSource};

        for profile in [Profile::FleetOps4, Profile::Fo4] {
            for hook in [true, false] {
                let mut ship = UnitDef::new("fx_ship", "craft");
                ship.hull = n(100);
                ship.special_energy_max = n(10);
                let mut device = WeaponDef::new("fx_device", if hook { "cloakingdeviceimp" } else { "cloakingdevice" }, WeaponKind::Beam);
                device.effect_ticks = 5;
                device.base.special = Some(true);
                device.refire = 100;
                device.fleet_cloak = hook.then_some(sta_content::def::FleetCloak {
                    initial: false, phase: false, disable_shields: false, shield_delay: 0, disable_weapons: true, drain: Fixed::ZERO,
                });
                device.raw = Arc::new(sta_odf::resolve("fx_device", &mut |_| Some("buttonSlot = 1\n".to_owned())).unwrap());
                ship.hardpoints.push(Hardpoint { weapon: DefRef::new("fx_device"), node: String::new(), arc: None });
                let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features()).weapon(device).unit(ship).build().unwrap());
                let mut sim = Sim::from_setup(&GameSetup {
                    seed: 5,
                    map: Arc::new(sta_content::MapDef::empty()),
                    content: Arc::clone(&db),
                    players: vec![PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle }],
                    options: GameOptions::default(),
                });
                let id = sim.spawn_def(db.key("fx_ship").unwrap(), PlayerId(1), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
                let mut fill_after_press = |ticks: u32| {
                    let press = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![id], slot: 0, target: Target::None }) };
                    sim.step(&[press]);
                    for _ in 1..ticks {
                        sim.step(&[]);
                    }
                    let feed = HudFeed {
                        view: sim.view(), player: PlayerId(1), selected: [id].into_iter().collect(), content: Some(Arc::clone(&db)), ..Default::default()
                    };
                    assert!(super::super::commands::palette_specials(&feed).iter().any(|s| s.key == 1), "{profile:?} hook {hook}: a button");
                    special_fill(&feed, 1)
                };
                assert_eq!(fill_after_press(10), None, "{profile:?} hook {hook}: cloaked, no wait");
                let sweep = fill_after_press(60);
                assert_eq!(sweep.is_some(), hook, "{profile:?} hook {hook}: {sweep:?}");
                // 60 of 100 ticks are gone; the shot jitter adds up to 5.
                assert!(sweep.is_none_or(|f| (0.53..=0.61).contains(&f)), "{profile:?}: {sweep:?}");
            }
        }
    }
}
