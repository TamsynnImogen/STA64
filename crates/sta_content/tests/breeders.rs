//! All files here are synthetic and mounted through the normal mod loader.
use sta_content::{ContentDb, Fixed, OdfIndex, Profile};
use sta_vfs::Vfs;
use std::fs;

#[test]
fn module_gates_the_inherited_alias_recipe_and_content_digest() {
    let dir = std::env::temp_dir().join(format!("sta64_breeders_{}", std::process::id()));
    let data = dir.join("Data");
    let odfs = data.join("odf");
    fs::create_dir_all(&odfs).unwrap();
    for (name, source) in [
        (
            "base",
            "classLabel = \"breeder\"\nbuildItem0 = \"product\"\nbreederConsumeRadius = '32'\n",
        ),
        (
            "virgin",
            "#include \"base.odf\"\nbreederConsumeRadius = 12junk\n",
        ),
        (
            "mother",
            "classLabel = \"shipyard\"\nbreederMother = 'YES'\n",
        ),
        ("seed", "classLabel = \"craft\"\n"),
        (
            "product",
            "classLabel = \"craft\"\nbreederSeed = \"units/SeEd.ODF\"\nbreederResult = \"final\"\n",
        ),
        (
            "final",
            "classLabel = \"breeder\"\nbreederProduces = \"product\"\n",
        ),
    ] {
        fs::write(odfs.join(format!("{name}.odf")), source).unwrap();
    }
    let load = |profile, info: &str| {
        fs::write(data.join("info.ini"), info).unwrap();
        let vfs = Vfs::mount_install(&dir, None).unwrap();
        let (index, _) = OdfIndex::build(&vfs);
        ContentDb::load_as(&vfs, profile, &index).unwrap().0
    };
    let selected = "[modules]\nactive0=A2FOBreeders\n";
    let on = load(Profile::Fo4, selected);
    let unit = |name| on.unit(on.key(name).unwrap()).unwrap();
    assert!(on.has_breeder_producers && unit("mother").breeder_mother);
    assert_eq!(
        unit("mother").breeder.as_ref().unwrap().mother_radius,
        Fixed::from_int(600)
    );
    assert_eq!(unit("virgin").class.0, "shipyard");
    assert!(unit("virgin").breeder_default_flag("builder_ship"));
    assert!(unit("virgin").breeder_default_flag("show_movement_autonomy"));
    assert_eq!(unit("virgin").transport.transporter, Some(true));
    assert!(unit("virgin").breeder.as_ref().unwrap().producer);
    assert_eq!(unit("virgin").build.list[0].key, on.key("product").unwrap());
    assert_eq!(
        unit("base").breeder.as_ref().unwrap().consume_radius,
        Fixed::from_int(32)
    );
    assert_eq!(
        unit("virgin").breeder.as_ref().unwrap().consume_radius,
        Fixed::from_int(40)
    );
    assert_eq!(
        unit("product")
            .breeder
            .as_ref()
            .unwrap()
            .seed
            .as_ref()
            .unwrap()
            .key,
        on.key("seed").unwrap()
    );
    assert_eq!(
        unit("final")
            .breeder
            .as_ref()
            .unwrap()
            .produces
            .as_ref()
            .unwrap()
            .key,
        on.key("product").unwrap()
    );
    for off in [
        load(Profile::Fo4, "[modules]\n"),
        load(Profile::Sta1Classic, selected),
    ] {
        assert!(!off.has_breeder_producers);
        assert!(
            !off.key("mother")
                .and_then(|k| off.unit(k))
                .is_some_and(|d| d.breeder_mother)
        );
    }
    fs::write(
        odfs.join("mother.odf"),
        "classLabel = \"shipyard\"\nbreederMother = 1\nbreederRadius = 451\n",
    )
    .unwrap();
    assert_ne!(on.digest(), load(Profile::Fo4, selected).digest());
    fs::remove_dir_all(dir).unwrap();
}
