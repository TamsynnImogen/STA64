//! UI-19 tests on authored cfg and header text (no game files).

use std::sync::Arc;

use bevy::prelude::*;
use sta_content::{A1BaseOfficers, A1SpecialDef, A1SpecialKind, A2Effect, A2SpecialDef, A2Target, ButtonSlots, ContentDb, DefRef, GuiCfg, Hardpoint, SlotCommand, UnitDef, WeaponDef, WeaponKind};
use sta_sim::command::{AlertState, CommandKind, Order};
use sta_sim::fake::ScriptedSource;
use sta_sim::view::PlayerView;
use sta_sim::production::view::{OfficerUpgradeView, ProductionView};
use sta_sim::{EntityId, Fixed, PlayerId, TeamId, WorldSource};

use super::super::{StockBody, StockState, layout::StockLayout};
use super::control;
use crate::app::configure_sets;
use crate::sim_link::{CommandQueue, Selection};
use crate::ui::hud::{
    ExternalFeed, HudConfig, HudFeed, HudPlugin, HudState,
    layout::R,
    model::{Act, Look, Page, TargetMode, UnitOrder},
    panels::GridCell,
};
use super::super::info::StockBar;
use crate::ui::hud::panels::GroupTile;
use crate::ui::theme::click;
use crate::render::{gui_sprites::{GuiActive, GuiImage}, sprite_font::SpriteText};
use crate::shared::ui_profile::UiProfile;

/// An authored sheet in Armada I's key family, on the 640 x 480 canvas.
const CFG: &str = "\
resourcePanelArea = 301 3 177 19
minimapPanelArea = 11 301 129 171
infoPanelArea = 163 351 233 127
infoBlackArea = 7 9 211 99
infoSingleNameTextInformationArea = 91 27 101 11
infoSingleClassTextInformationArea = 91 13 103 8
infoSingleShieldBarArea = 33 29 51 6
infoSingleEnergyBarArea = 33 79 51 6
infoSingleCrewTextInformationArea = 71 61 37 11
infoSingleCrewTextLabel = \"MY_CREW_LABEL\"
infoSingleCrewTextLabelArea = 40 61 30 11
infoSingleCrewTextColor = 0 1 0
controlPanelArea = 517 311 109 151
controlBlackArea = 6 6 93 121
controlButton1 = 8 7 29 29
controlButton2 = 43 7 29 29
controlButton3 = 78 7 29 29
controlButton4 = 8 42 29 29
controlButton5 = 43 42 29 29
controlButton6 = 78 42 29 29
controlButton7 = 8 77 29 29
controlButton8 = 43 77 29 29
controlButton9 = 78 77 29 29
controlButton10 = 8 112 29 29
controlButton11 = 43 112 29 29
controlButton12 = 78 112 29 29
cinematicPanelArea = 381 347 139 133
cinematicDisplayArea = 11 33 119 88
cinematicCommButton = \"cine_comm\"
cinematicMenuButton = \"cine_menu\"
cinematicCommButtonArea = 12 12 50 16
cinematicMenuButtonArea = 72 12 50 16
speedPanelArea = 100 200 300 50
speedSingleButtonArea = 10 6 24 20
speedSeparatorArea = 10 6 6 30
speedSingleButtonGap = 5
speedSeparator = \"sep_sprite\"
infoMultiShipIcon_0 = 20 10 44 40
infoMultiShipIcon_1 = 70 10 44 40
infoMultiShipIcon_2 = 120 10 44 40
infoMultiShipIcon_3 = 170 10 44 40
infoMultiShipIcon_4 = 20 58 44 40
infoMultiShipIcon_5 = 70 58 44 40
infoMultiShipIcon_6 = 120 58 44 40
infoMultiShipIcon_7 = 170 58 44 40
infoMultiShieldBar = \"multi_shield\"
infoMultiShieldBarArea = 1 2 40 3
infoMultiEnergyBar = \"multi_energy\"
infoMultiEnergyBarArea = 1 35 40 3
infoMultiEnergyBarColor = 1 0 1
infoMultiCrewDot = \"multi_dot\"
infoMultiCrewDotArea = 38 30 4 4
infoMultiWireframeIconArea = 3 4 32 30
";

/// Authored slots: not the install's numbers.
const HEADER: &str = "\
int BUTTON_LOCATION_MOVE = 9;
int BUTTON_LOCATION_ATTACK = 10;
int BUTTON_LOCATION_STOP = 11;
int BUTTON_LOCATION_ORDERS = 12;
int BUTTON_LOCATION_ORDER_SCOUT = 2;
int BUTTON_LOCATION_ORDER_SEARCH_AND_DESTROY = 3;
int BUTTON_LOCATION_ORDER_PATROL = 4;
int BUTTON_LOCATION_ORDER_STAND_DOWN = 5;
int BUTTON_LOCATION_ORDER_RED_ALERT = 6;
int BUTTON_LOCATION_ORDER_GUARD = 9;
int BUTTON_LOCATION_BACK = 8;
int BUTTON_LOCATION_CANCEL = 7;
int BUTTON_LOCATION_BUILD = 1;
";

fn layout_cfg() -> sta_content::GuiLayout {
    let (cfg, warnings) = GuiCfg::parse("authored_a1.cfg", CFG);
    assert!(warnings.is_empty(), "{warnings:?}");
    cfg.layout_auto()
}

fn feed(db: &Arc<ContentDb>) -> HudFeed {
    let mut source = ScriptedSource::from_json5(
        "{ units: [{ id: 1, def: 'fx_cruiser', owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }] }",
        db,
    )
    .unwrap();
    let mut view = (*source.step(&[]).view).clone();
    view.players = vec![PlayerView {
        crew: None,
        id: PlayerId(1),
        team: TeamId(1),
        resources: [30, 20, 70, 5].map(Fixed::from_int).to_vec(),
        officers: [Fixed::ZERO; 2],
        eliminated: false,
        relations: Vec::new(),
    }];
    HudFeed { view: Arc::new(view), player: PlayerId(1), selected: vec![EntityId(1)], content: Some(db.clone()), ..Default::default() }
}

fn app(aspect: f32) -> App {
    let db = Arc::new(sta_content::fake::db());
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_sets(&mut app);
    app.insert_resource(UiProfile::Armada1)
        .insert_resource(HudConfig { gui: Some(layout_cfg()), aspect, fit_scale: false, ..default() })
        .insert_resource(feed(&db))
        .insert_resource(ExternalFeed)
        .insert_resource(Selection(vec![EntityId(1)]))
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_plugins(HudPlugin);
    app.world_mut().resource_mut::<StockState>().slots = Some(ButtonSlots::from_header(HEADER).0);
    app.update();
    app.update();
    app
}

fn cell(app: &mut App, f: impl Fn(&Act) -> bool) -> Entity {
    app.world_mut().query::<(Entity, &GridCell)>().iter(app.world()).find(|(_, c)| f(&c.0)).expect("no such cell").0
}

fn acts(app: &mut App) -> Vec<Act> {
    app.world_mut().query::<&GridCell>().iter(app.world()).map(|c| c.0.clone()).collect()
}

fn press(app: &mut App, e: Entity) {
    click(app.world_mut(), e);
    app.update();
    app.update();
}

#[test]
fn slot_rectangles_are_the_sheet_keys_on_one_640_by_480_canvas() {
    let l = StockLayout::new(&layout_cfg(), Vec2::new(640.0, 480.0));
    assert_eq!(l.canvas, Vec2::new(640.0, 480.0));
    let cells = control::cells(&l);
    assert_eq!(cells[0], Some(R::new(525.0, 318.0, 29.0, 29.0)));
    assert_eq!(cells[11], Some(R::new(595.0, 423.0, 29.0, 29.0)));
    assert!(cells.iter().all(Option::is_some));
    // The same sheet at 16:9 and 21:9 is one factor, centred: the grid keeps its shape (ADR 0008 H1, H2).
    for aspect in [16.0 / 9.0, 21.0 / 9.0] {
        let l = StockLayout::for_aspect(&layout_cfg(), aspect);
        let c = control::cells(&l);
        let (a, b) = (c[0].unwrap(), c[1].unwrap());
        assert_eq!((a.w, a.h), (c[11].unwrap().w, c[11].unwrap().h));
        assert!(((b.x - a.x) / l.scale - 35.0).abs() < 0.6, "pitch scales by the one factor");
        assert!(a.x >= l.hud.x && c[11].unwrap().right() <= l.hud.right());
    }
}

#[test]
fn panel_rectangles_stay_in_the_sheet_group() {
    let l = StockLayout::new(&layout_cfg(), Vec2::new(640.0, 480.0));
    let solid = super::solid(&l);
    assert!(solid.contains(&R::new(517.0, 311.0, 109.0, 151.0)));
    assert!(solid.contains(&R::new(163.0, 351.0, 233.0, 127.0)));
    assert!(solid.contains(&R::new(381.0, 347.0, 139.0, 133.0)), "the cinematic rectangle is reserved");
}

fn selection_feed() -> HudFeed {
    feed(&Arc::new(sta_content::fake::db()))
}

fn officer_feed(crew: Option<i32>, remaining: u32, completed: u32) -> HudFeed {
    let fake = sta_content::fake::db();
    let mut builder = ContentDb::builder().profile(sta_content::Profile::Sta1Classic);
    for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
    for unit in fake.units() {
        let mut unit = unit.clone();
        if unit.odf == "fx_cruiser" {
            unit.build.list = vec![DefRef::new("fx_station"), DefRef::new("fx_frigate")];
            unit.a1_base_officers = Some(A1BaseOfficers { gain: 10, maximum_upgrades: 2, upgrade: fake.key("fx_station") });
        }
        if unit.odf == "fx_station" {
            unit.a1_officer_upgrade_gain = Some(5);
            unit.crew = Fixed::from_int(20);
            unit.build.cost = vec![Fixed::from_int(500), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO];
        }
        builder = builder.unit(unit);
    }
    let db = Arc::new(builder.build().unwrap());
    let mut feed = feed(&db);
    let mut view = (*feed.view).clone();
    view.players[0].resources[0] = Fixed::from_int(600);
    view.players[0].crew = crew.map(Fixed::from_int);
    feed.view = Arc::new(view);
    feed.production = vec![ProductionView {
        builder: EntityId(1), jobs: Vec::new(), site: None, portal: None, research: None,
        officer_upgrades: Some(OfficerUpgradeView { completed, remaining }),
    }];
    feed
}

#[test]
fn officer_quarter_uses_root_slot_authored_cost_and_queue_admission() {
    let feed = officer_feed(Some(25), 2, 0);
    let slots = ButtonSlots::a1_compat_from_header("").0;
    let top = control::buttons(&feed, Page::Top, &slots, None);
    let upgrade = top.iter().find(|b| b.cell == 9).expect("A1 root command");
    let key = feed.content.as_ref().unwrap().key("fx_station").unwrap();
    assert!(matches!(upgrade.act, Act::Build { what, site: false, .. } if what == key));
    assert_eq!(upgrade.look, Look::Ready);
    assert!(upgrade.tip.contains("500 dilithium, 20 crew"), "{}", upgrade.tip);
    assert!(top.iter().any(|b| b.act == Act::OpenBuild && b.cell != 9));
    assert!(matches!(crate::ui::hud::model::command(&feed, &upgrade.act), Some((CommandKind::Order(Order::Build { what, at: None, .. }), _)) if what == key));
    let nested = control::buttons(&feed, Page::Build, &slots, None);
    assert!(!nested.iter().any(|b| matches!(b.act, Act::Build { what, .. } if what == key)));
    assert!(nested.iter().any(|b| matches!(b.act, Act::Build { .. })), "ordinary build stays");

    let queued = officer_feed(None, 0, 0);
    let button = control::buttons(&queued, Page::Top, &slots, None).into_iter().find(|b| b.cell == 9).unwrap();
    assert_eq!(button.look, Look::Locked);
    assert!(button.tip.contains("short of: crew"), "{}", button.tip);
    assert!(crate::ui::hud::model::command(&queued, &button.act).is_none());
    let complete = officer_feed(Some(25), 0, 2);
    assert!(!control::buttons(&complete, Page::Top, &slots, None).iter().any(|b| matches!(b.act, Act::Build { what, .. } if what == key)));
    assert!(!control::buttons(&complete, Page::Build, &slots, None).iter().any(|b| matches!(b.act, Act::Build { what, .. } if what == key)));
}

#[test]
fn officer_quarter_moves_a_conflicting_ordinary_command_to_a_free_cell() {
    let feed = officer_feed(Some(25), 1, 0);
    let slots = ButtonSlots::a1_compat_from_header("").0
        .with(SlotCommand::Move, Some(10))
        .with(SlotCommand::Build, Some(1));
    let top = control::buttons(&feed, Page::Top, &slots, None);
    assert!(matches!(top.iter().find(|b| b.cell == 9).unwrap().act, Act::Build { .. }));
    assert!(top.iter().any(|b| b.act == Act::Target(TargetMode::Move) && b.cell != 9));
    assert!(top.iter().any(|b| b.act == Act::OpenBuild));
}

#[test]
fn top_page_puts_commands_in_the_header_slots() {
    let slots = ButtonSlots::from_header(HEADER).0;
    let b = control::buttons(&selection_feed(), Page::Top, &slots, None);
    let at = |slot: usize| b.iter().find(|b| b.cell == slot - 1).map(|b| b.act.clone());
    assert_eq!(at(9), Some(Act::Target(TargetMode::Move)));
    assert_eq!(at(11), Some(Act::Stop));
    assert_eq!(at(12), Some(Act::OpenOrders));
    assert_eq!(at(6), None, "orders-page commands are not on the top page");
    assert_eq!(at(8), None, "back is not on the top page");
    assert!(b.windows(2).all(|w| w[0].cell < w[1].cell));
}

#[test]
fn orders_page_has_its_slots_and_locks_what_the_sim_cannot_take() {
    let slots = ButtonSlots::from_header(HEADER).0;
    let b = control::buttons(&selection_feed(), Page::Orders, &slots, None);
    let at = |slot: usize| b.iter().find(|b| b.cell == slot - 1).cloned();
    assert_eq!(at(2).unwrap().act, Act::Order(UnitOrder::Scout));
    assert_eq!(at(2).unwrap().look, Look::Ready);
    assert_eq!((at(4).unwrap().act, at(4).unwrap().look), (Act::Target(TargetMode::Patrol), Look::Ready));
    assert_eq!((at(9).unwrap().act, at(9).unwrap().look), (Act::Target(TargetMode::Guard), Look::Ready));
    assert_eq!((at(6).unwrap().act, at(6).unwrap().look), (Act::Alert(AlertState::Red), Look::Ready));
    assert_eq!(at(8).unwrap().act, Act::Back);
    assert_eq!(at(7), None, "cancel belongs to the build page");
    let none = control::buttons(&HudFeed::default(), Page::Orders, &slots, None);
    assert!(none.is_empty(), "nothing selected: no grid");
}

#[test]
fn a_header_without_keys_gives_an_empty_grid() {
    assert!(control::buttons(&selection_feed(), Page::Top, &ButtonSlots::default(), None).is_empty());
}

#[test]
fn a1_compat_stock_slots_show_selected_unit_commands() {
    let slots = ButtonSlots::a1_compat_from_header("").0;
    let b = control::buttons(&selection_feed(), Page::Top, &slots, None);
    let at = |slot: usize| b.iter().find(|b| b.cell == slot - 1).map(|b| b.act.clone());
    assert_eq!(at(1), Some(Act::Target(TargetMode::Move)));
    assert_eq!(at(2), Some(Act::Target(TargetMode::Attack)));
    assert_eq!(at(3), Some(Act::Stop));
    assert_eq!(at(5), Some(Act::OpenOrders));
}

#[test]
fn clicking_slots_issues_orders_through_the_shared_path_and_pages() {
    let mut app = app(4.0 / 3.0);
    let stop = cell(&mut app, |a| *a == Act::Stop);
    press(&mut app, stop);
    let sent = std::mem::take(&mut app.world_mut().resource_mut::<CommandQueue>().0);
    assert!(matches!(sent.as_slice(), [CommandKind::Order(Order::Stop { units })] if units == &[EntityId(1)]), "{sent:?}");

    let orders = cell(&mut app, |a| *a == Act::OpenOrders);
    press(&mut app, orders);
    assert_eq!(app.world().resource::<HudState>().page, Page::Orders);
    assert!(acts(&mut app).contains(&Act::Order(UnitOrder::Scout)));
    assert!(!acts(&mut app).contains(&Act::Stop), "the Orders page replaces the top page");
    let scout = cell(&mut app, |a| *a == Act::Order(UnitOrder::Scout));
    press(&mut app, scout);
    let sent = std::mem::take(&mut app.world_mut().resource_mut::<CommandQueue>().0);
    assert!(matches!(sent.as_slice(), [CommandKind::Order(Order::Scout { .. })]), "{sent:?}");

    let back = cell(&mut app, |a| *a == Act::Back);
    press(&mut app, back);
    assert_eq!(app.world().resource::<HudState>().page, Page::Top);
    assert!(acts(&mut app).contains(&Act::Stop));
}

#[test]
fn stand_down_button_and_shortcut_issue_the_same_order() {
    let mut app = app(4.0 / 3.0);
    app.insert_resource(feed(&a1_db()))
        .init_resource::<crate::shared::keys::KeyBindings>();
    app.update();
    let slot = cell(&mut app, |a| *a == Act::Order(UnitOrder::StandDown));
    press(&mut app, slot);
    let clicked = std::mem::take(&mut app.world_mut().resource_mut::<CommandQueue>().0);
    assert_eq!(clicked, [CommandKind::Order(Order::StandDown { units: vec![EntityId(1)] })]);

    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(KeyCode::ShiftRight);
        keys.press(KeyCode::KeyS);
    }
    app.update();
    assert_eq!(app.world().resource::<CommandQueue>().0, clicked);
}

#[test]
fn the_orders_page_closes_when_the_selection_goes() {
    let mut app = app(4.0 / 3.0);
    app.world_mut().resource_mut::<HudState>().page = Page::Orders;
    app.world_mut().resource_mut::<HudFeed>().selected.clear();
    app.update();
    app.update();
    assert_eq!(app.world().resource::<HudState>().page, Page::Top);
    assert!(acts(&mut app).is_empty());
}

#[test]
fn the_body_is_built_for_armada_one_only() {
    let mut app = app(16.0 / 9.0);
    assert_eq!(app.world_mut().query_filtered::<(), With<StockBody>>().iter(app.world()).count(), 1);
    assert!(!acts(&mut app).is_empty());
}

#[test]
fn emblem_names_follow_the_race_name_or_stem() {
    assert_eq!(super::info::emblem_names("federation"), ["federation_icon"]);
    assert_eq!(super::info::emblem_names("kli")[1], "klingon_icon");
    assert!(super::info::emblem_names("").is_empty());
}

#[test]
fn changing_energy_and_crew_patches_in_place_and_keeps_the_buttons() {
    let mut app = app(4.0 / 3.0);
    let set = |app: &mut App, energy: i32, crew: i32| {
        let mut feed = app.world_mut().resource_mut::<HudFeed>();
        let unit = &mut Arc::make_mut(&mut feed.view).units[0];
        unit.energy = Some([Fixed::from_int(energy), Fixed::from_int(100)]);
        unit.crew = Some([Fixed::from_int(crew), Fixed::from_int(100)]);
    };
    set(&mut app, 40, 90);
    app.update();
    app.update();
    let buttons = |app: &mut App| {
        let mut v: Vec<Entity> = app.world_mut().query_filtered::<Entity, With<GridCell>>().iter(app.world()).collect();
        v.sort();
        v
    };
    let crew_text = |app: &mut App| {
        app.world_mut().query_filtered::<&crate::render::sprite_font::SpriteText, With<super::info::CrewText>>().iter(app.world()).map(|t| t.text.clone()).collect::<Vec<_>>()
    };
    let before = buttons(&mut app);
    assert!(!before.is_empty());
    assert_eq!(crew_text(&mut app), ["90/100"]);
    set(&mut app, 41, 89);
    app.update();
    app.update();
    assert_eq!(buttons(&mut app), before, "the buttons are not respawned when energy or crew change");
    assert_eq!(crew_text(&mut app), ["89/100"], "the crew readout is patched in place");
}

/// #1501: the CREW label is centred both ways in its authored rectangle, not started at its left edge.
#[test]
fn the_crew_label_is_centred_in_its_cfg_rectangle() {
    use crate::render::sprite_font::SpriteTextStyle;
    use crate::render::stock_font::{HAlign, VAlign};
    for aspect in [4.0 / 3.0, 16.0 / 9.0] {
        let mut app = app(aspect);
        Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).units[0].crew =
            Some([Fixed::from_int(90), Fixed::from_int(100)]);
        app.update();
        app.update();
        let world = app.world_mut();
        let mut texts = world.query::<(&crate::render::sprite_font::SpriteText, &SpriteTextStyle)>();
        let place = texts.iter(world).find(|(t, _)| t.text == "CREW").expect("the label").1.place.expect("placed");
        assert_eq!((place.h, place.v), (HAlign::Centre, VAlign::Centre), "{aspect}");
        // The rectangle is the sheet's own (30 x 11 units), at the HUD's one scale: not narrowed.
        assert!((place.rect.x / place.rect.y - 30.0 / 11.0).abs() < 0.01, "{aspect}: {:?}", place.rect);
    }
}

/// The authored crew label colour and the compatibility renderer's green amount.
#[test]
fn the_crew_label_uses_its_cfg_colour_and_the_amount_is_green() {
    let mut app = app(4.0 / 3.0);
    let (cfg, _) = GuiCfg::parse("crew.cfg", &CFG.replace("infoSingleCrewTextColor = 0 1 0", "infoSingleCrewTextColor = 1 1 1"));
    app.world_mut().resource_mut::<HudConfig>().gui = Some(cfg.layout_auto());
    {
        let mut feed = app.world_mut().resource_mut::<HudFeed>();
        let unit = &mut Arc::make_mut(&mut feed.view).units[0];
        unit.crew = Some([Fixed::from_int(90), Fixed::from_int(100)]);
    }
    app.update();
    app.update();
    let texts: Vec<(String, Color)> = app.world_mut().query::<&crate::render::sprite_font::SpriteText>().iter(app.world()).map(|t| (t.text.clone(), t.color)).collect();
    let green = Color::srgba(0.0, 1.0, 0.0, 1.0);
    let white = Color::srgb(1.0, 1.0, 1.0);
    assert!(texts.iter().any(|(t, c)| t == "CREW" && *c == white), "{texts:?}");
    assert!(texts.iter().any(|(t, c)| t == "90/100" && *c == green), "{texts:?}");
}

#[test]
fn absent_identity_colours_use_black_and_the_class_has_its_panel_piece() {
    let mut app = app(4.0 / 3.0);
    let cfg = CFG.replace("infoSingleCrewTextColor = 0 1 0", "");
    let sheet = format!("{cfg}\ninfoSingleBackground=\"single_background\"\ninfoSingleBackgroundSize=1\ninfoSingleBackground_0=90 12 112 11\n");
    let (cfg, warnings) = GuiCfg::parse("a1_text.cfg", &sheet);
    assert!(warnings.is_empty(), "{warnings:?}");
    app.world_mut().resource_mut::<HudConfig>().gui = Some(cfg.layout_auto());
    Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).units[0].crew =
        Some([Fixed::from_int(90), Fixed::from_int(100)]);
    app.update();
    app.update();

    let world = app.world_mut();
    let mut texts = world.query::<&crate::render::sprite_font::SpriteText>();
    assert!(texts.iter(world).any(|t| t.text == "CREW" && t.color == Color::BLACK));
    assert!(world.query::<&GuiImage>().iter(world).any(|i| i.names == ["single_background"]));
}

#[test]
fn status_uses_authored_tracks_and_live_shield_and_team_tints() {
    use super::info::LiveTint;
    use crate::shared::team_colours::TeamColours;

    let mut app = app(4.0 / 3.0);
    let extras = "infoSingleRaceIconArea=34 13 60 13\ninfoSingleRaceIconDisplayArea=55 13 19 13\ninfoSingleShieldBarDisableColor=0.2 0.3 0.4\n";
    let (cfg, warnings) = GuiCfg::parse("tints.cfg", &format!("{CFG}{extras}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    app.world_mut().resource_mut::<HudConfig>().gui = Some(cfg.layout_auto());
    let owner = PlayerId(1);
    let team = Color::srgb(0.25, 0.5, 1.0);
    app.insert_resource(TeamColours::default().with_local_colour(owner, team, &[owner]));
    let set_shields = |app: &mut App, shields: i32| {
        let mut feed = app.world_mut().resource_mut::<HudFeed>();
        Arc::make_mut(&mut feed.view).units[0].shields[0] = [Fixed::from_int(shields), Fixed::from_int(100)];
    };
    set_shields(&mut app, 25);
    app.update();
    app.update();

    let mut query = app.world_mut().query::<(Entity, &GuiImage, Option<&LiveTint>)>();
    let mut shield = None;
    let mut race_layers = 0;
    let mut track = false;
    for (entity, image, tint) in query.iter(app.world()) {
        match tint {
            Some(LiveTint::Shield(_)) => {
                assert_eq!(image.color, Color::srgb(0.75, 0.25, 0.0));
                shield = Some(entity);
            }
            Some(LiveTint::Race(_)) => {
                assert_eq!(image.color, team);
                race_layers += 1;
            }
            None if image.names.iter().any(|name| name == "large_shield_bar") => {
                assert_eq!(image.color, Color::srgb(0.2, 0.3, 0.4));
                track = true;
            }
            _ => {}
        }
    }
    assert!(track);
    assert_eq!(race_layers, 2);
    let shield = shield.expect("shield fill");
    set_shields(&mut app, 75);
    app.update();
    assert_eq!(app.world().get::<GuiImage>(shield).unwrap().color, Color::srgb(0.25, 0.75, 0.0));
}

fn find<C: Component>(app: &mut App, f: impl Fn(&C) -> bool) -> Vec<Entity> {
    app.world_mut().query::<(Entity, &C)>().iter(app.world()).filter(|(_, c)| f(c)).map(|(e, _)| e).collect()
}

fn with_view(mut app: App) -> App {
    app.world_mut().insert_resource(crate::render::action_camera::ActionView { image: Handle::default() });
    app.world_mut().insert_resource(crate::render::action_camera::ActionSubject(Some(EntityId(1))));
    let unit = app.world_mut().spawn_empty().id();
    app.world_mut().insert_resource(crate::sim_link::SimEntities([(EntityId(1), unit)].into_iter().collect()));
    // Rebuild the body with the picture's resource in place.
    app.world_mut().resource_mut::<HudConfig>().aspect += 0.001;
    app.update();
    app.update();
    app
}

#[test]
fn the_window_has_comm_and_menu_at_their_cfg_places_inside_the_panel_on_every_aspect() {
    use crate::ui::hud::stock::buttons::PanelButton;
    use crate::shared::widgets::WidgetState;
    for aspect in [4.0 / 3.0, 16.0 / 9.0, 21.0 / 9.0] {
        let mut app = app(aspect);
        let layout = app.world().resource::<StockState>().layout.clone().expect("layout");
        let panel = layout.panel("cinematic").unwrap();
        let mut q = app.world_mut().query::<(&PanelButton, &Node, &WidgetState)>();
        let buttons: Vec<_> = q.iter(app.world()).filter(|(a, ..)| matches!(a, PanelButton::Menu | PanelButton::Unavailable)).collect();
        // Only the window's two buttons exist on the Armada I sheet (the Armada II panel buttons are not drawn).
        assert_eq!(buttons.len(), 2, "{aspect}");
        for (_, node, _) in &buttons {
            let (Val::Px(x), Val::Px(y), Val::Px(w), Val::Px(h)) = (node.left, node.top, node.width, node.height) else { panic!("px") };
            let r = R::new(x, y, w, h);
            assert!(r.x >= panel.x && r.y >= panel.y && r.right() <= panel.right() && r.bottom() <= panel.bottom(), "{aspect}: inside the panel");
            assert!(r.x >= layout.hud.x && r.right() <= layout.hud.right(), "{aspect}: inside the sheet group");
        }
        let at = |key: &str| layout.at(Vec2::new(panel.x, panel.y), key).unwrap();
        let rects: Vec<R> = buttons.iter().map(|(_, n, _)| { let (Val::Px(x), Val::Px(y), Val::Px(w), Val::Px(h)) = (n.left, n.top, n.width, n.height) else { unreachable!() }; R::new(x, y, w, h) }).collect();
        assert!(rects.contains(&at("cinematicMenuButtonArea")) && rects.contains(&at("cinematicCommButtonArea")));
        let state_of = |act: PanelButton| buttons.iter().find(|(a, ..)| **a == act).map(|(_, _, s)| **s);
        assert_eq!(state_of(PanelButton::Menu), Some(WidgetState::Normal));
        assert_eq!(state_of(PanelButton::Unavailable), Some(WidgetState::Disabled), "no comm menu in single player");
    }
}

#[test]
fn menu_opens_the_in_game_menu_and_comm_does_nothing() {
    use crate::ui::hud::stock::buttons::PanelButton;
    use crate::ui::ingame_menu::OpenInGameMenu;
    let mut app = app(16.0 / 9.0);
    let menu = find::<PanelButton>(&mut app, |b| *b == PanelButton::Menu);
    let comm = find::<PanelButton>(&mut app, |b| *b == PanelButton::Unavailable);
    assert_eq!((menu.len(), comm.len()), (1, 1));
    press(&mut app, comm[0]);
    assert_eq!(app.world().resource::<Messages<OpenInGameMenu>>().len(), 0, "a disabled button sends nothing");
    press(&mut app, menu[0]);
    assert_eq!(app.world().resource::<Messages<OpenInGameMenu>>().len(), 1);
}

#[test]
fn the_network_comm_button_can_change_diplomacy_and_gift_with_no_ship_selected() {
    use crate::shared::text_entry::{CheatInput, ChatTarget};
    use crate::ui::hud::stock::buttons::PanelButton;
    use crate::ui::ingame_menu::NetworkedMatch;
    use sta_sim::setup::{ArmadaOneDiplomacy, GameOptions, GameSetup};
    use sta_sim::view::Relation;
    use sta_sim::Sim;

    let mut app = app(16.0 / 9.0);
    let opponent = PlayerId(2);
    {
        let mut feed = app.world_mut().resource_mut::<HudFeed>();
        feed.selected.clear();
        let local = feed.player;
        let mut options = GameOptions::default();
        options.armada_one_diplomacy = Some(ArmadaOneDiplomacy::Alliances);
        let content = Arc::new(ContentDb::builder().profile(sta_content::Profile::Sta1Classic).build().unwrap());
        let sim = Sim::from_setup(&GameSetup {
            seed: 1, content, map: Arc::new(sta_content::MapDef::empty()),
            players: Vec::new(), options,
        });
        let view = Arc::make_mut(&mut feed.view);
        view.armada_one_victory = sim.view().armada_one_victory;
        let players = &mut view.players;
        let local_relations = &mut players.iter_mut().find(|player| player.id == local).unwrap().relations;
        local_relations.retain(|&(peer, _)| peer != opponent);
        local_relations.push((opponent, Relation::Neutral));
        players.push(PlayerView {
            id: opponent, team: TeamId(2), resources: Vec::new(), officers: [Fixed::ZERO; 2],
            eliminated: false, relations: vec![(local, Relation::Neutral)], crew: None,
        });
    }
    app.insert_resource(NetworkedMatch);
    app.init_resource::<CheatInput>();
    app.update();
    let comm = find::<PanelButton>(&mut app, |b| *b == PanelButton::Communications);
    assert_eq!(comm.len(), 1);
    press(&mut app, comm[0]);
    let allied_victory = cell(&mut app, |act| *act == Act::SetAlliedVictory(true));
    press(&mut app, allied_victory);
    let allies = cell(&mut app, |act| *act == Act::ChatTarget(ChatTarget::Allies));
    press(&mut app, allies);
    assert_eq!(app.world().resource::<CheatInput>().chat_target, ChatTarget::Allies);
    let peer = cell(&mut app, |act| *act == Act::Communications(Some(opponent)));
    press(&mut app, peer);
    assert_eq!(app.world().resource::<HudState>().page, Page::Communications(Some(opponent)));
    let private = cell(&mut app, |act| *act == Act::ChatTarget(ChatTarget::Private(opponent)));
    press(&mut app, private);
    assert_eq!(app.world().resource::<CheatInput>().chat_target, ChatTarget::Private(opponent));

    let ally = cell(&mut app, |act| *act == Act::SetDiplomacy(opponent, Relation::Ally));
    press(&mut app, ally);
    let gift = cell(&mut app, |act| matches!(act, Act::GiftResource { to, slot: 0, amount: 100 } if *to == opponent));
    press(&mut app, gift);
    let queue = &app.world().resource::<CommandQueue>().0;
    assert!(queue.contains(&CommandKind::Order(Order::SetAlliedVictory(true))));
    assert!(queue.contains(&CommandKind::Order(Order::SetDiplomacy { to: opponent, relation: Relation::Ally })));
    assert!(queue.contains(&CommandKind::Order(Order::GiftResource { to: opponent, slot: 0, amount: Fixed::from_int(100) })));

    app.world_mut().remove_resource::<NetworkedMatch>();
    app.update();
    assert_eq!(app.world().resource::<HudState>().page, Page::Top);
}

#[test]
fn the_picture_is_drawn_in_the_display_area_and_a_click_goes_to_the_subject() {
    use crate::input::select::CameraFocus;
    use crate::render::action_camera::ActionPicture;
    let mut app = with_view(app(16.0 / 9.0));
    let layout = app.world().resource::<StockState>().layout.clone().unwrap();
    let panel = layout.panel("cinematic").unwrap();
    let picture = app.world_mut().query_filtered::<(Entity, &Node), With<ActionPicture>>().iter(app.world()).map(|(e, n)| (e, n.clone())).collect::<Vec<_>>();
    assert_eq!(picture.len(), 1);
    // #1073: the shared window code left the Armada I buttons in place.
    let buttons = app.world_mut().query::<&crate::ui::hud::stock::buttons::PanelButton>().iter(app.world()).filter(|b| matches!(b, crate::ui::hud::stock::buttons::PanelButton::Menu | crate::ui::hud::stock::buttons::PanelButton::Unavailable)).count();
    assert_eq!(buttons, 2, "the Armada I window keeps its COMM and MENU buttons");
    let want = layout.at(Vec2::new(panel.x, panel.y), "cinematicDisplayArea").unwrap();
    assert_eq!((picture[0].1.left, picture[0].1.width), (Val::Px(want.x), Val::Px(want.w)));
    press(&mut app, picture[0].0);
    let focus: Vec<_> = app.world_mut().resource_mut::<Messages<CameraFocus>>().drain().collect();
    assert_eq!(focus.len(), 1, "one click, one move");
    // The subject leaves sight (the renderer no longer has it): the click moves nothing.
    app.world_mut().resource_mut::<crate::sim_link::SimEntities>().0.clear();
    press(&mut app, picture[0].0);
    assert_eq!(app.world_mut().resource_mut::<Messages<CameraFocus>>().drain().count(), 0, "no jump to an unseen unit");
}

#[test]
fn without_the_action_view_resource_there_is_no_picture_node() {
    use crate::render::action_camera::ActionPicture;
    let mut app = app(4.0 / 3.0);
    assert_eq!(app.world_mut().query_filtered::<(), With<ActionPicture>>().iter(app.world()).count(), 0);
}

// ---- the speed rail's TRANSPORT button (the sheet's rail numbers above are made up for the test, not any install's)

use sta_content::Profile;
use sta_sim::view::{UnitFlags, UnitView};
use super::speed;

/// `fake::db()`'s units under Armada I's game family (every crewed craft may transport).
fn a1_db() -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(Profile::Sta1Classic).features(Profile::Sta1Classic.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        b = b.unit(u.clone());
    }
    Arc::new(b.build().unwrap())
}

/// Own cruiser 1 with `crew` of 50 (None: no crew in the view), enemy cruiser 2 with 30 of 50.
fn rail_feed(crew: Option<i32>) -> HudFeed {
    let db = a1_db();
    let unit = |id: u32, owner: u8, x: f32, c: Option<[Fixed; 2]>| UnitView {
        id: EntityId(id), def: db.key("fx_cruiser").unwrap(), owner: PlayerId(owner), pos: sta_sim::Vec3::from_f32([x, 0.0, 0.0]),
        heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO, hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4], crew: c,
        energy: None, autonomy: None, flags: UnitFlags::SELECTABLE, progress: None,
    };
    let view = sta_sim::WorldView {
        units: vec![
            unit(1, 1, 0.0, crew.map(|c| [Fixed::from_int(c), Fixed::from_int(50)])),
            unit(2, 2, 100.0, Some([Fixed::from_int(30), Fixed::from_int(50)])),
        ],
        players: vec![
            PlayerView { crew: None, id: PlayerId(1), team: TeamId(1), resources: Vec::new(), officers: [Fixed::ZERO; 2], eliminated: false, relations: Vec::new() },
            PlayerView { crew: None, id: PlayerId(2), team: TeamId(2), resources: Vec::new(), officers: [Fixed::ZERO; 2], eliminated: false, relations: Vec::new() },
        ],
        ..Default::default()
    };
    HudFeed { view: Arc::new(view), player: PlayerId(1), selected: vec![EntityId(1)], content: Some(db), ..Default::default() }
}

fn special_rail_feed(kind: A1SpecialKind, button_slot: u8) -> HudFeed {
    let mut weapon = WeaponDef::new("gtest", "special", WeaponKind::Beam);
    weapon.a1_special = Some(A1SpecialDef::new(kind));
    weapon.raw = sta_odf::resolve("gtest.odf", &mut |_| Some(format!(
        "buttonSlot = {button_slot}\nwpnName = \"Test ability\"\ntooltip = \"Test tip (^F^2)\"\nverboseTooltip = \"Test detail\"\n"
    ))).unwrap().into();
    let mut craft = UnitDef::new("test_craft", "craft");
    craft.hardpoints.push(Hardpoint { weapon: DefRef::new("gtest"), node: String::new(), arc: None });
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic)
        .features(Profile::Sta1Classic.features()).weapon(weapon).unit(craft).build().unwrap());
    let view = sta_sim::WorldView {
        units: vec![UnitView {
            id: EntityId(1), def: db.key("test_craft").unwrap(), owner: PlayerId(1), pos: sta_sim::Vec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO, hull: [Fixed::ONE; 2],
            shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE, progress: None,
        }],
        players: vec![PlayerView { crew: None, id: PlayerId(1), team: TeamId(1), resources: Vec::new(), officers: [Fixed::ZERO; 2], eliminated: false, relations: Vec::new() }],
        ..Default::default()
    };
    HudFeed { view: Arc::new(view), player: PlayerId(1), selected: vec![EntityId(1)], content: Some(db), ..Default::default() }
}

fn a2_special_feed(effect: A2Effect, target: A2Target, button_slot: Option<u8>) -> HudFeed {
    let fake = sta_content::fake::db();
    let mut weapon = WeaponDef::new("a2_test", "special", WeaponKind::Beam);
    weapon.a2_special = Some(A2SpecialDef {
        target, effect, duration: 1, flight: 0, max_targets: 1,
        hit_condition: 0, projectile: false,
    });
    weapon.raw = sta_odf::resolve("a2_test.odf", &mut |_| Some(
        button_slot.map_or(String::new(), |slot| format!("buttonSlot = {slot}\n"))
    )).unwrap().into();
    let mut builder = ContentDb::builder().profile(Profile::Sta1Classic)
        .features(Profile::Sta1Classic.features()).weapon(weapon);
    for original in fake.weapons() { builder = builder.weapon(original.clone()); }
    for original in fake.units() {
        let mut unit = original.clone();
        if unit.odf == "fx_cruiser" {
            unit.hardpoints.push(Hardpoint { weapon: DefRef::new("a2_test"), node: String::new(), arc: None });
        }
        builder = builder.unit(unit);
    }
    let db = Arc::new(builder.build().unwrap());
    feed(&db)
}

/// Authored craft: `sd_first` mounts a self-destruct as its first special, `sd_second` as its
/// second (behind a rail special), `plain` none; `sd_base` is a station mounting one.
fn self_destruct_feed(selected: &[u32]) -> HudFeed {
    let special = |name: &str, effect: A2Effect, slot: Option<u8>| {
        let mut w = WeaponDef::new(name, "special", WeaponKind::Beam);
        w.a2_special = Some(A2SpecialDef { target: A2Target::Immediate, effect, duration: 30, flight: 0, max_targets: 1, hit_condition: 0, projectile: false });
        w.raw = sta_odf::resolve(&format!("{name}.odf"), &mut |_| Some(slot.map_or(String::new(), |n| format!("buttonSlot = {n}\n")))).unwrap().into();
        w
    };
    let unit = |name: &str, class: &str, mounts: &[&str]| {
        let mut u = UnitDef::new(name, class);
        u.hardpoints = mounts.iter().map(|m| Hardpoint { weapon: DefRef::new(*m), node: String::new(), arc: None }).collect();
        u
    };
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic).features(Profile::Sta1Classic.features())
        .weapon(special("sd", A2Effect::SelfDestruct(Fixed::from_int(60)), Some(0)))
        .weapon(special("myo", A2Effect::Myotron, Some(1)))
        .unit(unit("sd_first", "craft", &["sd"]))
        .unit(unit("sd_second", "craft", &["myo", "sd"]))
        .unit(unit("plain", "craft", &[]))
        .unit(unit("sd_base", "starbase", &["sd"]))
        .build().unwrap());
    let view_unit = |id: u32, def: &str| UnitView {
        id: EntityId(id), def: db.key(def).unwrap(), owner: PlayerId(1), pos: sta_sim::Vec3::from_f32([id as f32 * 100.0, 0.0, 0.0]),
        heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO, hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4], crew: None,
        energy: None, autonomy: None, flags: UnitFlags::SELECTABLE, progress: None,
    };
    let view = sta_sim::WorldView {
        units: vec![view_unit(1, "sd_first"), view_unit(2, "sd_second"), view_unit(3, "plain"), view_unit(4, "sd_base")],
        players: vec![PlayerView { crew: None, id: PlayerId(1), team: TeamId(1), resources: Vec::new(), officers: [Fixed::ZERO; 2], eliminated: false, relations: Vec::new() }],
        ..Default::default()
    };
    HudFeed { view: Arc::new(view), player: PlayerId(1), selected: selected.iter().map(|&id| EntityId(id)).collect(), content: Some(db), ..Default::default() }
}

#[test]
fn self_destruct_toggles_every_unit_that_mounts_one_at_its_own_slot() {
    let slots = ButtonSlots::from_header("int BUTTON_LOCATION_ORDER_SELF_DESTRUCT = 2;").0;
    let self_destruct = |feed: &HudFeed| control::buttons(feed, Page::Orders, &slots, None).into_iter().find(|b| b.cell == 1);

    let mixed = self_destruct_feed(&[1, 2, 3]);
    let button = self_destruct(&mixed).expect("a mixed selection has the control");
    assert_eq!((button.act.clone(), button.look), (Act::SelfDestruct, Look::Ready));
    assert_eq!(button.sprite_names, ["b_gselfdes"]);
    let sent = crate::ui::hud::model::press_commands(&mixed, &button.act);
    let orders: Vec<_> = sent.iter().map(|(kind, _)| match kind {
        CommandKind::Order(Order::Special { units, slot, target: sta_sim::command::Target::None }) => (units.clone(), *slot),
        other => panic!("{other:?}"),
    }).collect();
    assert_eq!(orders, [(vec![EntityId(1)], 0), (vec![EntityId(2)], 1)], "one order per slot, the plain craft left out");

    assert_eq!(self_destruct(&self_destruct_feed(&[3])), None, "nobody mounts one: no control");
    let base = self_destruct_feed(&[4]);
    assert_eq!(self_destruct(&base).map(|b| (b.act, b.look)), Some((Act::SelfDestruct, Look::Ready)), "a station mounting one has it");
    assert!(matches!(crate::ui::hud::model::press_commands(&base, &Act::SelfDestruct).as_slice(),
        [(CommandKind::Order(Order::Special { slot: 0, .. }), units)] if units == &[EntityId(4)]));
    assert!(speed::buttons(&self_destruct_feed(&[1]), None).is_empty(), "the self-destruct stays off the speed rail");
}

#[test]
fn a2_gate_and_tractor_use_authored_rail_slots_and_target_rules() {
    let gate = a2_special_feed(A2Effect::TranswarpGate, A2Target::Point, Some(3));
    let button = speed::buttons(&gate, None).into_iter().find(|b| b.cell == speed::RAIL_BASE + 2)
        .expect("gate rail button");
    assert_eq!(button.act, Act::Target(TargetMode::RailSpecial(2)));
    assert_eq!(button.look, Look::Ready);

    let tractor = a2_special_feed(A2Effect::TractorBeam(Fixed::from_int(80)), A2Target::Entity, Some(4));
    let button = speed::buttons(&tractor, None).into_iter().find(|b| b.cell == speed::RAIL_BASE + 3)
        .expect("tractor rail button");
    assert_eq!(button.act, Act::Target(TargetMode::RailSpecial(3)));
    assert_eq!(button.look, Look::Ready);
}

#[test]
fn shared_specials_use_armada_i_rail_slots_and_target_modes() {
    let area = a2_special_feed(A2Effect::Myotron, A2Target::Immediate, Some(1));
    let button = speed::buttons(&area, None).remove(0);
    assert_eq!(button.cell, speed::RAIL_BASE);
    assert_eq!(button.act, Act::RailSpecial(0));

    let aimed = a2_special_feed(A2Effect::Polaron, A2Target::Entity, Some(2));
    let button = speed::buttons(&aimed, None).remove(0);
    assert_eq!(button.cell, speed::RAIL_BASE + 1);
    assert_eq!(button.act, Act::Target(TargetMode::RailSpecial(1)));
}

#[test]
fn special_rail_uses_authored_slot_and_f2_issues_its_sim_slot() {
    let feed = special_rail_feed(A1SpecialKind::Mines, 2);
    let b = speed::buttons(&feed, None);
    assert_eq!(b.len(), 1);
    assert_eq!(b[0].cell, speed::RAIL_BASE + 1);
    assert_eq!(b[0].sprite_names, ["b_gtest"]);
    assert_eq!(b[0].tip, "Test tip (F2)");
    assert_eq!(b[0].act, Act::RailSpecial(1));
    let mut app = rail_app(feed);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::F2);
    app.update();
    assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(),
        [CommandKind::Order(Order::Special { slot: 0, target: sta_sim::command::Target::None, .. })]));
}

#[test]
fn rail_specials_use_each_ships_own_slot_including_an_assimilated_provider() {
    let mut feed = special_rail_feed(A1SpecialKind::Mines, 2);
    let source = feed.content.as_ref().unwrap();
    let mine = source.weapon(source.key("gtest").unwrap()).unwrap().clone();
    let first = source.unit(source.key("test_craft").unwrap()).unwrap().clone();
    let mut second = UnitDef::new("test_borg", "craft");
    let mut hidden = WeaponDef::new("hidden_detector", "special", WeaponKind::Beam);
    hidden.a1_special = Some(A1SpecialDef::new(A1SpecialKind::DetectCloak));
    second.hardpoints.push(Hardpoint { weapon: DefRef::new("hidden_detector"), node: String::new(), arc: None });
    let empty = UnitDef::new("test_empty", "craft");
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic)
        .features(Profile::Sta1Classic.features()).unit(first).unit(second).unit(empty)
        .weapon(mine).weapon(hidden).build().unwrap());
    let view = Arc::make_mut(&mut feed.view);
    view.units[0].def = db.key("test_craft").unwrap();
    for (id, name) in [(2, "test_borg"), (3, "test_empty")] {
        view.units.push(UnitView { id: EntityId(id), def: db.key(name).unwrap(), ..view.units[0].clone() });
    }
    view.a1_specials.assimilated = vec![(EntityId(2), db.key("gtest").unwrap())];
    feed.content = Some(db);
    feed.selected = vec![EntityId(3), EntityId(1), EntityId(2)];

    let button = speed::buttons(&feed, None).remove(0);
    assert_eq!((button.cell, button.look), (speed::RAIL_BASE + 1, Look::Ready));
    let commands = crate::ui::hud::model::press_commands(&feed, &button.act);
    assert!(matches!(commands.as_slice(), [
        (CommandKind::Order(Order::Special { slot: 0, .. }), first),
        (CommandKind::Order(Order::Special { slot: 1, .. }), second),
    ] if first == &[EntityId(1)] && second == &[EntityId(2)]));
}

#[test]
fn regular_and_phase_cloak_supply_their_authored_rail_buttons() {
    for (class, position) in [("cloakingdevice", 5), ("phasecloakdevice", 1)] {
        let mut feed = special_rail_feed(A1SpecialKind::Mines, position);
        let source = feed.content.as_ref().unwrap();
        let craft = source.unit(source.key("test_craft").unwrap()).unwrap().clone();
        let mut cloak = WeaponDef::new("gtest", class, WeaponKind::Beam);
        cloak.raw = source.weapon(source.key("gtest").unwrap()).unwrap().raw.clone();
        let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic)
            .features(Profile::Sta1Classic.features()).unit(craft).weapon(cloak).build().unwrap());
        let unit = &mut Arc::make_mut(&mut feed.view).units[0];
        unit.def = db.key("test_craft").unwrap();
        unit.flags = unit.flags.with(UnitFlags::CLOAKED, true);
        feed.content = Some(db);

        let button = speed::buttons(&feed, None).remove(0);
        assert_eq!((button.cell, button.act.clone()), (
            speed::RAIL_BASE + usize::from(position - 1), Act::RailSpecial(position - 1),
        ));
        assert!(speed::special_active(&feed, position - 1));
        assert!(matches!(crate::ui::hud::model::press_commands(&feed, &button.act).as_slice(),
            [(CommandKind::Order(Order::Special { slot: 0, .. }), units)] if units == &[EntityId(1)]));
    }
}

#[test]
fn passive_detector_has_no_button_and_f5_arms_stasis_point() {
    assert!(speed::buttons(&special_rail_feed(A1SpecialKind::DetectCloak, 0), None).is_empty());
    let mut app = rail_app(special_rail_feed(A1SpecialKind::Stasis, 5));
    let ability = speed::buttons(app.world().resource::<HudFeed>(), None);
    assert_eq!(ability[0].act, Act::Target(TargetMode::RailSpecial(4)));
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::F5);
    app.update();
    assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::RailSpecial(4)));
    assert!(app.world().resource::<CommandQueue>().0.is_empty());
}

fn rail_app(f: HudFeed) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_sets(&mut app);
    app.insert_resource(UiProfile::Armada1)
        .insert_resource(HudConfig { gui: Some(layout_cfg()), aspect: 4.0 / 3.0, fit_scale: false, ..default() })
        .insert_resource(f)
        .insert_resource(ExternalFeed)
        .insert_resource(Selection(vec![EntityId(1)]))
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<crate::shared::keys::KeyBindings>()
        .add_plugins(HudPlugin);
    app.world_mut().resource_mut::<StockState>().slots = Some(ButtonSlots::from_header(HEADER).0);
    app.update();
    app.update();
    app
}

#[test]
fn the_rail_positions_come_from_the_sheet_keys() {
    let l = StockLayout::new(&layout_cfg(), Vec2::new(640.0, 480.0));
    // Origin (100, 200); a button advances by its width and the gap (24 + 5), the separator by its own
    // width and the gap (6 + 5); position 5 is the separator, position 6 transport.
    assert_eq!(speed::rect(&l, 0), Some(R::new(110.0, 206.0, 24.0, 20.0)));
    assert_eq!(speed::rect(&l, 4), Some(R::new(226.0, 206.0, 24.0, 20.0)));
    assert_eq!(speed::rect(&l, 5), Some(R::new(255.0, 206.0, 6.0, 30.0)));
    assert_eq!(speed::rect(&l, 6), Some(R::new(266.0, 206.0, 24.0, 20.0)));
    assert_eq!(speed::rect(&l, 7), None);
    assert_eq!(speed::separator(&l).map(|(_, name)| name), Some("sep_sprite".to_owned()));
    // Inside the panel, and on 16:9 the same shape under the one factor.
    assert!(speed::rect(&l, 6).unwrap().right() <= l.panel("speed").unwrap().right());
    let w = StockLayout::for_aspect(&layout_cfg(), 16.0 / 9.0);
    let (a, b) = (speed::rect(&w, 0).unwrap(), speed::rect(&w, 6).unwrap());
    assert_eq!(a.w, b.w);
    assert!(((b.x - a.x) / w.scale - 156.0).abs() < 1.5, "five buttons and the separator, each with the gap: {} {}", a.x, b.x);
}

#[test]
fn the_rail_shows_transport_for_a_crewed_selection_with_the_game_art() {
    let b = speed::buttons(&rail_feed(Some(40)), None);
    let [t] = b.as_slice() else { panic!("{b:?}") };
    assert_eq!(t.act, Act::Target(TargetMode::Transport));
    assert_eq!(t.sprite_names, ["b_transport"]);
    assert_eq!(t.look, Look::Ready);
    assert_eq!(t.cell, speed::RAIL_BASE + 6);
    assert_eq!(speed::buttons(&rail_feed(Some(8)), None)[0].look, Look::Ready);
    assert_eq!(speed::buttons(&rail_feed(Some(0)), None)[0].look, Look::Locked);
    // No crew in the view, someone else's unit selected, nothing selected: no button.
    assert!(speed::buttons(&rail_feed(None), None).is_empty());
    let mut other = rail_feed(Some(40));
    other.selected = vec![EntityId(2)];
    assert!(speed::buttons(&other, None).is_empty());
    assert!(speed::buttons(&HudFeed::default(), None).is_empty());
}

#[test]
fn the_rail_button_is_drawn_at_its_place_with_its_separator_and_not_on_the_control_grid() {
    let mut app = rail_app(rail_feed(Some(40)));
    let t = cell(&mut app, |a| *a == Act::Target(TargetMode::Transport));
    let l = StockLayout::for_aspect(&layout_cfg(), 4.0 / 3.0);
    let node = app.world().get::<Node>(t).unwrap();
    let want = speed::rect(&l, 6).unwrap();
    assert_eq!((node.left, node.top, node.width, node.height), (Val::Px(want.x), Val::Px(want.y), Val::Px(want.w), Val::Px(want.h)));
    let sep = speed::rect(&l, 5).unwrap();
    let seps = find::<GuiImage>(&mut app, |_| true)
        .into_iter()
        .filter(|e| app.world().get::<Node>(*e).is_some_and(|n| n.left == Val::Px(sep.x) && n.top == Val::Px(sep.y)))
        .count();
    assert_eq!(seps, 1, "one separator at the rail's sixth position");
    // The control grid keeps its slots: Transport takes none of them (BUTTON_LOCATION_TRANSPORT is -1).
    assert!(acts(&mut app).contains(&Act::Stop));
    // No transporter selected: neither button nor separator.
    let mut none = rail_app(rail_feed(None));
    assert!(!acts(&mut none).contains(&Act::Target(TargetMode::Transport)));
}

#[test]
fn pressing_the_rail_button_arms_the_pick_and_the_click_issues_one_transport_order() {
    let mut app = rail_app(rail_feed(Some(40)));
    let t = cell(&mut app, |a| *a == Act::Target(TargetMode::Transport));
    press(&mut app, t);
    assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::Transport));
    // The click on a unit takes the same target gate and order as the Armada II button.
    let f = app.world().resource::<HudFeed>().clone();
    let (orders, _) = crate::ui::hud::target_order(&f, TargetMode::Transport, Some(EntityId(2)), None).expect("an enemy ship is a valid pick");
    assert!(matches!(orders.as_slice(), [Order::Transport { units, target: EntityId(2), attack: false }] if units == &[EntityId(1)]), "{orders:?}");
    // Crew below the floor can aim. A pick still cannot issue an order.
    let mut low = rail_app(rail_feed(Some(8)));
    let t = cell(&mut low, |a| *a == Act::Target(TargetMode::Transport));
    press(&mut low, t);
    assert_eq!(low.world().resource::<HudState>().targeting, Some(TargetMode::Transport));
    let f = low.world().resource::<HudFeed>();
    assert!(crate::ui::hud::target_order(f, TargetMode::Transport, Some(EntityId(2)), None).is_none());
    assert!(low.world().resource::<CommandQueue>().0.is_empty());

    let mut empty = rail_app(rail_feed(Some(0)));
    let t = cell(&mut empty, |a| *a == Act::Target(TargetMode::Transport));
    press(&mut empty, t);
    assert_eq!(empty.world().resource::<HudState>().targeting, None);
}

#[test]
fn transport_shortcut_aims_and_stops_like_the_rail_button() {
    let mut app = rail_app(rail_feed(Some(8)));
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyT);
    app.update();
    assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::Transport));

    let mut feed = app.world_mut().resource_mut::<HudFeed>();
    Arc::make_mut(&mut feed.view).transport_rows.push((EntityId(1), EntityId(2)));
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.release(KeyCode::KeyT);
    keys.press(KeyCode::KeyT);
    app.update();
    assert_eq!(app.world().resource::<HudState>().targeting, None);
    assert_eq!(app.world().resource::<CommandQueue>().0,
        [CommandKind::Order(Order::StopTransport { units: vec![EntityId(1)] })]);
}

#[test]
fn special_transport_shortcut_aims_a_named_flag_without_requiring_a_boarding_party() {
    use sta_sim::command::{Command, Edit};
    use sta_sim::setup::{Control, GameSetup, PlayerSetup};

    let db = a1_db();
    let owner = PlayerId(1);
    let mut sim = sta_sim::Sim::from_setup(&GameSetup {
        seed: 2, map: Arc::new(sta_content::MapDef::empty()), content: db.clone(), options: Default::default(),
        players: vec![PlayerSetup { id: owner, team: TeamId(1), race: String::new(), control: Control::Human }],
    });
    let edit = |seq, edit| Command { player: PlayerId::SCRIPT, seq, kind: CommandKind::Edit(edit) };
    let key = db.key("fx_cruiser").unwrap();
    let spawn = |seq, x| edit(seq, Edit::Spawn {
        odf: key, player: owner, pos: sta_sim::Vec3::from_f32([x, 0.0, 0.0]), heading: (Fixed::ZERO, Fixed::ONE),
    });
    let source = EntityId(1);
    let destination = EntityId(2);
    let out = sim.step(&[
        spawn(0, 0.0), spawn(1, 120.0),
        edit(2, Edit::A1HeroFlag(sta_sim::a1_hero_flags::Edit::Create { id: 1, carrier: source, name: "Envoy".into() })),
    ]);
    let mut view = (*out.view).clone();
    view.units[0].crew = Some([Fixed::ZERO, Fixed::from_int(20)]);
    let mut app = rail_app(HudFeed { view: Arc::new(view), player: owner, selected: vec![source], content: Some(db), ..Default::default() });
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(KeyCode::ShiftLeft);
        keys.press(KeyCode::KeyT);
    }
    app.update();
    assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::HeroTransport));
    let feed = app.world().resource::<HudFeed>();
    let (orders, actors) = crate::ui::hud::target_order(feed, TargetMode::HeroTransport, Some(destination), None).unwrap();
    assert_eq!(orders, [Order::TransportHero { source, destination }]);
    assert_eq!(actors, [source]);
    assert!(crate::ui::hud::target_order(feed, TargetMode::Transport, Some(destination), None).is_none());
}

#[test]
fn gemini_copies_cannot_send_or_receive_transport() {
    let mut feed = rail_feed(Some(40));
    Arc::make_mut(&mut feed.view).a1_specials.copies = vec![EntityId(1)];
    assert_eq!(speed::buttons(&feed, None)[0].look, Look::Locked);

    Arc::make_mut(&mut feed.view).a1_specials.copies = vec![EntityId(2)];
    assert_eq!(speed::buttons(&feed, None)[0].look, Look::Ready);
    assert!(crate::ui::hud::target_order(&feed, TargetMode::Transport, Some(EntityId(2)), None).is_none());
}

const ALERT_HEADER: &str = "int BUTTON_LOCATION_ORDERS = 12;\nint BUTTON_LOCATION_ORDER_GREEN_ALERT = 4;\n\
int BUTTON_LOCATION_ORDER_YELLOW_ALERT = 5;\nint BUTTON_LOCATION_ORDER_RED_ALERT = 6;\nint BUTTON_LOCATION_BACK = 8;";

/// One unit of `def` selected.
fn lone_feed(db: &Arc<ContentDb>, def: &str) -> HudFeed {
    let mut source = ScriptedSource::from_json5(
        &format!("{{ units: [{{ id: 1, def: '{def}', owner: 1, hull: 100, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }}] }}"),
        db,
    )
    .unwrap();
    HudFeed { view: source.step(&[]).view.clone(), player: PlayerId(1), selected: vec![EntityId(1)], content: Some(db.clone()), ..Default::default() }
}

#[test]
fn alert_states_are_offered_to_every_craft_and_to_armed_stations_only() {
    let db = Arc::new(sta_content::fake::db());
    let slots = ButtonSlots::from_header(ALERT_HEADER).0;
    // A craft with weapons, one without, an armed station and an unarmed one.
    for (def, offered) in [("fx_cruiser", true), ("fx_miner", true), ("fx_station", true), ("fx_yard", false)] {
        let feed = lone_feed(&db, def);
        let top = control::buttons(&feed, Page::Top, &slots, None);
        assert!(top.iter().any(|b| b.act == Act::OpenOrders), "{def}: Orders button");
        let page = control::buttons(&feed, Page::Orders, &slots, None);
        let alerts: Vec<_> = page.iter().filter(|b| matches!(b.act, Act::Alert(_))).map(|b| (b.cell, b.look)).collect();
        let expected = if offered { vec![(3, Look::Ready), (4, Look::Ready), (5, Look::Ready)] } else { Vec::new() };
        assert_eq!(alerts, expected, "{def}");
        assert_eq!(control::settle_page(&feed, Page::Orders), Page::Orders, "{def}");
    }
}

#[test]
fn alert_buttons_send_the_order_and_light_the_level_in_the_view() {
    let mut app = app(4.0 / 3.0);
    app.world_mut().resource_mut::<StockState>().slots = Some(ButtonSlots::from_header(ALERT_HEADER).0);
    app.update();
    let orders = cell(&mut app, |a| *a == Act::OpenOrders);
    press(&mut app, orders);
    for level in [AlertState::Green, AlertState::Yellow, AlertState::Red] {
        let button = cell(&mut app, |a| *a == Act::Alert(level));
        press(&mut app, button);
        let sent = std::mem::take(&mut app.world_mut().resource_mut::<CommandQueue>().0);
        assert!(matches!(sent.as_slice(), [CommandKind::Order(Order::Alert { units, level: l })] if units == &[EntityId(1)] && *l == level), "{sent:?}");
    }
    let lit = |app: &mut App| {
        app.world_mut().query::<(&GridCell, &GuiActive)>().iter(app.world())
            .filter_map(|(c, a)| match c.0 { Act::Alert(level) if a.0 => Some(level), _ => None })
            .collect::<Vec<_>>()
    };
    assert_eq!(lit(&mut app), [AlertState::Red], "no row is red");
    let mut view = (*app.world().resource::<HudFeed>().view).clone();
    view.attrs.alerts = vec![(EntityId(1), AlertState::Yellow)];
    app.world_mut().resource_mut::<HudFeed>().view = Arc::new(view);
    app.update();
    app.update();
    assert_eq!(lit(&mut app), [AlertState::Yellow]);
}

/// `count` fixture cruisers, all selected; the first has special energy and a crew, the others
/// neither.
fn group_feed(count: u32) -> HudFeed {
    let db = Arc::new(sta_content::fake::db());
    let units: Vec<String> = (1..=count)
        .map(|id| format!("{{ id: {id}, def: 'fx_cruiser', owner: 1, hull: 100, rails: [{{ at: 0, pos: {{ x: {id}00, y: 0, z: 0 }} }}] }}"))
        .collect();
    let mut source = ScriptedSource::from_json5(&format!("{{ units: [{}] }}", units.join(",")), &db).unwrap();
    let mut view = (*source.step(&[]).view).clone();
    for unit in &mut view.units {
        (unit.energy, unit.crew) = if unit.id == EntityId(1) {
            (Some([30, 120].map(Fixed::from_int)), Some([9, 10].map(Fixed::from_int)))
        } else {
            (None, None)
        };
    }
    HudFeed { view: Arc::new(view), player: PlayerId(1), selected: (1..=count).map(EntityId).collect(), content: Some(db), ..Default::default() }
}

fn group_app(count: u32) -> App {
    let mut app = rail_app(group_feed(count));
    app.world_mut().resource_mut::<Selection>().0 = (1..=count).map(EntityId).collect();
    app
}

/// The tiles by unit id.
fn tiles(app: &mut App) -> Vec<(u32, Entity)> {
    let mut found: Vec<_> = app.world_mut().query::<(&GroupTile, Entity)>().iter(app.world()).map(|(t, e)| (t.0.0, e)).collect();
    found.sort_unstable();
    found
}

type TileParts = (Vec<(String, R)>, Vec<(StockBar, Val)>);

/// A tile's drawn sprites and its live bars, from all its descendants.
fn parts(app: &mut App, tile: Entity) -> TileParts {
    let (mut images, mut bars) = (Vec::new(), Vec::new());
    let mut stack = vec![tile];
    while let Some(entity) = stack.pop() {
        let world = app.world();
        if let (Some(image), Some(n)) = (world.get::<GuiImage>(entity), world.get::<Node>(entity))
            && let (Val::Px(x), Val::Px(y), Val::Px(w), Val::Px(h)) = (n.left, n.top, n.width, n.height)
        {
            images.push((image.names.first().cloned().unwrap_or_default(), R::new(x, y, w, h)));
        }
        if let (Some(bar), Some(n)) = (world.get::<StockBar>(entity), world.get::<Node>(entity)) {
            bars.push((*bar, n.width));
        }
        stack.extend(world.get::<Children>(entity).into_iter().flat_map(|c| c.iter()));
    }
    (images, bars)
}

#[test]
fn a_group_draws_one_tile_per_unit_at_the_sheet_keys() {
    let mut app = group_app(2);
    let layout = StockLayout::for_aspect(&layout_cfg(), 4.0 / 3.0);
    let panel = layout.panel("info").unwrap();
    let origin = Vec2::new(panel.x, panel.y);
    let tiles = tiles(&mut app);
    assert_eq!(tiles.iter().map(|t| t.0).collect::<Vec<_>>(), [1, 2]);
    for (slot, &(_, tile)) in tiles.iter().enumerate() {
        let cell = layout.at(origin, &format!("infoMultiShipIcon_{slot}")).unwrap();
        let n = app.world().get::<Node>(tile).unwrap();
        assert_eq!((n.left, n.top, n.width, n.height), (Val::Px(cell.x), Val::Px(cell.y), Val::Px(cell.w), Val::Px(cell.h)));
    }
    let (images, bars) = parts(&mut app, tiles[0].1);
    let at = |name: &str| images.iter().find(|(n, _)| n == name).map(|i| i.1);
    // Parts sit at their authored offsets from the tile's corner.
    let s = layout.scale;
    for (name, x, y) in [("multi_shield", 1.0, 2.0), ("multi_energy", 1.0, 35.0), ("multi_dot", 38.0, 30.0)] {
        let r = at(name).unwrap_or_else(|| panic!("{name} missing: {images:?}"));
        // The bar's fill image sits at the corner of its own track.
        let r = images.iter().filter(|(n, _)| n == name).map(|i| i.1).find(|r| r.x > 0.0).unwrap_or(r);
        assert!((r.x - x * s).abs() <= 1.0 && (r.y - y * s).abs() <= 1.0, "{name}: {r:?} at scale {s}");
    }
    let wire = images.iter().filter(|(_, r)| (r.w - 32.0 * s).abs() <= 1.0 && (r.h - 30.0 * s).abs() <= 1.0).count();
    assert_eq!(wire, 5, "the five wireframe layers: {images:?}");
    assert!(bars.iter().any(|(b, _)| matches!(b, StockBar::GroupEnergy(EntityId(1), _))));
    // The unit without special energy or crew has neither bar nor dot.
    let (images, bars) = parts(&mut app, tiles[1].1);
    assert!(images.iter().any(|(n, _)| n == "multi_shield"));
    assert!(!images.iter().any(|(n, _)| n == "multi_energy" || n == "multi_dot"), "{images:?}");
    assert_eq!(bars.len(), 1);
    assert_eq!(app.world_mut().query::<&SpriteText>().iter(app.world()).filter(|t| t.text.contains("fx_") || t.text.contains('/')).count(), 0, "tiles carry no captions");
}

#[test]
fn a_group_larger_than_the_panel_fills_the_first_eight_tiles() {
    let mut app = group_app(11);
    assert_eq!(tiles(&mut app).iter().map(|t| t.0).collect::<Vec<_>>(), (1..=8).collect::<Vec<_>>());
}

#[test]
fn group_bars_follow_the_units_and_a_tile_click_narrows_the_selection() {
    let mut app = group_app(3);
    let tile = tiles(&mut app)[0].1;
    let fraction = |app: &mut App, energy: bool| {
        parts(app, tile).1.into_iter().find_map(|(bar, width)| match (bar, width) {
            (StockBar::GroupEnergy(_, w), Val::Px(now)) if energy => Some(now / w),
            (StockBar::Group(_, w) | StockBar::GroupShield(_, w), Val::Px(now)) if !energy => Some(now / w),
            _ => None,
        }).unwrap()
    };
    assert_eq!(fraction(&mut app, true), 0.25);
    let mut view = (*app.world().resource::<HudFeed>().view).clone();
    view.units[0].energy = Some([90, 120].map(Fixed::from_int));
    view.units[0].shields = [[Fixed::ZERO; 2]; 4];
    view.units[0].hull = [50, 100].map(Fixed::from_int);
    app.world_mut().resource_mut::<HudFeed>().view = Arc::new(view);
    app.update();
    app.update();
    let tile = tiles(&mut app)[0].1;
    let fraction = |app: &mut App| parts(app, tile).1;
    for (bar, width) in fraction(&mut app) {
        let want = match bar {
            StockBar::GroupEnergy(_, w) => 0.75 * w,
            StockBar::Group(_, w) => 0.5 * w,
            _ => panic!("an unexpected bar"),
        };
        assert_eq!(width, Val::Px(want));
    }

    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ShiftLeft);
    press(&mut app, tile);
    assert_eq!(app.world().resource::<Selection>().0, [EntityId(2), EntityId(3)], "Shift takes the unit out");
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::ShiftLeft);
    let tile = tiles(&mut app).into_iter().find(|t| t.0 == 3).unwrap().1;
    press(&mut app, tile);
    assert_eq!(app.world().resource::<Selection>().0, [EntityId(3)], "a plain click keeps only it");
}

/// One own craft mounting an authored special whose ODF has `extra` lines (button keys).
fn bordered_special_feed(extra: &str) -> HudFeed {
    let mut weapon = WeaponDef::new("gframe", "special", WeaponKind::Beam);
    weapon.a1_special = Some(A1SpecialDef::new(A1SpecialKind::Mines));
    weapon.raw = sta_odf::resolve("gframe.odf", &mut |_| Some(format!("buttonSlot = 1\n{extra}"))).unwrap().into();
    let mut craft = UnitDef::new("frame_craft", "craft");
    craft.hardpoints.push(Hardpoint { weapon: DefRef::new("gframe"), node: String::new(), arc: None });
    let pod = UnitDef::new("frame_pod", "pod");
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic)
        .features(Profile::Sta1Classic.features()).weapon(weapon).unit(craft).unit(pod).build().unwrap());
    let view = sta_sim::WorldView {
        units: vec![UnitView {
            id: EntityId(1), def: db.key("frame_craft").unwrap(), owner: PlayerId(1), pos: sta_sim::Vec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO, hull: [Fixed::ONE; 2],
            shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE, progress: None,
        }],
        players: vec![PlayerView { crew: None, id: PlayerId(1), team: TeamId(1), resources: Vec::new(), officers: [Fixed::ZERO; 2], eliminated: false, relations: Vec::new() }],
        ..Default::default()
    };
    HudFeed { view: Arc::new(view), player: PlayerId(1), selected: vec![EntityId(1)], content: Some(db), ..Default::default() }
}

#[test]
fn each_control_button_kind_takes_its_own_border_picture() {
    use crate::ui::hud::button_border::STANDARD;
    // A weapon button: by the weapon's buttonBorder (0 none, 1 offensive, 2 defensive; absent none).
    for (extra, want) in [("buttonBorder = 1\n", Some("bb_weapon")), ("buttonBorder = 2\n", Some("bb_dweapon")), ("buttonBorder = 0\n", None), ("", None)] {
        let feed = bordered_special_feed(extra);
        let rail = speed::buttons(&feed, None);
        let special = rail.iter().find(|b| b.cell < speed::RAIL_BASE + 5).expect("the special's rail button");
        assert_eq!(control::border(&feed, &special.act), want, "{extra:?}");
    }
    // A build item: the research border for a research pod, the build border otherwise.
    let feed = bordered_special_feed("");
    let db = feed.content.clone().unwrap();
    let build = |odf: &str| Act::Build { builder: EntityId(1), what: db.key(odf).unwrap(), odf: odf.to_owned(), site: false };
    assert_eq!(control::border(&feed, &build("frame_pod")), Some("bb_research"));
    assert_eq!(control::border(&feed, &build("frame_craft")), Some("bb_build"));
    // Every command the standard one.
    for act in [Act::Stop, Act::Back, Act::OpenOrders, Act::Target(TargetMode::Move), Act::Target(TargetMode::Transport), Act::Alert(AlertState::Red)] {
        assert_eq!(control::border(&feed, &act), Some(STANDARD), "{act:?}");
    }
}

#[test]
fn the_control_grid_draws_the_border_under_each_button_s_label() {
    let mut app = app(4.0 / 3.0);
    let stop = cell(&mut app, |a| *a == Act::Stop);
    let first = app.world().get::<Children>(stop).expect("children")[0];
    assert!(app.world().get::<crate::ui::hud::button_border::ButtonBorder>(first).is_some(), "the border is the first child");
    assert_eq!(app.world().get::<GuiImage>(first).unwrap().names, [crate::ui::hud::button_border::STANDARD]);
}
