//! What the simulation reads of a definition and the older digest texts leave out: the `sim=` part at the end of a
//! `unit:` or `weapon:` entry, and the entries of [`entries`].
//!
//! Only values off their default are written, so content without them keeps its digest. The texts of older files
//! ([`older`]) are the entries without all this. `digest_guard` finds a field the simulation reads and no text names.

use super::{ContentDb, DigestEntry, crew_and_rows, group, quoted};
use crate::digest::{self, Canon, fixed_text};
use crate::{Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::Fixed;

const PART: &str = ";sim={";
const RACE_REPAIR_NAME: &str = "race-repair-name:";

/// `value` with the simulation part, if there is one, at its end.
pub(super) fn append(mut value: String, part: &str) -> String {
    if !part.is_empty() {
        value.push_str(PART);
        value.push_str(part);
        value.push('}');
    }
    value
}

/// The entries as files from before this part have them.
pub(super) fn older(all: &[DigestEntry]) -> impl Iterator<Item = DigestEntry> + '_ {
    all.iter().filter(|e| !e.key.starts_with(RACE_REPAIR_NAME)).map(|e| {
        let definition = e.key.starts_with("unit:") || e.key.starts_with("weapon:");
        match e.value.rfind(PART).filter(|_| definition) {
            Some(at) => DigestEntry::new(e.key.clone(), &e.value[..at]),
            None => e.clone(),
        }
    })
}

/// The race names a repair rule is found by.
pub(super) fn entries(db: &ContentDb) -> Vec<DigestEntry> {
    db.rules.renamed_race_repairs().map(|(name, stem)| DigestEntry::new(digest::key(RACE_REPAIR_NAME, name), quoted(stem))).collect()
}

pub(super) fn unit(db: &ContentDb, u: &UnitDef) -> String {
    let mut c = Canon::new();
    let (s, features) = (&u.stats, db.unit_features(u));
    for (key, on) in [
        // Where units have a dying phase, an entry of its own says so.
        ("hero", (!features.dying_phase || db.profile == Profile::Native) && s.is_hero == Some(true)),
        ("default_green_alert", s.default_green_alert == Some(true)),
        // The stock games have it in the older text.
        ("always_use_special_weapons", !db.profile.is_stock_armada() && s.always_use_special_weapons == Some(true)),
        ("weld_off", features.transport_attack_by_weld && u.transport.welding_anim_speed == Some(Fixed::ZERO)),
        // It makes a craft's attacks board (`TransportAttack` in the simulation); Armada I has no such key.
        ("assault", db.profile.is_armada2() && u.transport.assault),
        // `mines` holds for the class alone; a few combat rules ask for the key.
        ("miner_key", u.miner && u.class.0 == "freighter"),
        ("always_recompute_rally", u.always_recompute_rally),
    ] {
        if on {
            c.flag(key, true);
        }
    }
    if let Some(value) = s.intrinsic_value.filter(|_| !db.profile.is_stock_armada()) {
        c.fixed("special_target_value", value);
    }
    if let Some(class) = s.avoidance_class {
        c.int("avoidance_class", class);
    }
    if let Some(cap) = s.max_extra_weapons.filter(|&cap| cap > 0) {
        c.int("max_extra_weapons", cap);
    }
    if let Some(rate) = s.health_rate {
        c.fixed("health_rate", rate);
    }
    if u.yard_vanish != 0 && db.is_single_use_yard(u) {
        c.int("yard_vanish", u.yard_vanish);
    }
    if let Some(controller) = u.controller {
        c.raw("controller", &format!("{controller:?}"));
    }
    // The explosions themselves have entries of their own; here, which of them this unit ends in.
    for (key, explosion) in [("explosion", &u.fx.explosion), ("self_destruct", &s.self_destruct)] {
        if let Some(name) = explosion && (db.explosion_object(name).is_some() || db.explosion_blames_exploder(name)) {
            c.text(key, &crate::odf::stem(name));
        }
    }
    // The dock and site geometry is in model units.
    if u.scale != Fixed::ONE && (u.repair_attachment.is_some() || u.repair_bounds.is_some()) {
        c.fixed("scale", u.scale);
    }
    // A craft has margins too: the search for an open spot tests its box.
    if db.profile.is_armada2() {
        let plain = UnitDef::new("", "");
        let (side, vertical) = (u.station_placement_margins(db.profile), u.station_vertical_margins(db.profile));
        // With the rotation rule on, an entry of its own has them.
        if !db.rules.a2fo_station_rotation() && side != plain.station_placement_margins(db.profile) {
            c.list("side_margins", side.map(fixed_text));
        }
        if vertical != plain.station_vertical_margins(db.profile) {
            c.list("vertical_margins", [vertical.0, vertical.1].map(fixed_text));
        }
    }
    // The Armada II family has an entry of its own.
    if let Some(range) = s.damaged_scan.filter(|&range| db.profile == Profile::Sta1Classic && range != Fixed::ZERO) {
        c.fixed("damaged_scan", range);
    }
    if let Some(launch) = u.launch.as_ref().filter(|launch| launch.height != Fixed::ZERO) {
        c.fixed("launch_height", launch.height);
    }
    if let Some(dock) = u.dock.as_ref().filter(|dock| dock.node.is_some()) {
        c.list("dock", [dock.offset.0, dock.height, dock.offset.1, dock.dir.0, dock.dir.1].map(fixed_text));
    }
    // Only mission scripts read these two, and a script's orders are part of the match.
    if u.dock_rise != Fixed::ZERO {
        c.fixed("dock_rise", u.dock_rise);
    }
    if u.personnel_transfer != [Fixed::ZERO; 2] {
        c.list("personnel_transfer", u.personnel_transfer.map(fixed_text));
    }
    if let Some(hazard) = u.special_hazard {
        let mut rule = Canon::new();
        rule.fixed("radius", hazard.radius).fixed("damage", hazard.damage).int("lifetime", hazard.lifetime);
        if let Some(storm) = hazard.storm {
            rule.int("storm_steps", storm.steps).fixed("storm_step_size", storm.step_size);
        }
        c.raw("hazard", &group(&mut rule));
    }
    c.finish()
}

pub(super) fn weapon(db: &ContentDb, w: &WeaponDef) -> String {
    let mut c = Canon::new();
    let (b, features) = (&w.base, db.weapon_features(w));
    // The older text has these for a weapon with a special of the Armada II kind only.
    let regular = w.a2_special.is_none();
    for (key, on) in [
        ("need_target", b.need_target == Some(true)),
        ("keep_order", b.switch_to_attack == Some(false)),
        ("warp_enable", b.warp_enable == Some(true)),
        ("crew_leaves_delay", features.crew_weapon_delay && b.crew_affects_weapon_delay == Some(false)),
        ("ai_location", b.targets.ai_location == Some(true)),
        ("enemy_planets", b.targets.enemy_planets == Some(true)),
        ("ignore_shield", b.ignore_shield == Some(true)),
        ("beneficial", b.beneficial == Some(true)),
        // With the switch on, the older text has it.
        ("cloak_enable", !features.weapon_cloak_fire && b.cloak_enable == Some(true)),
        ("area_launcher", regular && w.area_launcher),
        ("toggle", w.toggle && w.kind != WeaponKind::PointDefence),
        ("shift_hardpoint", w.fleet_policy.shift_hardpoint),
        ("wave", w.special_wave.is_some()),
        ("always_deduct_values", w.always_deduct_values),
    ] {
        if on {
            c.flag(key, true);
        }
    }
    if let Some(bank) = w.shot_bank {
        c.raw("shot_bank", &group(Canon::new().int("shots", u64::from(bank.shots)).int("interval", bank.interval)));
    }
    // Only the original games' hit roll asks for the plain launchers.
    let unasked = db.profile == Profile::Native && w.launcher_in(&["cannon", "launcher", "pointdefenselaser"]);
    if regular && w.launcher != w.class && !unasked {
        c.text("launcher", &w.launcher.0);
    }
    if let Some(stations) = b.can_attack_stations {
        c.flag("can_attack_stations", stations);
    }
    // The specials and a freighter's weapon for ships ask the masks whatever the switch says.
    if !features.weapon_target_masks {
        let m = &b.targets;
        for (key, mask) in [
            ("enemy_craft", m.enemy_craft), ("enemy_buildings", m.enemy_buildings), ("allied_craft", m.allied_craft),
            ("allied_buildings", m.allied_buildings), ("enemy_planets_only", m.enemy_planets_only), ("location", m.location),
        ] {
            if let Some(mask) = mask {
                c.flag(key, mask);
            }
        }
    }
    if let Some(drones) = &w.drones {
        let mut rule = Canon::new();
        rule.fixed("damage", drones.damage).fixed("variance", drones.variance);
        crew_and_rows(&mut rule, drones.crew_loss, drones.rows.as_deref());
        c.raw("drones", &group(&mut rule));
    }
    // Stock Armada II has it in the older text.
    if let Some(beam) = w.colonize_beam.filter(|_| db.profile != Profile::Sta2Classic) {
        c.raw("colonize_beam", &group(Canon::new().int("amount", beam.amount).int("transfer_ticks", beam.transfer_ticks)
            .int("duration", beam.duration).fixed("energy_cost", beam.energy_cost)));
    }
    // With the hit roll on, the older text has it; Fleet Operations 4 has it there without.
    if w.ordnance_defence && !features.weapon_hit_roll && db.profile != Profile::FleetOps4 && let Some(chance) = &b.hit_chance {
        c.raw("hit_chance", &group(Canon::new().fixed("base", chance.base)
            .list("rows", chance.iter().map(|(name, v)| format!("{}:{}", quoted(name), fixed_text(v))))));
    }
    // Fleet Operations 3.x refuses the replacement below these; the later games only show them.
    if db.profile == Profile::Fo3 && let Some(replace) = &w.replace && replace.options.required != [Fixed::ZERO; 4] {
        c.list("replace_required", replace.options.required.map(fixed_text));
    }
    c.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::def::{ColonizeBeamDef, Controller, LaunchPoint, Lookup};
    use crate::digest::ContentDigest;
    use crate::repair_geometry::RepairBounds;
    use crate::stock_special::Hazard;
    use sta_core::Vec3;

    type Edit = fn(&mut UnitDef, &mut WeaponDef);

    const ARMADA_TWO: &[Profile] = &[Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

    fn n(v: i32) -> Fixed {
        Fixed::from_int(v)
    }

    fn set_raw(unit: &mut UnitDef, line: &str) {
        unit.raw = std::sync::Arc::new(sta_odf::resolve("unit", &mut |_| Some(format!("[GameObjectClass]\n{line}\n"))).unwrap());
    }

    fn content(profile: Profile, edit: Edit) -> ContentDb {
        // Classes that make every field below count.
        let mut unit = UnitDef::new("yard", "buildyard");
        unit.launch = Some(LaunchPoint { offset: (n(0), n(0)), height: n(0), dir: (n(0), n(1)), clear: n(0), node: None });
        unit.dock = Some(LaunchPoint { offset: (n(0), n(0)), height: n(0), dir: (n(0), n(1)), clear: n(0), node: Some("dock".into()) });
        unit.repair_bounds = Some(RepairBounds { min: Vec3 { x: n(-1), y: n(-1), z: n(-1) }, max: Vec3 { x: n(1), y: n(1), z: n(1) } });
        unit.transport.welding_anim_speed = Some(n(1));
        let mut weapon = WeaponDef::new("gun", "launcher", WeaponKind::Projectile);
        edit(&mut unit, &mut weapon);
        // Only the field itself, not a switch, may tell the two apart.
        ContentDb::builder().profile(profile).features(profile.features()).unit(unit).weapon(weapon).build().unwrap()
    }

    /// Two players whose files differ in one of these play different matches: the digest tells them apart in every
    /// game whose simulation reads the field.
    #[test]
    fn a_field_the_simulation_reads_moves_the_digest() {
        let a2 = ARMADA_TWO;
        let fleet_ops = &a2[1..];
        let games: &[Profile] = &[Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
        let cases: &[(&str, &[Profile], Edit)] = &[
            ("green alert", games, |u, _| u.stats.default_green_alert = Some(true)),
            ("always use specials", games, |u, _| u.stats.always_use_special_weapons = Some(true)),
            ("special target value", games, |u, _| u.stats.intrinsic_value = Some(n(3))),
            ("avoidance class", a2, |u, _| u.stats.avoidance_class = Some(0)),
            ("extra weapons", a2, |u, _| u.stats.max_extra_weapons = Some(2)),
            ("hull repair", a2, |u, _| u.stats.health_rate = Some(n(4))),
            ("assault", a2, |u, _| u.transport.assault = true),
            ("yard vanish", fleet_ops, |u, _| u.yard_vanish = 1),
            ("controller", a2, |u, _| u.controller = Some(Controller::RepairShip)),
            ("scale", games, |u, _| u.scale = n(2)),
            ("vertical margin", a2, |u, _| set_raw(u, "downBuffer = 7")),
            ("side margin", a2, |u, _| set_raw(u, "westBuffer = 7")),
            ("damaged scan", games, |u, _| u.stats.damaged_scan = Some(n(70))),
            ("launch height", games, |u, _| u.launch.as_mut().unwrap().height = n(9)),
            ("rally point worked out at every use", a2, |u, _| u.always_recompute_rally = true),
            ("dock height", games, |u, _| u.dock.as_mut().unwrap().height = n(9)),
            ("dock rise", games, |u, _| u.dock_rise = n(1)),
            ("crew transfer rate", a2, |u, _| u.personnel_transfer[0] = n(3)),
            ("officer transfer rate", a2, |u, _| u.personnel_transfer[1] = n(3)),
            ("hazard", games, |u, _| u.special_hazard = Some(Hazard { radius: n(5), damage: n(1), lifetime: 30, storm: None })),
            ("need target", games, |_, w| w.base.need_target = Some(true)),
            ("switch to attack", games, |_, w| w.base.switch_to_attack = Some(false)),
            ("warp enable", games, |_, w| w.base.warp_enable = Some(true)),
            ("crew and delay", games, |_, w| w.base.crew_affects_weapon_delay = Some(false)),
            ("computer's target place", a2, |_, w| w.base.targets.ai_location = Some(true)),
            ("planets", games, |_, w| w.base.targets.enemy_planets = Some(true)),
            ("ignore shield", games, |_, w| w.base.ignore_shield = Some(true)),
            ("beneficial", games, |_, w| w.base.beneficial = Some(true)),
            ("cloak enable", games, |_, w| w.base.cloak_enable = Some(true)),
            ("mine and stations", a2, |_, w| w.base.can_attack_stations = Some(true)),
            ("area launcher", games, |_, w| w.area_launcher = true),
            ("launcher class", games, |_, w| w.launcher = crate::ClassLabel::new("toggleweapon")),
            ("wave", games, |_, w| w.special_wave = Some(crate::special_wave::SpecialWave {
                wave: "ring".into(), radius: n(5), when: crate::special_wave::WaveWhen::Impact,
            })),
            ("toggle", games, |_, w| w.toggle = !w.toggle),
            ("node shift", fleet_ops, |_, w| w.fleet_policy.shift_hardpoint = true),
            ("pays for nothing", fleet_ops, |_, w| w.always_deduct_values = true),
            ("shot bank", games, |_, w| w.shot_bank = Some(crate::def::ShotBank { shots: 1, interval: 2 })),
            ("drone damage", a2, |_, w| w.drones = Some(Box::new(crate::def::ClassDamage { damage: n(3), ..Default::default() }))),
            ("colony beam", a2, |_, w| w.colonize_beam = Some(ColonizeBeamDef { amount: 1, transfer_ticks: 2, duration: 3, energy_cost: n(4) })),
        ];
        let mut missed = Vec::new();
        for &(name, profiles, edit) in cases {
            for &profile in profiles {
                if content(profile, |_, _| {}).hash() == content(profile, edit).hash() {
                    missed.push(format!("{name} ({profile:?})"));
                }
            }
        }
        assert!(missed.is_empty(), "not told apart: {missed:?}");
    }

    /// The search for an open spot tests a craft's box with its margins.
    #[test]
    fn the_margins_of_a_craft_move_the_digest() {
        for &profile in ARMADA_TWO {
            let of = |line: &str| {
                let mut unit = UnitDef::new("ship", "craft");
                set_raw(&mut unit, line);
                ContentDb::builder().profile(profile).unit(unit).build().unwrap().hash()
            };
            for line in ["westBuffer = 7", "southBuffer = 7", "downBuffer = 7", if profile == Profile::Fo4 { "shieldScale = 7" } else { "upBuffer = 7" }] {
                assert_ne!(of(""), of(line), "{line} ({profile:?})");
            }
        }
    }

    /// What only a switch of the content makes the simulation read.
    #[test]
    fn a_field_read_under_a_switch_moves_the_digest() {
        let differ = |profile: Profile, set: fn(&mut crate::Features), base: Edit, edit: Edit| {
            let of = |edit: Edit| {
                let mut features = profile.features();
                set(&mut features);
                let (mut unit, mut weapon) = (UnitDef::new("ship", "craft"), WeaponDef::new("gun", "launcher", WeaponKind::Projectile));
                base(&mut unit, &mut weapon);
                edit(&mut unit, &mut weapon);
                ContentDb::builder().profile(profile).features(features).unit(unit).weapon(weapon).build().unwrap().hash()
            };
            of(|_, _| {}) != of(edit)
        };
        assert!(differ(Profile::Fo4, |f| f.transport_attack_by_weld = true, |u, _| u.transport.welding_anim_speed = Some(n(1)),
            |u, _| u.transport.welding_anim_speed = Some(n(0))), "welding speed");
        assert!(differ(Profile::Fo4, |f| f.weapon_hit_roll = false, |_, w| w.ordnance_defence = true,
            |_, w| w.base.hit_chance = Some(Lookup { base: n(0), rows: Default::default() })), "ordnance defence");
        assert!(differ(Profile::Fo4, |f| f.dying_phase = false, |_, _| {}, |u, _| u.stats.is_hero = Some(true)), "hero");
        assert!(differ(Profile::Sta2Classic, |f| f.weapon_target_masks = false, |_, _| {},
            |_, w| w.base.targets.enemy_craft = Some(false)), "target masks");
    }

    #[test]
    fn the_replacement_minimum_counts_in_fleet_operations_three_alone() {
        use crate::lifecycle::{ReplaceDef, ReplaceOptions};
        for &profile in ARMADA_TWO {
            let of = |required| content_with_replacement(profile, ReplaceDef { instant: [false; 3], delay: 0, mode: 0, required_officers: None,
                entries: Vec::new(), options: ReplaceOptions { required, ignore_same_class: true, ..Default::default() } }).hash();
            assert_eq!(of([n(0); 4]) != of([n(5); 4]), profile == Profile::Fo3, "{profile:?}");
        }
    }

    fn content_with_replacement(profile: Profile, replace: crate::lifecycle::ReplaceDef) -> ContentDb {
        let mut weapon = WeaponDef::new("gun", "replaceweapon", WeaponKind::Projectile);
        weapon.replace = Some(replace);
        ContentDb::builder().profile(profile).weapon(weapon).build().unwrap()
    }

    #[test]
    fn the_name_a_race_repair_rule_is_found_by_moves_the_digest() {
        let of = |name: &str| {
            let rules = crate::Rules::default()
                .with_race_repairs(vec![("dockers".into(), crate::RaceRepair { strength: Some(n(2)), ..Default::default() })])
                .with_race_repair_stems(vec![(name.into(), "dockers".into())]);
            content(Profile::Fo4, |_, _| {}).with_rules(rules).hash()
        };
        assert_ne!(of("one"), of("two"));
    }

    #[test]
    fn which_explosion_builds_an_object_moves_the_digest() {
        let of = |explosion: &str| {
            let mut keys = crate::explosion_object::SimExplosions::default();
            keys.objects.insert("rumble".into(), sta_core::ContentKey(0));
            keys.objects.insert("other".into(), sta_core::ContentKey(0));
            let mut unit = UnitDef::new("ship", "craft");
            unit.fx.explosion = Some(explosion.into());
            ContentDb::builder().profile(Profile::Fo4).unit(unit).build().unwrap().with_sim_explosions(keys).hash()
        };
        assert_ne!(of("rumble"), of("other"));
        assert_eq!(of("quiet"), of("silent"), "one without an object is a picture");
    }

    /// The entries of files from before this part come back whole.
    #[test]
    fn the_older_texts_are_the_entries_without_the_new_part() {
        let new = content(Profile::Fo4, |u, w| {
            u.stats.max_extra_weapons = Some(2);
            w.base.need_target = Some(true);
        });
        let plain = content(Profile::Fo4, |_, _| {});
        let older = |db: &ContentDb| ContentDigest::from_entries(older(db.digest().entries()).collect()).hash64();
        assert_ne!(new.hash(), plain.hash());
        assert_eq!(older(&new), older(&plain));
        assert!(super::older(new.digest().entries()).all(|e| !e.value.contains(PART)));
    }
}
