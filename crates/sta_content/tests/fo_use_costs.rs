//! Invented amounts. Compare the effective definition and the digest independently.
use sta_content::{A2Effect, ContentDb, Overrides, Profile};
use sta_core::Fixed;

fn load(profile: Profile, class: &str, costs: &str) -> ContentDb {
    let text =
        format!("wpnName=Sample\nclassLabel={class}\nspecial=1\nspecialEnergyCost=11\n{costs}");
    sta_content::odf::load_with(
        profile,
        &Overrides::default(),
        &["sample".into()],
        &mut |name, version| {
            (name.trim_end_matches(".odf") == "sample" && version == 0).then(|| text.clone())
        },
    )
    .unwrap()
    .0
}

#[test]
fn only_classes_with_cost_readers_charge_and_digest_the_authored_amounts() {
    let costs = "dilithiumCost=2\nlatinumCost=3\nmetalCost=5\nbiomatterCost=7\ncrewCost=13\n";
    for profile in Profile::ALL {
        for class in [
            "ramweapon",
            "cloakingdevicecontrol",
            "detectorweapon",
            "repairweapon",
            "sleeperagent",
            "agentsaboteur",
        ] {
            let db = load(profile, class, costs);
            let gun = db.weapon(db.key("sample").unwrap()).unwrap();
            let effect = gun.a2_special.map(|rule| rule.effect);
            if !profile.has_fo_hook() {
                assert!(!matches!(effect, Some(A2Effect::FleetOps(_))));
                continue;
            }
            let Some(A2Effect::FleetOps(rule)) = effect else {
                panic!("{profile:?} {class}")
            };
            let charges = !matches!(class, "ramweapon" | "cloakingdevicecontrol");
            assert_eq!(
                rule.cost,
                if charges {
                    [2, 3, 5, 7].map(Fixed::from_int)
                } else {
                    [Fixed::ZERO; 4]
                }
            );
            assert_eq!(
                rule.crew_cost,
                Fixed::from_int(if charges { 13 } else { 0 })
            );
            assert_eq!(gun.energy_cost, Fixed::from_int(11));
            let bare = load(profile, class, "");
            assert_eq!(
                db.digest().get("weapon:sample") != bare.digest().get("weapon:sample"),
                charges,
                "{profile:?} {class}"
            );
        }
    }
}
