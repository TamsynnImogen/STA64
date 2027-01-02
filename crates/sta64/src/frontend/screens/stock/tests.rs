//! Windowless tests of the stock screens: the layout of each screen in a window of
//! every shape and UI scale, the setup dropdowns and their `GameSetup`, and the
//! texts from the mounted `label.map` (install-gated).

use std::sync::Arc;

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::window::{PrimaryWindow, WindowResolution};
use sta_content::{RaceDef, Races};
use sta_sim::setup::{Control, GameSetup};

use super::layout::{self, Slot, region};
use super::*;
use crate::app::{AppState, configure_sets};
use crate::frontend::screens::{Act, ScreenRoot, ScreensConfig, ScreensPlugin, StartGame};
use crate::ui::options::OptionsPage;
use crate::ui::theme::{Dropdown, DropdownOption, Theme, kit_click};
use crate::shared::widgets::WidgetState;

/// What the screens sent out.
#[derive(Resource, Default)]
struct Seen {
    start: Vec<GameSetup>,
}

fn record(mut seen: ResMut<Seen>, mut a: MessageReader<StartGame>) {
    seen.start.extend(a.read().map(|m| m.0.clone()));
}

fn app_with(data: ScreenData, window: Option<(u32, u32)>, scale: f32) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin));
    configure_sets(&mut app);
    app.add_plugins((crate::ui::display::DisplayPlugin, crate::ui::graphics::GraphicsPlugin));
    app.add_plugins(crate::ui::profile::UiProfilePlugin);
    app.insert_resource(data)
        .insert_resource(UiScale(scale))
        .insert_resource(ScreensConfig { own_camera: false, fit_scale: false, start: Screen::Main, ..default() })
        .init_resource::<Seen>()
        .add_systems(Last, record)
        .add_plugins(ScreensPlugin);
    if let Some((w, h)) = window {
        app.world_mut().spawn((Window { resolution: WindowResolution::new(w, h), ..default() }, PrimaryWindow));
    }
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::FrontEnd);
    settle(&mut app);
    app
}

fn app() -> App {
    app_with(ScreenData::fake(), None, 1.0)
}

fn settle(app: &mut App) {
    for _ in 0..4 {
        app.update();
    }
}

fn go(app: &mut App, s: Screen) {
    app.world_mut().resource_mut::<NextState<Screen>>().set(s);
    settle(app);
}

fn race(name: &str, slot: i64) -> RaceDef {
    RaceDef {
        stem: name.into(), name: name.into(), display_key: None, slot: Some(slot), interface: None, interface_sprites: None, interface_sprites_override_global: false,
        single_player_music: None, multiplayer_music: None, music_tracks: Vec::new(),
        standard_units: Vec::new(), minimal_units: Vec::new(), super_units: Vec::new(), stock: [0; 4],
        lots_stock: [0; 4], normal_crew: None, lots_crew: None,
    }
}

fn four_races() -> ScreenData {
    let mut data = ScreenData::fake();
    data.races = Arc::new(Races::from_defs(vec![race("fed", 0), race("kli", 1), race("rom", 2), race("bor", 3)]));
    data
}

/// Slots out of order and a race that is not playable.
fn mixed_races() -> ScreenData {
    let mut data = ScreenData::fake();
    let mut observer = race("observer", 0);
    observer.slot = None;
    data.races = Arc::new(Races::from_defs(vec![race("rom", 2), observer, race("fed", 0), race("bor", 3), race("kli", 1)]));
    data
}

fn placed(app: &mut App) -> Vec<(Slot, Entity)> {
    app.world_mut().query::<(Entity, &Placed)>().iter(app.world()).map(|(e, p)| (p.0, e)).collect()
}

fn node_rect(app: &App, e: Entity) -> Rect {
    let n = app.world().get::<Node>(e).unwrap();
    let px = |v: Val| match v {
        Val::Px(p) => p,
        other => panic!("not px: {other:?}"),
    };
    Rect::new(px(n.left), px(n.top), px(n.left) + px(n.width), px(n.top) + px(n.height))
}

pub(super) fn dropdown_of(app: &mut App, row: usize, col: Col) -> Entity {
    app.world_mut().query::<(Entity, &SeatDrop)>().iter(app.world()).find(|(_, d)| d.row == row && d.col == col).map(|(e, _)| e).unwrap()
}

fn pick(app: &mut App, field: Entity, index: usize) {
    kit_click(app.world_mut(), field);
    settle(app);
    let row = app.world_mut().query::<(Entity, &DropdownOption)>().iter(app.world()).find(|(_, o)| o.0 == index).map(|(e, _)| e).unwrap();
    kit_click(app.world_mut(), row);
    settle(app);
}

fn act(app: &mut App, want: Act) -> Entity {
    app.world_mut().query::<(Entity, &Act)>().iter(app.world()).find(|(_, a)| **a == want).unwrap_or_else(|| panic!("no {want:?}")).0
}

fn press(app: &mut App, want: Act) {
    let e = act(app, want);
    crate::ui::theme::click(app.world_mut(), e);
    settle(app);
}

/// Windows: 21:9 (Cedric's 3440x1440), 16:9, 16:10 and 4:3, at the UI scales he uses.
const WINDOWS: [(&str, u32, u32); 4] = [("21:9", 3440, 1440), ("16:9", 1920, 1080), ("16:10", 1920, 1200), ("4:3", 1600, 1200)];
const SCALES: [f32; 3] = [1.0, 1.25, 1.333];

fn overlap(a: Rect, b: Rect) -> bool {
    a.min.x < b.max.x - 0.01 && b.min.x < a.max.x - 0.01 && a.min.y < b.max.y - 0.01 && b.min.y < a.max.y - 0.01
}

/// Each control of `screen` is in its stock region, inside the window, clear of the
/// others, and its widget fits the region, for every window shape and UI scale.
fn check_layout(screen: Screen, want: &[Slot]) {
    for (name, w, h) in WINDOWS {
        for scale in SCALES {
            let mut app = app_with(four_races(), Some((w, h)), scale);
            go(&mut app, screen);
            let ctx = format!("{screen:?} {name} x{scale}");
            let avail = Vec2::new(w as f32 / scale, h as f32 / scale);
            let b = layout::fit_box(avail);
            assert_eq!(app.world().resource::<StockBox>().0, b, "{ctx}: the box");
            assert!(b.x <= avail.x && b.y <= avail.y, "{ctx}: the box fits the window");
            let aspect = b.x / b.y;
            assert!((layout::MIN_ASPECT - 0.01..=layout::MAX_ASPECT + 0.01).contains(&aspect), "{ctx}: aspect {aspect}");
            let theme = app.world().resource::<Theme>().clone();
            let all = placed(&mut app);
            for slot in want {
                assert!(all.iter().any(|(s, _)| s == slot), "{ctx}: no {slot:?}");
            }
            let mut rects = Vec::new();
            for (slot, e) in &all {
                let r = node_rect(&app, *e);
                let want_r = if screen == Screen::Setup {
                    layout::setup_rect(*slot, b, app.world().resource::<SetupDraft>().seats.len())
                } else {
                    layout::placed_rect(*slot, b)
                };
                for (got, exp) in [(r.min.x, want_r.min.x), (r.min.y, want_r.min.y), (r.max.x, want_r.max.x), (r.max.y, want_r.max.y)] {
                    assert!((got - exp).abs() < 0.01, "{ctx}: {slot:?} {r:?} is not its region {want_r:?}");
                }
                assert!(r.min.x >= 0.0 && r.min.y >= 0.0 && r.max.x <= b.x + 0.01 && r.max.y <= b.y + 0.01, "{ctx}: {slot:?} leaves the box");
                // The widget inside fits the region (its fixed sizes against the region's).
                if let Some(kid) = app.world().get::<Children>(*e).and_then(|k| k.first().copied())
                    && let Some(n) = app.world().get::<Node>(kid)
                {
                    if let Val::Px(kh) = n.height {
                        assert!(kh <= r.height() + 0.5, "{ctx}: {slot:?} widget {kh}px high in a {}px region", r.height());
                    }
                    if let Val::Px(kw) = n.width {
                        assert!(kw <= r.width() + 0.5, "{ctx}: {slot:?} widget {kw}px wide in a {}px region", r.width());
                    }
                }
                rects.push((*slot, r));
            }
            for (i, (sa, ra)) in rects.iter().enumerate() {
                for (sb, rb) in &rects[i + 1..] {
                    assert!(!overlap(*ra, *rb), "{ctx}: {sa:?} overlaps {sb:?}");
                }
            }
            // The row pitch holds a dropdown at the theme's height.
            if screen == Screen::Setup {
                assert!(region(Slot::SeatSide(0)).px(b).height() + 0.01 >= theme.button_h, "{ctx}: rows are too tight");
                let preview = layout::placed_rect(Slot::Preview, b);
                assert!((preview.width() - preview.height()).abs() < 0.01, "{ctx}: map preview is stretched");
            }
        }
    }
}

#[test]
fn main_menu_layout_in_every_window_and_scale() {
    check_layout(
        Screen::Main,
        &[Slot::MainTitle, Slot::MainDivider, Slot::MainSinglePlayer, Slot::MainInstantAction, Slot::MainMultiplayer, Slot::MainMapEditor, Slot::MainMods, Slot::MainOptions, Slot::MainCredits, Slot::MainExit],
    );
}

#[test]
fn single_player_layout_in_every_window_and_scale() {
    check_layout(Screen::SinglePlayer, &[Slot::Card(0), Slot::Card(1), Slot::Card(2), Slot::Card(3), Slot::SpBack, Slot::SpLoad]);
}

#[test]
fn setup_layout_in_every_window_and_scale() {
    let mut want = vec![Slot::SetupTitle, Slot::HeadControl, Slot::HeadSide, Slot::HeadTeam, Slot::RandomColour, Slot::MapInfo, Slot::Preview, Slot::SelectMap, Slot::PreviewVisibility, Slot::StartMarkers, Slot::Resources, Slot::DefaultSettings, Slot::SaveSettings, Slot::LoadSettings, Slot::Fog, Slot::RandomPlacement, Slot::Advanced, Slot::SetupBack, Slot::Launch];
    // The fake map has two seats.
    for i in 0..2 {
        want.extend([Slot::SeatColour(i), Slot::SeatControl(i), Slot::SeatSide(i), Slot::SeatTeam(i)]);
    }
    check_layout(Screen::Setup, &want);
}

#[test]
fn setup_keeps_real_seat_rows_and_all_sixteen_colours_in_one_strip() {
    for count in [2, 3, 8] {
        let mut data = four_races();
        let mut map = data.maps[1].def.as_ref().clone();
        map.starts = (0..count).map(|i| {
            let mut start = map.starts[i % map.starts.len()].clone();
            start.slot = i as u8;
            start
        }).collect();
        data.maps = vec![crate::frontend::screens::data::MapEntry::new(map)];
        let palette = (1..=16).map(|i| format!("mpcolor{i:02} = {} 0.3 0.6", i as f32 / 16.0)).collect::<Vec<_>>().join("\n");
        data.colours = crate::shared::team_colours::TeamColours(crate::shared::team_colours::TeamColours::parse(&palette));
        let mut app = app_with(data, None, 1.0);
        go(&mut app, Screen::Setup);
        let all = placed(&mut app);
        assert_eq!(all.iter().filter(|(slot, _)| matches!(slot, Slot::SeatControl(_))).count(), count);
        assert_eq!(all.iter().filter(|(slot, _)| matches!(slot, Slot::Palette(_))).count(), 16);
        for i in 0..16 {
            let r = layout::setup_region(Slot::Palette(i), count).rect();
            assert!(r.min.x >= layout::setup_region(Slot::RandomColour, count).rect().max.x);
            assert!(r.max.x <= 454.0);
            assert!(r.min.y >= region(Slot::SeatControl(count - 1)).rect().max.y);
            assert_eq!(r.min.y, layout::setup_region(Slot::Palette(0), count).rect().min.y);
        }
    }
}

#[test]
fn setup_minimap_toggle_hides_the_image_child_but_keeps_its_frame() {
    let mut app = app_with(four_races(), None, 1.0);
    go(&mut app, Screen::Setup);
    assert!(placed(&mut app).iter().any(|(slot, _)| *slot == Slot::Preview));
    press(&mut app, Act::TogglePreview);
    assert!(!app.world().resource::<SetupDraft>().preview_visible);
    let mut q = app.world_mut().query_filtered::<&Visibility, With<crate::frontend::screens::preview::AuthoredPreview>>();
    assert_eq!(*q.single(app.world()).unwrap(), Visibility::Hidden);
    assert!(placed(&mut app).iter().any(|(slot, _)| *slot == Slot::Preview));
    press(&mut app, Act::CycleStartMarkers);
    assert_eq!(app.world().resource::<SetupDraft>().start_markers.label(), "Show Available");
}

#[test]
fn setup_colour_and_observer_controls_follow_the_local_seat() {
    let mut app = app_with(four_races(), None, 1.0);
    go(&mut app, Screen::Setup);
    let local = dropdown_of(&mut app, 0, Col::Team);
    let remote = dropdown_of(&mut app, 1, Col::Team);
    let teams = app.world().resource::<SetupDraft>().seats.len();
    assert_eq!(app.world().get::<Dropdown>(local).unwrap().options.last().map(String::as_str), Some("Observer"));
    assert_eq!(app.world().get::<Dropdown>(remote).unwrap().options.len(), teams);
    assert!(app.world_mut().query::<&Act>().iter(app.world()).any(|a| *a == Act::RandomTeamColour));
    assert!(placed(&mut app).iter().any(|(slot, _)| *slot == Slot::SeatColour(0)));
    press(&mut app, Act::PickTeamColour(1));
    assert_eq!(app.world().resource::<SetupDraft>().colour, Some(1));
    let team = dropdown_of(&mut app, 0, Col::Team);
    pick(&mut app, team, teams);
    assert!(app.world().resource::<SetupDraft>().observing);
    let team = dropdown_of(&mut app, 0, Col::Team);
    assert_eq!(app.world().get::<Dropdown>(team).unwrap().value(), Some("Observer"));
    assert!(app.world_mut().query::<&Act>().iter(app.world()).any(|a| matches!(a, Act::PickTeamColour(_) | Act::RandomTeamColour)));
    let data = app.world().resource::<ScreenData>().clone();
    let before = app.world().resource::<SetupDraft>().effective_colours(&data).owner_colour(sta_sim::PlayerId(0));
    press(&mut app, Act::RandomTeamColour);
    let draft = app.world().resource::<SetupDraft>();
    assert_ne!(draft.active_swatch(&data), Some(1));
    assert_ne!(draft.effective_colours(&data).owner_colour(sta_sim::PlayerId(0)), before);
    let team = dropdown_of(&mut app, 0, Col::Team);
    pick(&mut app, team, 0);
    assert!(!app.world().resource::<SetupDraft>().observing);
    assert_eq!(app.world().resource::<SetupDraft>().seats[0].control, SeatControl::Human);
}

#[test]
fn advanced_contains_only_modal_actions() {
    let mut app = app();
    go(&mut app, Screen::Advanced);
    let actions: Vec<_> = app.world_mut().query::<&Act>().iter(app.world()).copied().collect();
    assert!(actions.contains(&Act::CloseAdvanced(true)));
    assert!(actions.contains(&Act::CloseAdvanced(false)));
    assert!(actions.contains(&Act::DefaultOptions));
    assert!(!actions.iter().any(|a| matches!(a, Act::Launch | Act::PickMap | Act::PickTeamColour(_))));
    assert_eq!(app.world_mut().query::<&Dropdown>().iter(app.world()).count(), 0);
}

#[test]
fn options_layout_in_every_window_and_scale() {
    check_layout(Screen::Settings, &[Slot::OptionsTitle, Slot::OptionsBody, Slot::OptionsBack]);
}

#[test]
fn advanced_layout_in_every_window_and_scale() {
    check_layout(
        Screen::Advanced,
        &[
            Slot::AdvancedTitle,
            Slot::AdvancedResources,
            Slot::AdvancedTechLevel,
            Slot::AdvancedOfficers,
            Slot::AdvancedSpeed,
            Slot::AdvancedBuildTime,
            Slot::AdvancedDefault,
            Slot::AdvancedClose,
            Slot::AdvancedCancel,
        ],
    );
}

#[test]
fn observer_is_selected_in_remembered_team_row_and_advanced_options_reset() {
    let mut app = app_with(four_races(), None, 1.0);
    go(&mut app, Screen::Setup);
    assert!(region(Slot::SeatControl(layout::TABLE_ROWS - 1)).rect().max.y <= layout::setup_region(Slot::RandomColour, layout::TABLE_ROWS).rect().min.y);
    assert!(!app.world().resource::<SetupDraft>().observing);
    let team = dropdown_of(&mut app, 0, Col::Team);
    pick(&mut app, team, 2);
    assert!(app.world().resource::<SetupDraft>().observing);
    assert!(app.world().resource::<SetupDraft>().seats.iter().all(|seat| seat.control != SeatControl::Human));
    let field = dropdown_of(&mut app, 0, Col::Control);
    assert_eq!(app.world().get::<Dropdown>(field).unwrap().options.len(), SeatControl::choices(true).len());
    let idle = SeatControl::choices(true).iter().position(|control| *control == SeatControl::Idle).unwrap();
    pick(&mut app, field, idle);
    assert_eq!(app.world().resource::<SetupDraft>().seats[0].control, SeatControl::Idle);
    let team = dropdown_of(&mut app, 0, Col::Team);
    pick(&mut app, team, 0);
    assert_eq!(app.world().resource::<SetupDraft>().seats.iter().filter(|seat| seat.control == SeatControl::Human).count(), 1);

    press(&mut app, Act::Goto(Screen::Advanced));
    press(&mut app, Act::CycleResources);
    assert_eq!(app.world().resource::<SetupDraft>().options.starting_resources, sta_content::StartingResources::Lots);
    assert_eq!(app.world().resource::<SetupDraft>().speed, crate::clock::MatchSpeed::Normal);
    press(&mut app, Act::CycleMatchSpeed);
    assert_eq!(app.world().resource::<SetupDraft>().speed, crate::clock::MatchSpeed::Normal.next());
    press(&mut app, Act::DefaultOptions);
    assert_eq!(app.world().resource::<SetupDraft>().options, sta_sim::setup::GameOptions::default());
    assert_eq!(app.world().resource::<SetupDraft>().speed, crate::clock::MatchSpeed::Normal);
    press(&mut app, Act::CloseAdvanced(true));
    assert_eq!(*app.world().resource::<State<Screen>>().get(), Screen::Setup);
}

#[test]
fn advanced_officer_choice_uses_authored_rule_and_default_resets_it() {
    let mut data = four_races();
    let (rules, warnings) = sta_content::Rules::from_header(
        "int MP_OFFICER_LIST_SIZE = 2; Officer MP_OFFICER_LIMIT[2] = {\"ol_normal\", 600, \"ol_more\", 900};",
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    data.content = Arc::new(data.content.as_ref().clone().with_rules(rules));
    let mut app = app_with(data, None, 1.0);
    go(&mut app, Screen::Advanced);
    press(&mut app, Act::CycleOfficerLimit);
    assert_eq!(app.world().resource::<SetupDraft>().options.officer_limit, 1);
    press(&mut app, Act::DefaultOptions);
    assert_eq!(app.world().resource::<SetupDraft>().options.officer_limit, 0);
}

#[test]
fn both_advanced_layouts_cycle_cancel_and_commit_the_tech_level() {
    for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
        let mut app = app();
        app.world_mut().resource_mut::<ScreensConfig>().layout = layout;
        go(&mut app, Screen::Setup);
        press(&mut app, Act::Goto(Screen::Advanced));
        press(&mut app, Act::CycleTechLevel);
        assert_eq!(app.world().resource::<SetupDraft>().options.tech_level, 1);
        press(&mut app, Act::CloseAdvanced(false));
        assert_eq!(app.world().resource::<SetupDraft>().options.tech_level, 0);
        press(&mut app, Act::Goto(Screen::Advanced));
        press(&mut app, Act::CycleTechLevel);
        press(&mut app, Act::CloseAdvanced(true));
        assert_eq!(app.world().resource::<SetupDraft>().options.tech_level, 1);
    }
}

#[test]
fn evolution_tech_level_cycles_every_slot_in_both_layouts() {
    for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
        let mut data = four_races();
        data.content = Arc::new(sta_content::ContentDb::builder()
            .profile(sta_content::Profile::FleetOps4).build().unwrap());
        let mut app = app_with(data, None, 1.0);
        app.world_mut().resource_mut::<ScreensConfig>().layout = layout;
        go(&mut app, Screen::Setup);
        press(&mut app, Act::Goto(Screen::Advanced));
        for level in [1, 2, 3, 4, 5, 0, 1] {
            press(&mut app, Act::CycleTechLevel);
            assert_eq!(app.world().resource::<SetupDraft>().options.tech_level, level);
        }
        press(&mut app, Act::CloseAdvanced(true));
        press(&mut app, Act::Goto(Screen::Advanced));
        press(&mut app, Act::CycleTechLevel);
        press(&mut app, Act::CloseAdvanced(false));
        assert_eq!(app.world().resource::<SetupDraft>().options.tech_level, 1);
    }
}

#[test]
fn armada_one_modes_amounts_and_technology_survive_setup_cancel_and_launch() {
    use crate::frontend::a1_start::Field::*;
    use sta_content::StartingUnits;
    for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
        let mut data = four_races();
        data.content = Arc::new(sta_content::ContentDb::builder()
            .profile(sta_content::Profile::Sta1Classic).build().unwrap());
        let mut app = app_with(data.clone(), None, 1.0);
        app.world_mut().resource_mut::<ScreensConfig>().layout = layout;
        go(&mut app, Screen::Setup);
        let options = |a: &App| a.world().resource::<SetupDraft>().options.clone();
        let initial = options(&app);
        assert_eq!(initial.armada_one_start, Some(data.content.rules().a1_start_choices.initial()));
        assert!(!app.world_mut().query::<&Act>().iter(app.world()).any(|a| *a == Act::CycleResources));
        for field in [Dilithium, Crew, Crew, Officers, Units] {
            press(&mut app, Act::ArmadaOneStart(field));
        }
        let before = options(&app);
        assert_eq!(before.tech_level, 6);
        assert_eq!(before.armada_one_start.unwrap().units, StartingUnits::Super);
        let stock = sta_content::a1_start::Stock { dilithium: 4000, crew: 7500, officers: 150 };
        assert_eq!(before.armada_one_start.unwrap().stock, stock);
        press(&mut app, Act::Goto(Screen::Advanced));
        press(&mut app, Act::ArmadaOneStart(Units));
        assert_eq!(options(&app).armada_one_start.unwrap().units, StartingUnits::Map);
        assert_eq!(options(&app).tech_level, 6);
        assert!(!app.world_mut().query::<&Act>().iter(app.world()).any(|a| matches!(a, Act::ArmadaOneStart(Crew | Officers | Dilithium))));
        press(&mut app, Act::CloseAdvanced(false));
        assert_eq!(options(&app), before);
        press(&mut app, Act::CycleTechLevel);
        assert_eq!(options(&app).tech_level, 0);
        assert_eq!(options(&app).armada_one_start, before.armada_one_start);
        press(&mut app, Act::Goto(Screen::Advanced));
        press(&mut app, Act::ArmadaOneStart(Units));
        press(&mut app, Act::ArmadaOneStart(Units));
        press(&mut app, Act::CloseAdvanced(true));
        let setup = app.world().resource::<SetupDraft>().to_setup(&data).unwrap();
        assert_eq!(setup.options.armada_one_start, Some(sta_content::a1_start::Start { units: StartingUnits::Minimal, stock }));
        press(&mut app, Act::DefaultOptions);
        assert_eq!(options(&app), initial);
    }
}

#[test]
fn directors_cut_advanced_is_profile_gated_and_cancel_restores_the_choice() {
    for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
        let mut data = four_races();
        data.content = Arc::new(sta_content::ContentDb::builder()
            .profile(sta_content::Profile::Sta1Classic).build().unwrap());
        let mut app = app_with(data, None, 1.0);
        app.world_mut().resource_mut::<ScreensConfig>().layout = layout;
        go(&mut app, Screen::Setup);
        press(&mut app, Act::Goto(Screen::Advanced));
        press(&mut app, Act::ToggleDirectorsCut);
        assert!(app.world().resource::<SetupDraft>().options.directors_cut);
        press(&mut app, Act::CloseAdvanced(false));
        assert!(!app.world().resource::<SetupDraft>().options.directors_cut);
        press(&mut app, Act::Goto(Screen::Advanced));
        press(&mut app, Act::ToggleDirectorsCut);
        press(&mut app, Act::CloseAdvanced(true));
        assert!(app.world().resource::<SetupDraft>().options.directors_cut);
    }
    let mut app = app();
    go(&mut app, Screen::Advanced);
    assert!(!app.world_mut().query::<&Act>().iter(app.world()).any(|a| *a == Act::ToggleDirectorsCut));
}

/// The content of the stock Armada II profile, with or without the warp rule on.
fn warp_content(profile: sta_content::Profile, rule: Option<bool>) -> Arc<sta_content::ContentDb> {
    let db = sta_content::ContentDb::builder().profile(profile).build().unwrap();
    let rules = db.rules().clone().with_warp(rule);
    Arc::new(db.with_rules(rules))
}

#[test]
fn a_localised_setup_caption_fits_its_own_box_without_scaling_its_control() {
    let mut app = App::new();
    app.add_systems(Update, fit_captions);
    let panel = app.world_mut().spawn((Node::default(), CaptionBox::Plain)).id();
    let caption = app.world_mut().spawn((
        ChildOf(panel), Node::default(),
        crate::render::sprite_font::sprite_text("A long title", 17.0, Color::WHITE),
    )).id();
    app.world_mut().get_mut::<ComputedNode>(panel).unwrap().size = Vec2::new(160.0, 48.0);
    for (width, height, fit) in [(320.0, 30.0, 0.5), (150.0, 60.0, 0.8), (120.0, 40.0, 1.0)] {
        app.world_mut().get_mut::<ComputedNode>(caption).unwrap().size = Vec2::new(width, height);
        app.update();
        assert_eq!(app.world().get::<UiTransform>(caption).unwrap().scale, Vec2::splat(fit));
        assert_eq!(app.world().get::<UiTransform>(panel).unwrap().scale, Vec2::ONE);
    }
    app.world_mut().entity_mut(panel).insert(CaptionBox::ArmadaOneButton);
    app.world_mut().get_mut::<ComputedNode>(caption).unwrap().size = Vec2::new(160.0, 32.0);
    app.update();
    assert_eq!(app.world().get::<UiTransform>(caption).unwrap().scale, Vec2::splat(0.9));
    assert_eq!(app.world().get::<UiTransform>(panel).unwrap().scale, Vec2::ONE);
    app.world_mut().entity_mut(panel).insert(CaptionBox::LeadingIcon);
    app.world_mut().get_mut::<ComputedNode>(caption).unwrap().size = Vec2::new(120.0, 40.0);
    {
        let mut node = app.world_mut().get_mut::<ComputedNode>(panel).unwrap();
        node.size = Vec2::new(120.0, 40.0);
        node.inverse_scale_factor = 0.5;
    }
    app.update();
    let label = app.world().get::<UiTransform>(caption).unwrap();
    assert_eq!(label.scale, Vec2::splat(80.0 / 120.0));
    assert_eq!(label.translation.x, Val::Px(10.0));
    assert_eq!(app.world().get::<UiTransform>(panel).unwrap(), &UiTransform::IDENTITY);
}

#[test]
fn the_officer_visibility_switch_hides_only_the_hook_selector_and_keeps_the_limit() {
    use sta_content::Profile::*;
    use sta_assets::cfg_h::CfgH;
    for profile in [Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4, Native] {
        assert!(ScreenData::officer_control(profile, None));
        for value in [0, 1, 2] {
            let text = format!("int GAME_OPTIONS_OFFICERS = {value};\nint MP_OFFICER_LIST_SIZE = 2;\nOfficer MP_OFFICER_LIMIT[2] = {{ \"fx_low\", 20, \"fx_high\", 80 }};");
            let visible = ScreenData::officer_control(profile, Some(&CfgH::parse(&text)));
            assert_eq!(visible, value == 1 || matches!(profile, Sta1Classic | Sta2Classic | Native));
            let (rules, warnings) = sta_content::Rules::from_header(&text);
            assert!(warnings.is_empty(), "{warnings:?}");
            let mut data = four_races();
            data.show_officer_limit = visible;
            data.content = Arc::new(warp_content(profile, None).as_ref().clone().with_rules(rules));
            assert_eq!(data.content.rules().officer_limit(0), Some(20));
            assert_eq!(data.content.rules().officer_limit(1), Some(80));
            for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
                let mut app = app_with(data.clone(), None, 1.0);
                app.world_mut().resource_mut::<ScreensConfig>().layout = layout;
                go(&mut app, Screen::Advanced);
                let has_control = app.world_mut().query::<&Act>().iter(app.world()).any(|a| *a == Act::CycleOfficerLimit);
                let uses_table = profile != Sta1Classic && visible;
                assert_eq!(has_control, uses_table, "{profile:?} flag {value}");
                let independent = app.world_mut().query::<&Act>().iter(app.world())
                    .any(|a| *a == Act::ArmadaOneStart(crate::frontend::a1_start::Field::Officers));
                assert_eq!(independent, profile == Sta1Classic, "{profile:?} flag {value}");
                crate::frontend::match_options::change(Act::CycleOfficerLimit, &data, &mut app.world_mut().resource_mut::<SetupDraft>().options);
                assert_eq!(app.world().resource::<SetupDraft>().options.officer_limit, u32::from(uses_table));
            }
        }
    }
}

#[test]
fn build_time_steps_are_bounded_and_survive_the_advanced_dialog_and_launch() {
    use sta_content::Profile::*;
    for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
        for profile in [Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4, Native] {
            let mut data = four_races();
            data.content = warp_content(profile, None);
            let mut app = app_with(data.clone(), None, 1.0);
            app.world_mut().resource_mut::<ScreensConfig>().layout = layout;
            go(&mut app, Screen::Setup);
            press(&mut app, Act::Goto(Screen::Advanced));
            let choices = |app: &mut App| {
                let mut values: Vec<_> = app.world_mut().query::<&Act>().iter(app.world())
                    .filter_map(|a| if let Act::SetBuildTime(n) = a { Some(*n) } else { None })
                    .collect();
                values.sort_unstable();
                values
            };
            let percent = |app: &App| app.world().resource::<SetupDraft>().options.build_time_percent;
            if profile == Sta1Classic {
                assert!(choices(&mut app).is_empty());
                continue;
            }
            assert_eq!(choices(&mut app), [95, 105]);
            press(&mut app, Act::SetBuildTime(95));
            assert_eq!(percent(&app), 95);
            press(&mut app, Act::CloseAdvanced(false));
            assert_eq!(percent(&app), 100);
            press(&mut app, Act::Goto(Screen::Advanced));
            let high = if matches!(profile, Sta2Classic | Native) { 295 } else { 200 };
            for (limit, available) in [(5, 10), (high, high - 5)] {
                app.world_mut().resource_mut::<SetupDraft>().options.build_time_percent = limit;
                settle(&mut app);
                assert_eq!(choices(&mut app), [available]);
            }
            press(&mut app, Act::DefaultOptions);
            assert_eq!(percent(&app), 100);
            press(&mut app, Act::SetBuildTime(105));
            press(&mut app, Act::CloseAdvanced(true));
            let setup = app.world().resource::<SetupDraft>().to_setup(&data).unwrap();
            assert_eq!(setup.options.build_time_counted(&setup.content), 105);
        }
    }
}

/// The cost and computer-player sliders show in the Armada II family only, step within each
/// profile's range, survive the advanced dialog's OK (not its Cancel), go back to their defaults with
/// Default, and the chosen unit cost modifier reaches the match.
#[test]
fn cost_and_computer_sliders_step_within_the_profile_and_reach_the_match() {
    use sta_content::Profile::*;
    use sta_content::setup_sliders::{self, Slider};
    for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
        for profile in [Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4, Native] {
            let mut data = four_races();
            data.content = warp_content(profile, None);
            let mut app = app_with(data.clone(), None, 1.0);
            app.world_mut().resource_mut::<ScreensConfig>().layout = layout;
            go(&mut app, Screen::Setup);
            press(&mut app, Act::Goto(Screen::Advanced));
            let choices = |app: &mut App, slider: Slider| {
                let mut values: Vec<_> = app.world_mut().query::<&Act>().iter(app.world())
                    .filter_map(|a| if let Act::SetSlider(s, n) = a && *s == slider { Some(*n) } else { None })
                    .collect();
                values.sort_unstable();
                values
            };
            let options = |app: &App| app.world().resource::<SetupDraft>().options.clone();
            for slider in Slider::ALL {
                let Some((low, high, step)) = setup_sliders::range(profile, slider) else {
                    assert!(choices(&mut app, slider).is_empty(), "{profile:?} {slider:?} {layout:?}");
                    continue;
                };
                assert_eq!(choices(&mut app, slider), [100 - step, 100 + step], "{profile:?} {slider:?} {layout:?}");
                for (limit, available) in [(low, low + step), (high, high - step)] {
                    app.world_mut().resource_mut::<SetupDraft>().options.set_slider(&data.content, slider, limit);
                    settle(&mut app);
                    assert_eq!(choices(&mut app, slider), [available], "{profile:?} {slider:?} {layout:?}");
                }
            }
            if !profile.is_armada2() {
                continue;
            }
            press(&mut app, Act::DefaultOptions);
            assert_eq!(options(&app).unit_cost_percent, 100);
            let (_, _, step) = setup_sliders::range(profile, Slider::UnitCost).unwrap();
            press(&mut app, Act::SetSlider(Slider::UnitCost, 100 + step));
            press(&mut app, Act::CloseAdvanced(false));
            assert_eq!(options(&app).unit_cost_percent, 100, "Cancel restores the slider");
            press(&mut app, Act::Goto(Screen::Advanced));
            press(&mut app, Act::SetSlider(Slider::UnitCost, 100 + step));
            press(&mut app, Act::CloseAdvanced(true));
            let setup = app.world().resource::<SetupDraft>().to_setup(&data).unwrap();
            assert_eq!(setup.options.slider_counted(&setup.content, Slider::UnitCost), 100 + step);
            let sim = sta_sim::Sim::from_setup(&setup);
            let factor = setup_sliders::factor(profile, Slider::UnitCost, 100 + step);
            let want = sta_core::Fixed::from_int((1000.0 * f64::from(factor)).trunc() as i32);
            assert_eq!(sta_sim::WorldSource::view(&sim).build_cost(setup.players[0].id, &[sta_core::Fixed::from_int(1000)]), [want], "{profile:?} {layout:?}");
        }
    }
}

#[test]
fn the_hook_switch_controls_visibility_and_the_selected_value_reaches_the_match() {
    use sta_assets::cfg_h::CfgH;
    use sta_content::Profile::*;

    for profile in [Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4, Native] {
        for value in [None, Some(0), Some(1), Some(2)] {
            let cfg = value.map(|v| CfgH::parse(&format!("int GAME_OPTIONS_WARP = {v};\n")));
            let mut data = four_races();
            data.content = warp_content(profile, None);
            data.show_warp = ScreenData::warp_control(profile, cfg.as_ref());
            let visible = profile == Sta2Classic ||
                (matches!(profile, Fo3 | FleetOps4 | Fo4) && matches!(value, None | Some(1)));
            assert_eq!(data.warp_offered(), visible, "{profile:?} {value:?}");
            assert!(data.content.rules().warp_enabled());
            for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
                let mut app = app_with(data.clone(), None, 1.0);
                app.world_mut().resource_mut::<ScreensConfig>().layout = layout;
                go(&mut app, Screen::Setup);
                press(&mut app, Act::Goto(Screen::Advanced));
                let count = app.world_mut().query::<&Act>().iter(app.world()).filter(|a| **a == Act::ToggleWarp).count();
                assert_eq!(count, usize::from(visible), "{profile:?} {value:?}");
                if visible {
                    press(&mut app, Act::ToggleWarp);
                    press(&mut app, Act::CloseAdvanced(false));
                    assert!(app.world().resource::<SetupDraft>().options.allow_warp);
                    press(&mut app, Act::Goto(Screen::Advanced));
                    press(&mut app, Act::ToggleWarp);
                }
                press(&mut app, Act::CloseAdvanced(true));
                let start = app.world().resource::<SetupDraft>().to_setup(&data).expect("skirmish");
                assert_eq!(start.options.allow_warp, !visible);
                assert_eq!(sta_sim::Sim::from_setup_with_warnings(&start).0.match_warp_off(), visible);
            }
        }
    }
}

/// `cfgSINGLE_PLAYER_ENABLED = 0` leaves Single Player out of the main menu in the Fleet Operations profiles, with no
/// button or focus stop left behind; the other buttons stay where they are.
#[test]
fn the_hook_switch_leaves_single_player_out_of_the_main_menu() {
    use sta_assets::cfg_h::CfgH;
    use sta_content::Profile::*;

    for profile in [Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4, Native] {
        for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
            // How many Single Player buttons the front page has, and where that slot and the next one stand.
            let shown = |value: Option<i32>| {
                let cfg = value.map(|v| CfgH::parse(&format!("int cfgSINGLE_PLAYER_ENABLED = {v};\n")));
                let mut data = four_races();
                data.content = warp_content(profile, None);
                data.single_player = ScreenData::single_player_control(profile, cfg.as_ref());
                let mut app = app_with(data, None, 1.0);
                app.world_mut().resource_mut::<ScreensConfig>().layout = layout;
                go(&mut app, Screen::Main);
                let world = app.world_mut();
                let single = world.query::<&Act>().iter(world).filter(|a| **a == Act::Goto(Screen::SinglePlayer)).count();
                let slots: Vec<_> = placed(&mut app).into_iter()
                    .filter(|(s, _)| matches!(s, Slot::MainSinglePlayer | Slot::MainInstantAction))
                    .map(|(s, e)| (s, node_rect(&app, e)))
                    .collect();
                (single, slots)
            };
            let (on, slots_on) = shown(Some(1));
            assert!(on > 0, "{profile:?} {layout:?}");
            assert_eq!(shown(None), (on, slots_on.clone()), "{profile:?} {layout:?} absent");
            let (off, slots_off) = shown(Some(0));
            if matches!(profile, Fo3 | FleetOps4 | Fo4) {
                assert_eq!(off, 0, "{profile:?} {layout:?}");
                let kept: Vec<_> = slots_on.into_iter().filter(|(s, _)| *s != Slot::MainSinglePlayer).collect();
                assert_eq!(slots_off, kept, "{profile:?} {layout:?} keeps the other places");
            } else {
                assert_eq!((off, slots_off), (on, slots_on), "{profile:?} {layout:?} ignores the entry");
            }
        }
    }
}

/// Steps the map depth as the drawn control does: the button, or the slider one step to the right and
/// from its right end to its left.
fn next_depth(app: &mut App) {
    let slider = app.world_mut().query_filtered::<Entity, With<super::MapDepthSlider>>().iter(app.world()).next();
    let Some(slider) = slider else { return press(app, Act::CycleMapDepth) };
    let mut slider = app.world_mut().get_mut::<crate::ui::theme::Slider>(slider).unwrap();
    slider.value = if slider.value >= slider.max { slider.min } else { slider.value + 1.0 };
    settle(app);
}

/// The map depth control follows the hook's `GAME_OPTIONS_MAP_DEPTH` entry in the Fleet Operations profiles (only 1,
/// or the entry absent, shows it), is always there in stock Armada II, never in Armada I or the native profile,
/// and the chosen depth reaches the match; a hidden control cycles nothing.
#[test]
fn the_hook_switch_controls_the_map_depth_choice_and_the_selected_depth_reaches_the_match() {
    use sta_assets::cfg_h::CfgH;
    use sta_content::{MapDepth, Profile::*};

    for profile in [Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4, Native] {
        for value in [None, Some(0), Some(1), Some(2)] {
            let cfg = value.map(|v| CfgH::parse(&format!("int GAME_OPTIONS_MAP_DEPTH = {v};\n")));
            let mut data = four_races();
            data.content = warp_content(profile, None);
            data.show_map_depth = ScreenData::map_depth_control(profile, cfg.as_ref());
            let visible = profile == Sta2Classic || (matches!(profile, Fo3 | FleetOps4 | Fo4) && matches!(value, None | Some(1)));
            assert_eq!(data.map_depth_offered(), visible, "{profile:?} {value:?}");
            for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
                let mut app = app_with(data.clone(), None, 1.0);
                app.world_mut().resource_mut::<ScreensConfig>().layout = layout;
                go(&mut app, Screen::Setup);
                press(&mut app, Act::Goto(Screen::Advanced));
                let slider = app.world_mut().query_filtered::<Entity, With<super::MapDepthSlider>>().iter(app.world()).count();
                assert_eq!(slider, usize::from(profile == Sta2Classic && layout == ScreenLayout::Stock), "{profile:?} {layout:?}");
                let count = slider + app.world_mut().query::<&Act>().iter(app.world()).filter(|a| **a == Act::CycleMapDepth).count();
                assert_eq!(count, usize::from(visible), "{profile:?} {value:?} {layout:?}");
                let depth = |app: &App| app.world().resource::<SetupDraft>().options.map_depth;
                if visible {
                    next_depth(&mut app);
                    assert_eq!(depth(&app), MapDepth::Deep);
                    press(&mut app, Act::CloseAdvanced(false));
                    assert_eq!(depth(&app), MapDepth::Normal, "cancel restores the depth");
                    press(&mut app, Act::Goto(Screen::Advanced));
                    next_depth(&mut app);
                    next_depth(&mut app);
                    assert_eq!(depth(&app), MapDepth::Skinny, "deep wraps to skinny");
                    press(&mut app, Act::DefaultOptions);
                    assert_eq!(depth(&app), MapDepth::Normal, "default restores normal");
                    next_depth(&mut app);
                    next_depth(&mut app);
                } else {
                    crate::frontend::match_options::change(Act::CycleMapDepth, &data, &mut app.world_mut().resource_mut::<SetupDraft>().options);
                    assert_eq!(depth(&app), MapDepth::Normal, "a hidden control cycles nothing");
                }
                press(&mut app, Act::CloseAdvanced(true));
                let start = app.world().resource::<SetupDraft>().to_setup(&data).expect("skirmish");
                let want = if visible { MapDepth::Skinny } else { MapDepth::Normal };
                if visible {
                    assert_eq!(start.options.map_depth, want, "{profile:?} {value:?}");
                }
                assert_eq!(sta_sim::Sim::from_setup_with_warnings(&start).0.map_depth(), want, "{profile:?} {value:?}");
            }
        }
    }
}

/// Dragging stock Armada II's depth slider changes nothing until it is let go, and then lands on the
/// nearest of the three steps.
#[test]
fn the_depth_slider_takes_the_nearest_step_when_it_is_let_go() {
    let mut data = four_races();
    data.content = warp_content(sta_content::Profile::Sta2Classic, None);
    let mut app = app_with(data, None, 1.0);
    go(&mut app, Screen::Setup);
    press(&mut app, Act::Goto(Screen::Advanced));
    let depth = |app: &App| app.world().resource::<SetupDraft>().options.map_depth;
    let find = |app: &mut App| app.world_mut().query_filtered::<Entity, With<super::MapDepthSlider>>().single(app.world()).unwrap();
    let slider = find(&mut app);
    app.world_mut().entity_mut(slider).insert(WidgetState::Pressed);
    app.world_mut().get_mut::<crate::ui::theme::Slider>(slider).unwrap().value = 0.4;
    settle(&mut app);
    assert_eq!(depth(&app), sta_content::MapDepth::Normal, "still held");
    assert_eq!(find(&mut app), slider, "the drag is not interrupted by a redraw");
    app.world_mut().entity_mut(slider).insert(WidgetState::Normal);
    settle(&mut app);
    assert_eq!(depth(&app), sta_content::MapDepth::Skinny);
    let slider = find(&mut app);
    assert_eq!(app.world().get::<crate::ui::theme::Slider>(slider).unwrap().value, 0.0, "drawn at the step");
    // Let go beside the step it is on: the thumb goes back to it.
    app.world_mut().get_mut::<crate::ui::theme::Slider>(slider).unwrap().value = 0.2;
    settle(&mut app);
    let slider = find(&mut app);
    assert_eq!((depth(&app), app.world().get::<crate::ui::theme::Slider>(slider).unwrap().value), (sta_content::MapDepth::Skinny, 0.0));
}

/// Ferengi and automatic special weapons are two buttons of the Armada II family's dialog, on by
/// default; Cancel and Default follow the draft, and a choice reaches the match.
#[test]
fn the_match_switches_show_in_the_armada_ii_family_and_reach_the_match() {
    for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
        for profile in sta_content::Profile::ALL {
            let mut data = four_races();
            data.content = warp_content(profile, None);
            let mut app = app_with(data.clone(), None, 1.0);
            app.world_mut().resource_mut::<ScreensConfig>().layout = layout;
            go(&mut app, Screen::Setup);
            press(&mut app, Act::Goto(Screen::Advanced));
            let offered = profile.is_armada2();
            for act in [Act::ToggleFerengi, Act::ToggleAutoSpecials] {
                let shown = app.world_mut().query::<&Act>().iter(app.world()).any(|a| *a == act);
                assert_eq!(shown, offered, "{profile:?} {layout:?} {act:?}");
            }
            if !offered {
                continue;
            }
            let switches = |app: &App| {
                let options = &app.world().resource::<SetupDraft>().options;
                (options.ferengi, options.auto_special_weapons)
            };
            press(&mut app, Act::ToggleFerengi);
            assert_eq!(switches(&app), (false, true));
            press(&mut app, Act::CloseAdvanced(false));
            assert_eq!(switches(&app), (true, true), "Cancel");
            press(&mut app, Act::Goto(Screen::Advanced));
            press(&mut app, Act::ToggleAutoSpecials);
            press(&mut app, Act::DefaultOptions);
            assert_eq!(switches(&app), (true, true), "Default");
            press(&mut app, Act::ToggleFerengi);
            press(&mut app, Act::ToggleAutoSpecials);
            press(&mut app, Act::CloseAdvanced(true));
            let start = app.world().resource::<SetupDraft>().to_setup(&data).expect("skirmish");
            let off = sta_sim::Sim::from_setup(&start).match_switches();
            assert!(off.ferengi_off && off.auto_specials_off, "{profile:?} {layout:?}");
        }
    }
}

#[test]
fn warp_allowed_is_offered_only_where_the_content_has_it_and_cancel_and_default_follow_the_draft() {
    for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
        let mut data = four_races();
        data.content = warp_content(sta_content::Profile::Sta2Classic, None);
        let mut app = app_with(data, None, 1.0);
        app.world_mut().resource_mut::<ScreensConfig>().layout = layout;
        go(&mut app, Screen::Setup);
        press(&mut app, Act::Goto(Screen::Advanced));
        assert!(app.world().resource::<SetupDraft>().options.allow_warp, "on by default");
        press(&mut app, Act::ToggleWarp);
        assert!(!app.world().resource::<SetupDraft>().options.allow_warp);
        press(&mut app, Act::CloseAdvanced(false));
        assert!(app.world().resource::<SetupDraft>().options.allow_warp, "cancel restores the choice");
        press(&mut app, Act::Goto(Screen::Advanced));
        press(&mut app, Act::ToggleWarp);
        press(&mut app, Act::CloseAdvanced(true));
        assert!(!app.world().resource::<SetupDraft>().options.allow_warp, "OK keeps it");
        press(&mut app, Act::Goto(Screen::Advanced));
        press(&mut app, Act::DefaultOptions);
        assert!(app.world().resource::<SetupDraft>().options.allow_warp, "Default is on");
    }
    // Not offered: another profile, the content rule off, a game without content.
    for (what, content) in [
        ("armada one", warp_content(sta_content::Profile::Sta1Classic, None)),
        ("rule off", warp_content(sta_content::Profile::Sta2Classic, Some(false))),
        ("no content", four_races().content),
    ] {
        for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
            let mut data = four_races();
            data.content = content.clone();
            let mut app = app_with(data, None, 1.0);
            app.world_mut().resource_mut::<ScreensConfig>().layout = layout;
            go(&mut app, Screen::Advanced);
            assert!(!app.world_mut().query::<&Act>().iter(app.world()).any(|a| *a == Act::ToggleWarp), "{what}");
        }
    }
}

#[test]
fn warp_allowed_reads_its_captions_through_the_two_label_keys_and_falls_back_to_its_own_wording() {
    let text_on_screen = |app: &mut App, want: &str| {
        let want = want.to_lowercase();
        app.world_mut().query::<&crate::render::sprite_font::SpriteText>().iter(app.world()).any(|t| t.text.to_lowercase() == want)
    };
    let mut data = four_races();
    data.content = warp_content(sta_content::Profile::Sta2Classic, None);
    // label data authored here, with invented texts
    let authored = crate::shared::i18n::Strings::from_pairs("english", &[]).with_labels("+ warp_enabled {Alpha text}\n+ warp_disabled {Beta text}\n");
    let mut app = app_with(data.clone(), None, 1.0);
    app.insert_resource(authored);
    go(&mut app, Screen::Advanced);
    assert!(text_on_screen(&mut app, "Alpha text"));
    press(&mut app, Act::ToggleWarp);
    assert!(text_on_screen(&mut app, "Beta text") && !text_on_screen(&mut app, "Alpha text"));
    // label data without the keys: STA64's own wording
    let mut app = app_with(data, None, 1.0);
    app.insert_resource(crate::shared::i18n::Strings::from_pairs("english", &[]).with_labels("+ other_key {Gamma text}\n"));
    go(&mut app, Screen::Advanced);
    assert!(text_on_screen(&mut app, "Warp: On"));
    press(&mut app, Act::ToggleWarp);
    assert!(text_on_screen(&mut app, "Warp: Off"));
}

#[test]
fn plain_advanced_speed_cycles_and_resets() {
    let mut app = app();
    app.world_mut().resource_mut::<ScreensConfig>().layout = ScreenLayout::Plain;
    settle(&mut app);
    go(&mut app, Screen::Advanced);
    assert!(placed(&mut app).is_empty());
    press(&mut app, Act::CycleMatchSpeed);
    assert_eq!(app.world().resource::<SetupDraft>().speed, crate::clock::MatchSpeed::Fast);
    press(&mut app, Act::DefaultOptions);
    assert_eq!(app.world().resource::<SetupDraft>().speed, crate::clock::MatchSpeed::Normal);
}

#[test]
fn the_stock_arrangement_holds_in_a_window() {
    // Same controls in the same places as the stock screen, in relative terms: the
    // table's columns left to right, the table left of the map column, the map
    // Preview right of the settings and the bottom row last. The main menu has
    // a title and divider above the Fleet Ops navigation column.
    let mut app = app_with(four_races(), Some((3440, 1440)), 1.333);
    go(&mut app, Screen::Setup);
    let at = |app: &App, slot: Slot| node_rect(app, placed_one(app, slot));
    fn placed_one(app: &App, slot: Slot) -> Entity {
        let mut q = app.world().try_query::<(Entity, &Placed)>().unwrap();
        q.iter(app.world()).find(|(_, p)| p.0 == slot).unwrap().0
    }
    let (c, s, t) = (at(&app, Slot::SeatControl(0)), at(&app, Slot::SeatSide(0)), at(&app, Slot::SeatTeam(0)));
    assert!(c.max.x <= s.min.x && s.max.x <= t.min.x);
    assert!(t.max.x <= at(&app, Slot::MapInfo).min.x);
    assert!(at(&app, Slot::Preview).max.y <= at(&app, Slot::Resources).min.y);
    assert!(at(&app, Slot::Preview).max.y <= at(&app, Slot::Launch).min.y);
    let b_scale = app.world().resource::<StockBox>().0.y / 1080.0;
    go(&mut app, Screen::Main);
    let order = [Slot::MainTitle, Slot::MainDivider, Slot::MainSinglePlayer, Slot::MainInstantAction, Slot::MainMultiplayer, Slot::MainOptions, Slot::MainMapEditor, Slot::MainCredits, Slot::MainExit];
    for pair in order.windows(2) {
        assert!(at(&app, pair[0]).max.y <= at(&app, pair[1]).min.y, "{pair:?} overlaps vertically");
    }
    let rows = &order[2..];
    assert!(rows.iter().all(|slot| (at(&app, *slot).min.x - at(&app, rows[0]).min.x).abs() < 0.01));
    assert!((at(&app, Slot::MainInstantAction).min.y - at(&app, Slot::MainSinglePlayer).min.y - (41.0 * 1.2) * b_scale).abs() < 0.1);
}

#[test]
fn the_default_layout_is_stock_and_plain_keeps_the_old_screens() {
    assert_eq!(ScreensConfig::default().layout, ScreenLayout::Stock);
    let mut app = app();
    assert!(!placed(&mut app).is_empty());
    app.world_mut().resource_mut::<ScreensConfig>().layout = ScreenLayout::Plain;
    settle(&mut app);
    assert!(placed(&mut app).is_empty());
    assert_eq!(app.world_mut().query::<&ScreenRoot>().iter(app.world()).count(), 1);
    // Map select and mod select are UI-07's in both.
    app.world_mut().resource_mut::<ScreensConfig>().layout = ScreenLayout::Stock;
    go(&mut app, Screen::MapSelect);
    assert!(placed(&mut app).is_empty());
}

#[test]
fn original_sides_use_control_order_for_both_seats_and_keep_random_last() {
    let data = ScreenData::with_original_sides("Third");
    let names = ["federation", "borg", "romulan", "klingon"];
    assert_eq!(data.races(), names);
    assert!(data.races.get_playable("extra").is_some());
    let mut app = app_with(data.clone(), None, 1.0);
    go(&mut app, Screen::Setup);
    for row in 0..2 {
        let field = dropdown_of(&mut app, row, Col::Race);
        let control = app.world().get::<Dropdown>(field).unwrap();
        assert_eq!(control.options, ["First", "Second", "Third", "Third", "Roll"]);
        assert_eq!(control.value(), Some("Roll"));
    }
    for i in 0..4 {
        let choices = [i, (i + 1) % 4];
        for (row, &index) in choices.iter().enumerate() {
            let field = dropdown_of(&mut app, row, Col::Race);
            pick(&mut app, field, index);
        }
        press(&mut app, Act::Launch);
        let setup = app.world_mut().resource_mut::<Seen>().start.pop().unwrap();
        for (player, index) in setup.players.iter().zip(choices) {
            assert_eq!(player.race, names[index]);
        }
    }
    for row in 0..2 {
        let field = dropdown_of(&mut app, row, Col::Race);
        pick(&mut app, field, 4);
    }
    let mut draft = app.world().resource::<SetupDraft>().clone();
    assert!(draft.seats.iter().all(|s| s.race.is_empty()));
    for seed in 0..48 {
        draft.seed = seed;
        let a = draft.to_setup(&data).unwrap();
        assert!(a.players.iter().all(|p| names.contains(&p.race.as_str())));
        assert_eq!(a.players, draft.to_setup(&data).unwrap().players);
    }
    for expected in names.into_iter().chain([""]) {
        draft.cycle_race(&data, 0);
        assert_eq!(draft.seats[0].race, expected);
    }
}

#[test]
fn the_faction_dropdown_lists_the_playable_factions_in_skirmish_order() {
    let mut app = app_with(mixed_races(), None, 1.0);
    go(&mut app, Screen::Setup);
    let field = dropdown_of(&mut app, 0, Col::Race);
    let options = app.world().get::<Dropdown>(field).unwrap().options.clone();
    let ids = app.world().resource::<ScreenData>().races();
    assert!(!ids.iter().any(|i| i == "observer"), "a race without a skirmish slot is not offered: {ids:?}");
    assert_eq!(ids.len(), 4);
    // The dropdown shows the same factions in the same order (these have no display key).
    assert_eq!(options[..4], ids);
    assert_eq!(options[4..], ["Random"], "the original lists Random last");
    // Each seat has one, and each shows its own seat's side.
    let two = app.world().resource::<SetupDraft>().seats.clone();
    for (i, seat) in two.iter().enumerate() {
        let d = dropdown_of(&mut app, i, Col::Race);
        let d = app.world().get::<Dropdown>(d).unwrap();
        assert_eq!(seat.race, crate::frontend::screens::data::RANDOM_SIDE);
        assert_eq!(d.value(), Some("Random"));
    }
}

#[test]
fn a_side_the_game_type_bars_stays_listed_and_blocks_the_launch() {
    for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
        let mut data = ScreenData::fake();
        data.races = Arc::new(crate::frontend::testkit::races_barring_one());
        Arc::make_mut(&mut data.maps[1].def).objective = sta_content::MapObjective::CaptureTheFlag;
        let mut app = app_with(data.clone(), None, 1.0);
        app.world_mut().resource_mut::<ScreensConfig>().layout = layout;
        go(&mut app, Screen::Setup);
        // Changing to the game type puts a barred side back to Random.
        app.world_mut().resource_mut::<SetupDraft>().seats[0].race = "barred".into();
        app.world_mut().resource_mut::<SetupDraft>().set_map(&data, 1);
        settle(&mut app);
        assert_eq!(app.world().resource::<SetupDraft>().seats[0].race, crate::frontend::screens::data::RANDOM_SIDE);
        // It can still be chosen; then there is no launch, and the screen says why.
        if layout == ScreenLayout::Stock {
            let field = dropdown_of(&mut app, 0, Col::Race);
            assert_eq!(app.world().get::<Dropdown>(field).unwrap().options, ["free", "barred", "Random"]);
            pick(&mut app, field, 1);
        } else {
            press(&mut app, Act::Cycle(0, Col::Race));
            press(&mut app, Act::Cycle(0, Col::Race));
        }
        assert_eq!(app.world().resource::<SetupDraft>().seats[0].race, "barred", "{layout:?}");
        assert!(app.world().resource::<SetupDraft>().to_setup(&data).is_none());
        assert!(!app.world_mut().query::<&Act>().iter(app.world()).any(|act| *act == Act::Launch), "{layout:?}");
        let says = |app: &mut App| {
            app.world_mut().query::<&crate::render::sprite_font::SpriteText>().iter(app.world()).any(|t| t.text.contains("barred cannot be played"))
                || app.world_mut().query::<&Text>().iter(app.world()).any(|t| t.0.contains("barred cannot be played"))
        };
        assert!(says(&mut app), "{layout:?}");
        // Random never draws it.
        app.world_mut().resource_mut::<SetupDraft>().seats[0].race = String::new();
        settle(&mut app);
        assert!(!says(&mut app));
        let mut draft = app.world().resource::<SetupDraft>().clone();
        for seed in 0..32 {
            draft.seed = seed;
            assert!(draft.to_setup(&data).unwrap().players.iter().all(|p| p.race == "free"));
        }
    }
}

/// Eight sides and Random, and eight teams and Observer, are nine rows each.
#[test]
fn a_full_side_or_team_list_opens_without_scrolling() {
    use crate::ui::theme::{DropdownPopup, ScrollArea};
    let mut data = ScreenData::fake();
    data.races = Arc::new(Races::from_defs((0..8).map(|i| race(&format!("side{i}"), i)).collect()));
    let map = Arc::make_mut(&mut data.maps[0].def);
    let first = map.starts[0].clone();
    map.starts = (0..8).map(|slot| sta_content::StartPos { slot, ..first.clone() }).collect();
    let mut app = app_with(data, None, 1.0);
    go(&mut app, Screen::Setup);
    for col in [Col::Race, Col::Team] {
        let field = dropdown_of(&mut app, 0, col);
        kit_click(app.world_mut(), field);
        settle(&mut app);
        let area = *app.world_mut().query_filtered::<&ScrollArea, With<DropdownPopup>>().single(app.world()).unwrap();
        assert_eq!((area.count, area.rows), (9, 9), "{col:?}");
        kit_click(app.world_mut(), field);
        settle(&mut app);
    }
}

#[test]
fn escape_on_an_open_list_keeps_the_options_page() {
    use crate::ui::theme::{DropdownPopup, KitFocus, KitKey, kit_key};
    let mut app = app();
    let graphics = Screen::SettingsPage(OptionsPage::Graphics);
    go(&mut app, graphics);
    let field = app.world_mut().query_filtered::<Entity, With<Dropdown>>().iter(app.world()).next().unwrap();
    app.world_mut().resource_mut::<KitFocus>().0 = Some(field);
    kit_click(app.world_mut(), field);
    settle(&mut app);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
    app.update();
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().reset_all();
    kit_key(app.world_mut(), KitKey::code(KeyCode::Escape));
    settle(&mut app);
    assert_eq!(*app.world().resource::<State<Screen>>().get(), graphics);
    assert!(app.world_mut().query::<&DropdownPopup>().iter(app.world()).next().is_none());
}

#[test]
fn setup_dropdowns_edit_the_draft_and_launch_round_trips() {
    let mut app = app_with(four_races(), None, 1.0);
    go(&mut app, Screen::Setup);
    // Seat 1: side Romulan (index 2), team 1, control Idle; seat 0: Klingon.
    let f = dropdown_of(&mut app, 1, Col::Race);
    pick(&mut app, f, 2);
    let f = dropdown_of(&mut app, 0, Col::Race);
    pick(&mut app, f, 1);
    let f = dropdown_of(&mut app, 1, Col::Team);
    pick(&mut app, f, 0);
    let f = dropdown_of(&mut app, 1, Col::Control);
    let idle = SeatControl::choices(false).iter().position(|control| *control == SeatControl::Idle).unwrap();
    pick(&mut app, f, idle);
    let d = app.world().resource::<SetupDraft>().clone();
    assert_eq!((d.seats[0].race.as_str(), d.seats[1].race.as_str()), ("kli", "rom"));
    assert_eq!((d.seats[0].team, d.seats[1].team), (0, 0));
    assert_eq!((d.seats[0].control, d.seats[1].control), (SeatControl::Human, SeatControl::Idle));
    // The screen shows the choices it was rebuilt with.
    let field = dropdown_of(&mut app, 1, Col::Race);
    let shown = app.world().get::<Dropdown>(field).unwrap().value().map(str::to_owned);
    assert_eq!(shown.as_deref(), Some("rom"));

    press(&mut app, Act::Launch);
    let setup = app.world().resource::<Seen>().start.last().cloned().expect("Launch sends a setup");
    assert_eq!(setup.players.len(), 2);
    assert_eq!((setup.players[0].race.as_str(), setup.players[1].race.as_str()), ("kli", "rom"));
    assert!(matches!(setup.players[0].control, Control::Human));
    assert!(matches!(setup.players[1].control, Control::Idle));
    assert_eq!((setup.players[0].team.0, setup.players[1].team.0), (0, 0));
    // The setup reads back as the same draft, and the sim takes it.
    let data = app.world().resource::<ScreenData>().clone();
    assert_eq!(SetupDraft::from_setup(&setup, &data), Some(d));
    let sim = sta_sim::Sim::from_setup(&setup);
    assert_eq!(sta_sim::WorldSource::view(&sim).players.len(), 2);
}

#[test]
fn both_setup_layouts_offer_mcp_and_use_installed_control_labels() {
    let header = "\"GUI_PLAYER\", \"Local Captain\", \"Computer Easy\", \"Cadet\", \"Computer Medium\", \"Officer\", \"Computer Hard\", \"Admiral\"";
    for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
        let mut app = app_with(four_races(), None, 1.0);
        app.insert_resource(crate::shared::i18n::Strings::from_game("english", header));
        app.world_mut().resource_mut::<ScreensConfig>().layout = layout;
        go(&mut app, Screen::Setup);

        let field = dropdown_of(&mut app, 1, Col::Control);
        let options = &app.world().get::<Dropdown>(field).unwrap().options;
        assert_eq!(options, &vec!["Local Captain", "Cadet", "Officer", "Admiral", "MCP", "Idle"], "{layout:?}");
        let mcp = SeatControl::choices(false).iter().position(|control| *control == SeatControl::Mcp).unwrap();
        pick(&mut app, field, mcp);
        assert_eq!(app.world().resource::<SetupDraft>().seats[1].control, SeatControl::Mcp, "{layout:?}");

        let field = dropdown_of(&mut app, 1, Col::Control);
        assert_eq!(app.world().get::<Dropdown>(field).unwrap().value(), Some("MCP"), "{layout:?}");

        let observer = app.world().resource::<SetupDraft>().seats.len();
        app.world_mut().resource_mut::<SetupDraft>().choose_team(0, observer);
        settle(&mut app);
        let field = dropdown_of(&mut app, 1, Col::Control);
        let options = &app.world().get::<Dropdown>(field).unwrap().options;
        assert_eq!(options.len(), SeatControl::choices(true).len(), "{layout:?}");
        assert!(!options.iter().any(|label| label == "Local Captain"), "{layout:?}");
    }
}

#[test]
fn a_launch_without_a_playable_faction_stays_disabled() {
    let mut data = ScreenData::fake();
    data.races = Arc::new(Races::from_defs(vec![]));
    let mut app = app_with(data, None, 1.0);
    go(&mut app, Screen::Setup);
    assert!(app.world_mut().query::<&Act>().iter(app.world()).all(|a| *a != Act::Launch));
}

#[test]
fn control_choices_keep_exactly_one_player() {
    let mut app = app_with(four_races(), None, 1.0);
    go(&mut app, Screen::Setup);
    let mut d = app.world().resource::<SetupDraft>().clone();
    set_control(&mut d, 1, SeatControl::Human);
    assert_eq!((d.seats[0].control, d.seats[1].control), (SeatControl::Computer, SeatControl::Human));
    set_control(&mut d, 1, SeatControl::Idle);
    assert_eq!((d.seats[0].control, d.seats[1].control), (SeatControl::Human, SeatControl::Idle));
    // A lone player cannot step off.
    let mut one = SetupDraft { seats: vec![d.seats[0].clone()], ..d.clone() };
    set_control(&mut one, 0, SeatControl::Computer);
    assert_eq!(one.seats[0].control, SeatControl::Human);
}

#[test]
fn the_preview_shows_the_start_positions_of_the_picked_map() {
    let mut app = app();
    go(&mut app, Screen::Setup);
    let data = app.world().resource::<ScreenData>().clone();
    let draft = app.world().resource::<SetupDraft>().clone();
    let theme = app.world().resource::<Theme>().clone();
    let browse = app.world().resource::<crate::frontend::screens::Browse>().clone();
    let settings = app.world().resource::<crate::shared::settings::Settings>().clone();
    let controls = app.world().resource::<crate::ui::options::controls::ControlsDraft>().clone();
    let selected = app.world().resource::<crate::frontend::screens::SelectedMod>().clone();
    let active_mod = app.world().resource::<crate::frontend::screens::ActiveMod>().clone();
    let scroll = *app.world().resource::<crate::frontend::screens::ListScroll>();
    let ctx = crate::frontend::screens::view::Ctx {
        theme: &theme, data: &data, strings: None, draft: &draft, browse: &browse, settings: &settings, controls: &controls, selected: &selected, active_mod: &active_mod, scroll: &scroll,
        layout: ScreenLayout::Stock, stock_box: Vec2::new(1440.0, 1080.0), graphics: None, campaigns: None, editor_maps: &[], editor_map_selected: 0, admirals_log: false,
    };
    let dots = preview_dots(&ctx);
    assert_eq!(dots.len(), data.maps[0].slots());
    assert!(dots.iter().all(|(x, y)| (0.0..=1.0).contains(x) && (0.0..=1.0).contains(y)));
    // Two bases apart: the dots differ.
    assert!(dots.windows(2).all(|w| w[0] != w[1]));
}

#[test]
fn main_menu_buttons_go_where_they_say() {
    let mut app = app();
    press(&mut app, Act::Goto(Screen::SinglePlayer));
    assert_eq!(*app.world().resource::<State<Screen>>().get(), Screen::SinglePlayer);
    press(&mut app, Act::Goto(Screen::Main));
    press(&mut app, Act::Goto(Screen::Setup));
    assert_eq!(*app.world().resource::<State<Screen>>().get(), Screen::Setup);
    press(&mut app, Act::PickMap);
    assert_eq!(*app.world().resource::<State<Screen>>().get(), Screen::MapSelect);
}

#[test]
fn main_menu_has_the_fleet_ops_column_and_mod_manager_route() {
    use crate::render::sprite_font::SpriteText;
    use crate::ui::shell_art::ShellButton;
    use super::main_menu::MainMenuLabel;
    use crate::shared::widgets::UiButton;

    let mut app = app();
    let order = [Slot::MainSinglePlayer, Slot::MainInstantAction, Slot::MainMultiplayer, Slot::MainMapEditor, Slot::MainMods, Slot::MainOptions, Slot::MainCredits, Slot::MainExit];
    let labels = ["SINGLE PLAYER", "INSTANT ACTION", "MULTIPLAYER", "MAP EDITOR", "MOD MANAGER", "OPTIONS", "CREDITS", "EXIT"];
    for (slot, want) in order.into_iter().zip(labels) {
        let entity = placed(&mut app).into_iter().find(|(s, _)| *s == slot).unwrap().1;
        assert!(app.world().get::<UiButton>(entity).is_some(), "{slot:?}");
        assert_eq!(app.world().get::<BackgroundColor>(entity).unwrap().0, super::main_menu::BUTTON_BACK);
        assert_eq!(app.world().get::<ShellButton>(entity), Some(&ShellButton::Main));
        let label = app.world().get::<Children>(entity).unwrap().iter().find(|e| app.world().get::<MainMenuLabel>(*e).is_some()).unwrap();
        let text = app.world().get::<SpriteText>(label).unwrap();
        assert_eq!(text.text, want, "{slot:?}");
        let disabled = slot == Slot::MainCredits;
        assert_eq!(*app.world().get::<WidgetState>(entity).unwrap() == WidgetState::Disabled, disabled, "{slot:?}");
        assert_eq!(app.world().get::<Act>(entity).is_some(), !disabled, "{slot:?}");
    }
    let title = placed(&mut app).into_iter().find(|(s, _)| *s == Slot::MainTitle).unwrap().1;
    let title_text = app.world().get::<Children>(title).unwrap()[0];
    assert_eq!(app.world().get::<SpriteText>(title_text).unwrap().text, "STA64");
    assert!(!placed(&mut app).iter().any(|(s, _)| *s == Slot::MainKicker));

    press(&mut app, Act::PickMod);
    assert_eq!(*app.world().resource::<State<Screen>>().get(), Screen::ModSelect);
    go(&mut app, Screen::Main);
    press(&mut app, Act::Goto(Screen::Settings));
    assert_eq!(*app.world().resource::<State<Screen>>().get(), Screen::Settings);
}

#[test]
fn main_menu_uses_active_mod_display_name_and_wraps_long_names() {
    use crate::frontend::screens::{ActiveMod, SelectedMod};
    use crate::render::sprite_font::{SpriteText, SpriteTextStyle};

    let mut data = ScreenData::fake();
    let name = "A Very Long Mod Name With Federation, Klingon, Romulan And More Ships";
    data.mods[0].name = name.into();
    let mut app = app_with(data, None, 1.0);
    app.world_mut().resource_mut::<SelectedMod>().0 = Some("FX_BALANCE".into());
    settle(&mut app);
    let title_text = |app: &mut App| {
        let title = placed(app).into_iter().find(|(s, _)| *s == Slot::MainTitle).unwrap().1;
        app.world().get::<Children>(title).unwrap()[0]
    };
    let text = title_text(&mut app);
    assert_eq!(app.world().get::<SpriteText>(text).unwrap().text, "STA64", "picker state does not confirm a mount");
    app.world_mut().resource_mut::<ActiveMod>().0 = Some("FX_BALANCE".into());
    settle(&mut app);
    let title = placed(&mut app).into_iter().find(|(s, _)| *s == Slot::MainTitle).unwrap().1;
    let text = app.world().get::<Children>(title).unwrap()[0];
    assert_eq!(app.world().get::<SpriteText>(text).unwrap().text, name);
    let style = app.world().get::<SpriteTextStyle>(text).unwrap();
    assert_eq!(style.wrap, Some(region(Slot::MainTitle).px(app.world().resource::<StockBox>().0).width()));
    assert!(app.world().get::<SpriteText>(text).unwrap().size < 68.0);
    assert_eq!(region(Slot::MainSinglePlayer).rect().min.y, 232.0);
}

#[test]
fn stock_look_keeps_label_case_and_moves_the_mod_manager_under_options() {
    use crate::render::sprite_font::SpriteText;

    let mut app = app();
    app.world_mut().resource_mut::<Theme>().caps_buttons = false;
    settle(&mut app);
    assert!(!placed(&mut app).iter().any(|(s, _)| *s == Slot::MainMods), "no Mod manager on the stock main menu");
    let single = placed(&mut app).into_iter().find(|(s, _)| *s == Slot::MainSinglePlayer).unwrap().1;
    let label = app.world().get::<Children>(single).unwrap().iter().find(|e| app.world().get::<main_menu::MainMenuLabel>(*e).is_some()).unwrap();
    assert_eq!(app.world().get::<SpriteText>(label).unwrap().text, "Single player");

    go(&mut app, Screen::Settings);
    press(&mut app, Act::PickMod);
    assert_eq!(*app.world().resource::<State<Screen>>().get(), Screen::ModSelect, "reachable from Options");
}

#[test]
fn main_menu_focus_skips_unavailable_rows_and_keeps_dark_fallback() {
    use crate::render::sprite_font::SpriteText;
    use crate::ui::theme::{KitFocus, focus_order, move_focus};

    let mut app = app();
    let order = focus_order(app.world_mut());
    let slots: Vec<_> = order.iter().map(|e| app.world().get::<Placed>(*e).unwrap().0).collect();
    assert_eq!(slots, [Slot::MainSinglePlayer, Slot::MainInstantAction, Slot::MainMultiplayer, Slot::MainOptions, Slot::MainMapEditor, Slot::MainExit, Slot::MainMods]);
    let first = order[0];
    let label = app.world().get::<Children>(first).unwrap().iter().find(|e| app.world().get::<main_menu::MainMenuLabel>(*e).is_some()).unwrap();
    let normal = app.world().get::<SpriteText>(label).unwrap().color;
    move_focus(app.world_mut(), false);
    settle(&mut app);
    assert_eq!(app.world().resource::<KitFocus>().0, Some(first));
    assert_ne!(app.world().get::<SpriteText>(label).unwrap().color, normal);
    assert_eq!(app.world().get::<BackgroundColor>(first).unwrap().0, super::main_menu::BUTTON_BACK);
    for _ in 0..order.len() {
        move_focus(app.world_mut(), false);
    }
    assert_eq!(app.world().resource::<KitFocus>().0, Some(first));
    let editor = placed(&mut app).into_iter().find(|(s, _)| *s == Slot::MainMapEditor).unwrap().1;
    crate::ui::theme::click(app.world_mut(), editor);
    settle(&mut app);
    assert_eq!(*app.world().resource::<State<Screen>>().get(), Screen::MapEditorPicker);
}

#[cfg(not(target_os = "android"))]
#[test]
fn options_pages_open_separately_and_settings_follow() {
    use crate::shared::settings::{SettingKey, WindowSize};
    use crate::ui::options::{SettingSlider, SettingToggle, WindowSizeSelect};
    use crate::ui::theme::{Dropdown, DropdownChanged, SliderChanged, ToggleChanged};
    let mut app = app_with(ScreenData::fake(), Some((1100, 700)), 1.0);
    go(&mut app, Screen::Settings);
    press(&mut app, Act::Goto(Screen::SettingsPage(OptionsPage::Graphics)));
    assert_eq!(*app.world().resource::<State<Screen>>().get(), Screen::SettingsPage(OptionsPage::Graphics));
    assert!(app.world_mut().query::<&SettingSlider>().iter(app.world()).all(|s| s.0 != SettingKey::MusicVolume));
    let size = app.world_mut().query_filtered::<Entity, With<WindowSizeSelect>>().single(app.world()).unwrap();
    assert_eq!(app.world().get::<Dropdown>(size).unwrap().selected, 0);
    pick(&mut app, size, 3);
    assert_eq!(app.world().resource::<crate::shared::settings::Settings>().window_size, WindowSize::R1600x900);
    let window = app.world_mut().query_filtered::<&Window, With<PrimaryWindow>>().single(app.world()).unwrap();
    assert_eq!((window.resolution.physical_width(), window.resolution.physical_height()), (1600, 900));
    let size = app.world_mut().query_filtered::<Entity, With<WindowSizeSelect>>().single(app.world()).unwrap();
    app.world_mut().write_message(DropdownChanged { entity: size, index: usize::MAX });
    settle(&mut app);
    assert_eq!(app.world().resource::<crate::shared::settings::Settings>().window_size, WindowSize::R1600x900);
    let toggle = app.world_mut().query::<(Entity, &SettingToggle)>().iter(app.world()).find(|(_, k)| k.0 == SettingKey::Vsync).map(|(e, _)| e).unwrap();
    app.world_mut().write_message(ToggleChanged { entity: toggle, on: false });
    settle(&mut app);
    press(&mut app, Act::Goto(Screen::Settings));
    assert_eq!(*app.world().resource::<State<Screen>>().get(), Screen::Settings);
    press(&mut app, Act::Goto(Screen::SettingsPage(OptionsPage::Sound)));
    let slider = app.world_mut().query::<(Entity, &SettingSlider)>().iter(app.world()).find(|(_, k)| k.0 == SettingKey::MusicVolume).map(|(e, _)| e).unwrap();
    app.world_mut().write_message(SliderChanged { entity: slider, value: 12.0 });
    settle(&mut app);
    let s = app.world().resource::<crate::shared::settings::Settings>();
    assert_eq!(s.music, 12.0);
    assert!(!s.vsync);
    go(&mut app, Screen::SettingsPage(OptionsPage::Graphics));
    let size = app.world_mut().query_filtered::<Entity, With<WindowSizeSelect>>().single(app.world()).unwrap();
    assert_eq!(app.world().get::<Dropdown>(size).unwrap().selected, 3);
}

#[test]
fn armada_ii_game_and_sound_controls_write_independent_settings() {
    use crate::shared::settings::{SettingKey, Settings};
    use crate::ui::options::SettingSlider;
    use crate::ui::theme::SliderChanged;
    let mut data = ScreenData::fake();
    data.content = warp_content(sta_content::Profile::Sta2Classic, None);
    let mut app = app_with(data, Some((1280, 720)), 1.0);
    let set = |app: &mut App, key, value| {
        let entity = app.world_mut().query::<(Entity, &SettingSlider)>()
            .iter(app.world()).find(|(_, item)| item.0 == key).unwrap().0;
        app.world_mut().write_message(SliderChanged { entity, value });
        settle(app);
    };
    go(&mut app, Screen::SettingsPage(OptionsPage::Game));
    set(&mut app, SettingKey::MouseScrollSpeed, 27.0);
    assert_eq!(app.world().resource::<Settings>().number(SettingKey::KeyboardScrollSpeed), Some(50.0));
    set(&mut app, SettingKey::KeyboardScrollSpeed, 70.0);
    go(&mut app, Screen::SettingsPage(OptionsPage::Sound));
    set(&mut app, SettingKey::ButtonVolume, 23.0);
    let settings = app.world().resource::<Settings>();
    assert_eq!((settings.scroll_speed, settings.keyboard_scroll_speed, settings.button_volume), (27.0, Some(70.0), 23.0));
}

/// The Graphics tab's HUD layout dropdown starts centred, writes the setting and survives a rebuild.
#[cfg(not(target_os = "android"))]
#[test]
fn hud_layout_dropdown_follows_the_setting() {
    use crate::ui::options::HudFitSelect;
    use crate::shared::settings::HudFit;
    use crate::ui::theme::{Dropdown, DropdownChanged};
    let mut app = app_with(ScreenData::fake(), Some((1100, 700)), 1.0);
    go(&mut app, Screen::SettingsPage(OptionsPage::Graphics));
    let field = app.world_mut().query_filtered::<Entity, With<HudFitSelect>>().single(app.world()).unwrap();
    assert_eq!(app.world().get::<Dropdown>(field).unwrap().selected, 0);
    pick(&mut app, field, 1);
    assert_eq!(app.world().resource::<crate::shared::settings::Settings>().hud_fit, HudFit::Stretched);
    app.world_mut().write_message(DropdownChanged { entity: field, index: usize::MAX });
    settle(&mut app);
    assert_eq!(app.world().resource::<crate::shared::settings::Settings>().hud_fit, HudFit::Stretched);
    go(&mut app, Screen::Main);
    go(&mut app, Screen::SettingsPage(OptionsPage::Graphics));
    let field = app.world_mut().query_filtered::<Entity, With<HudFitSelect>>().single(app.world()).unwrap();
    assert_eq!(app.world().get::<Dropdown>(field).unwrap().selected, 1);
}

/// Every game's Game page offers the campaign level: it starts normal, writes the setting and survives a rebuild.
/// Armada I has three levels and shows a stored hardcore as hard.
#[test]
fn the_campaign_level_dropdown_follows_the_setting_in_every_game() {
    use crate::shared::settings::Settings;
    use crate::ui::options::CampaignLevelSelect;
    use crate::ui::theme::Dropdown;
    use sta_content::{Difficulty, Profile};
    let shown = |app: &mut App| {
        go(app, Screen::Main);
        go(app, Screen::SettingsPage(OptionsPage::Game));
        let field = app.world_mut().query_filtered::<Entity, With<CampaignLevelSelect>>().single(app.world()).unwrap();
        (field, app.world().get::<Dropdown>(field).unwrap().selected)
    };
    for profile in Profile::ALL {
        let mut data = ScreenData::fake();
        data.content = warp_content(profile, None);
        let mut app = app_with(data, Some((1100, 700)), 1.0);
        let (field, selected) = shown(&mut app);
        assert_eq!(selected, 1, "{profile:?}");
        pick(&mut app, field, 0);
        assert_eq!(app.world().resource::<Settings>().campaign_difficulty, Difficulty::Easy, "{profile:?}");
        assert_eq!(shown(&mut app).1, 0, "{profile:?}");
        app.world_mut().resource_mut::<Settings>().campaign_difficulty = Difficulty::Hardcore;
        assert_eq!(shown(&mut app).1, if profile == Profile::Sta1Classic { 2 } else { 3 }, "{profile:?}");
    }
}

/// The Graphics tab's 3D resolution dropdown (#1141) starts at Automatic, writes the setting and survives a rebuild,
/// in the wide and the compact layout.
#[test]
fn render_scale_dropdown_follows_the_setting() {
    use crate::ui::options::RenderScaleSelect;
    use crate::shared::settings::RenderScale;
    use crate::ui::theme::Dropdown;
    for profile in [sta_content::Profile::Native, sta_content::Profile::Sta2Classic] {
        for size in [(1100, 700), (800, 600)] {
            let mut data = ScreenData::fake();
            data.content = warp_content(profile, None);
            let mut app = app_with(data, Some(size), 1.0);
            go(&mut app, Screen::SettingsPage(OptionsPage::Graphics));
            let field = app.world_mut().query_filtered::<Entity, With<RenderScaleSelect>>().single(app.world()).unwrap();
            assert_eq!(app.world().get::<Dropdown>(field).unwrap().selected, 0, "{size:?}");
            pick(&mut app, field, 3);
            assert_eq!(app.world().resource::<crate::shared::settings::Settings>().render_scale, RenderScale::Percent(50));
            go(&mut app, Screen::Main);
            go(&mut app, Screen::SettingsPage(OptionsPage::Graphics));
            let field = app.world_mut().query_filtered::<Entity, With<RenderScaleSelect>>().single(app.world()).unwrap();
            assert_eq!(app.world().get::<Dropdown>(field).unwrap().selected, 3, "{size:?}");
        }
    }
}

/// The texts come from the install's own `label.map`: the stock captions on the
/// stock buttons. Needs `STA64_TEST_INSTALL` (and `STA64_TEST_MOD`).
#[test]
fn captions_come_from_the_installs_label_map() {
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
    let root = found.root_string();
    let active = found.active_mod.clone();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), active.as_deref()).unwrap();
    let strings = crate::shared::i18n::Strings::load(&vfs, "english");
    let native = |k: &str| strings.native_label(k).map(str::to_owned);
    let mut app = app();
    app.insert_resource(strings.clone());
    go(&mut app, Screen::Setup);
    let texts: Vec<String> = app.world_mut().query::<&crate::render::sprite_font::SpriteText>().iter(app.world()).map(|t| t.text.clone()).collect();
    let mut found = 0;
    for key in ["launch", "select_map", "previous_menu"] {
        if let Some(text) = native(key) {
            found += 1;
            assert!(texts.iter().any(|t| t.eq_ignore_ascii_case(&text)), "{key}: {text} not on the screen: {texts:?}");
        }
    }
    assert!(found > 0, "the install's label.map has none of the keys");
}

#[test]
fn the_options_page_survives_a_rebuild() {
    let mut app = app();
    let graphics = Screen::SettingsPage(OptionsPage::Graphics);
    go(&mut app, graphics);
    app.world_mut().resource_mut::<StockBox>().0 = Vec2::new(1200.0, 900.0);
    settle(&mut app);
    assert_eq!(*app.world().resource::<State<Screen>>().get(), graphics);
}

#[test]
fn controls_editor_keeps_page_text_and_applies_only_valid_bindings() {
    use crate::shared::keys::{Action, KeyBindings};
    use crate::ui::theme::TextField;
    let mut app = app();
    go(&mut app, Screen::SettingsPage(OptionsPage::Controls));
    let field = |app: &mut App, action| app.world_mut().query::<(Entity, &controls::BindingField)>().iter(app.world()).find(|(_, f)| f.0 == action).unwrap().0;
    let button = |app: &mut App, act| app.world_mut().query::<(Entity, &controls::ControlsAct)>().iter(app.world()).find(|(_, a)| **a == act).unwrap().0;
    let add = field(&mut app, Action::AddModifier);
    app.world_mut().get_mut::<TextField>(add).unwrap().text = "KeyL".into();
    let next = button(&mut app, controls::ControlsAct::Next);
    crate::ui::theme::click(app.world_mut(), next);
    settle(&mut app);
    assert_eq!(app.world().resource::<controls::ControlsDraft>().text[0], "KeyL");
    for _ in 0..2 {
        let next = button(&mut app, controls::ControlsAct::Next);
        crate::ui::theme::click(app.world_mut(), next);
        settle(&mut app);
    }
    let reveal = field(&mut app, Action::RevealShroud);
    app.world_mut().get_mut::<TextField>(reveal).unwrap().text = "KeyJ, NotAKey".into();
    let apply = button(&mut app, controls::ControlsAct::Apply);
    crate::ui::theme::click(app.world_mut(), apply);
    settle(&mut app);
    let live = app.world().resource::<KeyBindings>();
    assert_eq!(live.keys(Action::AddModifier), [KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    assert_eq!(live.keys(Action::RevealShroud), [KeyCode::KeyV]);
    assert!(app.world().resource::<controls::ControlsDraft>().error.as_ref().unwrap().contains("NotAKey"));
    let reveal = field(&mut app, Action::RevealShroud);
    app.world_mut().get_mut::<TextField>(reveal).unwrap().text = "KeyJ".into();
    let apply = button(&mut app, controls::ControlsAct::Apply);
    crate::ui::theme::click(app.world_mut(), apply);
    settle(&mut app);
    let live = app.world().resource::<KeyBindings>();
    assert_eq!(live.keys(Action::AddModifier), [KeyCode::KeyL]);
    assert_eq!(live.keys(Action::RevealShroud), [KeyCode::KeyJ]);
    assert_eq!(KeyBindings::from_text(&live.to_text()), *live);
    go(&mut app, Screen::Main);
    go(&mut app, Screen::SettingsPage(OptionsPage::Controls));
    assert_eq!(app.world().resource::<controls::ControlsDraft>().text[0], "KeyL");
}

#[test]
fn a_dropdown_keeps_keyboard_focus_through_the_rebuild_its_choice_causes() {
    use crate::ui::theme::{KitFocus, KitKey, kit_key};
    let mut app = app_with(four_races(), None, 1.0);
    go(&mut app, Screen::Setup);
    let field = dropdown_of(&mut app, 0, Col::Race);
    app.world_mut().resource_mut::<KitFocus>().0 = Some(field);
    kit_key(app.world_mut(), KitKey::code(KeyCode::ArrowUp));
    settle(&mut app);
    assert_eq!(app.world().resource::<SetupDraft>().seats[0].race, "bor");
    let now = dropdown_of(&mut app, 0, Col::Race);
    assert_ne!(now, field, "the screen was rebuilt");
    assert_eq!(app.world().resource::<KitFocus>().0, Some(now));
}

#[cfg(not(target_os = "android"))]
#[test]
fn graphics_checkboxes_and_multisampling_apply_in_the_shared_panel() {
    use crate::shared::settings::{Settings, SettingKey};
    use crate::ui::options::{MsaaSelect, SettingToggle, WindowedMode};
    use crate::render::{quality::RenderQuality, post::PostFx};
    let mut app = app_with(ScreenData::fake(), Some((1280, 720)), 1.0);
    app.insert_resource(RenderQuality::default()).insert_resource(PostFx::default());
    go(&mut app, Screen::SettingsPage(OptionsPage::Graphics));
    let windowed = app.world_mut().query_filtered::<Entity, With<WindowedMode>>().single(app.world()).unwrap();
    kit_click(app.world_mut(), windowed);
    settle(&mut app);
    assert!(app.world().resource::<Settings>().fullscreen);
    let checkbox = |app: &mut App, key| app.world_mut().query::<(Entity, &SettingToggle)>().iter(app.world()).find(|(_, k)| k.0 == key).unwrap().0;
    let shadows = checkbox(&mut app, SettingKey::Shadows);
    kit_click(app.world_mut(), shadows);
    settle(&mut app);
    assert_eq!(app.world().resource::<Settings>().shadows, Some(false));
    assert!(!app.world().resource::<RenderQuality>().shadows);
    let bloom = checkbox(&mut app, SettingKey::Bloom);
    kit_click(app.world_mut(), bloom);
    settle(&mut app);
    assert!(app.world().resource::<PostFx>().bloom);
    let aa = app.world_mut().query_filtered::<Entity, With<MsaaSelect>>().single(app.world()).unwrap();
    pick(&mut app, aa, 2);
    assert_eq!(app.world().resource::<Settings>().msaa, Some(2));
    assert_eq!(app.world().resource::<RenderQuality>().msaa, 2);
}

#[test]
fn bloom_checkbox_shows_live_preset_and_reapplies_an_unchanged_saved_choice() {
    use crate::shared::settings::{Settings, SettingKey};
    use crate::ui::options::SettingToggle;
    use crate::render::post::PostFx;
    use crate::ui::theme::Checkbox;
    let mut app = app();
    app.insert_resource(PostFx::default());
    app.world_mut().resource_mut::<Settings>().bloom = Some(true);
    go(&mut app, Screen::SettingsPage(OptionsPage::Graphics));
    app.world_mut().resource_mut::<PostFx>().bloom = false;
    settle(&mut app);
    let bloom = app.world_mut().query::<(Entity, &SettingToggle)>().iter(app.world()).find(|(_, k)| k.0 == SettingKey::Bloom).unwrap().0;
    assert!(!app.world().get::<Checkbox>(bloom).unwrap().on);
    kit_click(app.world_mut(), bloom);
    settle(&mut app);
    assert_eq!(app.world().resource::<Settings>().bloom, Some(true));
    assert!(app.world().resource::<PostFx>().bloom);
}

/// Map compatibility aliases can inherit a caption and a slot. Neither
/// identifies the side selected in the other seat (#2378).
#[test]
fn matching_captions_keep_the_selected_race_keys_and_seats_distinct() {
    let mut data = ScreenData::fake();
    let mut parent = race("north", 0);
    parent.display_key = Some("Northern Alliance".into());
    let alias = RaceDef { name: "archive".into(), stem: "archive".into(), ..parent.clone() };
    data.races = Arc::new(Races::from_defs(vec![parent, alias, race("south", 1)]));
    let ids = data.races();
    let mut app = app_with(data, None, 1.0);
    go(&mut app, Screen::Setup);
    for (human, computer) in [("north", "archive"), ("archive", "south"), ("south", "north")] {
        for (row, id) in [human, computer].into_iter().enumerate() {
            let field = dropdown_of(&mut app, row, Col::Race);
            let index = ids.iter().position(|key| key == id).unwrap();
            pick(&mut app, field, index);
        }
        press(&mut app, Act::Launch);
        let setup = app.world_mut().resource_mut::<Seen>().start.pop().unwrap();
        assert_eq!(setup.players[0].race, human);
        assert_eq!(setup.players[1].race, computer);
    }
}

#[test]
fn a_shared_slot_is_one_choice_for_both_seats_and_random() {
    let mut data = ScreenData::fake();
    data.content = Arc::new(sta_content::ContentDb::builder().profile(sta_content::Profile::FleetOps4).build().unwrap());
    let mut north = race("north", 1);
    north.display_key = Some("Same".into());
    let mut south = race("south", 0);
    south.display_key = Some("Same".into());
    data.races = Arc::new(Races::from_defs(vec![north, south, race("archive", 1)]));
    assert_eq!(data.races(), ["south", "north"]);
    let mut app = app_with(data.clone(), None, 1.0);
    go(&mut app, Screen::Setup);
    for row in 0..2 {
        let field = dropdown_of(&mut app, row, Col::Race);
        assert_eq!(app.world().get::<Dropdown>(field).unwrap().options[..2], ["Same", "Same"]);
        pick(&mut app, field, 1 - row);
    }
    press(&mut app, Act::Launch);
    let setup = app.world_mut().resource_mut::<Seen>().start.pop().unwrap();
    assert_eq!(setup.players[0].race, "north");
    assert_eq!(setup.players[1].race, "south");

    let mut draft = SetupDraft::new(&data);
    for seed in 0..64 {
        draft.seed = seed;
        let started = draft.to_setup(&data).unwrap();
        assert!(started.players.iter().all(|p| matches!(p.race.as_str(), "north" | "south")));
        assert_eq!(draft.to_setup(&data).unwrap().players, started.players);
    }
    draft.seats[1].race = "archive".into();
    assert!(draft.to_setup(&data).is_none());

    let slot = data.maps[0].playable_starts()[1].slot;
    Arc::make_mut(&mut data.maps[0].def).objective = sta_content::MapObjective::Assault {
        duration: sta_core::Fixed::from_int(10),
        starts: vec![sta_content::AssaultStart { slot, team: None, race: Some("archive".into()) }],
    };
    let mut app = app_with(data, None, 1.0);
    go(&mut app, Screen::Setup);
    let fixed = dropdown_of(&mut app, 1, Col::Race);
    assert_eq!(app.world().get::<Dropdown>(fixed).unwrap().options, ["archive"]);
    press(&mut app, Act::Launch);
    let setup = app.world_mut().resource_mut::<Seen>().start.pop().unwrap();
    assert_eq!(setup.players[1].race, "archive");
    assert_ne!(setup.players[0].race, "archive");
}

/// Exercise both seat controls through the actual mounted setup menu. Set
/// STA64_TEST_INSTALL and optionally STA64_TEST_MOD and STA64_TEST_MAP.
/// Requires a deathmatch with authored standard starts. Defaults to a two-seat
/// map. A larger named map still checks the first two seats.
#[test]
#[ignore = "requires an installed skirmish catalogue with two playable sides"]
fn mounted_player_and_computer_dropdowns_launch_the_selected_sides() {
    use sta_sim::WorldSource;

    let found = sta_testkit::install_with_mod(sta_testkit::Kind::Any).expect("set STA64_TEST_INSTALL");
    let (vfs, _) = sta_content::profile::mount_install(&found.root, found.active_mod.as_deref()).unwrap();
    let mut catalogue = crate::map::Catalogue::default();
    let mut data = crate::game::flow::front_end_data(&vfs, &mut catalogue, Some(&found.root)).unwrap().screens;
    let requested = sta_testkit::var("STA64_TEST_MAP");
    data.maps.retain(|m| m.slots() >= 2 && m.def.objective == sta_content::MapObjective::ToTheDeath
        && requested.as_ref().map_or_else(|| m.slots() == 2, |key| m.def.name.eq_ignore_ascii_case(key)));
    assert!(!data.maps.is_empty(), "no matching deathmatch");
    let ids = data.races_for_map(0);
    assert!(ids.len() >= 2);
    let strings = crate::shared::i18n::Strings::load(&vfs, "english");
    let labels: Vec<_> = ids.iter().map(|id| data.race_label(id, Some(&strings))).collect();
    eprintln!("{}: {} sides, {} distinct captions", data.maps[0].def.name, ids.len(), labels.iter().collect::<std::collections::BTreeSet<_>>().len());
    let mut app = app_with(data.clone(), None, 1.0);
    app.insert_resource(strings);
    go(&mut app, Screen::Setup);
    for i in 0..ids.len() {
        let choices = [i, (i + 1) % ids.len()];
        for (row, &index) in choices.iter().enumerate() {
            let field = dropdown_of(&mut app, row, Col::Race);
            let menu = app.world().get::<Dropdown>(field).unwrap();
            assert_eq!(menu.options[..ids.len()], labels);
            assert_eq!(menu.options.len(), ids.len() + 1);
            if let Some(random) = data.races.original_random_caption() {
                assert_eq!(menu.options.last().map(String::as_str), Some(random));
            }
            pick(&mut app, field, index);
        }
        for (row, &index) in choices.iter().enumerate() {
            let field = dropdown_of(&mut app, row, Col::Race);
            assert_eq!(app.world().get::<Dropdown>(field).unwrap().value(), Some(labels[index].as_str()));
        }
        press(&mut app, Act::Launch);
        let setup = app.world_mut().resource_mut::<Seen>().start.pop().expect("setup sent");
        assert!(matches!(setup.players[0].control, Control::Human));
        assert!(matches!(setup.players[1].control, Control::Ai(_)));
        let (sim, _) = sta_sim::Sim::from_setup_with_starts(&setup, &data.races);
        let view = sim.view();
        for (seat, index) in setup.players.iter().zip(choices) {
            assert_eq!(seat.race, ids[index]);
            let start = data.races.loadout_with_mode(&data.content, &ids[index], setup.options.starting_resources);
            assert!(!start.units.is_empty(), "side {index} needs standard units");
            let mut present: Vec<_> = view.units.iter().filter(|u| u.owner == seat.id).map(|u| u.def).collect();
            for def in start.units {
                let slot = present.iter().position(|&key| key == def).unwrap_or_else(|| panic!("missing start for side {index}"));
                present.swap_remove(slot);
            }
        }
    }
    for row in 0..2 {
        let field = dropdown_of(&mut app, row, Col::Race);
        pick(&mut app, field, ids.len());
    }
    let draft = app.world().resource::<SetupDraft>();
    assert!(draft.seats[..2].iter().all(|seat| seat.race == super::super::data::RANDOM_SIDE));
    let random = draft.to_setup(&data).unwrap();
    assert!(random.players.iter().all(|player| ids.contains(&player.race)));
    assert_eq!(random.players, draft.to_setup(&data).unwrap().players);
}

fn armada_one() -> ScreenData {
    let mut data = ScreenData::fake();
    data.content = Arc::new(sta_content::ContentDb::builder().profile(sta_content::Profile::Sta1Classic).build().unwrap());
    data
}

#[test]
fn instant_action_is_entered_where_each_game_has_it() {
    use sta_content::Profile::*;
    for profile in [Sta2Classic, Fo3, FleetOps4, Fo4, Native] {
        assert_eq!(super::InstantActionEntry::of(profile), super::InstantActionEntry::MainMenu, "{profile:?}");
    }
    assert_eq!(super::InstantActionEntry::of(Sta1Classic), super::InstantActionEntry::MultiplayerScreen);
    // Previous Menu of the set-up leads back to where it was entered.
    assert_eq!(super::screens::setup_back(Sta1Classic), Screen::Multiplayer);
    assert_eq!(super::screens::setup_back(Sta2Classic), Screen::Main);
}

#[test]
fn armada_one_main_menu_has_no_instant_action_and_loops_its_four_idle_movies() {
    let mut a1 = app_with(armada_one(), None, 1.0);
    let slots: Vec<Slot> = placed(&mut a1).into_iter().map(|(slot, _)| slot).collect();
    assert!(slots.contains(&Slot::MainSinglePlayer) && slots.contains(&Slot::MainMultiplayer), "{slots:?}");
    assert!(!slots.contains(&Slot::MainInstantAction), "the original's main menu has no such button: {slots:?}");
    let to_setup = a1.world_mut().query::<&Act>().iter(a1.world()).filter(|a| **a == Act::Goto(Screen::Setup)).count();
    assert_eq!(to_setup, 0, "nothing on the main menu opens the game set-up");
    let idle = a1.world_mut().query::<&crate::frontend::shell_art::ShellIdleBik>().iter(a1.world()).count();
    assert_eq!(idle, 4, "one looping idle movie per quadrant");
    // The stock main menus that have the button keep it.
    let mut other = app();
    assert!(placed(&mut other).iter().any(|(slot, _)| *slot == Slot::MainInstantAction));
}

#[test]
fn armada_one_single_player_plays_the_first_four_campaign_movies_and_none_for_the_closed_fifth() {
    use super::campaign_art::CampaignCardArt;
    use crate::frontend::shell_art::ShellIdleBik;
    let mut app = app_with(armada_one(), None, 1.0);
    go(&mut app, Screen::SinglePlayer);
    let mut cards: Vec<usize> = app.world_mut().query::<&CampaignCardArt>().iter(app.world()).map(|c| c.0).collect();
    cards.sort_unstable();
    assert_eq!(cards, [0, 1, 2, 3], "no campaign is installed here, so none is open: four still play, the fifth is not drawn");
    let looping: Vec<Entity> = app.world_mut().query_filtered::<&ChildOf, With<ShellIdleBik>>().iter(app.world()).map(ChildOf::parent).collect();
    assert_eq!(looping.len(), 4);
    assert!(looping.iter().all(|e| app.world().get::<CampaignCardArt>(*e).is_some()), "each movie plays in its card's picture");
}
