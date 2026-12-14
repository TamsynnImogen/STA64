//! The cloak order's research gate: every cloaking device class needs its weapon researched.

use super::*;

/// The three device classes of the fixture with the content of [`content_in`], plus a tech tree
/// in which each device needs a research unit (`fx_lab`) of its owner.
fn gated(profile: sta_content::Profile) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let (units, weapons) = fixture::defs();
    let (stock_units, stock_weapons) = fixture::stock_defs();
    let tree = "fx_cloak_plain.odf 1 fx_lab.odf\nfx_cloak_phase.odf 1 fx_lab.odf\nfx_cloak_cool.odf 1 fx_lab.odf\n";
    let mut b = sta_content::ContentDb::builder()
        .profile(profile)
        .features(fake.features().clone())
        .tech_tree(sta_content::TechTree::parse("test", tree).0)
        .unit(lab());
    for w in fake.weapons().cloned().chain(weapons).chain(stock_weapons) {
        b = b.weapon(w);
    }
    for u in fake.units().cloned().chain(units).chain(stock_units) {
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

fn lab() -> sta_content::UnitDef {
    let mut u = sta_content::UnitDef::new("fx_lab", "craft");
    u.hull = Fixed::from_int(100);
    u
}

#[test]
fn a_cloak_order_waits_for_the_research_of_every_device_class_in_every_profile() {
    for profile in sta_content::Profile::ALL {
        for odf in ["fx_cloaker_plain", "fx_cloaker_phase", "fx_cloaker_cool"] {
            let db = gated(profile);
            let (mut sim, c, _, _) = scene_with(world_with(Arc::clone(&db)), odf, 2000);
            run(&mut sim, &[], 1);
            assert!(!sim.cloak_researched(&db, PlayerId(1), c, None), "{profile:?} {odf}");
            run(&mut sim, &[cloak(1, c, true)], 2);
            assert_eq!(sim.specials.cloak_state(c), None, "cloak order before research: {profile:?} {odf}");
            run(&mut sim, &[special(1, c, 0)], 2);
            assert_eq!(sim.specials.cloak_state(c), None, "special order before research: {profile:?} {odf}");

            sim.spawn_def(db.key("fx_lab").unwrap(), PlayerId(1), v(-300, 0), AHEAD).unwrap();
            run(&mut sim, &[], 1);
            assert!(sim.cloak_researched(&db, PlayerId(1), c, None), "{profile:?} {odf}");
            run(&mut sim, &[cloak(1, c, true)], 1);
            assert!(sim.specials.cloak_state(c).is_some(), "engages once researched: {profile:?} {odf}");
        }
    }
}
