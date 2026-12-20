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
    for (page, valid) in [(PAGE, true), ("buildItem0Refit1=missing", false)] {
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
