//! Authored A1 special key shapes, based on the installed A1 class/key audit.
use sta_content::{
    A1SpecialDef, A1SpecialKind as K, ContentDb, Fixed, Overrides, Profile, odf::load_with,
};
use sta_content::stock_special::{NaniteDrift, StockSpecial};

fn load(profile: Profile, launch: &str, ordnance: Option<&str>) -> ContentDb {
    let launch = format!("wpnName = \"Fixture\"\n{launch}");
    let files = [
        ("fixture.odf", launch.as_str()),
        ("shot.odf", ordnance.unwrap_or("")),
    ];
    load_with(
        profile,
        &Overrides::default(),
        &["fixture".into()],
        &mut |name, version| {
            files
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name) && version == 0)
                .map(|(_, text)| (*text).to_owned())
        },
    )
    .unwrap()
    .0
}

fn payload(db: &ContentDb) -> A1SpecialDef {
    db.weapon(db.key("fixture").unwrap())
        .unwrap()
        .a1_special
        .unwrap()
}

fn ticks(seconds: f64) -> u32 {
    sta_core::seconds_to_ticks(seconds) as u32
}

#[test]
fn shared_specials_load_with_armada_i_keys_and_optional_armada_ii_fields() {
    use sta_content::A2Effect;
    let launch = "classLabel = \"minelayer\"\nspecial = 1\nordName = \"shot\"\n";
    let ordnance = "classLabel = \"gravmine\"\nslowPercent = 37\ndetectRadius = 86\nlifeSpan = 4\n";
    let a1 = load(Profile::Sta1Classic, launch, Some(ordnance));
    let a2 = load(Profile::Sta2Classic, launch, Some(&format!("{ordnance}canAttackStations = 1\n")));
    let weapon = |db: &ContentDb| db.key("fixture").unwrap();
    let original = a1.weapon(weapon(&a1)).unwrap();
    let extended = a2.weapon(weapon(&a2)).unwrap();
    assert!(matches!(original.a2_special.unwrap().effect, A2Effect::Stock(StockSpecial::GravityMine { .. })));
    assert_eq!(original.a2_special, extended.a2_special);
    assert_eq!(original.base.can_attack_stations, None);
    assert_eq!(extended.base.can_attack_stations, Some(true));

    let launch = "classLabel = \"cannon\"\nspecial = 1\nneedTarget = 1\nordName = \"shot\"\n";
    let ordnance = "classLabel = \"nanitesordnance\"\nspecialValue = 11\nlifeSpan = 2\n";
    let a1 = load(Profile::Sta1Classic, launch, Some(ordnance));
    let a2 = load(Profile::Sta2Classic, launch, Some(&format!("{ordnance}AIeffectTime = 3\n")));
    let a1 = a1.weapon(weapon(&a1)).unwrap().a2_special.unwrap();
    let a2 = a2.weapon(weapon(&a2)).unwrap().a2_special.unwrap();
    assert_eq!(a1.duration, a2.duration);
    let drift = NaniteDrift::default();
    assert_eq!(a1.effect, A2Effect::Stock(StockSpecial::Nanites { ai_duration: u64::from(ticks(10.0)), drift }));
    assert_eq!(a2.effect, A2Effect::Stock(StockSpecial::Nanites { ai_duration: u64::from(ticks(3.0)), drift }));
}

#[test]
fn ordnance_classes_read_their_distinct_keys() {
    let cases = [
        ("minelayer", "antimine", "detectRadius = 250\n", K::Mines),
        (
            "minelayer",
            "chainpulsar",
            "chainRadius = 300\nmaxHits = 5\nchainDamageModifier = 20\n",
            K::ChainPulsar,
        ),
        (
            "areacannon",
            "warpcoreoverload",
            "specialValue = 25\n",
            K::EngineOverload,
        ),
        ("launcher", "manheimeffect", "effectTimer = 30\n", K::Gemini),
        (
            "areamissile",
            "shieldh",
            "specialValue = 15\n",
            K::ShieldDisruptor,
        ),
        (
            "cannon",
            "fedrepairteam",
            "shieldsReturned = 0.5\n",
            K::EngineeringTeam,
        ),
        (
            "cannon",
            "temporal",
            "lifeSpan = 45\nRadius = 400\n",
            K::Stasis,
        ),
    ];
    for (launch_class, ord_class, keys, kind) in cases {
        let launch = format!(
            "classLabel = \"{launch_class}\"\nordName = \"shot\"\nmaxTargets = 4\nhitCondition = 2\n"
        );
        let ord = format!("classLabel = \"{ord_class}\"\nspecialEnergyCost = 600\n{keys}");
        let db = load(Profile::Sta1Classic, &launch, Some(&ord));
        let s = payload(&db);
        assert_eq!(s.kind, kind);
        assert_eq!(
            db.weapon(db.key("fixture").unwrap()).unwrap().energy_cost,
            Fixed::from_int(600)
        );
        if kind == K::ChainPulsar {
            assert_eq!(
                (s.radius, s.limit, s.bonus_damage),
                (Fixed::from_int(300), 5, Fixed::from_int(20))
            );
        }
        if kind == K::Mines {
            assert_eq!(s.radius, Fixed::from_int(250));
        }
        if kind == K::EngineOverload {
            assert_eq!(
                (s.duration_ticks, s.limit, s.hit_condition),
                (ticks(25.0), 4, 2)
            );
        }
        if kind == K::Gemini {
            assert_eq!(s.duration_ticks, ticks(30.0));
        }
        if kind == K::ShieldDisruptor {
            assert_eq!(
                (s.duration_ticks, s.limit, s.hit_condition),
                (ticks(15.0), 4, 2)
            );
        }
        if kind == K::EngineeringTeam {
            assert_eq!(s.shields_returned, Fixed::from_f64(0.5));
        }
        if kind == K::Stasis {
            assert_eq!(
                (s.duration_ticks, s.radius),
                (ticks(45.0), Fixed::from_int(400))
            );
        }
    }
}

#[test]
fn launch_only_forms_and_energy_precedence() {
    let reflector = load(
        Profile::Sta1Classic,
        "classLabel = \"reflectweapon\"\nreflectMissile = 1\nreflectBeam = 1\nspecialEnergyCost = 60\n",
        None,
    );
    assert_eq!(payload(&reflector).kind, K::Reflector);
    assert!(payload(&reflector).reflect_missile && payload(&reflector).reflect_beam);
    let detect = load(
        Profile::Sta1Classic,
        "classLabel = \"detectcloak\"\ndetectClass = 3\ndetectTimer = 10\nspecialEnergyCost = 2\n",
        None,
    );
    assert_eq!(
        (
            payload(&detect).kind,
            payload(&detect).detect_class,
            payload(&detect).duration_ticks
        ),
        (K::DetectCloak, 3, 0),
        "detectTimer has no effect: not read"
    );
    let pd = load(
        Profile::Sta1Classic,
        "classLabel = \"PointDefenseLaser\"\nordName = \"shot\"\nspecialEnergyCost = 40\n",
        Some("classLabel = \"PDLBeam\"\n"),
    );
    assert_eq!(payload(&pd).kind, K::PointDefense);
    let temporal = load(
        Profile::Sta1Classic,
        "classLabel = \"cannon\"\nordName = \"shot\"\nspecialEnergyCost = 5000\n",
        Some("classLabel = \"temporal\"\nspecialEnergyCost = 100\nlifeSpan = 45\nRadius = 400\n"),
    );
    assert_eq!(
        temporal
            .weapon(temporal.key("fixture").unwrap())
            .unwrap()
            .energy_cost,
        Fixed::from_int(5000)
    );
}

#[test]
fn a1_provenance_gates_the_payload_and_digest() {
    let launch = "classLabel = \"reflectweapon\"\nreflectMissile = 1\n";
    let a1 = load(Profile::Sta1Classic, launch, None);
    let a2 = load(Profile::Sta2Classic, launch, None);
    assert_eq!(payload(&a1).kind, K::Reflector);
    assert!(
        a2.weapon(a2.key("fixture").unwrap())
            .unwrap()
            .a1_special
            .is_none()
    );
    let other = load(
        Profile::Sta1Classic,
        "classLabel = \"reflectweapon\"\nreflectMissile = 0\n",
        None,
    );
    assert_ne!(
        a1.digest().get("weapon:fixture"),
        other.digest().get("weapon:fixture")
    );
    let normal = load(Profile::Sta1Classic, "classLabel = \"cannon\"\n", None);
    assert!(
        normal
            .weapon(normal.key("fixture").unwrap())
            .unwrap()
            .a1_special
            .is_none()
    );
    assert!(
        !normal
            .digest()
            .get("weapon:fixture")
            .unwrap()
            .contains("a1_special")
    );
}

/// The nanite HUD scramble keys come from the ordnance, in every profile, with the class defaults
/// where absent; a fractional speed is cut to whole pixels.
#[test]
fn nanite_drift_keys_are_read_from_the_ordnance() {
    use sta_content::A2Effect;
    use sta_core::Fixed;
    let launch = "classLabel = \"cannon\"\nspecial = 1\nneedTarget = 1\nordName = \"shot\"\n";
    let ordnance = "classLabel = \"nanitesordnance\"\nspecialValue = 9\nmovementSpeed = 7.9\nminTime = 1.5\n\
        maxTime = 4\nstartReturnTime = 3.25\n";
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = load(profile, launch, Some(ordnance));
        let special = db.weapon(db.key("fixture").unwrap()).unwrap().a2_special.unwrap();
        let A2Effect::Stock(StockSpecial::Nanites { drift, .. }) = special.effect else { panic!("{profile:?}: {:?}", special.effect) };
        assert_eq!(drift, NaniteDrift {
            speed: 7,
            min_time: Fixed::from_f64(1.5),
            max_time: Fixed::from_int(4),
            return_time: Fixed::from_f64(3.25),
        }, "{profile:?}");
    }
}

#[test]
fn repair_team_restores_half_the_shields_when_the_key_is_absent() {
    let launch = "classLabel = \"cannon\"\nordName = \"shot\"\nspecial = 1\n";
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let absent = load(profile, launch, Some("classLabel = \"fedrepairteam\"\n"));
        assert_eq!(payload(&absent).shields_returned, Fixed::from_f64(0.5), "{profile:?}");
        let set = load(profile, launch, Some("classLabel = \"fedrepairteam\"\nshieldsReturned = 0.25\n"));
        assert_eq!(payload(&set).shields_returned, Fixed::from_f64(0.25), "{profile:?}");
    }
}
