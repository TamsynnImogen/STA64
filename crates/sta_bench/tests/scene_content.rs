//! A scene refuses objects whose content does not resolve (`AllowMissing=`),
//! and `Resources=` decides what each team starts with. Built-in content with
//! the loader warnings and the model check an install would supply injected.

use std::sync::Arc;

use sta_bench::parse::SceneFile;
use sta_bench::run::validate::{ModelCheck, RefKind};
use sta_bench::run::{Bench, RunConfig};
use sta_content::Warning;
use sta_core::{Fixed, PlayerId};

fn broken() -> RunConfig {
    let mut cfg = RunConfig::fake();
    cfg.content_warnings = vec![
        Warning::new("fx_cruiser.odf", "weapon gone_cannon is not a defined weapon; hardpoint hp03 left empty"),
        Warning::new("fx_torpedo.odf", "Ordnance ODF unavailable: gone_ord.odf (ordName)"),
        // Another unit's warning: the frigate is not concerned.
        Warning::new("fx_station.odf", "weapon other_gun is not a defined weapon; hardpoint hp01 left empty"),
    ];
    let check: ModelCheck = Arc::new(|model| if model == "fx_frigate" { vec![(RefKind::Texture, "gone_tex".into())] } else { Vec::new() });
    cfg.model_check = Some(check);
    cfg
}

fn build(cfg: RunConfig, text: &str) -> Result<Bench, String> {
    Bench::build(Arc::new(cfg), &SceneFile::parse(text).expect("scene parses"))
}

const CRUISER: &str = "[Scene]\nResources=none\n[Object.a]\nOdf=fx_cruiser\n";
const FRIGATE: &str = "[Scene]\nResources=none\n[Object.b]\nOdf=fx_frigate\n";

#[test]
fn a_missing_weapon_ordnance_or_texture_refuses_the_scene() {
    let Err(e) = build(broken(), CRUISER) else { panic!("the cruiser's weapons are missing") };
    assert!(e.contains("[Object.a] Odf=fx_cruiser: weapon \"gone_cannon\" not found"), "{e}");
    assert!(e.contains("[Object.a] Odf=fx_cruiser: ordnance \"gone_ord\" not found"), "{e}");
    let Err(e) = build(broken(), FRIGATE) else { panic!("the frigate's texture is missing") };
    assert!(e.contains("[Object.b] Odf=fx_frigate: texture \"gone_tex\" not found"), "{e}");
    assert!(!e.contains("other_gun"), "{e}");
}

/// Feed real inherited ODF warnings to the strict scene path. An area
/// affector operates on the host without launching a separate shot (#2382).
#[test]
fn optional_affector_ordnance_does_not_relax_cannon_validation() {
    use sta_content::Profile;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        for (class, present) in [("RangedObjectAffector", false), ("cannon", false), ("cannon", true), ("RangedObjectAffector", true)] {
            let files = [
                ("platform.odf", "classLabel = starbase\nunitName = \"Platform\"\nweapon1 = \"field\"\nweaponHardpoints1 = \"hp01\"\n".to_owned()),
                ("field.odf", "#include \"parent.odf\"\naffectorType = 2\n".to_owned()),
                ("parent.odf", format!("[WeaponClass]\nwpnName = \"field\"\nclassLabel = \"{class}\"\nordName = \"optional.odf\"\n")),
                ("optional.odf", "classLabel = phaser\nhitSound = \"beam.wav\"\n".to_owned()),
            ];
            let stems = ["platform", "field"].map(str::to_owned);
            let (db, warnings) = sta_content::odf::load_with(profile, &Default::default(), &stems, &mut |name, version| {
                if version != 0 || (!present && name.eq_ignore_ascii_case("optional.odf")) { return None; }
                files.iter().find(|(file, _)| file.eq_ignore_ascii_case(name)).map(|(_, body)| body.clone())
            }).unwrap();
            let field = db.weapon(db.key("field").unwrap()).unwrap();
            assert_eq!(field.sounds.hit.as_deref(), present.then_some("beam.wav"));
            let mut cfg = RunConfig::fake();
            cfg.content = Arc::new(db);
            cfg.content_warnings = warnings;
            let scene = "[Scene]\nResources=none\n[Object.test]\nOdf=platform\n";
            let result = build(cfg, scene);
            if present || (profile.is_armada2() && class == "RangedObjectAffector") {
                result.unwrap_or_else(|e| panic!("{profile:?} {class}: {e}"));
            } else {
                let Err(e) = result else { panic!("{profile:?} {class}: missing required ordnance accepted") };
                assert!(e.contains("ordnance \"optional\" not found"), "{e}");
            }
        }
    }
}

/// Read-only local verification with a scene and installation supplied by the tester.
#[test]
#[ignore = "requires STA64_SCENE_ROOT, STA64_SCENE_MOD and STA64_SCENE_FILE"]
fn installed_strict_scene_builds_with_real_content_warnings() {
    let root = std::path::PathBuf::from(std::env::var_os("STA64_SCENE_ROOT").unwrap());
    let active = std::env::var("STA64_SCENE_MOD").unwrap();
    let text = std::fs::read_to_string(std::env::var_os("STA64_SCENE_FILE").unwrap()).unwrap();
    assert!(!text.to_ascii_lowercase().contains("allowmissing"));
    let (vfs, _) = sta_content::profile::mount_install(&root, Some(&active)).unwrap();
    let index = sta_content::OdfIndex::build(&vfs).0;
    let (db, warnings) = sta_content::ContentDb::load(&vfs, &index).unwrap();
    let mut cfg = RunConfig::fake();
    cfg.aliases.clear();
    cfg.content = Arc::new(db);
    cfg.content_warnings = warnings;
    build(cfg, &text).unwrap();
}

#[test]
fn allow_missing_runs_the_same_scene() {
    let all = "[Scene]\nResources=none\nAllowMissing=weapons,ordnance\n[Object.a]\nOdf=fx_cruiser\n";
    assert!(build(broken(), all).is_ok());
    // Only the kinds named are allowed.
    let some = "[Scene]\nResources=none\nAllowMissing=weapons\n[Object.a]\nOdf=fx_cruiser\n";
    let Err(e) = build(broken(), some) else { panic!("ordnance is still missing") };
    assert!(e.contains("ordnance \"gone_ord\"") && !e.contains("weapon \"gone_cannon\""), "{e}");
    // Per object: the other object is still checked.
    let two = "[Scene]\nResources=none\n[Object.a]\nOdf=fx_cruiser\nAllowMissing=weapons,ordnance\n[Object.b]\nOdf=fx_frigate\n";
    let Err(e) = build(broken(), two) else { panic!("the frigate has no texture") };
    assert!(e.contains("[Object.b]") && !e.contains("[Object.a]"), "{e}");
    let tex = "[Scene]\nResources=none\n[Object.b]\nOdf=fx_frigate\nAllowMissing=textures\n";
    assert!(build(broken(), tex).is_ok());
}

#[test]
fn content_that_resolves_is_accepted() {
    assert!(build(RunConfig::fake(), CRUISER).is_ok());
}

fn stock(b: &Bench, p: u8) -> Vec<Fixed> {
    b.view().players.iter().find(|x| x.id == PlayerId(p)).map(|x| x.resources.clone()).unwrap_or_default()
}

fn after_one_tick(text: &str) -> Bench {
    let mut b = build(RunConfig::fake(), text).expect("builds");
    b.advance();
    b
}

#[test]
fn resources_grant_is_the_default_and_none_starts_empty() {
    let scene = "[Object.a]\nOdf=fx_cruiser\nTeam=1\n[Object.b]\nOdf=fx_frigate\nTeam=2\n";
    let b = after_one_tick(scene);
    for p in [1, 2] {
        let s = stock(&b, p);
        assert_eq!(s.len(), 4);
        assert!(s.iter().all(|v| *v >= Fixed::from_int(10_000)), "player {p}: {s:?}");
    }
    let b = after_one_tick(&format!("[Scene]\nResources=none\n{scene}"));
    assert!(stock(&b, 1).iter().all(|v| *v == Fixed::ZERO));
    let b = after_one_tick(&format!("[Scene]\nResources=map\n{scene}"));
    assert!(stock(&b, 2).iter().all(|v| *v == Fixed::ZERO));
    let b = after_one_tick(&format!("[Scene]\nResources=5,6,7,8\n{scene}"));
    assert_eq!(stock(&b, 1), [5, 6, 7, 8].map(Fixed::from_int));
}
