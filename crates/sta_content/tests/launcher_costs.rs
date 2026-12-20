//! A2FO registers a single positive store cost after resolving inheritance.
//! Native can spend several stores together and must keep that distinction.
use sta_content::{ContentDb, Profile, Warning};
use sta_core::Fixed;

fn load(profile: Profile, child: &str) -> (ContentDb, Vec<Warning>) {
    sta_content::odf::load_with(profile, &Default::default(), &["gun".into()], &mut |name, version| {
        if version != 0 {
            return None;
        }
        match name.trim_end_matches(".odf") {
            "gun" => Some(format!("#include \"base.odf\"\nwpnName = \"Gun\"\nclassLabel = \"cannonimp\"\n{child}\n")),
            "base" => Some("photonTorpedoCost = 2\n".into()),
            _ => None,
        }
    }).unwrap()
}

fn costs(db: &ContentDb) -> [Fixed; 3] {
    db.weapon(db.key("gun").unwrap()).unwrap().ammunition_cost
}

#[test]
fn conflicting_costs_are_resolved_before_digesting_the_launcher() {
    for profile in Profile::ALL {
        let (empty, _) = load(profile, "photonTorpedoCost = 0");
        let (one, _) = load(profile, "shuttleCraftCost = 0");
        assert_eq!(costs(&one), [Fixed::from_int(2), Fixed::ZERO, Fixed::ZERO]);
        assert_ne!(one.digest(), empty.digest());
        let (switched, _) = load(profile, "photonTorpedoCost = 0\nquantumTorpedoCost = 1");
        assert_eq!(costs(&switched), [Fixed::ZERO, Fixed::ONE, Fixed::ZERO]);
        for third in [0, 3] {
            let (mixed, notes) = load(profile, &format!("quantumTorpedoCost = 1\nshuttleCraftCost = {third}"));
            if profile.is_armada2() {
                assert_eq!(costs(&mixed), [Fixed::ZERO; 3], "{profile:?}");
                assert_eq!(mixed.digest(), empty.digest());
                assert!(notes.iter().any(|n| n.file == "gun.odf" && n.message.contains("ammunition cost")));
            } else {
                assert_eq!(costs(&mixed), [Fixed::from_int(2), Fixed::ONE, Fixed::from_int(third)]);
                assert_ne!(mixed.digest(), empty.digest());
            }
        }
    }
}
