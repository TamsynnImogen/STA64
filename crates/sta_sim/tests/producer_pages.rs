//! A producer page is a label. Synchronized orders must use a child class.
use std::sync::Arc;

use sta_content::{ContentDb, MapDef, MapObject, Profile};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::replay::{Recorder, Replay};
use sta_sim::setup::{Control, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

fn load(profile: Profile, page: &str) -> Arc<ContentDb> {
    let yard = format!("#include \"site.odf\"\n{page}\n");
    let files = [
        ("site", "classLabel = shipyard\nmaxHealth = 500\nbuildItem0 = menu\n"),
        ("yard", yard.as_str()),
        ("menu", "classLabel = craft\nunitName = Menu\n"),
        ("scout", "classLabel = craft\nmaxHealth = 100\nbuildTime = 1\ndilithiumCost = 25\n"),
        ("heavy", "classLabel = craft\nmaxHealth = 300\nbuildTime = 2\n"),
    ];
    let names = ["yard", "scout", "heavy", "menu"].map(str::to_owned);
    Arc::new(sta_content::odf::load_with(profile, &Default::default(), &names, &mut |path, layer| {
        files.iter().find(|(key, _)| layer == 0 && *key == path.trim_end_matches(".odf")).map(|(_, text)| text.to_string())
    }).unwrap().0)
}

const PAGE: &str = "buildItem0Refit56 = heavy\nBuildItem0Refit2 = \"fleet/SCOUT.ODF\"\nbuildItem0Refit57 = menu\nbuildItem1Refit0 = menu";

#[test]
fn children_are_sparse_ordered_and_contribute_to_the_effective_digest() {
    for profile in Profile::ALL {
        let db = load(profile, PAGE);
        let yard = db.unit(db.key("yard").unwrap()).unwrap();
        let products: Vec<_> = yard.build.list.iter().map(|r| r.odf.as_str()).collect();
        if profile.is_armada2() {
            assert_eq!(products, ["scout", "heavy"], "{profile:?}");
            assert_ne!(db.digest(), load(profile, "").digest());
            assert_eq!(db.digest(), load(profile, "buildItem0Refit2=scout\nbuildItem0Refit56=heavy").digest());
        } else {
            assert!(!yard.build.has_submenus);
            assert!(products.iter().all(|name| *name == "menu"), "{profile:?}");
            if profile == Profile::Native { assert_eq!(products, ["menu"]); }
        }
    }
}

#[test]
fn page_cannot_be_purchased_and_child_keeps_its_own_cost_on_replay() {
    let overflow = full_page(57) + "buildItem1Refit0 = heavy\nbuildItem1 = heavy\n";
    for (page, valid) in [(PAGE, true), ("buildItem0Refit1=missing", false), (overflow.as_str(), false)] {
        let db = load(Profile::Fo4, page);
        let mut map = MapDef::empty();
        map.objects.push(MapObject {
            odf: "yard".into(), owner: Some(0), pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), label: None, initial: None,
        });
        let owner = PlayerId(0);
        let setup = GameSetup {
            seed: 8, content: db.clone(), map: Arc::new(map),
            players: vec![PlayerSetup { id: owner, team: TeamId(0), race: String::new(), control: Control::Human }],
            options: Default::default(),
        };
        let mut game = Recorder::with_interval(&setup, 1);
        let builder = game.sim().view().units[0].id;
        game.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::Cargo(owner, 0, Fixed::from_int(100))) }]);
        let build = |seq, odf| Command { player: owner, seq, kind: CommandKind::Order(Order::Build {
            builder, what: db.key(odf).unwrap(), at: None,
        }) };
        let rejected = |events: &[SimEvent]| events.iter().any(|e| matches!(e, SimEvent::Rejected { .. }));
        assert!(rejected(&game.step(&[build(0, "menu")]).events));
        assert_eq!(game.sim().view().players[0].resources[0], Fixed::from_int(100));
        assert_eq!(rejected(&game.step(&[build(1, "scout")]).events), !valid);
        let mut copy = Sim::from_snapshot(&game.sim().snapshot(), Some(db.clone())).unwrap();
        for _ in 0..180 {
            assert_eq!(copy.step(&[]).view.digest, game.step(&[]).view.digest);
        }
        let view = game.sim().view();
        assert_eq!(view.units.iter().any(|u| u.def == db.key("scout").unwrap()), valid);
        assert_eq!(view.players[0].resources[0], Fixed::from_int(if valid { 75 } else { 100 }));
        let replay = Replay::decode(&game.finish().encode()).unwrap();
        assert_eq!(view.digest, replay.play(db).unwrap().digest());
    }
}

fn full_page(count: usize) -> String {
    (0..count).map(|i| format!("buildItem0Refit{i} = scout\n")).collect()
}

#[test]
fn duplicate_page_identity_keeps_only_the_first_resolved_page() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = load(profile, "buildItem0Refit5=scout\nbuildItem2=fleet/MENU.odf\nbuildItem2Refit9=heavy");
        let yard = db.unit(db.key("yard").unwrap()).unwrap();
        assert_eq!(yard.build.list.len(), 1, "{profile:?}");
        assert_eq!(yard.build.list[0].key, db.key("scout").unwrap());
    }
}

#[test]
fn expanded_limit_counts_resolved_targets_and_preserves_ordinary_siblings() {
    let products = |text: &str| {
        let db = load(Profile::Fo4, text);
        db.unit(db.key("yard").unwrap()).unwrap().build.list.iter()
            .map(|item| item.odf.clone()).collect::<Vec<_>>()
    };
    let mut text = full_page(56);
    text.push_str("buildItem0Refit56=absent\nbuildItem3=heavy\n");
    assert_eq!(products(&text).len(), 57);
    assert_eq!(products(&(full_page(57) + "buildItem3=heavy\n")), ["heavy"]);
    assert_eq!(products("buildItem1=absent\nbuildItem1Refit0=scout"), ["menu"]);
}

#[test]
fn testbed_inherited_page_collision_warns_and_cannot_add_products() {
    const YARD: &str = include_str!("../../../tools/testbed/fixtures/submenus/STA64Testbed_Pages/odf/tb_page_yard.odf");
    const DUPLICATE: &str = include_str!("../../../tools/testbed/fixtures/submenus/STA64Testbed_Pages/odf/tb_page_duplicate.odf");
    let names = ["tb_page_yard", "tb_page_label", "tb_page_duplicate", "tb_t_scout", "tb_t_destroyer", "tb_t_miner", "tb_t_cruiser"]
        .map(str::to_owned);
    let (db, warnings) = sta_content::odf::load_with(Profile::FleetOps4, &Default::default(), &names, &mut |path, layer| {
        if layer != 0 { return None; }
        Some(match path.trim_end_matches(".odf") {
            "tb_page_yard" => YARD,
            "tb_page_duplicate" => DUPLICATE,
            _ => "classLabel = craft\nmaxHealth = 100\n",
        }.to_owned())
    }).unwrap();
    assert!(warnings.iter().any(|w| w.file.contains("tb_page_duplicate") && w.message.contains("duplicate submenu parent")));
    for name in ["tb_page_yard", "tb_page_duplicate"] {
        let yard = db.unit(db.key(name).unwrap()).unwrap();
        let products: Vec<_> = yard.build.list.iter().map(|r| r.odf.as_str()).collect();
        assert_eq!(products, ["tb_t_scout", "tb_t_destroyer", "tb_t_miner"]);
    }
}
