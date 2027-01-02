//! Special-weapon hotkeys of the input map (`special_hotkeys`), per profile. Invented names throughout.

use std::sync::Arc;

use sta_content::{Profile, WeaponDef};
use sta_sim::command::{CommandKind, Order, Target};
use sta_sim::{EntityId, Fixed, PlayerId};

use super::commands::specials::tests::mixed_feed_with;
use super::commands::palette_specials;
use super::model::TargetMode;
use super::special_hotkeys::{SpecialHotkey, special_controls, special_hotkey};
use super::HudFeed;
use crate::input::input_map::InputMap;

const ENEMY: EntityId = EntityId(10);
const OWN_UNSELECTED: EntityId = EntityId(11);

/// The mixed feed of `ships` (all selected, ids from 1) plus an enemy craft and an own craft that is not selected.
fn feed(profile: Profile, ships: &[&[(&str, Option<&str>, i64)]], adjust: &dyn Fn(&mut WeaponDef)) -> HudFeed {
    let mut feed = mixed_feed_with(profile, ships, adjust, &|_| {});
    let view = Arc::make_mut(&mut feed.view);
    for (id, owner) in [(ENEMY, PlayerId(2)), (OWN_UNSELECTED, PlayerId(1))] {
        let mut unit = view.units[0].clone();
        unit.id = id;
        unit.owner = owner;
        view.units.push(unit);
    }
    view.players = vec![sta_sim::view::PlayerView {
        id: PlayerId(1), team: sta_sim::TeamId(1), crew: None,
        resources: Vec::new(), officers: [Fixed::ZERO; 2], eliminated: false,
        relations: vec![(PlayerId(2), sta_sim::view::Relation::Enemy)],
    }];
    feed
}

/// An aimed special that may be aimed at enemy craft and at allied craft as `allied` says.
fn aimed(allied: bool) -> impl Fn(&mut WeaponDef) {
    move |w: &mut WeaponDef| {
        if w.odf.starts_with("hk_aimed") {
            w.a2_special.as_mut().unwrap().target = sta_content::A2Target::Entity;
            w.base.need_target = Some(true);
            w.range = Fixed::from_int(1000);
            w.base.targets.enemy_craft = Some(true);
            w.base.targets.allied_craft = Some(allied);
        }
    }
}

/// The (units, slot, target) of each special order of a press, without the word to the craft it leaves as they are;
/// panics on a pick.
fn orders(press: Option<SpecialHotkey>) -> Vec<(Vec<EntityId>, u8, Target)> {
    match press {
        None => Vec::new(),
        Some(SpecialHotkey::Orders(orders)) => orders.into_iter().filter_map(|(kind, _)| match kind {
            CommandKind::Order(Order::Special { units, slot, target }) => Some((units, slot, target)),
            CommandKind::Order(Order::SpecialPressed { .. }) => None,
            other => panic!("{other:?}"),
        }).collect(),
        Some(SpecialHotkey::Pick(mode)) => panic!("a pick of {mode:?}"),
    }
}

fn armada2() -> impl Iterator<Item = Profile> {
    Profile::ALL.into_iter().filter(|p| p.is_armada2())
}

#[test]
fn the_input_maps_prefixed_controls_name_the_weapons() {
    let (map, _) = InputMap::parse(
        "wc_hk_burst {\n+ keyboard Q\n}\nWC_HK_Aimed.odf {\n+ keyboard W\n}\nhk_wc_not {\n+ keyboard E\n}\nwc_ {\n+ keyboard R\n}\n",
    );
    let names: Vec<String> = special_controls(&map).into_iter().map(|(_, stem)| stem).collect();
    assert_eq!(names, ["hk_burst", "hk_aimed"], "case ignored; only the prefix counts; a bare prefix names nothing");
}

#[test]
fn a_hotkey_orders_the_selected_craft_that_carry_its_weapon_in_the_armada_two_family_only() {
    let ships: [&[(&str, Option<&str>, i64)]; 2] = [&[("hk_burst", None, 2)], &[("hk_other", None, 3)]];
    for profile in Profile::ALL {
        let f = feed(profile, &ships, &|_| {});
        let press = orders(special_hotkey(&f, "hk_burst", None, false));
        if profile.is_armada2() {
            assert_eq!(press, [(vec![EntityId(1)], 0, Target::None)], "{profile:?}");
            assert!(special_hotkey(&f, "hk_missing", None, false).is_none(), "{profile:?}: nobody carries it");
        } else {
            assert!(press.is_empty(), "{profile:?}: no special-weapon hotkeys");
        }
    }
}

#[test]
fn a_weapon_without_a_palette_button_still_fires_by_its_key() {
    let ships: [&[(&str, Option<&str>, i64)]; 1] = [&[("hk_hidden", None, 0)]];
    let hidden = |w: &mut WeaponDef| w.base.special = Some(false);
    for profile in armada2() {
        let f = feed(profile, &ships, &hidden);
        assert!(palette_specials(&f).is_empty(), "{profile:?}: no button");
        assert_eq!(orders(special_hotkey(&f, "hk_hidden", None, false)), [(vec![EntityId(1)], 0, Target::None)], "{profile:?}");
    }
}

#[test]
fn an_aimed_hotkey_over_a_selected_craft_fires_the_others_at_it() {
    let ships: [&[(&str, Option<&str>, i64)]; 2] = [&[("hk_aimed", None, 2)], &[("hk_aimed", None, 2)]];
    for profile in armada2() {
        let f = feed(profile, &ships, &aimed(true));
        assert_eq!(orders(special_hotkey(&f, "hk_aimed", Some(EntityId(2)), false)), [(vec![EntityId(1)], 0, Target::Entity(EntityId(2)))], "{profile:?}");
        assert_eq!(orders(special_hotkey(&f, "hk_aimed", Some(ENEMY), false)), [(vec![EntityId(1), EntityId(2)], 0, Target::Entity(ENEMY))], "{profile:?}");
    }
}

#[test]
fn an_aimed_hotkey_over_empty_space_or_the_first_selected_craft_starts_the_pick() {
    let ships: [&[(&str, Option<&str>, i64)]; 2] = [&[("hk_aimed", None, 2)], &[("hk_aimed", None, 2)]];
    for profile in armada2() {
        let f = feed(profile, &ships, &aimed(true));
        let key = palette_specials(&f).first().expect("a button").key;
        for hovered in [None, Some(EntityId(1))] {
            assert_eq!(special_hotkey(&f, "hk_aimed", hovered, false), Some(SpecialHotkey::Pick(TargetMode::Special(key))), "{profile:?} {hovered:?}");
        }
    }
}

#[test]
fn a_hovered_object_the_weapon_may_not_target_cancels_the_press() {
    let ships: [&[(&str, Option<&str>, i64)]; 1] = [&[("hk_aimed", None, 2)]];
    for profile in armada2() {
        let f = feed(profile, &ships, &aimed(false));
        assert!(special_hotkey(&f, "hk_aimed", Some(OWN_UNSELECTED), false).is_none(), "{profile:?}: allied craft refused");
        assert_eq!(orders(special_hotkey(&f, "hk_aimed", Some(ENEMY), false)), [(vec![EntityId(1)], 0, Target::Entity(ENEMY))], "{profile:?}");
    }
}

/// A hovered craft in disguise is asked by the side it shows.
#[test]
fn a_disguised_craft_is_refused_as_the_side_it_shows() {
    let ships: [&[(&str, Option<&str>, i64)]; 1] = [&[("hk_aimed", None, 2)]];
    for profile in armada2() {
        let mut f = feed(profile, &ships, &aimed(false));
        Arc::make_mut(&mut f.view).perceived_owners = vec![(ENEMY, PlayerId(1))];
        assert!(special_hotkey(&f, "hk_aimed", Some(ENEMY), false).is_none(), "{profile:?}");
    }
}

#[test]
fn an_unaimed_hotkey_acts_only_over_nothing_or_the_selection() {
    let ships: [&[(&str, Option<&str>, i64)]; 2] = [&[("hk_burst", None, 2)], &[("hk_burst", None, 2)]];
    for profile in armada2() {
        let f = feed(profile, &ships, &|_| {});
        assert!(special_hotkey(&f, "hk_burst", Some(ENEMY), false).is_none(), "{profile:?}: an object outside the selection");
        assert_eq!(orders(special_hotkey(&f, "hk_burst", None, false)), [(vec![EntityId(1), EntityId(2)], 0, Target::None)], "{profile:?}");
        // A hovered selected craft gives no order of its own.
        assert_eq!(orders(special_hotkey(&f, "hk_burst", Some(EntityId(2)), false)), [(vec![EntityId(1)], 0, Target::None)], "{profile:?}");
    }
}

#[test]
fn shift_switches_on_even_where_the_weapon_is_on() {
    let ships: [&[(&str, Option<&str>, i64)]; 2] = [&[("hk_toggle", None, 2)], &[("hk_toggle", None, 2)]];
    for profile in armada2() {
        let mut f = feed(profile, &ships, &|_| {});
        Arc::make_mut(&mut f.view).a1_specials.active = vec![(EntityId(2), 0)];
        assert_eq!(orders(special_hotkey(&f, "hk_toggle", None, false)), [(vec![EntityId(2)], 0, Target::None)], "{profile:?}: off where on");
        assert_eq!(orders(special_hotkey(&f, "hk_toggle", None, true)), [(vec![EntityId(1)], 0, Target::None)], "{profile:?}: Shift switches on");
    }
}

#[test]
fn an_aimed_hotkey_without_a_palette_button_starts_the_weapons_own_pick() {
    let ships: [&[(&str, Option<&str>, i64)]; 2] = [&[("hk_aimed", None, 2)], &[("hk_aimed", None, 2)]];
    let hidden = |w: &mut WeaponDef| {
        aimed(true)(w);
        w.base.special = Some(false);
    };
    for profile in armada2() {
        let f = feed(profile, &ships, &hidden);
        assert!(palette_specials(&f).is_empty(), "{profile:?}: no button");
        let Some(SpecialHotkey::Pick(mode @ TargetMode::WeaponPick(_))) = special_hotkey(&f, "hk_aimed", None, false) else {
            panic!("{profile:?}: the weapon's own pick");
        };
        assert_eq!(special_hotkey(&f, "hk_aimed", Some(EntityId(1)), false), Some(SpecialHotkey::Pick(mode)), "{profile:?}: over the first selected craft");
        // The pick's click at an enemy orders every selected carrier, each at its own copy.
        let (picked, _) = super::target_order(&f, mode, Some(ENEMY), None).expect("orders");
        let picked: Vec<_> = picked.into_iter().map(|order| match order {
            Order::Special { units, slot, target } => (units, slot, target),
            other => panic!("{other:?}"),
        }).collect();
        assert_eq!(picked, [(vec![EntityId(1), EntityId(2)], 0, Target::Entity(ENEMY))], "{profile:?}");
    }
}

/// The special's `hotkeyLabel` belongs to its button's tooltip in the Armada II family only.
#[test]
fn a_specials_button_names_its_hotkey_label() {
    use super::stock::tooltip_text::StockTip;
    let label = |w: &mut WeaponDef| {
        if w.odf.starts_with("hk_burst") {
            w.raw = Arc::new(sta_odf::resolve("hk_burst", &mut |_| Some("buttonSlot = 2\nhotkeyLabel = \"HK_KEY\"\n".to_owned())).unwrap());
        }
    };
    for profile in Profile::ALL {
        for (weapon, key) in [("hk_burst", Some("HK_KEY")), ("hk_bare", None)] {
            let f = feed(profile, &[&[(weapon, None, 2)]], &label);
            let tips: Vec<_> = palette_specials(&f).iter().map(|s| super::model::special_tip(&f, &super::model::Act::Special(s.key))).collect();
            let expected = profile.is_armada2().then(|| StockTip::Special { hotkey: key.map(str::to_owned), requirements: Vec::new(), cost: Vec::new() });
            assert_eq!(tips, [expected], "{profile:?} {weapon}");
        }
    }
}

/// A replacement weapon's button lists what the replacement needs, else what it costs, in Fleet Operations 4 and Roots.
#[test]
fn a_replacement_weapons_tooltip_lists_what_it_needs_there() {
    use super::stock::tooltip_text::StockTip;
    let replace = |w: &mut WeaponDef| {
        let odf = sta_odf::resolve("hk_burst", &mut |_| Some(
            "classLabel = \"replaceweapon\"\nrequiredDilithium = 12\nDilithiumCost = 5\nMetalCost = 30\nLatinumCost = -4\nrequiredCrew = 3\nCrewCost = 9\nrequiredOfficers = 2\n".to_owned(),
        )).unwrap();
        w.replace = sta_content::lifecycle::replace_def(&odf);
        assert!(w.replace.is_some());
    };
    for profile in armada2() {
        let f = feed(profile, &[&[("hk_burst", None, 2)]], &replace);
        let key = palette_specials(&f)[0].key;
        let Some(StockTip::Special { cost, .. }) = super::model::special_tip(&f, &super::model::Act::Special(key)) else { panic!("{profile:?}") };
        let listed: Vec<_> = cost.iter().map(|c| (c.key.as_ref(), c.amount)).collect();
        let expected = [("GUI_CP_DILITHIUM_RES", 12.0), ("GUI_CP_LATINUM_RES", -4.0), ("GUI_CP_METAL_RES", 30.0), ("GUI_CP_CREW_RES", 3.0), ("GUI_CP_OFFICER_RES", 2.0)];
        match profile {
            Profile::FleetOps4 | Profile::Fo4 => assert_eq!(listed, expected, "{profile:?}"),
            _ => assert!(listed.is_empty(), "{profile:?}"),
        }
    }
}

/// What the technology tree lacks for the weapon goes into the same tooltip.
#[test]
fn a_specials_tooltip_names_the_technology_it_lacks() {
    use super::stock::tooltip_text::StockTip;
    use sta_content::{TechTree, techtree::Unmet};
    for profile in armada2() {
        for (tree, lacks) in [("hk_burst 1 hk_lab\nhk_lab 0\n", vec![Unmet::Missing("hk_lab".into())]), ("hk_burst 0\n", Vec::new())] {
            let mut f = feed(profile, &[&[("hk_burst", None, 2)]], &|_| {});
            let old = f.content.take().unwrap();
            let mut db = sta_content::ContentDb::builder().profile(profile).features(old.features().clone());
            for weapon in old.weapons() { db = db.weapon(weapon.clone()); }
            for unit in old.units() { db = db.unit(unit.clone()); }
            f.content = Some(Arc::new(db.tech_tree(TechTree::parse("t.tt", tree).0).build().unwrap()));
            let key = palette_specials(&f)[0].key;
            let tip = super::model::special_tip(&f, &super::model::Act::Special(key));
            assert_eq!(tip, Some(StockTip::Special { hotkey: None, requirements: lacks, cost: Vec::new() }), "{profile:?}");
        }
    }
}

/// Two given specials that ask for the same palette place: when the first leaves its craft, the second takes
/// its place. An armed pick of the first ends, one of the second moves with its weapon. Before: both picks kept
/// the place, so the first one aimed the other weapon.
#[test]
fn an_armed_special_pick_stays_with_its_weapon_when_a_given_one_leaves() {
    let ships: [&[(&str, Option<&str>, i64)]; 2] =
        [&[("hk_aimed_a", Some("hk_shot_a"), 2), ("hk_aimed_b", Some("hk_shot_b"), 2)], &[("hk_own", None, 3)]];
    for profile in armada2() {
        let with = |given: &[&str]| {
            let mut f = feed(profile, &ships, &aimed(true));
            f.selected = vec![EntityId(2)];
            let db = f.content.clone().unwrap();
            Arc::make_mut(&mut f.view).a1_specials.assimilated = given.iter().map(|w| (EntityId(2), db.key(w).unwrap())).collect();
            f
        };
        let place = |f: &HudFeed, weapon: &str| {
            let key = f.content.as_ref().unwrap().key(weapon).unwrap();
            TargetMode::Special(palette_specials(f).iter().find(|s| s.weapon == key).unwrap().key)
        };
        let (both, later) = (with(&["hk_aimed_a", "hk_aimed_b"]), with(&["hk_aimed_b"]));
        let (first, second) = (place(&both, "hk_aimed_a"), place(&both, "hk_aimed_b"));
        assert_eq!(place(&later, "hk_aimed_b"), first, "{profile:?}: the second moves up");

        let mut state = super::HudState::default();
        state.aim(&both, first, false);
        state.hold_aimed_weapon(&both);
        assert_eq!(state.targeting, Some(first), "{profile:?}: both there");
        state.hold_aimed_weapon(&later);
        assert_eq!(state.targeting, None, "{profile:?}: its weapon is gone");

        state.aim(&both, second, false);
        state.hold_aimed_weapon(&later);
        assert_eq!(state.targeting, Some(first), "{profile:?}: moved with its weapon");
    }
}
