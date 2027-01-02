use std::sync::Arc;

use sta_content::setup_sliders::{self, Slider};
use sta_content::{ContentDb, RaceDef, Races, Rules};
use sta_core::Fixed;
use sta_sim::Sim;

use super::*;
use crate::frontend::a1_start::Field;
use crate::frontend::screens::SetupDraft;

/// Content of `profile` with every match option to choose from, and one race whose two stocks differ.
fn data(profile: Profile) -> ScreenData {
    let (rules, warnings) = Rules::from_header(
        "int MP_OFFICER_LIST_SIZE = 2;\nOfficer MP_OFFICER_LIMIT[2] = { \"ol_normal\", 600, \"ol_small\", 300 };\nint MAX_DILITHIUM = 900;\n",
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut data = ScreenData::fake();
    data.content = Arc::new(ContentDb::builder().profile(profile).features(profile.features()).build().unwrap().with_rules(rules));
    data.races = Arc::new(Races::from_defs(vec![RaceDef {
        stem: "own".into(), name: "own".into(), display_key: None, slot: Some(0), interface: None, interface_sprites: None,
        interface_sprites_override_global: false, single_player_music: None, multiplayer_music: None, music_tracks: Vec::new(),
        standard_units: Vec::new(), minimal_units: Vec::new(), super_units: Vec::new(),
        stock: [100; 4], lots_stock: [200; 4], normal_crew: Some(10), lots_crew: Some(20),
    }]));
    data
}

/// The digest of the match the setup starts after `acts`.
fn started(data: &ScreenData, acts: &[Act]) -> u64 {
    let mut draft = SetupDraft::new(data);
    for &act in acts {
        assert!(change(act, data, &mut draft.options), "{act:?} is no match option");
    }
    let setup = draft.to_setup(data).expect("a setup that can start");
    Sim::from_setup_with_starts(&setup, &data.races).0.digest()
}

/// Every option a setup offers reaches the match: one click on it starts another game than the
/// default, by the simulation's own state. In a profile that does not offer it, it starts the same
/// one. The tech level is read when the match's content is built, so its test is there
/// (`a_mission_plays_the_maps_tree_and_a_match_the_tech_levels`); speed, fog and random placement
/// belong to the launch, not to `GameOptions`, and are tested with the setup screen.
#[test]
fn every_option_a_setup_offers_reaches_the_match() {
    let family = |p: Profile| p.is_armada2();
    let armada_one = |p: Profile| p == Profile::Sta1Classic;
    for profile in Profile::ALL {
        let data = data(profile);
        let slid = |slider| setup_sliders::range(profile, slider).map_or(100, |(_, _, step)| 100 + step);
        let built = sta_content::build_time::range(profile).map_or(100, |(_, _, step)| 100 + step);
        let table = [
            (Act::CycleResources, !armada_one(profile)),
            (Act::CycleOfficerLimit, !armada_one(profile)),
            (Act::ArmadaOneStart(Field::Dilithium), armada_one(profile)),
            (Act::ArmadaOneStart(Field::Crew), armada_one(profile)),
            (Act::ArmadaOneStart(Field::Officers), armada_one(profile)),
            (Act::ToggleDirectorsCut, armada_one(profile)),
            (Act::ToggleWarp, family(profile)),
            (Act::ToggleFerengi, family(profile)),
            (Act::ToggleAutoSpecials, family(profile)),
            (Act::CycleMapDepth, family(profile)),
            (Act::SetBuildTime(built), !armada_one(profile)),
            (Act::SetSlider(Slider::AiBuildTime, slid(Slider::AiBuildTime)), family(profile)),
            (Act::SetSlider(Slider::AiResourceCost, slid(Slider::AiResourceCost)), family(profile)),
            (Act::SetSlider(Slider::UnitCost, slid(Slider::UnitCost)), family(profile)),
        ];
        let default = started(&data, &[]);
        assert_eq!(started(&data, &[]), default, "the same setup starts the same game");
        for (act, offered) in table {
            assert_eq!(started(&data, &[act]) != default, offered, "{profile:?} {act:?}");
        }
    }
}

/// The two choices the digest of an empty match cannot tell apart from their neighbours: which
/// stock the third level gives, and the units of an Armada I start.
#[test]
fn the_third_level_and_the_armada_one_units_choose_the_start() {
    for profile in Profile::ALL {
        let data = data(profile);
        let mut options = defaults(&data);
        for act in [Act::CycleResources, Act::CycleResources, Act::ArmadaOneStart(Field::Units)] {
            assert!(change(act, &data, &mut options));
        }
        let mut draft = SetupDraft::new(&data);
        draft.options = options;
        let setup = draft.to_setup(&data).unwrap();
        let loadout = sta_sim::start::match_loadout(&setup, &data.races, &setup.players[0]);
        let want = match profile {
            // The family's third level is the team's maximum; Native's two levels are round to the first.
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => 900,
            Profile::Native => 100,
            Profile::Sta1Classic => data.content.rules().a1_start_choices.initial().stock.dilithium,
        };
        assert_eq!(loadout.stock[0], Fixed::from_int(want), "{profile:?}");
        let units = setup.options.armada_one_start.map(|start| start.units);
        let first = data.content.rules().a1_start_choices.initial().units;
        assert_eq!(units.is_some_and(|units| units != first), profile == Profile::Sta1Classic, "{profile:?}");
    }
}

#[test]
fn an_act_that_is_no_match_option_changes_nothing() {
    let data = data(Profile::Fo4);
    let mut options = defaults(&data);
    for act in [Act::CycleFog, Act::CycleMatchSpeed, Act::ToggleRandomPlacement, Act::Launch, Act::DefaultOptions] {
        assert!(!change(act, &data, &mut options), "{act:?}");
    }
    assert_eq!(options, defaults(&data));
}
