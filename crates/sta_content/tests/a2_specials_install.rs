//! Stock install smoke test. The proprietary ODFs are supplied by the caller
//! via STA64_TEST_INSTALL and STA64_TEST_MOD, as in the other install tests.

use std::path::Path;

use sta_content::{A1SpecialKind, A2Effect, A2Target, ContentDb, Fixed, OdfIndex, Profile};
use sta_vfs::Vfs;

#[test]
fn the_installed_stock_specials_resolve_to_mounted_abilities() {
    let Ok(root) = std::env::var("STA64_TEST_INSTALL") else { return };
    let active_mod = std::env::var("STA64_TEST_MOD").ok().filter(|m| !m.is_empty());
    let vfs = Vfs::mount_install(Path::new(&root), active_mod.as_deref()).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    let profile = db.profile();
    if !matches!(profile, Profile::Sta1Classic | Profile::Sta2Classic) || active_mod.is_some() {
        return;
    }

    let weapons: Vec<_> = db.units().flat_map(|u| &u.hardpoints)
        .filter_map(|hp| db.weapon(hp.weapon.key))
        .filter_map(|w| Some((w, w.a2_special?)))
        .collect();
    for class in ["deathchant", "posijammer", "myotron", "polerontorpedo", "remodulation",
        "psychonicblast", "micro", "klingoncommandoteam", "holding_bm", "borgbore",
        "esconverter", "shieldinv", "regeneration", "plasmacannon", "transwarpdrive"]
    {
        assert!(weapons.iter().any(|(w, _)| w.class.0 == class), "{profile:?}: {class}");
    }
    assert!(weapons.iter().any(|(_, rule)| matches!(rule.effect, A2Effect::TranswarpDrive { .. })
        && rule.target == A2Target::Point && rule.flight > 0));
    assert!(weapons.iter().any(|(_, rule)| matches!(rule.effect, A2Effect::MicroDrain { system, per_second }
        if system == if profile == Profile::Sta1Classic { 9 } else { 1 } && per_second > Fixed::ZERO)));
    if profile == Profile::Sta2Classic {
        assert!(weapons.iter().any(|(_, rule)| matches!(rule.effect, A2Effect::PlasmaOverload { delay, .. } if delay > 0)));
        assert!(weapons.iter().any(|(w, rule)| rule.effect == A2Effect::Damage && w.damage > Fixed::ZERO));
    }

    let mut unsupported: Vec<_> = db.units().flat_map(|u| &u.hardpoints)
        .filter_map(|mount| db.weapon(mount.weapon.key))
        .filter(|w| w.base.special == Some(true) && w.a1_special.is_none() && w.a2_special.is_none()
            && w.colonize.is_none() && w.replace.is_none() && w.kind != sta_content::WeaponKind::PointDefence
            && !matches!(w.class.0.as_str(), "cloakingdevice" | "cloakingdeviceimp" | "phasecloakdevice" | "minebm"))
        .map(|w| (w.odf.as_str(), w.class.0.as_str())).collect();
    unsupported.sort_unstable();
    unsupported.dedup();
    assert!(unsupported.is_empty(), "{profile:?}: missing handlers for {unsupported:?}");
}

#[test]
fn the_installed_a2_specials_resolve_their_launcher_and_ordnance_keys() {
    let Ok(root) = std::env::var("STA64_TEST_INSTALL") else {
        return;
    };
    let chosen_mod = std::env::var("STA64_TEST_MOD")
        .ok()
        .filter(|m| !m.is_empty());
    let vfs = Vfs::mount_install(Path::new(&root), chosen_mod.as_deref()).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    if db.profile() != Profile::Sta2Classic && chosen_mod.as_deref() != Some("STA2 Classic Mod") {
        return;
    }
    let weapon = |name| db.weapon(db.key(name).unwrap()).unwrap();
    let support = db
        .weapons()
        .filter(|w| {
            w.a2_special.is_some() || w.a1_special.is_some() || w.class.0 == "phasecloakdevice"
        })
        .count();
    eprintln!("{support} loaded Armada II definitions have supported special payloads");
    let defender = weapon("gmyotron");
    assert_eq!(defender.a2_special.unwrap().effect, A2Effect::Myotron);
    assert_eq!(defender.energy_cost, Fixed::from_int(1_000));
    assert_eq!(defender.a2_special.unwrap().max_targets, 4);
    assert_eq!(
        weapon("gpoleron").a2_special.unwrap().target,
        A2Target::Entity
    );
    assert!(matches!(
        weapon("gholdbm").a2_special.unwrap().effect,
        A2Effect::HoldingBeam { .. }
    ));
    assert!(matches!(
        weapon("gborgbor").a2_special.unwrap().effect,
        A2Effect::AutoAssimilator { rate, attack_range } if rate == Fixed::from_int(5) && attack_range > Fixed::ZERO
    ));
    assert_eq!(
        weapon("gshieldi").a2_special.unwrap().effect,
        A2Effect::ShieldInversion(Fixed::from_int(50))
    );
    let reflector = weapon("gcorbom").a1_special.unwrap();
    assert_eq!(reflector.kind, A1SpecialKind::Reflector);
    assert_eq!(
        reflector.reflect_chance,
        Some((
            Fixed::from_f64(f64::from(0.9_f32)),
            Fixed::from_f64(f64::from(0.3_f32))
        ))
    );
    use sta_content::stock_special::{Beam, StockSpecial};
    let pulse = weapon("gbiopulse");
    assert!(matches!(pulse.a2_special.unwrap().effect, A2Effect::Stock(StockSpecial::Beam { effect: Beam::BioPulse { .. }, .. })));
    let pulse = pulse.bio_pulse.as_ref().unwrap();
    assert!(pulse.rows.len() > 1 && pulse.rows.iter().all(|row| row.min > 0 && db.key(&row.class).is_some()));
    let collector = db.unit(db.key("8472_collector").unwrap()).unwrap();
    assert!(collector.mines());
    assert_eq!(collector.max_biomatter, Some(Fixed::from_int(150)));
    let ship = db.unit(db.key("fbattle").unwrap()).unwrap();
    assert_eq!(
        ship.self_destruct_blast.as_ref().unwrap().damage,
        Fixed::from_int(380)
    );
}
