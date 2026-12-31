//! Install-gated (`STA64_TEST_INSTALL`, optional `STA64_TEST_MOD`; skipped when unset): the
//! explosion definitions of a mounted install load, and every authored reference and available default resolves. Asserts
//! structure only (found, counts above zero, references resolve), never values.

use std::path::Path;

use sta_content::{ContentDb, OdfIndex, Profile};
use sta_vfs::Vfs;

#[test]
fn explosion_definitions_load_and_every_reference_resolves() {
    let Ok(root) = std::env::var("STA64_TEST_INSTALL") else {
        return;
    };
    let vfs = Vfs::mount_install(
        Path::new(&root),
        std::env::var("STA64_TEST_MOD")
            .ok()
            .as_deref()
            .filter(|m| !m.is_empty()),
    )
    .unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, warnings) = ContentDb::load(&vfs, &index).unwrap();
    let table = db.explosions();
    let (mut named, mut resolved) = (0, 0);
    for unit in db.units() {
        for (key, name, found) in [
            (
                "fireball",
                unit.fx.explosion.as_deref(),
                db.explosion_of(unit),
            ),
            (
                "selfDestruct",
                unit.stats.self_destruct.as_deref(),
                db.self_destruct_explosion_of(unit),
            ),
        ] {
            let Some(name) = name
                .map(str::trim)
                .filter(|n| !n.is_empty() && !n.eq_ignore_ascii_case("null"))
            else {
                continue;
            };
            // A missing implicit default is allowed. A reference authored
            // anywhere in the include chain still has to resolve, even if it
            // spells the default name. Check installed defaults as well.
            if unit.raw.raw(key).is_none() && index.get(name).is_none() {
                assert!(found.is_none(), "{}: unexpected {key} effect", unit.odf);
                continue;
            }
            named += 1;
            resolved += found.is_some() as u32;
            assert!(found.is_some(), "{}: {name} does not resolve", unit.odf);
        }
    }
    eprintln!(
        "{named} references, {resolved} resolved, {} explosions, {} shockwaves",
        table.explosions().count(),
        table.shockwaves().count()
    );
    assert!(
        named > 0 && table.explosions().count() > 0,
        "no explosion definitions found"
    );
    let mut missing_waves = Vec::new();
    for e in table.explosions() {
        let wave = e
            .shockwave
            .as_deref()
            .map(str::trim)
            .filter(|w| !w.is_empty() && !w.eq_ignore_ascii_case("null"));
        if let Some(wave) = wave
            && table.shockwave(wave).is_none()
        {
            missing_waves.push(format!("{}: shockwave {wave} does not resolve", e.name));
        }
    }
    let warned = warnings
        .iter()
        .any(|w| w.message.contains("Shockwave ODF unavailable"));
    if db.profile() == Profile::FleetOps4 {
        // Known fault of the install's own data: it ships an explosion that names a shockwave
        // it does not have. STA64 has to say so.
        eprintln!("not in the install: {missing_waves:?}");
        assert_eq!(warned, !missing_waves.is_empty());
        assert!(missing_waves.len() * 2 < table.shockwaves().count().max(1), "most shockwaves are missing");
        return;
    }
    assert!(missing_waves.is_empty(), "{missing_waves:?}");
    assert!(!warned, "an explosion names a missing shockwave");
}
