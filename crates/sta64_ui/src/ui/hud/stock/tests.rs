use std::sync::Arc;

use sta_content::{ContentDb, DefRef, GuiCfg};
use sta_sim::command::{CommandKind, Order};
use sta_sim::fake::ScriptedSource;
use sta_sim::view::PlayerView;
use sta_sim::{EntityId, Fixed, PlayerId, TeamId, WorldSource};

use super::*;
use super::commands::ButtonOdfColors;
use crate::app::configure_sets;
use crate::sim_link::{CommandQueue, Selection};
use crate::ui::hud::{Armed, ExternalFeed, HudPlugin};
use crate::render::sprite_font::SpriteText;
use crate::ui::theme::click;


const CFG: &str = "\
screenWidth = 1600
screenHeight = 1200
resourcePanelArea = 0 0 400 80
resource_1 = 220 10 80 30
resource_2 = 20 10 80 30
resource_4 = 120 10 80 30
minimapPanelArea = 0 800 400 400
minimapDisplayArea = 10 10 320 320
infoPanelArea = 400 900 500 300
infoPanelArea_1 = 400 900 500 300
infoPanelArea_2 = 400 900 500 300
infoSingleNameTextArea = 10 10 200 30
infoSingleHullBarArea = 10 50 200 12
hull = 10 70 200 30
paletteSingleButtonArea = 0 0 80 40
paletteSingleButtonGap = 5
popupPaletteXA = 1000
popupPaletteYA = 800
staticPaletteWidthA = 3
staticPaletteHeightA = 3
";

pub(super) fn config() -> HudConfig {
    let (cfg, warnings) = GuiCfg::parse("synthetic_stock.cfg", CFG);
    assert!(warnings.is_empty(), "{warnings:?}");
    HudConfig {
        gui: Some(cfg.layout_auto()),
        fit_scale: false,
        ..default()
    }
}

fn content_with_build_count(build_count: usize) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut builder = ContentDb::builder()
        .profile(fake.profile())
        .features(fake.features().clone());
    for weapon in fake.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    for unit in fake.units() {
        let mut unit = unit.clone();
        if unit.odf == "fx_cruiser" {
            unit.build.list = if build_count == 1 {
                vec![DefRef::new("fx_station")]
            } else {
                (0..build_count)
                    .map(|i| DefRef::new(format!("fx_build_{i:02}")))
                    .collect()
            };
        }
        builder = builder.unit(unit);
    }
    if build_count > 1 {
        let station = fake.units().find(|u| u.odf == "fx_station").unwrap();
        for i in 0..build_count {
            let mut unit = station.clone();
            unit.odf = format!("fx_build_{i:02}");
            builder = builder.unit(unit);
        }
    }
    Arc::new(builder.build().unwrap())
}

fn content() -> Arc<ContentDb> {
    content_with_build_count(1)
}

fn feed(db: &Arc<ContentDb>) -> HudFeed {
    let mut source = ScriptedSource::from_json5(
        "{ units: [{ id: 1, def: 'fx_cruiser', owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }] }",
        db,
    )
    .unwrap();
    let mut view = (*source.step(&[]).view).clone();
    // The simulation drew the first name of the class's list for the one craft.
    view.craft_names = vec![(EntityId(1), sta_sim::craft_names::CraftName { row: 0, repeat: 0 })];
    view.players = vec![PlayerView { crew: None,
        id: PlayerId(1),
        team: TeamId(1),
        resources: [3000, 20, 700, 5].map(Fixed::from_int).to_vec(),
        officers: [Fixed::ZERO; 2],
        eliminated: false,
        relations: Vec::new(),
    }];
    HudFeed {
        view: Arc::new(view),
        player: PlayerId(1),
        selected: vec![EntityId(1)],
        content: Some(db.clone()), ..Default::default()
    }
}

fn app_with_content(db: Arc<ContentDb>) -> App {
    app_with_content_and_config(db, config(), crate::shared::ui_profile::UiProfile::Armada2)
}

fn app_with_content_and_config(db: Arc<ContentDb>, config: HudConfig, profile: UiProfile) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_sets(&mut app);
    app.insert_resource(profile)
        .insert_resource(config)
        .insert_resource(feed(&db))
        .insert_resource(ExternalFeed)
        .insert_resource(Selection(vec![EntityId(1)]))
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_plugins(HudPlugin);
    app.update();
    app
}

fn app() -> App {
    app_with_content(content())
}

fn inherited_config(overlay: &str, base_extra: &str) -> HudConfig {
    let race = format!("#include \"interface.cfg\"\n{overlay}");
    let interface = format!("{CFG}\ninfoSingleClassTextArea = 10 100 200 30\ninfoBuildName = 20 10 200 30\ninfoBuildClass = 20 100 200 30\nshipName = 10 140 200 30\n{base_extra}");
    let (cfg, warnings) = GuiCfg::load("race.cfg", &mut |name| match name {
        "race.cfg" => Some(race.clone()),
        "interface.cfg" => Some(interface.clone()),
        _ => None,
    });
    assert!(warnings.is_empty(), "{warnings:?}");
    HudConfig {
        gui: Some(cfg.layout_auto()),
        fit_scale: false,
        ..default()
    }
}

fn stock_colour_at(app: &mut App, key: &str, top_strip: bool) -> Color {
    let expected = {
        let layout = app.world().resource::<StockState>().layout.as_ref().unwrap();
        let info = model::info(app.world().resource::<HudFeed>());
        let variant = layout.info_variant(&info);
        let mut origin = layout.info_origin(variant);
        if top_strip {
            origin += layout.point(&format!("infoBarOffset_{variant}")).unwrap_or(Vec2::ZERO);
        }
        layout.at(origin, key).unwrap()
    };
    app.world_mut()
        .query::<(&SpriteText, &ChildOf)>()
        .iter(app.world())
        .filter_map(|(text, parent)| {
            let node = app.world().get::<Node>(parent.parent())?;
            ((node.left, node.top) == (Val::Px(expected.x), Val::Px(expected.y))).then_some(text.color)
        })
        .next()
        .unwrap_or_else(|| panic!("missing SpriteText at {key}"))
}

fn resource_colour(app: &mut App, id: usize) -> Color {
    app.world_mut()
        .query::<(&info::StockText, &SpriteText)>()
        .iter(app.world())
        .find_map(|(kind, text)| matches!(kind, info::StockText::Resource(n) if *n == id).then_some(text.color))
        .unwrap()
}

fn resource_label(app: &mut App, id: usize) -> Option<(Entity, String, Color, Node)> {
    app.world_mut()
        .query::<(Entity, &info::StockText, &SpriteText, &ChildOf)>()
        .iter(app.world())
        .find_map(|(entity, kind, text, parent)| {
            matches!(kind, info::StockText::Resource(n) if *n == id).then(|| {
                (entity, text.text.clone(), text.color, app.world().get::<Node>(parent.parent()).unwrap().clone())
            })
        })
}

fn set_personnel(app: &mut App, crew: Option<Fixed>, officers: [Fixed; 2]) {
    let mut feed = app.world().resource::<HudFeed>().clone();
    let mut view = (*feed.view).clone();
    view.players[0].crew = crew;
    view.players[0].officers = officers;
    feed.view = Arc::new(view);
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();
}

#[test]
fn personnel_uses_inherited_cfg_rectangles_colours_and_live_values() {
    let cfg = inherited_config(
        "resourcePanelArea = 13 7 400 80\nresource_0 = 17 9 73 21\nresource_0_color = 0 1 1 1\nresource_1_color = 1 1 0 1\n",
        "resource_0 = 4 5 30 10\nresource_0_color = 1 0 0 1\n",
    );
    let mut app = app_with_content_and_config(content(), cfg, crate::shared::ui_profile::UiProfile::Armada2);
    let (crew_entity, crew, crew_color, crew_node) = resource_label(&mut app, 0).unwrap();
    let (officer_entity, officers, officer_color, officer_node) = resource_label(&mut app, 1).unwrap();
    assert_eq!(crew, "");
    assert_eq!(officers, "0/0");
    assert_eq!(crew_color, Color::srgba(0.0, 1.0, 1.0, 1.0));
    assert_eq!(officer_color, Color::srgba(1.0, 1.0, 0.0, 1.0));
    // The 1600x1200 CFG on the 1920x1080 test viewport: one factor 0.9, HUD 1440 wide, centred (x + 240).
    assert_eq!((crew_node.left, crew_node.top, crew_node.width, crew_node.height),
        (Val::Px(267.0), Val::Px(14.0), Val::Px(66.0), Val::Px(19.0)));
    assert_eq!((officer_node.left, officer_node.top, officer_node.width, officer_node.height),
        (Val::Px(450.0), Val::Px(15.0), Val::Px(72.0), Val::Px(27.0)));
    set_personnel(&mut app, Some(Fixed::from_int(1200)), [Fixed::from_int(16), Fixed::from_int(600)]);
    assert_eq!(resource_label(&mut app, 0).unwrap().0, crew_entity);
    assert_eq!(resource_label(&mut app, 0).unwrap().1, "1200");
    assert_eq!(resource_label(&mut app, 1).unwrap().0, officer_entity);
    assert_eq!(resource_label(&mut app, 1).unwrap().1, "16/600");
    set_personnel(&mut app, Some(Fixed::from_int(30000)), [Fixed::from_int(16), Fixed::from_int(300)]);
    assert_eq!(resource_label(&mut app, 0).unwrap().1, "30000");
    assert_eq!(resource_label(&mut app, 1).unwrap().1, "16/300");
    set_personnel(&mut app, None, [Fixed::ZERO; 2]);
    assert_eq!(resource_label(&mut app, 0).unwrap().1, "");
    set_personnel(&mut app, Some(Fixed::ZERO), [Fixed::ZERO; 2]);
    assert_eq!(resource_label(&mut app, 0).unwrap().1, "0");
}

/// An authored sheet (own values) with the Armada I shape: no `resourcePanelArea`, three
/// panels each with a background piece, an icon and a panel-relative text area.
const A1_RESOURCES: &str = "\
screenWidth = 640
screenHeight = 480
officerPanelArea = 500 2 80 14
officerBackgroundPanel = \"res_bg_c\"
officerBackgroundPanelSize = 1
officerBackgroundPanel_0 = 0 0 80 14
officerIcon = \"res_icon_c\"
officerIconArea = 3 2 9 9
officerTextArea = 14 1 60 13
crewPanelArea = 400 2 80 14
crewBackgroundPanel = \"res_bg_b\"
crewBackgroundPanelSize = 1
crewBackgroundPanel_0 = 0 0 80 14
crewIcon = \"res_icon_b\"
crewIconArea = 3 2 9 9
crewTextArea = 14 1 60 13
dilithiumPanelArea = 300 2 80 14
dilithiumBackgroundPanel = \"res_bg_a\"
dilithiumBackgroundPanelSize = 1
dilithiumBackgroundPanel_0 = 0 0 80 14
dilithiumIcon = \"res_icon_a\"
dilithiumIconArea = 3 2 9 9
dilithiumTextArea = 14 1 60 13
";

fn single_file_config(raw: &str) -> HudConfig {
    let (cfg, _) = GuiCfg::parse("gui_fed.cfg", raw);
    HudConfig { gui: Some(cfg.layout_auto()), fit_scale: false, ..default() }
}

fn resource_label_count(app: &mut App) -> usize {
    app.world_mut().query::<&info::StockText>().iter(app.world()).count()
}

#[test]
fn armada1_separate_panels_draw_three_readouts_with_live_values() {
    let mut app = app_with_content_and_config(content(), single_file_config(A1_RESOURCES), crate::shared::ui_profile::UiProfile::Armada2);
    assert_eq!(resource_label_count(&mut app), 3);
    // 640x480 canvas on the 1920x1080 test viewport: one factor 2.25, HUD 1440 wide, centred (x + 240).
    let (_, dilithium, _, node) = resource_label(&mut app, 2).unwrap();
    assert_eq!(dilithium, "3000");
    // Panel origin (240 + 300*2.25, round(2*2.25)) plus the text area (14*2.25, round(1*2.25)).
    assert_eq!((node.left, node.top), (Val::Px(947.0), Val::Px(7.0)));
    assert_eq!(resource_label(&mut app, 0).unwrap().1, "");
    assert_eq!(resource_label(&mut app, 1).unwrap().1, "0/0");
    set_personnel(&mut app, Some(Fixed::from_int(4000)), [Fixed::from_int(7), Fixed::from_int(100)]);
    assert_eq!(resource_label(&mut app, 0).unwrap().1, "4000");
    assert_eq!(resource_label(&mut app, 1).unwrap().1, "7/100");
    // Three backgrounds and three icons are drawn as pictures.
    assert_eq!(app.world_mut().query::<&crate::render::gui_sprites::GuiImage>().iter(app.world()).count(), 6);
}

/// The three icons are multiplied by the local player's map colour and follow it; the backgrounds are not.
#[test]
fn the_icons_of_the_separate_readouts_take_the_local_players_map_colour() {
    use crate::render::gui_sprites::{GuiImage, GuiImageDisplayTint};
    use crate::shared::team_colours::{MapTeamColours, TeamColours};
    let mut app = app_with_content_and_config(content(), single_file_config(A1_RESOURCES), crate::shared::ui_profile::UiProfile::Armada1);
    let tints = |app: &mut App| -> Vec<[f32; 3]> {
        app.update();
        app.world_mut().query_filtered::<&GuiImageDisplayTint, With<info::ResourceIcon>>().iter(app.world())
            // White goes through linear light and back, so it comes out a hair off.
            .map(|tint| tint.0.map(|v| (v * 1000.0).round() / 1000.0)).collect()
    };
    assert_eq!(tints(&mut app), [[1.0; 3]; 3], "no palette");
    let local = app.world().resource::<HudFeed>().player;
    let blue = Color::srgb(0.25, 0.5, 1.0);
    let palette = TeamColours::default().with_local_colour(local, blue, &[local]);
    app.insert_resource(palette.clone());
    assert_eq!(tints(&mut app), [[0.25, 0.5, 1.0]; 3]);
    app.insert_resource(palette.with_local_colour(local, Color::srgb(0.0, 0.75, 0.25), &[local]));
    assert_eq!(tints(&mut app), [[0.0, 0.75, 0.25]; 3], "the player's colour changed");
    // A map with a team table of its own: the entry of the marks, not the one of the hulls.
    app.insert_resource(TeamColours(vec![("empty".into(), Color::BLACK), ("red".into(), Color::srgb(1.0, 0.0, 0.0)), ("blue".into(), blue)]));
    app.insert_resource(MapTeamColours(vec![[2, 3]; 9]));
    assert_eq!(tints(&mut app), [[0.25, 0.5, 1.0]; 3], "the map's own colour");
    let backgrounds: Vec<_> = app.world_mut().query::<(&GuiImage, Has<GuiImageDisplayTint>)>().iter(app.world())
        .filter(|(image, _)| image.names[0].starts_with("res_bg")).map(|(image, tinted)| (image.color, tinted)).collect();
    assert_eq!(backgrounds, [(Color::WHITE, false); 3]);
}

/// With `STA64_TEST_A1_INSTALL=<Armada I root>`: every race's real GUI cfg draws the three
/// readouts (crew 0, officers 1, dilithium 2) inside the window at 4:3 and 16:9.
#[test]
fn installed_armada1_guis_draw_three_resource_readouts_inside_the_window() {
    let Some(root) = std::env::var_os("STA64_TEST_A1_INSTALL") else {
        eprintln!("SKIP: set STA64_TEST_A1_INSTALL to an Armada I root");
        return;
    };
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), None).unwrap();
    for cfg_name in ["gui_fed.cfg", "gui_kli.cfg", "gui_rom.cfg", "gui_bor.cfg"] {
        let layout = crate::ui::hud::gui_sheet::gui_layout(&vfs, cfg_name).unwrap_or_else(|| panic!("{cfg_name} missing"));
        assert!(!layout.panels.contains_key("resource"), "{cfg_name} now has a resource panel");
        for aspect in [4.0_f32 / 3.0, 16.0 / 9.0] {
            let config = HudConfig { gui: Some(layout.clone()), aspect, fit_scale: false, ..default() };
            let mut app = app_with_content_and_config(content(), config, crate::shared::ui_profile::UiProfile::Armada2);
            assert_eq!(resource_label_count(&mut app), 3, "{cfg_name} at {aspect}");
            let (w, h) = (1080.0 * aspect, 1080.0);
            for id in 0..3 {
                let (_, _, _, node) = resource_label(&mut app, id).unwrap_or_else(|| panic!("{cfg_name} id {id}"));
                let (Val::Px(x), Val::Px(y), Val::Px(nw), Val::Px(nh)) = (node.left, node.top, node.width, node.height)
                else {
                    panic!("{cfg_name} id {id}: not pixel placed");
                };
                // The node sits where the cfg puts this race's text area inside its panel.
                let stock = StockLayout::new(&layout, Vec2::new(w, h));
                let prefix = ["crew", "officer", "dilithium"][id];
                let area = stock.panel(prefix).unwrap_or_else(|| panic!("{cfg_name} {prefix} panel"));
                let want = stock.at(Vec2::new(area.x, area.y), &format!("{prefix}TextArea")).unwrap();
                assert_eq!((x, y, nw, nh), (want.x, want.y, want.w, want.h), "{cfg_name} {prefix} text area at {aspect}");
                assert!(nw >= 20.0 && nh >= 8.0, "{cfg_name} id {id}: {nw}x{nh}");
                assert!(x >= 0.0 && y >= 0.0 && x + nw <= w + 0.5 && y + nh <= h, "{cfg_name} id {id}: {x},{y} {nw}x{nh} in {w}x{h}");
            }
        }
    }
}

/// The player's HUD layout choice applies live, through the real path: the `Settings` value
/// is copied into `HudConfig::fit` by `fit_screen`, the stock HUD redraws in place with
/// different rectangles, and switching back restores the exact centred layout.
#[test]
fn hud_fit_switch_redraws_the_stock_hud_live() {
    use crate::shared::settings::{HudFit, Settings};
    let aspect = 2752.0_f32 / 1152.0;
    let mut app = app_with_content_and_config(content(), HudConfig { aspect, ..config() }, crate::shared::ui_profile::UiProfile::Armada2);
    app.insert_resource(Settings::default());
    app.update();
    let snapshot = |app: &App| {
        let state = app.world().resource::<StockState>();
        let l = state.layout.as_ref().unwrap();
        (l.fit, l.hud, l.panel("minimap"), l.palette().unwrap().origin, state.solid.clone())
    };
    let label = |app: &mut App| (0..3).find_map(|id| resource_label(app, id)).expect("a resource readout").3.left;
    let centred = snapshot(&app);
    assert_eq!(centred.0, HudFit::Centred);
    assert!(centred.1.x > 0.0 && centred.1.w < 1080.0 * aspect, "{:?}", centred.1);
    let before = label(&mut app);

    app.world_mut().resource_mut::<Settings>().hud_fit = HudFit::Stretched;
    app.update();
    assert_eq!(app.world().resource::<HudConfig>().fit, HudFit::Stretched);
    let stretched = snapshot(&app);
    assert_eq!((stretched.1.x, stretched.1.y, stretched.1.h), (0.0, 0.0, 1080.0));
    assert!((stretched.1.w - 1080.0 * aspect).abs() < 0.01, "{:?}", stretched.1);
    assert_ne!(stretched.2, centred.2);
    assert_ne!(stretched.3, centred.3);
    assert_ne!(label(&mut app), before);

    app.world_mut().resource_mut::<Settings>().hud_fit = HudFit::Centred;
    app.update();
    let back = snapshot(&app);
    assert_eq!(back, centred, "switching back restores the exact centred layout");
    assert_eq!(label(&mut app), before);
}

/// Stretched mode: the HUD is the whole window, so no side margin exists; the pointer-solid
/// rectangles cover the minimap and the command cells where they are drawn, the open view
/// above the HUD stays free, and a click on a command cell still queues its order.
#[test]
fn stretched_hud_keeps_pointer_solids_and_clicks_on_its_cells() {
    use crate::shared::settings::HudFit;
    let aspect = 21.0_f32 / 9.0;
    let mut app = app_with_content_and_config(content(), HudConfig { aspect, fit: HudFit::Stretched, ..config() }, crate::shared::ui_profile::UiProfile::Armada2);
    let state = app.world().resource::<StockState>();
    let layout = state.layout.as_ref().unwrap();
    assert_eq!(layout.fit, HudFit::Stretched);
    assert_eq!(layout.hud, R::new(0.0, 0.0, 1080.0 * aspect, 1080.0));
    let map = layout.panel("minimap").unwrap();
    assert_eq!(map.x, 0.0, "panels start at the window edge");
    let first = layout.palette().unwrap().cell_rect(0, 0);
    let centre = |r: R| Vec2::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    assert!(state.solid.iter().any(|r| r.contains(centre(map))), "minimap is pointer-solid");
    assert!(state.solid.iter().any(|r| r.contains(centre(first))), "a command cell is pointer-solid");
    for p in [Vec2::new(1080.0 * aspect / 2.0, 100.0), Vec2::new(1080.0 * aspect - 3.0, 100.0)] {
        assert!(!state.solid.iter().any(|r| r.contains(p)), "{p:?} is the open view");
    }
    // The built button sits on that rectangle, and a click on it queues the order.
    let stop = cell_rect_of(&mut app, Act::Stop);
    let origin = app.world().resource::<StockState>().layout.as_ref().unwrap().palette().unwrap();
    assert!((0..origin.columns).any(|c| (0..origin.rows).any(|r| origin.cell_rect(c, r) == stop)), "{stop:?} is a palette cell");
    let stop = cell(&mut app, Act::Stop);
    click(app.world_mut(), stop);
    app.update();
    assert_eq!(app.world().resource::<CommandQueue>().0, [CommandKind::Order(Order::Stop { units: vec![EntityId(1)] })]);
}

/// The placed rectangle of a palette button (its absolute-positioned node).
fn cell_rect_of(app: &mut App, act: Act) -> R {
    let e = cell(app, act);
    let n = app.world().get::<Node>(e).unwrap().clone();
    let (Val::Px(x), Val::Px(y), Val::Px(w), Val::Px(h)) = (n.left, n.top, n.width, n.height) else { panic!("not pixel placed") };
    R::new(x, y, w, h)
}

#[test]
fn armada1_separate_panels_respect_no_flags_and_missing_text_areas() {
    let raw = A1_RESOURCES.replace("dilithiumTextArea = 14 1 60 13", "dilithiumTextArea = 0 0 0 0") + "noCrew = 1\n";
    let mut app = app_with_content_and_config(content(), single_file_config(&raw), crate::shared::ui_profile::UiProfile::Armada2);
    assert!(resource_label(&mut app, 0).is_none());
    assert!(resource_label(&mut app, 2).is_none());
    assert!(resource_label(&mut app, 1).is_some());
}

#[test]
fn single_resource_panel_wins_over_separate_panels() {
    // A2 / FO / Roots sheets author `resourcePanelArea`; stray A1 style keys must not add readouts.
    let raw = format!("{A1_RESOURCES}resourcePanelArea = 0 0 400 80\nresource_2 = 20 10 80 30\n");
    let mut mixed = app_with_content_and_config(content(), single_file_config(&raw), crate::shared::ui_profile::UiProfile::Armada2);
    assert_eq!(resource_label_count(&mut mixed), 1);
    assert_eq!(resource_label(&mut mixed, 2).unwrap().1, "3000");
    // The shipped A2 test sheet still draws its three authored readouts unchanged.
    let mut a2 = app();
    assert_eq!(resource_label_count(&mut a2), 3);
}

#[test]
fn personnel_flags_and_zero_rectangles_suppress_only_authored_labels() {
    for extra in ["noCrew = 1\nnoOfficers = 1\n", "resource_0 = 8 8 0 20\nresource_1 = 9 9 40 0\n"] {
        let mut app = app_with_content_and_config(content(), inherited_config(extra, "resource_0 = 4 5 30 10\n"), crate::shared::ui_profile::UiProfile::Armada2);
        set_personnel(&mut app, Some(Fixed::from_int(1200)), [Fixed::from_int(16), Fixed::from_int(600)]);
        assert!(resource_label(&mut app, 0).is_none());
        assert!(resource_label(&mut app, 1).is_none());
        assert_eq!(resource_label(&mut app, 2).unwrap().1, "3000");
        assert_eq!(resource_label(&mut app, 4).unwrap().1, "700");
    }
}

/// Install-gated: the mounted STA2 Classic race CFGs determine which personnel
/// readouts exist; a live PlayerView supplies their values without rebuilding them.
#[test]
fn installed_sta2_classic_personnel_respects_race_cfg() {
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::ModFamily) else { return };
    let root = found.root.clone();
    let mode = found.mod_string();
    if !matches!(mode.as_str(), "STA2 Classic" | "STA2 Classic Mod") {
        sta_testkit::skip("set STA64_TEST_ROOTS_MOD=STA2 Classic (this test needs that mod)");
        return;
    }
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(&mode)).unwrap();
    for (cfg_name, crew_visible) in [
        ("gui_fed.cfg", true), ("gui_kli.cfg", true), ("gui_rom.cfg", true),
        ("gui_bor.cfg", true), ("gui_species8472.cfg", false),
    ] {
        let cfg = crate::ui::hud::gui_sheet::gui_layout(&vfs, cfg_name).unwrap_or_else(|| panic!("{cfg_name} missing"));
        let layout = StockLayout::new(&cfg, Vec2::new(1920.0, 1080.0));
        assert_eq!(layout.number("noCrew").is_some_and(|n| n != 0.0), !crew_visible, "{cfg_name}");
        assert!(!layout.number("noOfficers").is_some_and(|n| n != 0.0), "{cfg_name}");
        let mut app = app_with_content_and_config(content(), HudConfig { gui: Some(cfg), ..default() }, crate::shared::ui_profile::UiProfile::Armada2);
        set_personnel(&mut app, Some(Fixed::from_int(1200)), [Fixed::from_int(16), Fixed::from_int(600)]);
        assert_eq!(resource_label(&mut app, 0).map(|r| r.1), crew_visible.then(|| "1200".to_owned()), "{cfg_name}");
        assert_eq!(resource_label(&mut app, 1).map(|r| r.1), Some("16/600".to_owned()), "{cfg_name}");
    }
}

#[test]
fn stock_resources_and_officers_format_large_fixed_values_exactly() {
    let cfg = inherited_config("resource_0 = 4 5 30 10\nresource_3 = 30 10 80 30\nresource_5 = 320 10 80 30\n", "");
    let mut app = app_with_content_and_config(content(), cfg, crate::shared::ui_profile::UiProfile::Armada2);
    let mut feed = app.world().resource::<HudFeed>().clone();
    let mut view = (*feed.view).clone();
    view.players[0].crew = Some(Fixed::from_int(16_777_217));
    view.players[0].officers = [Fixed::from_int(16_777_217), Fixed::from_int(16_777_218)];
    view.players[0].resources = [Fixed::from_int(16_777_217); 4].to_vec();
    feed.view = Arc::new(view);
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();
    for id in [0, 2, 3, 4, 5] {
        assert_eq!(resource_label(&mut app, id).unwrap().1, "16777217");
    }
    assert_eq!(resource_label(&mut app, 1).unwrap().1, "16777217/16777218");
}

#[test]
fn inherited_a2_info_colour_tints_single_and_builder_text() {
    let cfg = inherited_config("", "infoTextColor = 1 0 1 1\nshipNameColor = 0 1 0 1\nresource_2_color = 1 0 0 1\n");
    for build_count in [0, 1] {
        let mut app = app_with_content_and_config(content_with_build_count(build_count), cfg.clone(), crate::shared::ui_profile::UiProfile::Armada2);
        if build_count == 1 {
            let mut feed = app.world().resource::<HudFeed>().clone();
            let yard = feed.content.as_ref().unwrap().key("fx_yard").unwrap();
            Arc::make_mut(&mut feed.view).units[0].def = yard;
            *app.world_mut().resource_mut::<HudFeed>() = feed;
            app.update();
        }
        // The info bar follows the pointer: hover the selected ship to read its values there.
        app.world_mut().resource_mut::<crate::shared::selection::HoveredUnit>().0 = Some(EntityId(1));
        app.update();
        let (name_key, class_key) = if build_count == 0 {
            ("infoSingleNameTextArea", "infoSingleClassTextArea")
        } else {
            ("infoBuildName", "infoBuildClass")
        };
        assert_eq!(stock_colour_at(&mut app, name_key, false), Color::srgba(1.0, 0.0, 1.0, 1.0));
        assert_eq!(stock_colour_at(&mut app, class_key, false), Color::srgba(1.0, 0.0, 1.0, 1.0));
        // The strip's name is `infoTextColor` in every engine; `shipNameColor` does not reach it.
        assert_eq!(stock_colour_at(&mut app, "shipName", true), Color::srgba(1.0, 0.0, 1.0, 1.0));
        assert_eq!(stock_colour_at(&mut app, "hull", true), Color::srgb(0.0, 1.0, 0.0));
        assert_eq!(resource_colour(&mut app, 2), Color::srgba(1.0, 0.0, 0.0, 1.0));
    }
}

#[test]
fn fo_separate_colours_and_legacy_overrides_take_precedence() {
    let selected = |cfg, yard| {
        let mut app = app_with_content_and_config(content(), cfg, crate::shared::ui_profile::UiProfile::FleetOps);
        if yard {
            let mut feed = app.world().resource::<HudFeed>().clone();
            let def = feed.content.as_ref().unwrap().key("fx_yard").unwrap();
            Arc::make_mut(&mut feed.view).units[0].def = def;
            *app.world_mut().resource_mut::<HudFeed>() = feed;
            app.update();
        }
        app
    };
    let cfg = inherited_config(
        "infoSingleNameTextColor = 0 1 1 1\ninfoSingleClassTextColor = 1 1 0 1\n",
        "nameTextColor = 1 0 0 1\nclassTextColor = 0 0 1 1\ninfoTextColor = 1 0 1 1\n",
    );
    for yard in [false, true] {
        let mut app = selected(cfg.clone(), yard);
        let (name_key, class_key) = if !yard {
            ("infoSingleNameTextArea", "infoSingleClassTextArea")
        } else {
            ("infoBuildName", "infoBuildClass")
        };
        assert_eq!(stock_colour_at(&mut app, name_key, false), Color::srgba(0.0, 1.0, 1.0, 1.0));
        assert_eq!(stock_colour_at(&mut app, class_key, false), Color::srgba(1.0, 1.0, 0.0, 1.0));
    }

    let cfg = inherited_config("", "nameTextColor = 1 0 0 1\nclassTextColor = 0 0 1 1\ninfoTextColor = 1 0 1 1\n");
    for yard in [false, true] {
        let mut app = selected(cfg.clone(), yard);
        let (name_key, class_key) = if !yard {
            ("infoSingleNameTextArea", "infoSingleClassTextArea")
        } else {
            ("infoBuildName", "infoBuildClass")
        };
        assert_eq!(stock_colour_at(&mut app, name_key, false), Color::srgba(1.0, 0.0, 0.0, 1.0));
        assert_eq!(stock_colour_at(&mut app, class_key, false), Color::srgba(0.0, 0.0, 1.0, 1.0));
    }
}

/// [`content`] under another rule profile.
fn content_with_profile(profile: sta_content::Profile) -> Arc<ContentDb> {
    let base = content();
    let mut builder = ContentDb::builder().profile(profile).features(base.features().clone());
    for weapon in base.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    for unit in base.units() {
        builder = builder.unit(unit.clone());
    }
    Arc::new(builder.build().unwrap())
}

#[test]
fn the_selected_name_and_class_colours_follow_each_games_keys() {
    use sta_content::Profile;
    let (red, green, blue, magenta) = (
        Color::srgba(1.0, 0.0, 0.0, 1.0),
        Color::srgba(0.0, 1.0, 0.0, 1.0),
        Color::srgba(0.0, 0.0, 1.0, 1.0),
        Color::srgba(1.0, 0.0, 1.0, 1.0),
    );
    let cfg = inherited_config("", "nameTextColor = 1 0 0 1\nshipNameColor = 0 1 0 1\nclassTextColor = 0 0 1 1\ninfoTextColor = 1 0 1 1\n");
    // Stock Armada II reads none of the three name and class keys; the Fleet Operations hooks read
    // `nameTextColor` and `classTextColor`; the Roots hook reads `shipNameColor` for the name instead.
    for (profile, name, class) in [
        (Profile::Sta2Classic, magenta, magenta),
        (Profile::Fo3, red, blue),
        (Profile::FleetOps4, red, blue),
        (Profile::Fo4, green, blue),
        (Profile::Native, red, blue),
    ] {
        for yard in [false, true] {
            let look = if profile == Profile::Sta2Classic { crate::shared::ui_profile::UiProfile::Armada2 } else { crate::shared::ui_profile::UiProfile::FleetOps };
            let mut app = app_with_content_and_config(content_with_profile(profile), cfg.clone(), look);
            let (name_key, class_key) = if yard {
                let mut feed = app.world().resource::<HudFeed>().clone();
                let def = feed.content.as_ref().unwrap().key("fx_yard").unwrap();
                Arc::make_mut(&mut feed.view).units[0].def = def;
                *app.world_mut().resource_mut::<HudFeed>() = feed;
                app.update();
                ("infoBuildName", "infoBuildClass")
            } else {
                ("infoSingleNameTextArea", "infoSingleClassTextArea")
            };
            assert_eq!(stock_colour_at(&mut app, name_key, false), name, "{profile:?} {name_key}");
            assert_eq!(stock_colour_at(&mut app, class_key, false), class, "{profile:?} {class_key}");
        }
    }
}

#[test]
fn missing_authored_colours_keep_theme_defaults() {
    let mut app = app_with_content_and_config(content(), inherited_config("", ""), crate::shared::ui_profile::UiProfile::Armada2);
    let mut feed = app.world().resource::<HudFeed>().clone();
    let yard = feed.content.as_ref().unwrap().key("fx_yard").unwrap();
    Arc::make_mut(&mut feed.view).units[0].def = yard;
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();
    let theme = app.world().resource::<Theme>().clone();
    assert_eq!(stock_colour_at(&mut app, "infoBuildName", false), theme.text);
    assert_eq!(stock_colour_at(&mut app, "infoBuildClass", false), theme.text_dim);
    assert_eq!(stock_colour_at(&mut app, "shipName", true), theme.text);
    assert_eq!(resource_colour(&mut app, 2), Color::srgba(0.6, 0.9, 1.0, 1.0));
}

#[test]
fn stock_resources_render_all_six_native_default_colours() {
    let cfg = inherited_config(
        "",
        "resource_0 = 4 5 30 10\nresource_3 = 30 10 80 30\nresource_5 = 320 10 80 30\n",
    );
    let mut app = app_with_content_and_config(content(), cfg, crate::shared::ui_profile::UiProfile::Armada2);
    for (id, expected) in [
        (0, Color::srgba(0.0, 1.0, 0.0, 1.0)),
        (1, Color::srgba(1.0, 1.0, 1.0, 1.0)),
        (2, Color::srgba(0.6, 0.9, 1.0, 1.0)),
        (3, Color::srgba(1.0, 1.0, 0.0, 1.0)),
        (4, Color::srgba(0.8, 0.8, 0.8, 1.0)),
        (5, Color::srgba(1.0, 0.0, 0.0, 1.0)),
    ] {
        assert_eq!(resource_label(&mut app, id).unwrap().2, expected, "resource {id}");
    }
}

#[test]
fn authored_resource_colours_override_palette_and_survive_value_updates() {
    let cfg = inherited_config(
        "resource_0_color = 1 1 1 1\n",
        "resource_0 = 4 5 30 10\nresource_3 = 30 10 80 30\nresource_5 = 320 10 80 30\nReSoUrCe_2_CoLoR = 0.25 0.5 0.75 0.4\nresource_5_color = 0 0 0 0.25\n",
    );
    let mut app = app_with_content_and_config(content(), cfg, crate::shared::ui_profile::UiProfile::Armada2);
    let expected = [
        Color::srgba(1.0, 1.0, 1.0, 1.0),
        Color::srgba(1.0, 1.0, 1.0, 1.0),
        Color::srgba(0.25, 0.5, 0.75, 0.4),
        Color::srgba(1.0, 1.0, 0.0, 1.0),
        Color::srgba(0.8, 0.8, 0.8, 1.0),
        Color::srgba(0.0, 0.0, 0.0, 0.25),
    ];
    let before: Vec<_> = (0..6)
        .map(|id| {
            let (entity, _, colour, _) = resource_label(&mut app, id).unwrap();
            assert_eq!(colour, expected[id], "resource {id}");
            entity
        })
        .collect();

    let mut feed = app.world().resource::<HudFeed>().clone();
    let mut view = (*feed.view).clone();
    view.players[0].crew = Some(Fixed::from_int(1200));
    view.players[0].officers = [Fixed::from_int(16), Fixed::from_int(600)];
    view.players[0].resources = [1234, 6, 42, 9].map(Fixed::from_int).to_vec();
    feed.view = Arc::new(view);
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();

    for id in 0..6 {
        let (entity, text, colour, _) = resource_label(&mut app, id).unwrap();
        assert_eq!(entity, before[id], "resource {id} entity");
        assert_eq!(colour, expected[id], "resource {id} colour");
        assert_eq!(text, ["1200", "16/600", "1234", "6", "42", "9"][id]);
    }
}

fn info_bar_label(app: &mut App, field: infobar::InfoBarField) -> Option<(Entity, String, Color, Visibility, Node)> {
    app.world_mut().query::<(Entity, &infobar::InfoBarField, &SpriteText, &Visibility, &ChildOf)>()
        .iter(app.world()).find_map(|(entity, kind, text, visibility, parent)| {
            (*kind == field).then(|| (entity, text.text.clone(), text.color, *visibility,
                app.world().get::<Node>(parent.parent()).unwrap().clone()))
        })
}

fn info_bar_content(builder: bool) -> Arc<ContentDb> {
    let base = content_with_build_count(usize::from(builder));
    let mut db = ContentDb::builder().profile(base.profile()).features(base.features().clone());
    for weapon in base.weapons() { db = db.weapon(weapon.clone()); }
    for unit in base.units() {
        let mut unit = unit.clone();
        if unit.odf == "fx_cruiser" {
            unit.raw = Arc::new(sta_odf::resolve("unit", &mut |_| Some(
                "unitName = \"Construction Ship\"\npossibleCraftNames = \"USS Test\"".into()
            )).unwrap());
            unit.stats.possible_craft_names = vec!["USS Test".into()];
        }
        db = db.unit(unit);
    }
    Arc::new(db.build().unwrap())
}

const INFO_BAR_CFG: &str = "\
shields = 110 10 50 20
crew_amt = 200 10 50 20
energy_amt = 300 10 60 20
icon_hull = 0 10 24 24
icon_shields = 80 10 24 24
icon_crew_amt = 170 10 24 24
icon_energy_amt = 270 10 24 24
infoBarOffset_0 = 11 7 0 0
infoBarOffset_1 = 22 -3 0 0
infoBarOffset_2 = 33 4 0 0
";

fn populated_info_bar(builder: bool, extra: &str) -> App {
    let cfg = inherited_config(extra, INFO_BAR_CFG);
    let mut app = app_with_content_and_config(info_bar_content(builder), cfg, crate::shared::ui_profile::UiProfile::Armada2);
    let mut feed = app.world().resource::<HudFeed>().clone();
    let mut view = (*feed.view).clone();
    view.units[0].hull = [Fixed::from_int(100); 2];
    view.units[0].shields = [[Fixed::from_int(100); 2]; 4];
    view.units[0].crew = Some([Fixed::from_int(150); 2]);
    view.units[0].energy = Some([Fixed::from_int(600); 2]);
    let mut other = view.units[0].clone();
    other.id = EntityId(2);
    other.hull[0] = Fixed::from_int(50);
    other.shields = [[Fixed::from_int(25), Fixed::from_int(100)]; 4];
    other.crew = Some([Fixed::from_int(73), Fixed::from_int(150)]);
    other.energy = Some([Fixed::from_int(17), Fixed::from_int(600)]);
    if builder {
        view.units[0].def = feed.content.as_ref().unwrap().key("fx_yard").unwrap();
    }
    view.units.push(other);
    feed.view = Arc::new(view);
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();
    app
}

#[test]
fn native_hover_readouts_update_values_and_colours() {
    use infobar::InfoBarField::{Hull, Shields, Crew};
    let mut app = populated_info_bar(false, "systemIconHealthyColor=0 1 0\nsystemIconLowColor=1 1 0\nsystemIconCriticalColor=1 0 0\n");
    // The info bar follows the pointer: hover the selected ship to read its values there.
    app.world_mut().resource_mut::<crate::shared::selection::HoveredUnit>().0 = Some(EntityId(1));
    app.update();
    assert_eq!(info_bar_label(&mut app, Hull).unwrap().1, "100%");
    let crew_node = info_bar_label(&mut app, Crew).unwrap().0;
    let mut feed = app.world().resource::<HudFeed>().clone();
    let mut view = (*feed.view).clone();
    view.units[0].hull[0] = Fixed::from_int(50);
    view.units[0].shields = [[Fixed::from_int(25), Fixed::from_int(100)]; 4];
    view.units[0].crew = Some([Fixed::from_int(37), Fixed::from_int(150)]);
    feed.view = Arc::new(view);
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();
    for (field, text, colour) in [
        (Hull, "50%", Color::srgb(1.0, 1.0, 0.0)),
        (Shields, "25%", Color::srgb(1.0, 0.0, 0.0)),
        (Crew, "37", Color::srgb(1.0, 0.0, 0.0)),
    ] {
        let label = info_bar_label(&mut app, field).unwrap();
        assert_eq!(label.1, text);
        assert_eq!(label.2, colour);
    }
    assert_eq!(info_bar_label(&mut app, Crew).unwrap().0, crew_node);
}

#[test]
fn the_fleet_operations_look_scales_its_bars_with_the_sheet() {
    use crate::render::overlays::GaugeStyle;
    for (profile, fo) in [(UiProfile::FleetOps, true), (UiProfile::Armada2, false)] {
        let app = app_with_content_and_config(content(), inherited_config("", ""), profile);
        let state = app.world().resource::<StockState>();
        let scale = state.layout.as_ref().unwrap().screen.y / state.cfg.as_ref().unwrap().canvas.1 as f32;
        let want = if fo { GaugeStyle::fleet_ops(scale) } else { GaugeStyle::default() };
        assert_eq!(*app.world().resource::<GaugeStyle>(), want, "{profile:?}");
    }
}

#[test]
fn resolved_cfg_supplies_optional_selection_gauge_dimensions() {
    let mut app = populated_info_bar(false, "selectionGaugeHeight=3\nselectionGaugeGap=5\n");
    assert_eq!(*app.world().resource::<crate::render::overlays::GaugeStyle>(),
        crate::render::overlays::GaugeStyle { height: 3.0, gap: 5.0, lift: 0.0 });
    *app.world_mut().resource_mut::<UiProfile>() = crate::shared::ui_profile::UiProfile::Lcars;
    app.update();
    assert_eq!(*app.world().resource::<crate::render::overlays::GaugeStyle>(),
        crate::render::overlays::GaugeStyle::default());
}

#[test]
fn the_sheet_gives_the_system_icons_their_rectangles_and_colours() {
    use crate::render::overlays::SystemIconStyle;
    let mut app = populated_info_bar(false, "selectSystem_1=2 3 20 10\nsystemIconCriticalColor=0.25 0.5 0.75\n");
    let style = app.world().resource::<SystemIconStyle>();
    assert_eq!(style.rects[1], Rect::new(2.0, 3.0, 22.0, 13.0));
    assert_eq!((style.critical, style.disabled), ([0.25, 0.5, 0.75], SystemIconStyle::default().disabled));
    *app.world_mut().resource_mut::<UiProfile>() = crate::shared::ui_profile::UiProfile::Lcars;
    app.update();
    assert_eq!(*app.world().resource::<SystemIconStyle>(), SystemIconStyle::default());
}

#[test]
fn info_bar_follows_only_the_pointer_and_updates_real_pools_in_place() {
    use infobar::InfoBarField::{Name, Hull, Shields, Crew, Energy};
    let mut app = populated_info_bar(true, "hull_color = 0.2 0.4 0.6 0.8\ncrew_amt_color = 0 1 1 1\ninfoTextColor = 1 0 1 1\nshipNameColor = 1 1 0 1\n");
    let fields = [Name, Hull, Shields, Crew, Energy];
    let ids: Vec<_> = fields.iter().map(|&field| info_bar_label(&mut app, field).unwrap().0).collect();
    assert_eq!(info_bar_label(&mut app, Name).unwrap().1, "", "the selection alone shows nothing: the bar follows the pointer");
    app.world_mut().resource_mut::<crate::shared::selection::HoveredUnit>().0 = Some(EntityId(2));
    app.update();
    for (field, expected) in [(Name,"Construction Ship"), (Hull,"50%"), (Shields,"25%"), (Crew,"73"), (Energy,"3%")] {
        let label = info_bar_label(&mut app, field).unwrap();
        assert_eq!(label.1, expected);
        assert_eq!(label.3, Visibility::Inherited, "bar must follow HUD root visibility");
    }
    assert_eq!(info_bar_label(&mut app, Hull).unwrap().2, Color::srgba(0.2,0.4,0.6,0.8));
    assert_eq!(info_bar_label(&mut app, Crew).unwrap().2, Color::srgb(0.0,1.0,1.0));
    assert_eq!(info_bar_label(&mut app, Name).unwrap().2, Color::srgb(1.0,0.0,1.0));
    assert_eq!(app.world().resource::<HudFeed>().selected, [EntityId(1)]);
    assert_eq!(app.world().resource::<Selection>().0, [EntityId(1)]);
    for (old, field) in ids.iter().zip(fields) {
        assert_eq!(*old, info_bar_label(&mut app, field).unwrap().0);
    }
    let crew = info_bar_label(&mut app, Crew).unwrap().4;
    assert_eq!((crew.left,crew.top,crew.width,crew.height),
        (Val::Px(810.0),Val::Px(823.0),Val::Px(45.0),Val::Px(18.0)));
    let icons: Vec<_> = app.world_mut().query::<(&infobar::InfoBarIcon, &crate::render::gui_sprites::GuiImage, &Visibility)>()
        .iter(app.world()).map(|(kind,image,visibility)| (kind.0,image.color,*visibility,image.names.clone())).collect();
    assert_eq!(icons.len(),4);
    let icon = icons.iter().find(|i| i.0 == Crew).unwrap();
    assert_eq!(icon.1, Color::srgb(0.0,1.0,1.0));
    assert_eq!(icon.2, Visibility::Inherited);
    assert_eq!(icon.3, ["crew_amt"]);
    let mut feed = app.world().resource::<HudFeed>().clone();
    let mut view = (*feed.view).clone();
    view.units[1].crew = Some([Fixed::from_int(41), Fixed::from_int(150)]);
    view.units[1].energy = None;
    feed.view = Arc::new(view);
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();
    assert_eq!(info_bar_label(&mut app, Crew).unwrap().1, "41");
    assert_eq!(info_bar_label(&mut app, Energy).unwrap().3, Visibility::Hidden);
    assert_eq!(info_bar_label(&mut app, Crew).unwrap().0, ids[3]);
    app.world_mut().resource_mut::<crate::shared::selection::HoveredUnit>().0 = None;
    app.update();
    assert_eq!(info_bar_label(&mut app, Name).unwrap().3, Visibility::Hidden, "off the unit the bar empties, the selection notwithstanding");
    assert_eq!(info_bar_label(&mut app, Crew).unwrap().1, "");
}

#[test]
fn no_selection_hover_uses_low_offset_and_missing_or_hidden_targets_clear_stats() {
    use infobar::InfoBarField::{Name,Crew};
    let mut app = populated_info_bar(false, "");
    let mut feed = app.world().resource::<HudFeed>().clone();
    feed.selected.clear();
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.world_mut().resource_mut::<crate::shared::selection::HoveredUnit>().0 = Some(EntityId(2));
    app.update();
    assert_eq!(info_bar_label(&mut app, Name).unwrap().1,"Construction Ship");
    let node = info_bar_label(&mut app, Crew).unwrap().4;
    assert_eq!((node.left,node.top), (Val::Px(790.0),Val::Px(825.0)));
    let mut feed = app.world().resource::<HudFeed>().clone();
    let mut view = (*feed.view).clone();
    view.visibility = vec![(feed.player,vec![EntityId(1)])];
    feed.view = Arc::new(view);
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();
    assert_eq!(info_bar_label(&mut app, Name).unwrap().3, Visibility::Hidden);
    assert_eq!(info_bar_label(&mut app, Crew).unwrap().1, "");
    let mut feed = app.world().resource::<HudFeed>().clone();
    feed.selected = vec![EntityId(99)]; // No indexing panic or stale source.
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();
    assert_eq!(info_bar_label(&mut app, Crew).unwrap().3, Visibility::Hidden);
}

/// The strip does not depend on how long the pointer has rested: the short and the verbose tooltip phase leave it as it
/// is (measured, frame, modded bench, one launch; it holds by construction, this pins it).
#[test]
fn the_strip_is_the_same_through_the_tooltip_phases() {
    use infobar::InfoBarField::{Name, Hull, Shields, Crew, Energy};
    let mut app = populated_info_bar(false, "");
    let mut feed = app.world().resource::<HudFeed>().clone();
    feed.selected.clear();
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.world_mut().resource_mut::<crate::shared::selection::HoveredUnit>().0 = Some(EntityId(2));
    app.update();
    let read = |app: &mut App| [Name, Hull, Shields, Crew, Energy].map(|f| info_bar_label(app, f).map(|l| (l.1, l.2, l.3)));
    let first = read(&mut app);
    assert!(first.iter().flatten().any(|l| !l.0.is_empty()), "the strip is filled");
    for _ in 0..240 {
        app.update();
    }
    assert_eq!(read(&mut app), first);
}

fn tiered_info_config() -> HudConfig {
    let mut raw = CFG.replace("infoPanelArea_1 = 400 900 500 300", "infoPanelArea_1 = 400 1000 500 200");
    raw.push_str("\
infoPanelArea_0 = 400 1100 500 100
infoLowBackgroundPanel = \"low_frame\"
infoLowBackgroundPanelArea = 3 4 490 96
infoLowBackgroundPanelSize = 1
infoLowBackgroundPanel_0 = 0 0 490 96
infoMiddleBackgroundPanel = \"middle_frame\"
infoMiddleBackgroundPanelArea = 5 6 480 194
infoMiddleBackgroundPanelSize = 1
infoMiddleBackgroundPanel_0 = 0 0 480 194
infoBackgroundPanel = \"high_frame\"
infoBackgroundPanelArea = 7 8 475 292
infoBackgroundPanelSize = 1
infoBackgroundPanel_0 = 0 0 475 292
infoBlackArea_0 = 12 13 440 70
infoBlackArea_1 = 12 13 440 160
infoBlackArea_2 = 12 13 440 260
infoBarOffset_0 = 10 5 0 0
infoBarOffset_1 = 20 6 0 0
infoBarOffset_2 = 30 7 0 0
shipName = 0 0 180 20
infoMultiShipIconSm_0 = 350 10 30 30
");
    for index in 0..16 {
        raw.push_str(&format!(
            "infoMultiShipIcon_{index} = {} {} 40 40\n",
            10 + (index % 8) * 55,
            70 + (index / 8) * 65,
        ));
    }
    single_file_config(&raw)
}

#[test]
fn armada2_info_frame_bar_and_hit_area_follow_selection_tier() {
    use crate::render::gui_sprites::GuiImage;
    use crate::ui::hud::panels::GroupTile;
    use infobar::InfoBarField::Name;

    let mut app = app_with_content_and_config(content_with_build_count(1), tiered_info_config(), crate::shared::ui_profile::UiProfile::Armada2);
    let keys = {
        let feed = app.world().resource::<HudFeed>();
        let db = feed.content.as_ref().unwrap();
        ["fx_frigate", "fx_cruiser", "fx_yard", "fx_station"]
            .map(|name| db.key(name).unwrap())
    };
    {
        let mut feed = app.world().resource::<HudFeed>().clone();
        let view = Arc::make_mut(&mut feed.view);
        for id in 2..=17 {
            let mut unit = view.units[0].clone();
            unit.id = EntityId(id);
            view.units.push(unit);
        }
        view.units[0].def = keys[0];
        feed.selected.clear();
        *app.world_mut().resource_mut::<HudFeed>() = feed;
    }
    app.world_mut().resource_mut::<crate::shared::selection::HoveredUnit>().0 = Some(EntityId(1));
    app.update();

    let assert_tier = |app: &mut App, tier: usize, frame_name: &str, tiles: usize| {
        let (frame_area, black_area, bar, hit) = {
            let state = app.world().resource::<StockState>();
            let layout = state.layout.as_ref().unwrap();
            let info = model::info(app.world().resource::<HudFeed>());
            assert_eq!(layout.info_variant(&info), tier);
            let area = layout.info_area(tier).unwrap();
            let frame_key = match tier {
                0 => "infoLowBackgroundPanelArea",
                1 => "infoMiddleBackgroundPanelArea",
                _ => "infoBackgroundPanelArea",
            };
            let frame_area = layout.info_at(tier, frame_key).unwrap();
            let black_area = layout.info_at(tier, &format!("infoBlackArea_{tier}")).unwrap();
            let bar = layout.info_bar_at(tier, "shipName").unwrap();
            let hit = state.solid.iter().any(|rect| rect.contains(Vec2::new(area.x + 20.0, area.y + 20.0)));
            (frame_area, black_area, bar, hit)
        };
        assert!(hit, "the drawn {frame_name} owns its pointer area");
        let parent = one::<StockInfo>(app);
        let frame = app.world_mut()
            .query::<(&GuiImage, &Node, &ChildOf)>()
            .iter(app.world())
            .find(|(image, _, child)| child.parent() == parent && image.names.iter().any(|name| name == frame_name))
            .map(|(_, node, _)| node.clone())
            .unwrap_or_else(|| panic!("missing {frame_name}"));
        assert_eq!((frame.left, frame.top, frame.width, frame.height),
            (Val::Px(frame_area.x), Val::Px(frame_area.y), Val::Px(frame_area.w), Val::Px(frame_area.h)));
        let black = app.world_mut()
            .query::<(&BackgroundColor, &Node, &ChildOf)>()
            .iter(app.world())
            .find(|(color, _, child)| child.parent() == parent && color.0 == Color::BLACK.with_alpha(0.5))
            .map(|(_, node, _)| node.clone())
            .unwrap_or_else(|| panic!("missing {frame_name} backing"));
        assert_eq!((black.left, black.top, black.width, black.height),
            (Val::Px(black_area.x), Val::Px(black_area.y), Val::Px(black_area.w), Val::Px(black_area.h)));
        let name = info_bar_label(app, Name).unwrap().4;
        assert_eq!((name.left, name.top), (Val::Px(bar.x), Val::Px(bar.y)));
        let rendered = app.world_mut().query::<&GroupTile>().iter(app.world()).count();
        assert_eq!(rendered, tiles, "{frame_name} group tiles");
    };

    assert_tier(&mut app, 0, "low_frame", 0);
    let high_only = {
        let layout = app.world().resource::<StockState>().layout.as_ref().unwrap();
        let area = layout.info_area(2).unwrap();
        Vec2::new(area.x + 20.0, area.y + 20.0)
    };
    assert!(!app.world().resource::<StockState>().solid.iter().any(|r| r.contains(high_only)),
        "the collapsed HUD leaves the space above the low frame open to the map");

    let select = |app: &mut App, ids: Vec<EntityId>, def: Option<sta_sim::ContentKey>| {
        let mut feed = app.world().resource::<HudFeed>().clone();
        if let Some(def) = def {
            Arc::make_mut(&mut feed.view).units[0].def = def;
        }
        feed.selected = ids;
        *app.world_mut().resource_mut::<HudFeed>() = feed;
        app.update();
    };
    select(&mut app, vec![EntityId(1)], None);
    assert_tier(&mut app, 1, "middle_frame", 0);
    // A craft with a build list remains in the middle tier in Armada II.
    select(&mut app, vec![EntityId(1)], Some(keys[1]));
    assert_tier(&mut app, 1, "middle_frame", 0);
    for (count, tier, frame) in [(8, 1, "middle_frame"), (9, 2, "high_frame"), (17, 2, "high_frame")] {
        select(&mut app, (1..=count).map(EntityId).collect(), None);
        assert_tier(&mut app, tier, frame, count.min(16) as usize);
        let expected = {
            let layout = app.world().resource::<StockState>().layout.as_ref().unwrap();
            layout.info_at(tier, "infoMultiShipIcon_0").unwrap()
        };
        let first = app.world_mut()
            .query::<(&GroupTile, &Node)>()
            .iter(app.world())
            .find(|(tile, _)| tile.0 == EntityId(1))
            .map(|(_, node)| node.clone())
            .unwrap();
        assert_eq!((first.left, first.top, first.width, first.height),
            (Val::Px(expected.x), Val::Px(expected.y), Val::Px(expected.w), Val::Px(expected.h)),
            "{count} selected units use the normal group geometry");
    }
    // An idle yard and a starbase keep the tall builder layout.
    assert!(app.world().resource::<HudFeed>().production.is_empty());
    for def in [keys[2], keys[3]] {
        select(&mut app, vec![EntityId(1)], Some(def));
        assert_tier(&mut app, 2, "high_frame", 0);
    }
    select(&mut app, Vec::new(), None);
    assert_tier(&mut app, 0, "low_frame", 0);
    assert!(!app.world().resource::<StockState>().solid.iter().any(|r| r.contains(high_only)));
}

#[test]
fn middle_info_bar_and_zero_area_fields_follow_the_cfg() {
    use infobar::InfoBarField::{Crew,Energy};
    let mut app = populated_info_bar(false, "icon_energy_amt = 0 0 0 0\ncrew_amt = 0 0 0 0\n");
    assert!(info_bar_label(&mut app, Crew).is_none());
    let energy = info_bar_label(&mut app, Energy).unwrap().4;
    assert_eq!((energy.left,energy.top), (Val::Px(890.0),Val::Px(816.0)));
    assert!(app.world_mut().query::<&infobar::InfoBarIcon>().iter(app.world()).all(|i| i.0 != Energy));
}

fn one<C: Component>(app: &mut App) -> Entity {
    app.world_mut()
        .query_filtered::<Entity, With<C>>()
        .single(app.world())
        .unwrap()
}

fn cell(app: &mut App, act: Act) -> Entity {
    app.world_mut()
        .query::<(Entity, &GridCell)>()
        .iter(app.world())
        .find(|(_, c)| c.0 == act)
        .unwrap_or_else(|| panic!("grid is missing {act:?}"))
        .0
}

#[test]
fn profile_and_selection_changes_preserve_root_camera_and_state() {
    let mut app = app();
    let root = one::<HudRoot>(&mut app);
    assert_eq!(
        app.world_mut()
            .query_filtered::<(), With<StockBody>>()
            .iter(app.world())
            .count(),
        1
    );
    let target = app.world_mut().spawn_empty().id();
    app.world_mut()
        .entity_mut(root)
        .insert((UiTargetCamera(target), Visibility::Hidden));
    app.world_mut().resource_mut::<HudFeed>().selected.clear();
    app.update();
    assert_eq!(one::<HudRoot>(&mut app), root);
    app.world_mut().resource_mut::<HudFeed>().selected = vec![EntityId(1)];
    app.update();
    assert_eq!(one::<HudRoot>(&mut app), root);
    let station = app
        .world()
        .resource::<HudFeed>()
        .content
        .as_ref()
        .unwrap()
        .key("fx_station")
        .unwrap();
    app.world_mut().resource_mut::<HudState>().page = Page::Build;
    app.world_mut().resource_mut::<HudState>().placing = Some(Armed {
        turns: 0,
        builder: EntityId(1),
        what: station,
        odf: "fx_station".into(),
    });
    app.update();
    assert_eq!(app.world().resource::<HudState>().page, Page::Build);
    app.world_mut().insert_resource(crate::shared::ui_profile::UiProfile::Lcars);
    app.update();
    assert_eq!(one::<HudRoot>(&mut app), root);
    assert_eq!(app.world().get::<UiTargetCamera>(root).unwrap().0, target);
    assert_eq!(app.world().get::<Visibility>(root), Some(&Visibility::Hidden));
    assert_eq!(app.world().resource::<HudState>().page, Page::Build);
    assert_eq!(
        app.world()
            .resource::<HudState>()
            .placing
            .as_ref()
            .map(|a| a.odf.as_str()),
        Some("fx_station")
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<(), With<StockBody>>()
            .iter(app.world())
            .count(),
        0
    );
    app.world_mut().insert_resource(crate::shared::ui_profile::UiProfile::FleetOps);
    app.world_mut().resource_mut::<HudConfig>().aspect = 4.0 / 3.0;
    app.update();
    assert_eq!(one::<HudRoot>(&mut app), root);
    assert_eq!(app.world().get::<UiTargetCamera>(root).unwrap().0, target);
    assert_eq!(app.world().get::<Visibility>(root), Some(&Visibility::Hidden));
    assert_eq!(app.world().resource::<HudState>().page, Page::Build);
    assert!(app.world().resource::<HudState>().placing.is_some());
    assert_eq!(
        app.world_mut()
            .query_filtered::<(), With<StockBody>>()
            .iter(app.world())
            .count(),
        1
    );
}

#[test]
fn selected_moon_draws_a_live_resource_bar_in_the_stock_panel() {
    use bevy::ecs::system::RunSystemOnce;
    use sta_sim::economy::view::NodeView;

    let mut app = app();
    let id = EntityId(1);
    {
        let mut feed = app.world_mut().resource_mut::<HudFeed>();
        let moon = feed.content.as_ref().unwrap().key("fx_moon").unwrap();
        let unit = &mut Arc::make_mut(&mut feed.view).units[0];
        unit.def = moon;
        unit.owner = sta_sim::world::NEUTRAL;
    }
    app.update();
    app.world_mut().resource_mut::<crate::ui::hud::status::StatusFeed>().nodes = vec![NodeView {
        entity: id,
        resource: 0,
        amount: Fixed::from_int(100),
        start: Fixed::from_int(400),
        infinite: false,
    }];
    app.world_mut().run_system_once(info::update).unwrap();
    let world = app.world_mut();
    let fills: Vec<_> = world.query::<(&info::StockBar, &Node)>().iter(world).collect();
    assert!(!fills.iter().any(|(bar, _)| matches!(bar, info::StockBar::Hull(_))));
    let [(width, expected)] = fills.iter().filter_map(|(bar, node)| match bar {
        info::StockBar::Node(full_width) => Some((node.width, Val::Px(*full_width * 0.25))),
        _ => None,
    }).collect::<Vec<_>>().try_into().expect("one resource bar");
    assert_eq!(width, expected);
}

#[test]
fn numeric_values_patch_existing_stock_entities() {
    let mut app = app();
    // The info bar follows the pointer: hover the selected ship to read its values there.
    app.world_mut().resource_mut::<crate::shared::selection::HoveredUnit>().0 = Some(EntityId(1));
    app.update();
    let resources = |app: &mut App| -> Vec<(Entity, usize, String)> {
        app.world_mut()
            .query::<(Entity, &info::StockText, &SpriteText)>()
            .iter(app.world())
            .filter_map(|(e, kind, text)| match kind {
                info::StockText::Resource(id) => Some((e, *id, text.text.clone())),
                info::StockText::Population(_) | info::StockText::RigJob(_) | info::StockText::Ammunition(_, _) => None,
            })
            .collect()
    };
    let old = resources(&mut app);
    assert!(old.iter().any(|(_, id, text)| *id == 2 && text == "3000"));
    assert!(old.iter().any(|(_, id, text)| *id == 4 && text == "700"));
    let hull = app
        .world_mut()
        .query::<(Entity, &infobar::InfoBarField, &SpriteText)>()
        .iter(app.world())
        .find(|(_, kind, _)| matches!(kind, infobar::InfoBarField::Hull))
        .map(|(e, _, text)| (e, text.text.clone()))
        .unwrap();
    let mut feed = app.world().resource::<HudFeed>().clone();
    let mut view = (*feed.view).clone();
    view.players[0].resources[0] = Fixed::from_int(1234);
    view.units[0].hull[0] = Fixed::from_int(60);
    feed.view = Arc::new(view);
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();
    let new = resources(&mut app);
    assert_eq!(
        old.iter().map(|(e, id, _)| (*e, *id)).collect::<Vec<_>>(),
        new.iter().map(|(e, id, _)| (*e, *id)).collect::<Vec<_>>()
    );
    assert!(new.iter().any(|(_, id, text)| *id == 2 && text == "1234"));
    let updated = app.world().get::<SpriteText>(hull.0).unwrap();
    assert_ne!(updated.text, hull.1);
    assert_eq!(updated.text, "60%");
}

#[test]
fn officers_appear_when_capacity_arrives_after_first_frame() {
    let mut app = app();
    let root = one::<HudRoot>(&mut app);
    let resource_two = app
        .world_mut()
        .query::<(Entity, &info::StockText)>()
        .iter(app.world())
        .find(|(_, kind)| matches!(kind, info::StockText::Resource(2)))
        .unwrap()
        .0;
    let mut feed = app.world().resource::<HudFeed>().clone();
    let mut view = (*feed.view).clone();
    view.players[0].officers = [Fixed::from_int(2), Fixed::from_int(6)];
    feed.view = Arc::new(view);
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();
    let officers = app
        .world_mut()
        .query::<(&info::StockText, &SpriteText)>()
        .iter(app.world())
        .find_map(|(kind, text)| matches!(kind, info::StockText::Resource(1)).then_some(text.text.clone()));
    assert_eq!(officers.as_deref(), Some("2/6"));
    assert_eq!(one::<HudRoot>(&mut app), root);
    assert!(app.world().get::<info::StockText>(resource_two).is_some());
}

#[test]
fn stock_build_palette_pages_reach_every_build_option() {
    use std::collections::BTreeSet;

    let mut app = app_with_content(content_with_build_count(24));
    app.world_mut().resource_mut::<HudState>().page = Page::Build;
    app.update();
    let mut reached = BTreeSet::new();
    for page in 0..5 {
        for cell in app.world_mut().query::<&GridCell>().iter(app.world()) {
            if let Act::Build { odf, .. } = &cell.0 {
                reached.insert(odf.clone());
            }
        }
        assert!(
            app.world().resource::<CommandQueue>().0.is_empty(),
            "navigation must not issue an order"
        );
        let next = app
            .world_mut()
            .query::<(Entity, &StockNav, &WidgetState)>()
            .iter(app.world())
            .find(|(_, nav, _)| nav.0 > 0)
            .map(|(e, _, state)| (e, *state))
            .unwrap();
        if next.1 == crate::shared::widgets::WidgetState::Disabled {
            break;
        }
        assert!(page < 4, "paging did not terminate");
        click(app.world_mut(), next.0);
        app.update();
        app.update();
    }
    let expected: BTreeSet<_> = (0..24).map(|i| format!("fx_build_{i:02}")).collect();
    assert_eq!(reached, expected);
    let back = cell(&mut app, Act::Back);
    click(app.world_mut(), back);
    app.update();
    assert_eq!(app.world().resource::<HudState>().page, Page::Top);
    assert!(app.world().resource::<CommandQueue>().0.is_empty());
}

#[test]
fn changing_stock_selection_closes_build_page_and_resets_palette_index() {
    let mut app = app_with_content(content_with_build_count(24));
    let mut feed = app.world().resource::<HudFeed>().clone();
    let mut view = (*feed.view).clone();
    let mut other = view.units[0].clone();
    other.id = EntityId(2);
    view.units.push(other);
    feed.view = Arc::new(view);
    *app.world_mut().resource_mut::<HudFeed>() = feed;

    app.world_mut().resource_mut::<HudState>().page = Page::Build;
    app.update();
    {
        let mut stock = app.world_mut().resource_mut::<StockState>();
        stock.build_page = 1;
        stock.grid.clear();
    }
    app.update();
    assert_eq!(app.world().resource::<StockState>().build_page, 1);

    app.world_mut().resource_mut::<HudFeed>().selected = vec![EntityId(2)];
    app.update();
    assert_eq!(app.world().resource::<HudState>().page, Page::Top);
    assert_eq!(app.world().resource::<StockState>().build_page, 0);

    app.world_mut().resource_mut::<HudState>().page = Page::Build;
    app.update();
    assert_eq!(app.world().resource::<StockState>().build_page, 0);
}

#[test]
fn stock_hud_build_buttons_show_station_and_ship_costs_without_authored_verbose_text() {
    let mut app = app();
    let delays = crate::ui::stock_tooltip::TipDelays::default();
    for (builder, product, cost) in [("fx_cruiser", "fx_station", "1200"), ("fx_yard", "fx_cruiser", "600")] {
        let mut feed = app.world().resource::<HudFeed>().clone();
        let mut view = (*feed.view).clone();
        view.units[0].def = feed.content.as_ref().unwrap().key(builder).unwrap();
        feed.view = Arc::new(view);
        *app.world_mut().resource_mut::<HudFeed>() = feed;
        app.world_mut().resource_mut::<super::super::HudState>().page = super::super::Page::Build;
        app.update();
        let tip = app.world_mut().query::<(&GridCell, &crate::ui::notices::Tooltip)>().iter(app.world())
            .find_map(|(cell, tip)| matches!(&cell.0, Act::Build { odf, .. } if odf == product).then_some(tip.clone()))
            .unwrap_or_else(|| panic!("missing {product} build button"));
        for rest in [delays.short, delays.verbose] {
            let text = tip.stock_text_at(rest, &delays, &|key| key.into()).unwrap();
            assert!(text.contains(cost), "{builder} -> {product} at {rest}: {text:?}");
        }
    }
}

#[test]
fn stock_grid_clicks_still_queue_orders_and_arm_targets() {
    let mut app = app();
    let stop = cell(&mut app, Act::Stop);
    click(app.world_mut(), stop);
    app.update();
    assert_eq!(
        app.world().resource::<CommandQueue>().0,
        [CommandKind::Order(Order::Stop {
            units: vec![EntityId(1)]
        })]
    );
    let move_cell = cell(&mut app, Act::Target(TargetMode::Move));
    click(app.world_mut(), move_cell);
    app.update();
    assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::Move));
}

#[test]
fn metadata_groups_only_available_actions() {
    let db = content();
    let feed = feed(&db);
    let mut native = NativeCommands {
        groups: vec!["orders".into(), "unavailable".into()],
        ..default()
    };
    for (key, command, menu) in [
        ("move", "GO", "orders"),
        ("attack", "ATTACK", "orders"),
        ("harvest", "MINE", "unavailable"),
    ] {
        native.commands.insert(
            key.into(),
            NativeCommand {
                odf: format!("{key}.odf"),
                command: command.into(),
                button: key.into(),
                preferred: None,
                menu: Some(menu.into()),
                source: Vec::new(),
                param: None,
                tooltip: Some("GUI_MOVE_TOOLTIP".into()),
                verbose: Some("GUI_MOVE_VERBOSE".into()),
                ..Default::default()
            },
        );
    }
    let shown = buttons(&feed, Page::Top, &native);
    assert!(shown.iter().any(|b| b.act == Act::OpenNativeMenu(0)));
    assert!(!shown.iter().any(|b| b.act == Act::OpenNativeMenu(1)));
    assert!(!shown.iter().any(|b| b.act == Act::Target(TargetMode::Mine)));
    let grouped = buttons(&feed, Page::Native(0), &native);
    assert_eq!(
        grouped.iter().map(|b| &b.act).collect::<Vec<_>>(),
        [&Act::Target(TargetMode::Move), &Act::Target(TargetMode::Attack), &Act::Back],
    );
    let move_button = grouped.iter().find(|b| b.act == Act::Target(TargetMode::Move)).unwrap();
    assert_eq!(move_button.tip, "GUI_MOVE_TOOLTIP");
    assert_eq!(move_button.verbose.as_deref(), Some("GUI_MOVE_VERBOSE"));
    assert!(!grouped.iter().any(|b| b.act == Act::Target(TargetMode::Mine)));
}

#[test]
fn recrew_button_is_lit_while_the_toggle_is_on() {
    let mut view = sta_sim::view::WorldView::default();
    let (a, b) = (EntityId(1), EntityId(2));
    assert!(!recrew_lit(&view, &[a]));
    assert!(!recrew_lit(&view, &[]), "nothing to recrew: not lit");
    view.recrewing = vec![a];
    assert!(recrew_lit(&view, &[a]));
    assert!(!recrew_lit(&view, &[a, b]), "a mixed selection is lit only when every station is on");
    view.recrewing.clear();
    assert!(!recrew_lit(&view, &[a]), "the highlight clears when recrewing ends");
}

#[test]
fn move_shows_in_the_stock_palette_only_where_the_install_command_list_names_it() {
    let db = content();
    let feed = feed(&db);
    let has = |native: &NativeCommands, act: Act| buttons(&feed, Page::Top, native).iter().any(|b| b.act == act);
    let move_act = Act::Target(TargetMode::Move);
    assert!(has(&NativeCommands::default(), move_act.clone()), "no command list: the shared button stays");
    let listing = |stems: &[&str]| {
        let mut native = NativeCommands { listed: Some(stems.iter().map(|s| (*s).to_owned()).collect()), ..default() };
        for (stem, code) in [("attack", "ATTACK"), ("stop", "STOP"), ("move", "GO")].into_iter().filter(|(stem, _)| stems.contains(stem)) {
            native.commands.insert(stem.into(), NativeCommand { odf: format!("{stem}.odf"), command: code.into(), button: stem.into(), ..default() });
        }
        native
    };
    let without = listing(&["attack", "stop"]);
    assert!(!has(&without, move_act.clone()));
    assert!(has(&without, Act::Stop));
    assert!(has(&listing(&["attack", "move"]), move_act));
}

/// #1793: the Armada II family loads only the command ODFs its list names, so a shared action whose command the list
/// leaves out has no button, and the loader no longer adds STA64's own set beside a list (read from the executable,
/// static).
#[test]
fn an_unlisted_command_has_no_button_and_is_not_loaded() {
    let db = content();
    let feed = feed(&db);
    let mut native = NativeCommands { listed: Some(["attack".to_owned()].into()), ..default() };
    native.commands.insert("attack".into(), NativeCommand { odf: "attack.odf".into(), command: "ATTACK".into(), button: "attack".into(), ..default() });
    let shown = buttons(&feed, Page::Top, &native);
    assert!(!shown.iter().any(|b| b.act == Act::Stop), "stop is not listed");
    assert!(buttons(&feed, Page::Top, &NativeCommands::default()).iter().any(|b| b.act == Act::Stop), "no list: STA64's own set");
}

const _: () = assert!(OPENER_ORDERS < OPENER_BUILD && OPENER_BUILD < OPENER_FORMATIONS && OPENER_FORMATIONS < OPENER_AI);

#[test]
fn menu_openers_sit_in_the_engines_fixed_cells() {
    let native = NativeCommands { groups: vec!["ai".into(), "orders".into(), "trade".into(), "xyz".into()], ..default() };
    let key = |act: Act| menu_opener_key(&native, &act).unwrap();
    let index = |act: Act| {
        let (row, col, _) = key(act);
        row * PALETTE_WIDTH + col
    };
    assert_eq!(index(Act::OpenNativeMenu(1)), OPENER_ORDERS);
    assert_eq!(index(Act::OpenNativeMenu(0)), OPENER_AI);
    assert_eq!(index(Act::OpenFormations), OPENER_FORMATIONS);
    assert_eq!(index(Act::OpenBuild), OPENER_BUILD);
    // A trade menu shares the build opener's cell.
    assert_eq!(index(Act::OpenNativeMenu(2)), OPENER_BUILD);
    assert!(index(Act::OpenNativeMenu(3)) > OPENER_AI);
    assert!(menu_opener_key(&native, &Act::Stop).is_none());
}

#[test]
fn commands_follow_the_cells_their_data_names_before_the_special_weapons() {
    let db = content();
    let feed = feed(&db);
    let record = |odf: &str, command: &str, cell: [usize; 2]| NativeCommand {
        odf: format!("{odf}.odf"), command: command.into(), button: format!("b_{odf}"), preferred: Some(cell), menu: None,
        source: Vec::new(), source_any: false, source_not: Vec::new(), dest: Vec::new(), needs_target: true, param: None, display_trade: false, is_buy: false, is_toggle: false,
        tooltip: None, verbose: None,
    };
    let position = |native: &NativeCommands, act: Act| buttons(&feed, Page::Top, native).iter().position(|b| b.act == act);
    // Both share the native command-type priority; the cells decide.
    let mut native = NativeCommands::default();
    native.commands.insert("stop".into(), record("stop", "STOP", [2, 1]));
    native.commands.insert("patrol".into(), record("patrol", "PATROL", [0, 0]));
    let (stop, patrol) = (position(&native, Act::Stop), position(&native, Act::Target(TargetMode::Patrol)));
    assert!(stop.is_some() && patrol.is_some(), "{stop:?} {patrol:?}");
    assert!(patrol < stop, "the cell (0, 0) comes before the cell (2, 1)");
    native.commands.insert("stop".into(), record("stop", "STOP", [0, 0]));
    native.commands.insert("patrol".into(), record("patrol", "PATROL", [0, 2]));
    assert!(position(&native, Act::Stop) < position(&native, Act::Target(TargetMode::Patrol)));
}

#[test]
fn transport_shows_in_the_stock_palette_only_where_the_command_data_places_it() {
    let db = content();
    let mut feed = feed(&db);
    let mut view = (*feed.view).clone();
    view.units[0].crew = Some([Fixed::from_int(40), Fixed::from_int(50)]);
    feed.view = Arc::new(view);
    let transport = |native: &NativeCommands| buttons(&feed, Page::Top, native).into_iter().find(|b| b.act == Act::Target(TargetMode::Transport));
    // No command data (an install without the command, as Armada I's Armada II-style palette): absent, though
    // the model offers its fallback cell to STA64's own layout.
    assert!(model::grid(&feed, Page::Top).iter().any(|b| b.act == Act::Target(TargetMode::Transport)));
    assert!(transport(&NativeCommands::default()).is_none());
    let record = |preferred| NativeCommand {
        odf: "transport.odf".into(), command: "TRANSPORT".into(), button: "b_transport".into(), preferred, menu: None,
        source: Vec::new(), source_any: false, source_not: Vec::new(), dest: Vec::new(), needs_target: true, param: None, display_trade: false, is_buy: false,
        tooltip: None, verbose: None,
        ..Default::default()
    };
    let mut native = NativeCommands::default();
    native.commands.insert("transport".into(), record(None));
    assert!(transport(&native).is_none(), "a command with no place in the data");
    native.commands.insert("transport".into(), record(Some([2, 1])));
    let b = transport(&native).expect("placed by the data");
    assert_eq!(b.sprite_names.first().map(String::as_str), Some("b_transport"));
}

#[test]
fn patrol_and_guard_show_where_the_command_data_places_them_and_arm_their_picks() {
    let db = content();
    let feed = feed(&db);
    let record = |odf: &str, command: &str| NativeCommand {
        odf: format!("{odf}.odf"), command: command.into(), button: format!("b_{odf}"), preferred: Some([3, 1]), menu: None,
        source: Vec::new(), source_any: false, source_not: Vec::new(), dest: Vec::new(), needs_target: true, param: None, display_trade: false, is_buy: false, is_toggle: false,
        tooltip: None, verbose: None,
    };
    let acts = |native: &NativeCommands| buttons(&feed, Page::Top, native).into_iter().map(|b| b.act).collect::<Vec<_>>();
    assert!(!acts(&NativeCommands::default()).contains(&Act::Target(TargetMode::Patrol)), "no command data: no button");
    let mut native = NativeCommands::default();
    native.commands.insert("patrol".into(), record("patrol", "PATROL"));
    native.commands.insert("guard".into(), record("guard", "GUARD"));
    let shown = acts(&native);
    assert!(shown.contains(&Act::Target(TargetMode::Patrol)) && shown.contains(&Act::Target(TargetMode::Guard)), "{shown:?}");
}

#[test]
fn native_formation_choices_keep_odf_identity_and_cannot_queue_orders() {
    let db = content();
    let feed = feed(&db);
    let fallback = buttons(&feed, Page::Formations, &NativeCommands::default());
    assert!(fallback.iter().any(|b| b.act == Act::Formation(sta_sim::movement::FORM_LINE)));

    let mut native = NativeCommands::default();
    for (odf, tip, preferred) in [("zeta", "ZETA_TIP", [1, 1]), ("alpha", "ALPHA_TIP", [0, 0])] {
        native.commands.insert(odf.into(), NativeCommand {
            odf: format!("{odf}.odf"),
            command: "SET_FORMATION".into(),
            button: "same_unrelated_button".into(),
            preferred: Some(preferred),
            menu: None,
            source: Vec::new(),
            param: None,
            tooltip: Some(tip.into()),
            verbose: Some(format!("{tip}_VERBOSE")),
            ..Default::default()
        });
    }
    let shown = buttons(&feed, Page::Formations, &native);
    let choices: Vec<_> = shown.iter().filter(|b| matches!(b.act, Act::NativeFormation(_))).collect();
    assert_eq!(choices.len(), 2);
    assert_eq!(choices[0].act, Act::NativeFormation("alpha".into()));
    assert_eq!(choices[0].label, "ALPHA");
    assert_eq!(choices[0].tip, "ALPHA_TIP");
    assert_eq!(choices[0].verbose.as_deref(), Some("ALPHA_TIP_VERBOSE"));
    assert_eq!(choices[0].sprite_names, ["b_alpha"]);
    assert_eq!(choices[1].act, Act::NativeFormation("zeta".into()));
    assert_eq!(choices[1].sprite_names, ["b_zeta"]);
    assert!(choices.iter().all(|b| b.look == Look::Locked && !b.keep_label));
    assert!(choices.iter().all(|b| model::command(&feed, &b.act).is_none()));
    assert!(shown.iter().any(|b| b.act == Act::Back));
    assert!(!shown.iter().any(|b| matches!(b.act, Act::Formation(_))));
    assert!(buttons(&feed, Page::Top, &native).iter().any(|b| b.act == Act::Stop));
}

#[test]
fn stock_formation_buttons_keep_icons_and_grey_out_unmapped_entries() {
    let db = std::sync::Arc::new(sta_content::fake::db_with_formations());
    let f = feed(&db);
    let mut native = NativeCommands::default();
    for (odf, param, preferred) in [
        ("wall", Some(1), [0, 0]),
        ("xfrm", Some(3), [1, 0]),
        ("sheet", Some(4), [2, 0]),
        ("xform", Some(9), [0, 1]),
    ] {
        native.commands.insert(odf.into(), NativeCommand {
            odf: format!("{odf}.odf"),
            command: "SET_FORMATION".into(),
            button: odf.into(),
            preferred: Some(preferred),
            menu: None,
            source: Vec::new(),
            param,
            tooltip: Some(format!("{odf}_TIP")),
            verbose: None,
            ..Default::default()
        });
    }
    let shown = buttons(&f, Page::Formations, &native);
    let wall = shown.iter().find(|b| b.sprite_names == ["b_wall"]).unwrap();
    assert_eq!(wall.act, Act::Formation(sta_sim::group::content_formation_kind(0).unwrap()));
    assert_eq!(wall.look, Look::Ready);
    assert!(!wall.keep_label);

    let xfrm = shown.iter().find(|b| b.sprite_names == ["b_xfrm"]).unwrap();
    assert_eq!(xfrm.act, Act::Formation(sta_sim::group::built_in_formation_kind(sta_content::BuiltIn::X)));
    assert_eq!(xfrm.look, Look::Ready);
    assert!(!xfrm.keep_label);

    let sheet = shown.iter().find(|b| b.sprite_names == ["b_sheet"]).unwrap();
    assert_eq!(sheet.act, Act::Formation(sta_sim::group::built_in_formation_kind(sta_content::BuiltIn::Sheet)));
    assert_eq!(sheet.look, Look::Ready);
    assert!(!sheet.keep_label);

    let xform = shown.iter().find(|b| b.sprite_names == ["b_xform"]).unwrap();
    assert_eq!(xform.act, Act::NativeFormation("xform".into()));
    assert_eq!(xform.look, Look::Locked);
    assert!(!xform.keep_label);
}

#[test]
fn palette_cells_and_input_regions_use_cfg_geometry() {
    let app = app();
    let state = app.world().resource::<StockState>();
    let layout = state.layout.as_ref().unwrap();
    let palette = layout.palette().unwrap();
    let cells = visible_cells(&palette, layout.hud);
    assert_eq!(cells.len(), 9);
    assert_eq!((cells[0].x, cells[0].y), (1140.0, 720.0));
    assert_eq!((cells[1].x, cells[1].y), (1217.0, 720.0));
    assert_eq!((cells[3].x, cells[3].y), (1140.0, 679.0));
    assert!(state.solid.iter().any(|r| r.contains(Vec2::new(1150.0, 730.0))));
    assert!(state.solid.iter().any(|r| r.contains(Vec2::new(245.0, 5.0))));
    assert!(!state.solid.iter().any(|r| r.contains(Vec2::new(1100.0, 700.0))));
}

#[test]
fn disabled_info_variant_does_not_leave_invisible_stats_input_regions() {
    use sta_content::gui_cfg::Rect;
    let mut app = app();
    let mut config = app.world().resource::<HudConfig>().clone();
    let cfg = config.gui.as_mut().unwrap();
    cfg.panels.get_mut("info").unwrap().variants.insert(
        2,
        Rect {
            x: 400,
            y: 900,
            w: 0,
            h: 0,
        },
    );
    cfg.rects.insert(
        "hull".into(),
        Rect {
            x: 900,
            y: 100,
            w: 50,
            h: 50,
        },
    );
    app.insert_resource(config);
    app.update();
    assert!(
        !app.world()
            .resource::<StockState>()
            .solid
            .iter()
            .any(|r| r.contains(Vec2::new(1100.0, 100.0)))
    );
}

#[path = "identity_tests.rs"]
mod identity_tests;

#[test]
fn armada1_resource_readouts_are_solid_for_the_pointer() {
    let app = app_with_content_and_config(content(), single_file_config(A1_RESOURCES), crate::shared::ui_profile::UiProfile::Armada2);
    let state = app.world().resource::<StockState>();
    // Canvas 640x480 on the 1920x1080 test viewport (factor 2.25, x + 240): the dilithium, crew and
    // officer panels (80 wide, at 300, 400 and 500) cover x 915..1095, 1140..1320 and 1365..1545.
    for x in [920.0, 1150.0, 1370.0] {
        assert!(state.solid.iter().any(|r| r.contains(Vec2::new(x, 10.0))), "x {x}");
    }
    assert!(!state.solid.iter().any(|r| r.contains(Vec2::new(700.0, 10.0))));
}

#[test]
fn a_zero_resource_panel_area_hides_the_strip_instead_of_taking_the_armada1_path() {
    let raw = format!("{A1_RESOURCES}resourcePanelArea = 0 0 0 0\n");
    let mut app = app_with_content_and_config(content(), single_file_config(&raw), crate::shared::ui_profile::UiProfile::Armada2);
    assert_eq!(resource_label_count(&mut app), 0);
}

/// UI-37: on a 21:9 window the 4:3 sheet is centred; the margins beside it take world input
/// (nothing there is solid), the HUD art does, and every solid rectangle lies inside the one
/// HUD rectangle that the minimap and the palette share.
#[test]
fn margins_beside_the_centred_hud_are_not_solid() {
    for aspect in [21.0_f32 / 9.0, 32.0 / 9.0] {
        let mut cfg = config();
        cfg.aspect = aspect;
        let app = app_with_content_and_config(content(), cfg, crate::shared::ui_profile::UiProfile::Armada2);
        let state = app.world().resource::<StockState>();
        let layout = state.layout.as_ref().unwrap();
        let hud = layout.hud;
        assert_eq!((hud.w, hud.h), (1440.0, 1080.0), "{aspect}");
        assert!(hud.x > 0.0 && (hud.x - (1080.0 * aspect - hud.right())).abs() <= 1.0, "{aspect}: {hud:?}");
        for r in &state.solid {
            assert!(r.x >= hud.x && r.right() <= hud.right() + 0.5, "{aspect}: solid {r:?} leaves the HUD {hud:?}");
        }
        // Left and right margins, at the minimap's and the palette's heights.
        for y in [100.0, 700.0, 1000.0] {
            for x in [2.0, hud.x - 2.0, hud.right() + 2.0, 1080.0 * aspect - 2.0] {
                assert!(!state.solid.iter().any(|r| r.contains(Vec2::new(x, y))), "{aspect}: ({x},{y}) is a margin");
            }
        }
        // HUD art: the minimap panel's first unit and a palette cell, in the shifted positions.
        let map = layout.panel("minimap").unwrap();
        assert_eq!(map.x, hud.x, "{aspect}");
        assert!(state.solid.iter().any(|r| r.contains(Vec2::new(map.x + 5.0, map.y + 5.0))), "{aspect}");
        let cell = layout.palette().unwrap().cell_rect(0, 0);
        assert!(state.solid.iter().any(|r| r.contains(Vec2::new(cell.x + 5.0, cell.y + 5.0))), "{aspect}");
        // FO authors its minimap panel at x = -1: the placed art starts one unit left of the
        // HUD, but the pointer-solid part stops at the HUD's edge.
        {
            let mut fo = config();
            fo.aspect = aspect;
            fo.gui.as_mut().unwrap().rects.insert("minimapPanelArea".into(), sta_content::Rect { x: -1, y: 800, w: 400, h: 400 });
            let app = app_with_content_and_config(content(), fo, crate::shared::ui_profile::UiProfile::Armada2);
            let state = app.world().resource::<StockState>();
            let hud = state.layout.as_ref().unwrap().hud;
            assert_eq!(state.layout.as_ref().unwrap().panel("minimap").unwrap().x, hud.x - 1.0, "{aspect}");
            assert!(state.solid.iter().all(|r| r.x >= hud.x), "{aspect}: solid reaches into the margin");
            assert!(!state.solid.iter().any(|r| r.contains(Vec2::new(hud.x - 0.5, 1000.0))), "{aspect}");
            assert!(state.solid.iter().any(|r| r.contains(Vec2::new(hud.x + 5.0, 1000.0))), "{aspect}");
        }
        let app = {
            let mut cfg = config();
            cfg.aspect = aspect;
            app_with_content_and_config(content(), cfg, crate::shared::ui_profile::UiProfile::Armada2)
        };
        let state = app.world().resource::<StockState>();
        // The same condition input uses: a pointer in a margin leaves the map free.
        let in_margin = crate::ui::hud::HudPointer(state.solid.iter().any(|r| r.contains(Vec2::new(5.0, 900.0))));
        assert_eq!(in_margin, crate::ui::hud::HudPointer(false));
    }
}

/// UI-16, ADR 0007 T1: HUD labels come from the mod's sprite font. No HUD label is
/// plain Bevy `Text` and none opts out through `ScalableText`; the sprite font itself
/// falls back to the TTF where a mod has none.
#[test]
fn stock_hud_labels_are_sprite_text_and_never_scalable() {
    use crate::render::gui_sprites::GuiButtonLabel;
    use crate::render::sprite_font::ScalableText;

    let mut app = app_with_content(content_with_build_count(24));
    app.world_mut().resource_mut::<HudState>().page = Page::Build;
    app.update();
    app.update();
    let world = app.world_mut();
    assert!(world.query::<&ScalableText>().iter(world).next().is_none());
    assert_eq!(world.query::<&StockNav>().iter(world).count(), 2, "paged palette has PREV and NEXT");
    for nav in world.query_filtered::<Entity, With<StockNav>>().iter(world).collect::<Vec<_>>() {
        let kids = world.get::<Children>(nav).expect("nav label").to_vec();
        assert_eq!(kids.len(), 1);
        assert!(world.get::<SpriteText>(kids[0]).is_some());
        assert!(world.get::<Text>(kids[0]).is_none());
    }
    let labels: Vec<Entity> = world.query_filtered::<Entity, With<GuiButtonLabel>>().iter(world).collect();
    assert!(!labels.is_empty());
    for l in labels {
        assert_eq!(world.get::<Node>(l).unwrap().overflow, Overflow::clip());
        let caption = world.get::<Children>(l).unwrap()[0];
        assert!(world.get::<CellCaption>(caption).is_some());
        assert!(world.get::<SpriteText>(caption).is_some(), "button label drawn in the sprite font");
        assert!(world.get::<Text>(caption).is_none());
    }
}

#[test]
fn stock_cell_fallback_fits_wrapped_and_wide_labels_and_recovers() {
    let mut app = App::new();
    app.add_systems(Update, fit_cell_captions);
    let cell = app.world_mut().spawn(Node::default()).id();
    let label = app.world_mut().spawn((CellCaption, Node::default(), ChildOf(cell))).id();
    let set_size = |app: &mut App, id, size| {
        app.world_mut().get_mut::<ComputedNode>(id).unwrap().size = size;
    };
    set_size(&mut app, cell, Vec2::new(80.0, 40.0));
    for (size, scale) in [
        (Vec2::new(80.0, 100.0), 0.4),
        (Vec2::new(100.0, 20.0), 0.8),
        (Vec2::new(40.0, 20.0), 1.0),
    ] {
        set_size(&mut app, label, size);
        app.update();
        assert_eq!(app.world().get::<UiTransform>(label).unwrap().scale, Vec2::splat(scale));
    }
    set_size(&mut app, cell, Vec2::new(20.0, 20.0));
    app.update();
    assert_eq!(app.world().get::<UiTransform>(label).unwrap().scale, Vec2::splat(0.5));
}

// UI-48: the button panel.
mod button_panel {
    use super::*;
    use crate::input::select::CameraFocus;
    use crate::ui::hud::stock::buttons::{self, PanelButton};
    use crate::ui::presentation::ObjectivesView;

    fn panel_config() -> HudConfig {
        let text = format!("{CFG}menuButtonArea = 1500 0 50 30\nidleButtonArea = 1440 0 50 30\nobjectivesButtonArea = 1380 0 50 30\nobjectivesButton = \"my_objectives\"\ncommButtonArea = 0 0 0 0\nhelpButtonArea = 1320 0 50 30\n");
        let (cfg, warnings) = GuiCfg::parse("panel.cfg", &text);
        assert!(warnings.is_empty(), "{warnings:?}");
        HudConfig { gui: Some(cfg.layout_auto()), fit_scale: false, ..default() }
    }

    fn panel_app() -> App {
        let mut app = app_with_content_and_config(content(), panel_config(), crate::shared::ui_profile::UiProfile::Armada2);
        app.insert_resource(ObjectivesView::default());
        app.update();
        app
    }

    fn panel(app: &mut App) -> Vec<(Entity, PanelButton, Vec<String>, WidgetState)> {
        let mut out: Vec<_> = app
            .world_mut()
            .query::<(Entity, &PanelButton, &crate::render::gui_sprites::GuiButton, &WidgetState)>()
            .iter(app.world())
            .map(|(e, b, g, s)| (e, *b, g.names.clone(), *s))
            .collect();
        out.sort_by_key(|o| format!("{:?}", o.1));
        out
    }

    #[test]
    fn the_cfg_places_the_panel_buttons_with_their_sprites_and_a_zero_area_hides_one() {
        let mut app = panel_app();
        let got = panel(&mut app);
        let acts: Vec<_> = got.iter().map(|g| g.1).collect();
        assert_eq!(acts, [PanelButton::Help, PanelButton::Idle, PanelButton::Menu, PanelButton::Objectives], "comm hidden, help drawn: {got:?}");
        let sprite = |b: PanelButton| got.iter().find(|g| g.1 == b).unwrap().2.clone();
        assert_eq!(sprite(PanelButton::Objectives), ["my_objectives"], "the cfg's sprite");
        assert_eq!(sprite(PanelButton::Menu), ["menu_button"], "the engine's default");
        assert_eq!(got.iter().find(|g| g.1 == PanelButton::Help).unwrap().3, crate::shared::widgets::WidgetState::Normal, "help works");
    }

    #[test]
    fn each_panel_button_draws_the_cfg_border_picture_or_the_engine_s_standard_one() {
        let text = format!("{CFG}menuButtonArea = 1500 0 50 30\nidleButtonArea = 1440 0 50 30\nmenuBorder = \"my_frame\"\n");
        let (cfg, _) = GuiCfg::parse("panel.cfg", &text);
        let config = HudConfig { gui: Some(cfg.layout_auto()), fit_scale: false, ..default() };
        let mut app = app_with_content_and_config(content(), config, crate::shared::ui_profile::UiProfile::Armada2);
        app.update();
        let got = panel(&mut app);
        let border = |b: PanelButton| {
            let button = got.iter().find(|g| g.1 == b).unwrap().0;
            let first = app.world().get::<Children>(button).expect("a border child")[0];
            assert!(app.world().get::<crate::ui::hud::button_border::ButtonBorder>(first).is_some(), "the border is the first child");
            app.world().get::<crate::render::gui_sprites::GuiImage>(first).unwrap().names.clone()
        };
        assert_eq!(border(PanelButton::Menu), ["my_frame"], "the cfg's border");
        assert_eq!(border(PanelButton::Idle), [crate::ui::hud::button_border::STANDARD], "the engine's standard border");
    }

    #[test]
    fn help_steps_the_tooltip_mode_round_pointer_framed_off() {
        use crate::ui::tooltip_frame::TooltipMode;
        let mut app = panel_app();
        app.init_resource::<TooltipMode>();
        let help = panel(&mut app).iter().find(|g| g.1 == PanelButton::Help).unwrap().0;
        let mut seen = Vec::new();
        for _ in 0..3 {
            click(app.world_mut(), help);
            app.update();
            seen.push(*app.world().resource::<TooltipMode>());
        }
        assert_eq!(seen, [TooltipMode::Framed, TooltipMode::Off, TooltipMode::Pointer]);
    }

    #[test]
    fn objectives_shows_the_objectives_and_idle_asks_the_camera_for_an_idle_ship() {
        let mut app = panel_app();
        let got = panel(&mut app);
        let find = |b: PanelButton| got.iter().find(|g| g.1 == b).unwrap().0;
        click(app.world_mut(), find(PanelButton::Objectives));
        app.update();
        assert!(app.world().resource::<ObjectivesView>().visible);
        // The test feed's cruiser stands still: it is idle.
        click(app.world_mut(), find(PanelButton::Idle));
        app.update();
        let msgs = app.world().resource::<Messages<CameraFocus>>();
        assert!(msgs.iter_current_update_messages().count() + msgs.len() > 0, "a focus request was sent");
    }

    /// The cfg of an authored button panel near the sheet's top right (own numbers, not any game's): two end
    /// pieces, a first row and a second row below it.
    fn placed_config(aspect: f32) -> HudConfig {
        sheet_config(1600, 1338, aspect)
    }

    /// The same panel on a sheet `canvas_w` units wide, its area starting at `area_x` (a wider authored sheet).
    fn sheet_config(canvas_w: i32, area_x: i32, aspect: f32) -> HudConfig {
        let cfg_text = CFG.replace("screenWidth = 1600", &format!("screenWidth = {canvas_w}"));
        let text = format!(
            "{cfg_text}buttonPanelArea = {area_x} 14 240 36\nbuttonBackgroundPanel = \"bbp\"\nbuttonBackgroundPanelArea = 0 0 240 36\nbuttonBackgroundPanelSize = 2\nbuttonBackgroundPanel_0 = 0 0 18 36\nbuttonBackgroundPanel_1 = 222 0 18 36\n\
             idleButtonArea = 28 2 32 32\nobjectivesButtonArea = 124 2 32 32\nmoreButtonArea = 172 2 32 32\nmenuButtonArea = 172 40 32 32\n"
        );
        let (cfg, warnings) = GuiCfg::parse("panel.cfg", &text);
        assert!(warnings.is_empty(), "{warnings:?}");
        HudConfig { gui: Some(cfg.layout_auto()), aspect, fit_scale: false, ..default() }
    }

    fn group_rect(app: &mut App) -> (Vec2, Vec2) {
        let (node,) = app.world_mut().query_filtered::<(&Node,), With<buttons::ButtonPanelGroup>>().single(app.world()).unwrap();
        let px = |v: Val| if let Val::Px(p) = v { p } else { panic!("{v:?}") };
        (Vec2::new(px(node.left), px(node.top)), Vec2::new(px(node.width), px(node.height)))
    }

    #[test]
    fn the_group_sits_at_the_sheets_top_right_in_the_hud_area_with_its_end_pieces_and_the_buttons_inside_it() {
        let mut app = app_with_content_and_config(content(), placed_config(4.0 / 3.0), crate::shared::ui_profile::UiProfile::Armada2);
        app.update();
        let layout = app.world().resource::<StockState>().layout.clone().unwrap();
        let (pos, size) = group_rect(&mut app);
        let panel = layout.panel("button").unwrap();
        assert_eq!((pos.x, pos.y, size.x, size.y), (panel.x, panel.y, panel.w, panel.h));
        assert!(pos.x + size.x <= layout.hud.right() && (layout.hud.right() - (pos.x + size.x)).abs() < 30.0, "at the sheet's right edge: {pos:?} {size:?}");
        let pieces = app.world_mut().query_filtered::<&Node, (With<crate::render::gui_sprites::GuiImage>, Without<buttons::PanelButton>)>().iter(app.world()).count();
        assert!(pieces >= 2, "the two end pieces are drawn");
        // Every button is a child of the group (its area is relative to it).
        let group = app.world_mut().query_filtered::<Entity, With<buttons::ButtonPanelGroup>>().single(app.world()).unwrap();
        let n = app.world_mut().query::<(&buttons::PanelButton, &ChildOf)>().iter(app.world()).filter(|(_, c)| c.parent() == group).count();
        assert_eq!(n, 4);
    }

    #[test]
    fn the_group_is_placed_inside_the_clamped_centred_area_like_every_panel_with_its_pointer_rect_from_the_same_rect() {
        // ADR 0008 H1/H2: a 4:3 sheet and a 16:9 sheet, four window aspects, the Centred fit.
        for (canvas_w, area_x) in [(1600, 1338), (2000, 1738)] {
            for aspect in [4.0_f32 / 3.0, 16.0 / 9.0, 21.0 / 9.0, 32.0 / 9.0] {
                let mut app = app_with_content_and_config(content(), sheet_config(canvas_w, area_x, aspect), crate::shared::ui_profile::UiProfile::Armada2);
                let (layout, solid) = {
                    let state = app.world().resource::<StockState>();
                    (state.layout.clone().unwrap(), state.solid.clone())
                };
                let tag = format!("sheet {canvas_w}, window {aspect}");
                let r = layout.panel("button").unwrap();
                // Size and sheet-relative position are the sheet's (to the rounding of whole units).
                let s = layout.scale;
                assert!((r.w - 240.0 * s).abs() <= 1.0 && (r.h - 36.0 * s).abs() <= 1.0, "{tag}: size {r:?}");
                assert!(((r.x - layout.hud.x) - area_x as f32 * s).abs() <= 1.0 && ((r.y - layout.hud.y) - 14.0 * s).abs() <= 1.0, "{tag}: place {r:?}");
                assert!(r.x >= layout.hud.x && r.right() <= layout.hud.right() && r.y >= layout.hud.y && r.bottom() <= layout.hud.bottom(), "{tag}: inside the HUD area");
                // Drawn rectangle (the group node) and pointer-solid rectangle are the one placed rect.
                let (pos, size) = group_rect(&mut app);
                assert_eq!((pos.x, pos.y, size.x, size.y), (r.x, r.y, r.w, r.h), "{tag}: drawn");
                assert!(solid.contains(&r), "{tag}: pointer-solid equals the drawn rect");
                assert!(solid.iter().all(|o| o.x >= layout.hud.x - 0.5 && o.right() <= layout.hud.right() + 0.5), "{tag}: no solid outside the HUD area");
            }
        }
        // Stretched fills the window: the rect is the sheet's, scaled per axis, and solid.
        let mut cfg = placed_config(21.0 / 9.0);
        cfg.fit = crate::shared::settings::HudFit::Stretched;
        let app = app_with_content_and_config(content(), cfg, crate::shared::ui_profile::UiProfile::Armada2);
        let state = app.world().resource::<StockState>();
        let layout = state.layout.as_ref().unwrap();
        let r = layout.panel("button").unwrap();
        assert!((r.right() - 1578.0 * layout.scale_x).abs() <= 1.0, "stretched: the sheet's place on the whole window: {r:?}");
        assert!(state.solid.contains(&r));
    }

    #[test]
    fn a_click_on_a_shown_second_row_button_is_pointer_solid_and_a_hidden_one_is_not() {
        let mut app = app_with_content_and_config(content(), placed_config(4.0 / 3.0), crate::shared::ui_profile::UiProfile::Armada2);
        app.update();
        let more = app.world_mut().query::<(Entity, &PanelButton)>().iter(app.world()).find(|(_, p)| **p == PanelButton::More).map(|(e, _)| e).unwrap();
        let layout = app.world().resource::<StockState>().layout.clone().unwrap();
        let panel = layout.panel("button").unwrap();
        let second = layout.at(Vec2::new(panel.x, panel.y), "menuButtonArea").unwrap();
        let centre = Vec2::new(second.x + second.w / 2.0, second.y + second.h / 2.0);
        assert!(!app.world().resource::<StockState>().solid.iter().any(|r| r.contains(centre)), "hidden: the world's");
        click(app.world_mut(), more);
        app.update();
        app.update();
        assert!(app.world().resource::<StockState>().solid.iter().any(|r| r.contains(centre)), "shown: not the world's");
    }

    /// The solid rectangles with the second row open or closed, and the points of the gap between the rows
    /// and of the empty part of the second row, for a profile.
    fn gap_probe(profile: UiProfile, open: bool) -> (bool, bool) {
        let mut app = app_with_content_and_config(content(), placed_config(4.0 / 3.0), profile);
        app.update();
        if open {
            let more = app.world_mut().query::<(Entity, &PanelButton)>().iter(app.world()).find(|(_, p)| **p == PanelButton::More).map(|(e, _)| e).unwrap();
            click(app.world_mut(), more);
            app.update();
            app.update();
        }
        let state = app.world().resource::<StockState>();
        let layout = state.layout.as_ref().unwrap();
        let panel = layout.panel("button").unwrap();
        let second = layout.at(Vec2::new(panel.x, panel.y), "menuButtonArea").unwrap();
        let hit = |p: Vec2| state.solid.iter().any(|r| r.contains(p));
        // Between the rows (below the panel, above the second row) and left of the second row's buttons.
        (hit(Vec2::new(panel.x + panel.w / 2.0, panel.bottom() + 1.0)), hit(Vec2::new(panel.x + 10.0, second.y + 5.0)))
    }

    #[test]
    fn in_the_armada_ii_look_one_pointer_rect_covers_both_rows_while_the_second_row_is_open() {
        assert_eq!(gap_probe(crate::shared::ui_profile::UiProfile::Armada2, true), (true, true), "open: the gap and the empty part are the HUD's");
        assert_eq!(gap_probe(crate::shared::ui_profile::UiProfile::Armada2, false), (false, false), "closed: the first row's area only");
    }

    #[test]
    fn the_fleet_operations_look_keeps_the_buttons_own_areas_while_the_second_row_is_open() {
        assert_eq!(gap_probe(crate::shared::ui_profile::UiProfile::FleetOps, true), (false, false));
        assert_eq!(gap_probe(crate::shared::ui_profile::UiProfile::FleetOps, false), (false, false));
    }

    #[test]
    fn the_group_and_grid_buttons_of_both_armada_ii_family_looks_are_standard_buttons() {
        // Before: only the Armada II look's group carried the shared button ODF's tint, the grid none.
        use crate::ui::hud::button_face::StandardFace;
        for profile in [crate::shared::ui_profile::UiProfile::Armada2, crate::shared::ui_profile::UiProfile::FleetOps] {
            let mut app = app_with_content_and_config(content(), placed_config(4.0 / 3.0), profile);
            let buttons = app.world_mut().query::<&PanelButton>().iter(app.world()).count();
            assert!(buttons >= 4);
            let group = app.world_mut().query_filtered::<(), (With<StandardFace>, With<PanelButton>)>().iter(app.world()).count();
            assert_eq!(group, buttons, "{profile:?}: every group button");
            let cells = app.world_mut().query::<&GridCell>().iter(app.world()).count();
            let grid = app.world_mut().query_filtered::<(), (With<StandardFace>, With<GridCell>)>().iter(app.world()).count();
            assert_eq!(grid, cells, "{profile:?}: every grid button");
        }
    }

    #[test]
    fn the_group_overlaps_no_other_stock_panel_at_any_width() {
        for aspect in [1.0_f32, 5.0 / 4.0, 4.0 / 3.0, 16.0 / 9.0, 21.0 / 9.0] {
            let app = app_with_content_and_config(content(), placed_config(aspect), crate::shared::ui_profile::UiProfile::Armada2);
            let state = app.world().resource::<StockState>();
            let layout = state.layout.as_ref().unwrap();
            let r = layout.panel("button").unwrap();
            let overlaps = |o: R| r.x < o.right() && o.x < r.right() && r.y < o.bottom() && o.y < r.bottom();
            for name in ["resource", "minimap"] {
                assert!(!layout.panel(name).is_some_and(overlaps), "{aspect}: {name}");
            }
            assert!(!layout.info_area(0).is_some_and(overlaps), "{aspect}: info");
            assert!(r.right() <= layout.screen.x + 0.5, "{aspect}: on screen");
        }
    }

    #[test]
    fn the_second_row_starts_hidden_the_first_row_shows_and_more_expands_it_and_menu_opens_the_in_game_menu() {
        let mut app = app_with_content_and_config(content(), placed_config(4.0 / 3.0), crate::shared::ui_profile::UiProfile::Armada2);
        app.update();
        let find = |app: &mut App, b: PanelButton| {
            app.world_mut().query::<(Entity, &PanelButton)>().iter(app.world()).find(|(_, p)| **p == b).map(|(e, _)| e).unwrap()
        };
        let display = |app: &App, e: Entity| app.world().get::<Node>(e).unwrap().display;
        assert!(!app.world().resource::<buttons::ShowMore>().0, "collapsed by default");
        let (menu, more, idle, objectives) =
            (find(&mut app, PanelButton::Menu), find(&mut app, PanelButton::More), find(&mut app, PanelButton::Idle), find(&mut app, PanelButton::Objectives));
        assert_eq!(display(&app, menu), Display::None, "the second row is hidden at the start");
        // The always-visible row: drawn, inside the group, at its own cfg place (the area is relative to the group).
        let layout = app.world().resource::<StockState>().layout.clone().unwrap();
        for (e, key) in [(idle, "idleButtonArea"), (objectives, "objectivesButtonArea"), (more, "moreButtonArea")] {
            assert_eq!(display(&app, e), Display::Flex, "{key} shows when collapsed");
            let node = app.world().get::<Node>(e).unwrap();
            let r = layout.rect(key).unwrap();
            assert_eq!((node.left, node.top), (Val::Px(r.x), Val::Px(r.y)), "{key} at its stock place");
            assert_ne!(*app.world().get::<WidgetState>(e).unwrap(), crate::shared::widgets::WidgetState::Disabled, "{key} is enabled");
        }
        // More expands the row; the menu button then opens the menu through the real press system.
        click(app.world_mut(), more);
        app.update();
        app.update();
        assert_eq!(display(&app, menu), Display::Flex);
        assert_eq!(display(&app, idle), Display::Flex);
        click(app.world_mut(), menu);
        app.update();
        let msgs = app.world().resource::<Messages<crate::ui::ingame_menu::OpenInGameMenu>>();
        assert!(msgs.iter_current_update_messages().count() + msgs.len() > 0, "the in-game menu opens");
        // The expanded state survives a rebuild of the HUD (a layout change).
        app.world_mut().resource_mut::<HudConfig>().aspect = 21.0 / 9.0;
        app.update();
        app.update();
        let menu = find(&mut app, PanelButton::Menu);
        assert_eq!(display(&app, menu), Display::Flex);
        let more = find(&mut app, PanelButton::More);
        click(app.world_mut(), more);
        app.update();
        app.update();
        let menu = find(&mut app, PanelButton::Menu);
        assert_eq!(display(&app, menu), Display::None, "a second press collapses it again");
    }

    #[test]
    fn a_cfg_without_a_panel_area_or_background_still_gives_usable_buttons() {
        let text = format!("{CFG}idleButtonArea = 28 2 32 32\nmenuButtonArea = 172 40 32 32\n");
        let (cfg, _) = GuiCfg::parse("panel.cfg", &text);
        let config = HudConfig { gui: Some(cfg.layout_auto()), aspect: 21.0 / 9.0, fit_scale: false, ..default() };
        let mut app = app_with_content_and_config(content(), config, crate::shared::ui_profile::UiProfile::Armada2);
        app.update();
        assert_eq!(app.world_mut().query::<&PanelButton>().iter(app.world()).count(), 2);
    }

    #[test]
    fn next_idle_takes_the_idle_ships_in_turn() {
        let db = content();
        let mut feed = feed(&db);
        let mut view = (*feed.view).clone();
        let mut second = view.units[0].clone();
        second.id = EntityId(7);
        view.units.push(second);
        let mut enemy = view.units[0].clone();
        enemy.id = EntityId(9);
        enemy.owner = PlayerId(2);
        view.units.push(enemy);
        feed.view = Arc::new(view);
        let first = buttons::next_idle(&feed, None).unwrap().id;
        let then = buttons::next_idle(&feed, Some(first)).unwrap().id;
        let wrap = buttons::next_idle(&feed, Some(then)).unwrap().id;
        assert_eq!((first, then, wrap), (EntityId(1), EntityId(7), EntityId(1)), "own ships only, wrapping");
    }
}

#[test]
fn native_tara_requirements_gate_the_menu_and_dispatched_units() {
    let raw = |body: &str| Arc::new(sta_odf::resolve("test.odf", &mut |_| Some(body.to_owned())).unwrap());
    let fake = sta_content::fake::db();
    let mut builder = ContentDb::builder();
    for weapon in fake.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    for def in fake.units() {
        let mut def = def.clone();
        if def.odf == "fx_cruiser" {
            def.raw = raw("alert = 1\ncombat = 1\ncan_sandd = 1\ncan_explore = 1\nshow_movement_autonomy = 1\n");
            let mut scout = def.clone();
            scout.odf = "scout_only".into();
            scout.key = sta_content::DefRef::new("scout_only").key;
            scout.raw = raw("combat = 1\ncan_sandd = 0\ncan_explore = 1\n");
            builder = builder.unit(scout);
            let mut rig = def.clone();
            rig.odf = "rig".into();
            rig.key = DefRef::new("rig").key;
            rig.class = sta_content::ClassLabel("constructionrig".into());
            rig.raw = raw("ship = 1\nshow_movement_autonomy = 1\ncan_guard = 0\n");
            let mut silent = rig.clone();
            silent.odf = "silent_rig".into();
            silent.key = DefRef::new("silent_rig").key;
            silent.raw = raw("ship = 1\nalert = 0\nshow_movement_autonomy = 1\n");
            builder = builder.unit(rig).unit(silent);
        }
        builder = builder.unit(def);
    }
    let db = Arc::new(builder.build().unwrap());
    let mut app = app_with_content(db.clone());
    let mut source = ScriptedSource::from_json5(
        "{ units: [
          { id: 1, def: 'fx_cruiser', owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
          { id: 2, def: 'scout_only', owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
          { id: 3, def: 'fx_cruiser', owner: 2, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
          { id: 4, def: 'rig', owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
          { id: 5, def: 'silent_rig', owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }
        ] }",
        &db,
    ).unwrap();
    let mut view = (*source.step(&[]).view).clone();
    view.units[0].autonomy = Some([1, 0]);
    view.units[3].autonomy = Some([1, 0]);
    {
        let mut feed = app.world_mut().resource_mut::<HudFeed>();
        feed.view = Arc::new(view);
        feed.selected = (1..=5).map(EntityId).collect();
    }
    {
        let mut state = app.world_mut().resource_mut::<StockState>();
        state.native.groups = vec!["ai".into(), "orders".into()];
        for (odf, command, menu, requirements) in [
            ("scout", "SCOUT", "orders", "ship can_explore"),
            ("sandd", "SEARCH_AND_DESTROY", "orders", "ship combat can_sandd"),
            ("mod_guard", "GUARD", "orders", "ship can_guard"),
            ("green", "GREEN_ALERT", "ai", "alert"),
            ("red", "RED_ALERT", "ai", "alert"),
            ("movemed", "MOVE_MED", "ai", "alert show_movement_autonomy"),
            ("swhigh", "SPECIAL_WEAPON_AUTONOMY_HIGH", "ai", "alert show_sw_autonomy"),
        ] {
            state.native.commands.insert(odf.into(), NativeCommand {
                odf: format!("{odf}.odf"),
                command: command.into(),
                button: odf.into(),
                menu: Some(menu.into()),
                source: requirements.split_whitespace().map(str::to_owned).collect(),
                tooltip: Some(format!("TIP_{odf}")),
                verbose: Some(format!("VERBOSE_{odf}")),
                ..default()
            });
        }
    }
    app.update();
    let orders = cell(&mut app, Act::OpenNativeMenu(1));
    click(app.world_mut(), orders);
    app.update();
    app.update();
    let search = cell(&mut app, Act::NativeOrder("sandd".into()));
    let tooltip = app.world().get::<Tooltip>(search).unwrap();
    assert_eq!(tooltip.short, "TIP_sandd");
    assert_eq!(tooltip.verbose.as_deref(), Some("VERBOSE_sandd"));
    let guard = Act::Target(TargetMode::Guard);
    let _ = cell(&mut app, guard.clone());
    let state = app.world().resource::<StockState>();
    let feed = app.world().resource::<HudFeed>();
    assert_eq!(action_feed(Some(state), feed, &guard).own_selection(), [EntityId(1), EntityId(2), EntityId(5)]);
    let either = NativeCommand {
        source: vec!["alert".into(), "can_sandd".into()], source_any: true,
        source_not: vec!["combat".into()], ..default()
    };
    assert_eq!(feed.selected_units().into_iter().filter(|u| orders::source_allowed(feed, &either, u))
        .map(|u| u.id).collect::<Vec<_>>(), [EntityId(4)]);
    click(app.world_mut(), search);
    app.update();
    app.update();
    // The order closed the menu (`toggles::closes_menu`); the alerts below leave theirs open.
    assert_eq!(app.world().resource::<HudState>().page, Page::Top);
    let orders = cell(&mut app, Act::OpenNativeMenu(1));
    click(app.world_mut(), orders);
    app.update();
    app.update();
    let scout = cell(&mut app, Act::NativeOrder("scout".into()));
    click(app.world_mut(), scout);
    app.update();
    app.update();
    assert_eq!(app.world().resource::<HudState>().page, Page::Top);
    let ai = cell(&mut app, Act::OpenNativeMenu(0));
    click(app.world_mut(), ai);
    app.update();
    app.update();
    let red = cell(&mut app, Act::NativeOrder("red".into()));
    let medium = cell(&mut app, Act::NativeOrder("movemed".into()));
    assert!(app.world().get::<GuiActive>(red).unwrap().0);
    assert!(app.world().get::<GuiActive>(medium).unwrap().0);
    assert!(!app.world().resource::<StockState>().grid.iter().any(|b| b.act == Act::NativeOrder("swhigh".into())));
    let green = cell(&mut app, Act::NativeOrder("green".into()));
    click(app.world_mut(), green);
    app.update();
    click(app.world_mut(), medium);
    app.update();
    use sta_sim::command::{AlertState, AutonomyKind, AutonomyLevel};
    assert_eq!(app.world().resource::<CommandQueue>().0, [
        CommandKind::Order(Order::SearchAndDestroy { units: vec![EntityId(1)] }),
        CommandKind::Order(Order::Scout { units: vec![EntityId(1), EntityId(2)] }),
        CommandKind::Order(Order::Alert { units: vec![EntityId(1), EntityId(4)], level: AlertState::Green }),
        CommandKind::Order(Order::Autonomy { units: vec![EntityId(1), EntityId(4)], kind: AutonomyKind::Movement, level: AutonomyLevel::Medium }),
    ]);
}

#[test]
fn installed_a2_command_options_follow_producer_defaults_and_unit_roles() {
    use TargetMode as Target;
    let Some(vfs) = sta_testkit::install_with_mod(sta_testkit::Kind::StockSecond)
        .and_then(|install| install.mount()) else { return };
    check_installed_command_options(&vfs, &[
        ("fconst", true, Act::OpenBuild),
        ("kconst", true, Act::OpenBuild),
        ("fyard", true, Act::Target(Target::Rally)),
        ("fmining", false, Act::Recrew),
        ("ffreight", true, Act::Target(Target::Mine)),
        ("fcolony", true, Act::Target(Target::Colonize)),
        ("fsrepair", true, Act::Target(Target::RepairOther)),
    ]);
}

#[test]
fn installed_fo4_builders_keep_their_authored_command_options() {
    let Some(vfs) = sta_testkit::install_with_mod(sta_testkit::Kind::ModFamily)
        .filter(|install| install.mod_string() == "Fleet Ops 4.0")
        .and_then(|install| install.mount()) else { return };
    check_installed_command_options(&vfs, &[
        ("bor_assemblery", true, Act::OpenBuild),
        ("fed_outposty", true, Act::Target(TargetMode::Rally)),
    ]);
}

fn check_installed_command_options(vfs: &sta_vfs::Vfs, cases: &[(&str, bool, Act)]) {
    use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use sta_sim::{Sim, Vec3};

    let (index, _) = sta_content::OdfIndex::build(vfs);
    let (db, _) = ContentDb::load(vfs, &index).unwrap();
    let db = Arc::new(db);
    let native = NativeCommands::load(vfs);
    let ai = native.menu_id("ai").expect("stock AI menu");
    let orders = native.menu_id("orders").expect("stock orders menu");
    let player = PlayerId(1);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 1,
        map: Arc::new(sta_content::MapDef::empty()),
        content: db.clone(),
        players: vec![PlayerSetup { id: player, team: TeamId(1), race: "fed".into(), control: Control::Human }],
        options: GameOptions::default(),
    });
    for &(odf, has_ai, ref role_action) in cases {
        let def = db.key(odf).expect("installed ODF");
        let id = sim.spawn_def(def, player, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let feed = HudFeed { view: sim.view(), player, selected: vec![id], content: Some(db.clone()), ..default() };
        let root = buttons(&feed, Page::Top, &native);
        assert_eq!(root.iter().any(|b| b.act == Act::OpenNativeMenu(ai)), has_ai, "{odf}");
        assert!(root.iter().any(|b| &b.act == role_action), "{odf}: missing {role_action:?}");
        if odf == "fconst" {
            assert!(db.unit(def).unwrap().raw.bool("alert").is_none());
            let ai_buttons = buttons(&feed, Page::Native(ai), &native);
            for name in ["galert", "movelow", "swnone"] {
                assert!(ai_buttons.iter().any(|b| b.act == Act::NativeOrder(name.into())), "{odf}: {name}");
            }
            let ordinary = buttons(&feed, Page::Native(orders), &native);
            assert!(ordinary.iter().any(|b| b.act == Act::Target(TargetMode::Guard)));
            assert!(ordinary.iter().any(|b| b.act == Act::Target(TargetMode::Patrol)));
            assert!(ordinary.iter().any(|b| b.act == Act::NativeOrder("repair".into())));
            assert!(!ordinary.iter().any(|b| b.act == Act::Target(TargetMode::Attack)));
            let record = native.get("repair").unwrap();
            assert_eq!(super::orders::Kind::read(record).unwrap().command(&feed, record),
                Some((CommandKind::Order(Order::Repair { units: vec![id], yard: None }), vec![id])));
        } else if odf == "fyard" {
            let record = native.get("decom").unwrap();
            assert!(record.source_any);
            assert_eq!(super::orders::Kind::read(record).unwrap().command(&feed, record),
                Some((CommandKind::Order(Order::Decommission { units: vec![id], yard: None }), vec![id])));
        }
    }
}

#[test]
fn installed_a2_command_parity_roles_read_authored_odfs() {
    use sta_content::def::FerengiRole;
    use sta_sim::command::{AttackMode, TradeResource};
    use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use sta_sim::{Sim, Vec3};

    let Some(vfs) = sta_testkit::install_with_mod(sta_testkit::Kind::StockSecond)
        .and_then(|install| install.mount()) else { return };
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let db = Arc::new(ContentDb::load(&vfs, &index).unwrap().0);
    let native = NativeCommands::load(&vfs);
    let player = PlayerId(1);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 1, map: Arc::new(sta_content::MapDef::empty()), content: db.clone(),
        players: vec![PlayerSetup { id: player, team: TeamId(1), race: "fed".into(), control: Control::Human }],
        options: GameOptions::default(),
    });
    let mut select = |name: &str| {
        let key = db.key(name).unwrap();
        let id = sim.spawn_def(key, player, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let feed = HudFeed {
            view: sim.view(), player, selected: vec![id], content: Some(db.clone()), ..default()
        };
        (id, feed)
    };
    let (id, feed) = select("zferscav");
    let order = |feed: &HudFeed, name| {
        let record = native.get(name).unwrap();
        super::orders::Kind::read(record).unwrap().command(feed, record).map(|(cmd, _)| cmd)
    };
    assert_eq!(db.unit(db.key("zferscav").unwrap()).unwrap().ferengi_role, Some(FerengiRole::Scavenger));
    for (name, mode) in [("farrow", AttackMode::FlyBy), ("fcircle", AttackMode::Circle), ("fclover", AttackMode::Cloverleaf)] {
        assert_eq!(order(&feed, name), Some(CommandKind::Order(Order::AttackMode { units: vec![id], mode })));
    }
    assert_eq!(order(&feed, "superrepair"), Some(CommandKind::Order(Order::PriorityRepair { units: vec![id], yard: None })));

    let (id, feed) = select("brecycle");
    assert_eq!(order(&feed, "recyclemet"), Some(CommandKind::Order(Order::RecycleResources { units: vec![id], from: TradeResource::Metal })));
    assert_eq!(order(&feed, "recycledil"), Some(CommandKind::Order(Order::RecycleResources { units: vec![id], from: TradeResource::Dilithium })));

    let (_, feed) = select("ftrading");
    assert!(buttons(&feed, Page::Top, &native).iter().any(|b| b.act == Act::Target(TargetMode::Rally)));
    let (_, feed) = select("zfercarg");
    assert_eq!(db.unit(db.key("zfercarg").unwrap()).unwrap().ferengi_role, Some(FerengiRole::Trader));
    assert!(feed.selected_units().into_iter().all(|unit| feed.cargo_ship(unit)));
    let source = native.get("strade").unwrap();
    assert!(feed.selected_units().into_iter().all(|unit| super::orders::source_allowed(&feed, source, unit)));
}

// ---- the Armada II cinematic window (#1073): authored layout data only, no install numbers

/// A sheet that declares the window: the panel, the display, three frame pieces and the still.
const WINDOW_CFG: &str = "\
screenWidth = 1600
screenHeight = 1200
minimapPanelArea = 0 800 400 400
cinematicPanelArea = 1200 800 400 400
cinematicDisplayArea = 20 30 300 300
cinematicBackgroundPanel = \"cine_frame\"
cinematicBackgroundPanelSize = 3
cinematicBackgroundPanel_0 = 0 0 400 30
cinematicBackgroundPanel_1 = 0 30 20 340
cinematicBackgroundPanel_2 = 0 370 400 30
cinematicDefaultBackground = \"cine_still\"
";

/// The same sheet with the window declared off (no area, a zero size).
const OFF_CFG: &str = "\
screenWidth = 1600
screenHeight = 1200
minimapPanelArea = 0 800 400 400
cinematicPanelArea = -1 -1 0 0
cinematicDisplayArea = 0 0 0 0
cinematicBackgroundPanelSize = 0
";

fn window_app(cfg: &str, aspect: f32, fit: crate::shared::settings::HudFit, view: bool) -> App {
    let (parsed, warnings) = GuiCfg::parse("authored_window.cfg", cfg);
    assert!(warnings.is_empty(), "{warnings:?}");
    let config = HudConfig { gui: Some(parsed.layout_auto()), aspect, fit, fit_scale: false, ..default() };
    let mut app = app_with_content_and_config(content(), config, crate::shared::ui_profile::UiProfile::Armada2);
    if view {
        app.world_mut().insert_resource(crate::render::action_camera::ActionView { image: Handle::default() });
        // Rebuild the body with the picture's resource in place.
        app.world_mut().resource_mut::<HudConfig>().aspect += 0.001;
        app.update();
        app.update();
    }
    app
}

fn px(n: &Node) -> R {
    let (Val::Px(x), Val::Px(y), Val::Px(w), Val::Px(h)) = (n.left, n.top, n.width, n.height) else { panic!("px") };
    R::new(x, y, w, h)
}

fn art_named(app: &mut App, name: &str) -> Vec<(usize, R)> {
    let mut found: Vec<(usize, R)> = app
        .world_mut()
        .query::<(&crate::render::gui_sprites::GuiImage, &Node)>()
        .iter(app.world())
        .filter(|(g, _)| g.names.first().is_some_and(|n| n == name))
        .map(|(g, n)| (g.frame, px(n)))
        .collect();
    found.sort_by_key(|f| f.0);
    found
}

fn picture_nodes(app: &mut App) -> Vec<R> {
    app.world_mut().query_filtered::<&Node, With<crate::render::action_camera::ActionPicture>>().iter(app.world()).map(px).collect()
}

#[test]
fn a_layout_that_declares_the_window_gets_panel_frame_still_and_picture_in_both_fits() {
    use crate::shared::settings::HudFit;
    for fit in HudFit::ALL {
        for aspect in [4.0_f32 / 3.0, 16.0 / 9.0, 21.0 / 9.0] {
            let mut app = window_app(WINDOW_CFG, aspect, fit, true);
            let layout = app.world().resource::<StockState>().layout.clone().unwrap();
            let panel = layout.panel("cinematic").expect("the declared panel");
            let origin = Vec2::new(panel.x, panel.y);
            let display = layout.at(origin, "cinematicDisplayArea").unwrap();
            let want: Vec<(usize, R)> = layout
                .pieces_in("cinematic", "cinematicBackgroundPanel")
                .into_iter()
                .map(|p| (p.frame, R::new(origin.x + p.rect.x, origin.y + p.rect.y, p.rect.w, p.rect.h)))
                .collect();
            assert_eq!(want.len(), 3);
            assert_eq!(art_named(&mut app, "cine_frame"), want, "{fit:?} {aspect}: frame pieces at the declared rectangles");
            assert_eq!(art_named(&mut app, "cine_still"), vec![(0, display)], "{fit:?} {aspect}: the still picture fills the display");
            assert_eq!(picture_nodes(&mut app), vec![display], "{fit:?} {aspect}: the live picture is in the display");
            // The panel group moves as a whole with the sheet: everything stays inside it.
            let inside = |r: R| r.x >= layout.hud.x - 0.5 && r.right() <= layout.hud.right() + 0.5 && r.y >= layout.hud.y - 0.5 && r.bottom() <= layout.hud.bottom() + 0.5;
            assert!(inside(panel) && inside(display), "{fit:?} {aspect}");
            // Centred keeps the picture's aspect on every window; Stretched scales per axis like every panel.
            if fit == HudFit::Centred {
                assert!((display.w / display.h - 1.0).abs() < 0.01, "{aspect}: the 1:1 display stays square");
            }
            // The window has no buttons of its own and shields the pointer.
            let buttons = app.world_mut().query::<&super::buttons::PanelButton>().iter(app.world()).filter(|b| matches!(b, super::buttons::PanelButton::Menu | super::buttons::PanelButton::Unavailable)).count();
            assert_eq!(buttons, 0, "{fit:?} {aspect}");
            assert!(app.world().resource::<StockState>().solid.contains(&panel), "{fit:?} {aspect}: the panel takes the pointer");
        }
    }
}

#[test]
fn without_the_action_view_the_window_still_draws_its_frame_and_still_but_no_picture() {
    let mut app = window_app(WINDOW_CFG, 16.0 / 9.0, crate::shared::settings::HudFit::Centred, false);
    assert_eq!(art_named(&mut app, "cine_frame").len(), 3);
    assert_eq!(art_named(&mut app, "cine_still").len(), 1);
    assert!(picture_nodes(&mut app).is_empty());
}

#[test]
fn a_layout_that_declares_the_window_off_or_not_at_all_gets_no_window() {
    use crate::shared::settings::HudFit;
    for cfg in [OFF_CFG, "screenWidth = 1600\nscreenHeight = 1200\nminimapPanelArea = 0 800 400 400\n"] {
        for fit in HudFit::ALL {
            let mut app = window_app(cfg, 16.0 / 9.0, fit, true);
            assert!(art_named(&mut app, "cine_frame").is_empty() && art_named(&mut app, "cine_still").is_empty());
            assert!(picture_nodes(&mut app).is_empty(), "{fit:?}: no live picture");
            let layout = app.world().resource::<StockState>().layout.clone().unwrap();
            assert!(layout.panel("cinematic").is_none());
        }
    }
}

/// Fleet Operations and Roots switch the window off in `RTS_CFG.h`: frame, still and picture are gone and the panel no
/// longer takes the pointer. Without the entry, or with another value, the layout decides. Armada II ignores the entry
/// (all read from the executable and the hooks, static).
#[test]
fn the_rules_switch_the_window_off_under_the_fleet_operations_hooks_only() {
    use sta_content::Profile::{FleetOps4, Fo3, Fo4, Sta2Classic};
    let dir = std::env::temp_dir().join(format!("sta64_cinematic_switch_{}", std::process::id()));
    let shown = |profile, rules: &str| {
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Data")).unwrap();
        std::fs::write(dir.join("Data/RTS_CFG.h"), rules).unwrap();
        let mut app = window_app(WINDOW_CFG, 16.0 / 9.0, crate::shared::settings::HudFit::Centred, true);
        app.insert_resource(feed(&content_with_profile(profile)));
        app.insert_resource(crate::shared::mounted::Mounted(sta_vfs::Vfs::mount_install(&dir, None).unwrap()));
        app.update();
        app.update();
        let state = app.world().resource::<StockState>();
        let panel = state.layout.as_ref().unwrap().panel("cinematic").expect("the layout declares the window");
        let solid = state.solid.contains(&panel);
        let parts = (art_named(&mut app, "cine_frame").len(), art_named(&mut app, "cine_still").len(), picture_nodes(&mut app).len());
        assert!(parts == (3, 1, 1) && solid || parts == (0, 0, 0) && !solid, "all of the window or nothing: {parts:?} {solid}");
        solid
    };
    let (off, on, absent) = ("int cfgCINEMATIC_WINDOW_ENABLED = 0;\n", "int cfgCINEMATIC_WINDOW_ENABLED = 1;\n", "int OTHER = 0;\n");
    for profile in [Fo3, FleetOps4, Fo4] {
        assert_eq!([off, on, absent].map(|rules| shown(profile, rules)), [false, true, true], "{profile:?}");
    }
    assert_eq!([off, on, absent].map(|rules| shown(Sta2Classic, rules)), [true; 3]);
    let _ = std::fs::remove_dir_all(&dir);
}

fn picture_visibility(app: &mut App) -> Vec<Visibility> {
    app.world_mut().query_filtered::<&Visibility, With<crate::render::action_camera::ActionPicture>>().iter(app.world()).copied().collect()
}

/// The "Cinematic window" setting (read from the executable, static): on shows the live picture, off shows only the
/// still under it, and the cameras (which run only while the picture is visible) stop.
#[test]
fn the_cinematic_window_setting_shows_the_live_picture_or_only_the_still() {
    use crate::shared::settings::Settings;
    let mut app = window_app(WINDOW_CFG, 16.0 / 9.0, crate::shared::settings::HudFit::Centred, true);
    app.update();
    assert_eq!(picture_visibility(&mut app), vec![Visibility::Inherited], "no setting resource: shown");
    app.insert_resource(Settings { cinematic_window: false, ..default() });
    app.update();
    assert_eq!(picture_visibility(&mut app), vec![Visibility::Hidden], "off: the live picture is hidden");
    assert_eq!(art_named(&mut app, "cine_still").len(), 1, "and the still under it stays");
    assert_eq!(art_named(&mut app, "cine_frame").len(), 3, "and the frame");
    app.insert_resource(Settings { cinematic_window: true, ..default() });
    app.update();
    assert_eq!(picture_visibility(&mut app), vec![Visibility::Inherited], "on again");
}

/// A double click on the Armada II window's picture swaps the views (read from the executable, static), a single
/// click does not; the interval is the selection's (INTERIM). Time is stepped by hand.
#[test]
fn a_double_click_on_the_picture_swaps_the_views_and_a_single_click_does_not() {
    use bevy::time::TimeUpdateStrategy;
    let mut app = window_app(WINDOW_CFG, 16.0 / 9.0, crate::shared::settings::HudFit::Centred, true);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(100)))
        .init_resource::<crate::shared::camera::TacticalView>();
    app.update();
    let picture = app.world_mut().query_filtered::<Entity, With<crate::render::action_camera::ActionPicture>>().single(app.world()).unwrap();
    let swapped = |app: &mut App| app.world_mut().resource_mut::<crate::shared::camera::TacticalView>().take_toggle_request();
    click(app.world_mut(), picture);
    app.update();
    assert!(!swapped(&mut app), "one click: no swap");
    // The second click 0.1 s later: a double click.
    click(app.world_mut(), picture);
    app.update();
    assert!(swapped(&mut app), "two clicks inside the interval: the views swap");
    // A double click is spent: the next click starts over.
    click(app.world_mut(), picture);
    app.update();
    assert!(!swapped(&mut app));
    // Clicks further apart than the interval are two single clicks.
    for _ in 0..6 {
        app.update();
    }
    click(app.world_mut(), picture);
    app.update();
    assert!(!swapped(&mut app), "a slow second click is a single click");
}

#[test]
fn the_movie_panel_and_the_window_read_the_same_keys_and_the_window_goes_quiet_while_a_clip_plays() {
    use crate::shared::settings::HudFit;
    // One layout, one spec: the movie panel's display is the window's picture rectangle.
    let app = window_app(WINDOW_CFG, 16.0 / 9.0, HudFit::Centred, true);
    let layout = app.world().resource::<StockState>().layout.clone().unwrap();
    let spec = crate::ui::hud::cinematic::stock_spec(&layout).expect("the movie panel");
    let panel = layout.panel("cinematic").unwrap();
    let display = layout.at(Vec2::new(panel.x, panel.y), "cinematicDisplayArea").unwrap();
    assert_eq!((spec.panel, spec.display), (panel, display));
    // The window's camera pair goes quiet while a clip waits for or plays in a panel:
    // `render::action_camera::tests::the_cameras_go_quiet_while_a_clip_plays_in_the_panel`.
}

/// Install-gated (`STA64_TEST_A2_STOCK_INSTALL` or `STA64_TEST_ROOTS_INSTALL`,
/// read at run time, no numbers committed): for every mounted `gui_*.cfg`, the window exists exactly
/// when the layout declares a visible cinematic panel; then its frame pieces and its still picture
/// resolve in the install's GUI sprite tables. A layout that declares it off yields no window.
#[test]
fn installed_layouts_give_a_window_exactly_where_they_declare_one_and_its_art_resolves() {
    let mut ran = 0;
    for var in ["STA64_TEST_A2_STOCK_INSTALL", "STA64_TEST_ROOTS_INSTALL"] {
        let Some(root) = std::env::var_os(var) else { continue };
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), None).unwrap();
        let tables: Vec<_> = vfs
            .list("sprites")
            .into_iter()
            .filter(|p| p.rsplit('/').next().is_some_and(|f| f.starts_with("gui_") && f.ends_with(".spr")))
            .map(|p| crate::render::gui_sprites::read_table(&vfs, &p))
            .collect();
        let resolves = |name: &str, frame: usize| {
            tables.iter().any(|t| t.sprite(&format!("{name}.{frame}")).is_some() || (frame == 0 && t.sprite(name).is_some()))
        };
        for cfg in vfs.list("misc").into_iter().filter(|p| p.rsplit('/').next().is_some_and(|f| f.starts_with("gui_") && f.ends_with(".cfg"))) {
            let file = cfg.rsplit('/').next().unwrap();
            let Some(gui) = crate::ui::hud::gui_sheet::gui_layout(&vfs, file) else { continue };
            let layout = StockLayout::for_aspect_fit(&gui, 4.0 / 3.0, crate::shared::settings::HudFit::Centred);
            let mut world = World::new();
            let root_entity = world.spawn_empty().id();
            let mut queue = bevy::ecs::world::CommandQueue::default();
            let drawn = window::spawn_a2(&mut Commands::new(&mut queue, &world), root_entity, &layout, None);
            queue.apply(&mut world);
            assert_eq!(drawn, layout.panel("cinematic").is_some(), "{var} {file}: a window exactly where the layout declares one");
            if !drawn {
                assert_eq!(world.entity(root_entity).get::<Children>().map_or(0, |c| c.len()), 0, "{var} {file}: nothing drawn");
                continue;
            }
            ran += 1;
            for piece in layout.pieces_in("cinematic", "cinematicBackgroundPanel") {
                assert!(resolves(&piece.name, piece.frame), "{var} {file}: frame piece {} does not resolve", piece.frame);
            }
            if let Some(still) = layout.name("cinematicDefaultBackground") {
                assert!(resolves(still, 0), "{var} {file}: the still picture does not resolve");
            }
        }
    }
    if ran == 0 {
        eprintln!("SKIP: no install, or no layout declares the window: set STA64_TEST_A2_STOCK_INSTALL or STA64_TEST_ROOTS_INSTALL");
    }
}

#[test]
fn armada2_yard_personnel_and_emblem_use_builder_rectangles() {
    use crate::render::gui_sprites::GuiImage;
    use crate::ui::hud::readouts::{Readout, ReadoutTarget};

    let base = content();
    let mut db = ContentDb::builder().profile(base.profile()).features(base.features().clone());
    for weapon in base.weapons() {
        db = db.weapon(weapon.clone());
    }
    for def in base.units() {
        let mut def = def.clone();
        if def.odf == "fx_yard" {
            def.build.officers = Fixed::from_int(10);
            def.race = "federation".into();
        }
        db = db.unit(def);
    }
    let db = Arc::new(db.build().unwrap());
    let cfg = inherited_config("", "\
infoBuildCrew = 30 30 60 24
infoBuildCrewIcon = 5 30 24 24
infoBuildOfficers = 30 55 60 24
infoBuildOfficersIcon = 5 55 24 24
infoBuildEnergy = 30 80 60 24
infoBuildEnergyIcon = 5 80 24 24
infoBuildShieldBar = 5 105 80 8
infoProgressBar = 210 280 210 10
infoSingleRaceIconDisplayArea = 405 20 80 80
");
    let mut app = app_with_content_and_config(db.clone(), cfg, crate::shared::ui_profile::UiProfile::Armada2);
    let mut feed = app.world().resource::<HudFeed>().clone();
    let unit = &mut Arc::make_mut(&mut feed.view).units[0];
    unit.def = db.key("fx_yard").unwrap();
    unit.crew = Some([Fixed::from_int(150); 2]);
    unit.energy = Some([Fixed::from_int(7), Fixed::from_int(10)]);
    unit.hull = [Fixed::from_int(50), Fixed::from_int(100)];
    unit.shields = [[Fixed::from_int(100); 2]; 4];
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();
    let person_label = |app: &mut App, value: &str| {
        app.world_mut().query::<(Entity, &SpriteText, &ChildOf, &Visibility, &selection_readouts::SelectionReadout)>()
            .iter(app.world())
            .find(|(_, text, _, vis, _)| text.text == value && **vis == Visibility::Inherited)
            .map(|(entity, _, parent, _, _)| (entity, app.world().get::<Node>(parent.parent()).unwrap().clone()))
            .unwrap()
    };
    for (key, count) in [("infoBuildCrew", "150"), ("infoBuildOfficers", "10"), ("infoBuildEnergy", "70%")] {
        let (_, placement) = person_label(&mut app, count);
        let layout = app.world().resource::<StockState>().layout.as_ref().unwrap();
        let rect = layout.at(layout.info_origin(2), key).unwrap();
        assert_eq!((placement.left, placement.top), (Val::Px(rect.x), Val::Px(rect.y)));
    }
    assert!(app.world_mut().query::<&GuiImage>().iter(app.world())
        .any(|image| image.names.iter().any(|name| name == "federation_icon")));
    assert!(app.world().resource::<HudFeed>().production.is_empty());
    assert!(app.world_mut().query::<&GuiImage>().iter(app.world())
        .any(|image| image.names.iter().any(|name| name == "large_construction_bar")));
    assert!(app.world_mut()
        .query::<(&info::StockBar, &Node, &BackgroundColor)>()
        .iter(app.world())
        .any(|(bar, node, color)| matches!(bar, info::StockBar::NativeHealth(w) if node.width == Val::Px(*w * 0.5))
            && color.0 == Color::srgb(0.0, 1.0, 0.0)),
        "stock health gauge shows half hull with a full-shield tint");

    assert_eq!(app.world_mut().query::<&ReadoutTarget>().iter(app.world())
        .filter(|ReadoutTarget(_, kind)| matches!(kind, Readout::Officers)).count(), 2);

    let (officer, _) = person_label(&mut app, "10");
    let (crew, _) = person_label(&mut app, "150");
    let mut feed = app.world().resource::<HudFeed>().clone();
    let unit = &mut Arc::make_mut(&mut feed.view).units[0];
    unit.crew.as_mut().unwrap()[0] = Fixed::from_int(73);
    unit.energy = None;
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();
    assert_eq!(person_label(&mut app, "73").0, crew);
    assert_eq!(person_label(&mut app, "10").0, officer);
    assert!(app.world_mut().query::<(&SpriteText, &Visibility, &selection_readouts::SelectionReadout)>()
        .iter(app.world()).any(|(text, vis, _)| text.text == "70%" && *vis == Visibility::Hidden));
}

#[test]
fn a_full_build_queue_hides_the_builder_cards_race_icon_unless_roots_keeps_it() {
    use crate::render::gui_sprites::GuiImage;
    use sta_sim::production::view::{ProductionJobView, ProductionView};

    let base = content();
    let emblem_shown = |keep: bool, queued: u64| {
        let mut db = ContentDb::builder().profile(base.profile()).features(base.features().clone());
        for weapon in base.weapons() {
            db = db.weapon(weapon.clone());
        }
        for def in base.units() {
            let mut def = def.clone();
            if def.odf == "fx_yard" {
                def.race = "federation".into();
                def.stats.race_icon_at_full_queue = keep;
            }
            db = db.unit(def);
        }
        let db = Arc::new(db.build().unwrap());
        let cfg = inherited_config("", "infoSingleRaceIconDisplayArea = 405 20 80 80\n");
        let mut app = app_with_content_and_config(db.clone(), cfg, crate::shared::ui_profile::UiProfile::Armada2);
        let mut feed = app.world().resource::<HudFeed>().clone();
        let unit = &mut Arc::make_mut(&mut feed.view).units[0];
        unit.def = db.key("fx_yard").unwrap();
        let yard = unit.id;
        let item = db.key("fx_yard").unwrap();
        let jobs = (0..queued)
            .map(|n| ProductionJobView { queue_id: Some(sta_sim::command::BuildQueueId(n)), def: item, progress: Fixed::ZERO, paid: false, started: n == 0 })
            .collect();
        feed.production = vec![ProductionView { builder: yard, jobs, site: None, portal: None, research: None, officer_upgrades: None }];
        *app.world_mut().resource_mut::<HudFeed>() = feed;
        // One frame: the card is built and its race icon set in the same frame, so a full yard never flashes it.
        app.update();
        app.world_mut()
            .query::<(&GuiImage, &Visibility)>()
            .iter(app.world())
            .find(|(image, _)| image.names.iter().any(|name| name == "federation_icon"))
            .map(|(_, visibility)| *visibility != Visibility::Hidden)
            .expect("the builder card has a race icon")
    };
    assert!(emblem_shown(false, 9), "nine queued");
    assert!(!emblem_shown(false, 10), "a full queue covers it");
    assert!(emblem_shown(true, 10), "Roots: a zero percentNebulaWarn keeps it");
}

#[test]
fn roots_hosted_classic_uses_medium_card_readouts_and_live_values() {
    use crate::render::gui_sprites::GuiImage;
    use crate::ui::hud::readouts::{Readout, ReadoutTarget};

    let base = content();
    let mut db = ContentDb::builder().profile(base.profile()).features(base.features().clone());
    for weapon in base.weapons() {
        db = db.weapon(weapon.clone());
    }
    for def in base.units() {
        let mut def = def.clone();
        if def.odf == "fx_cruiser" {
            def.build.officers = Fixed::from_int(4);
            def.build.list.clear();
            let mut no_officers = def.clone();
            no_officers.odf = "fx_cruiser_no_officers".into();
            no_officers.build.officers = Fixed::ZERO;
            db = db.unit(no_officers);
        }
        db = db.unit(def);
    }
    let db = Arc::new(db.build().unwrap());
    let cfg = inherited_config("", "\
infoCrewNum = 37 35 57 24
infoCrewNumIcon = 8 35 24 24
infoOfficers = 37 65 57 24
infoOfficersIcon = 8 65 24 24
infoEnergy = 37 95 57 24
infoEnergyIcon = 8 95 24 24
");
    let mut app = app_with_content_and_config(db.clone(), cfg, crate::shared::ui_profile::UiProfile::FleetOps);
    let mut feed = app.world().resource::<HudFeed>().clone();
    let unit = &mut Arc::make_mut(&mut feed.view).units[0];
    unit.crew = Some([Fixed::from_int(150); 2]);
    unit.energy = Some([Fixed::from_int(2), Fixed::from_int(3)]);
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();

    let rect = |app: &App, key| {
        let layout = app.world().resource::<StockState>().layout.as_ref().unwrap();
        layout.at(layout.info_origin(1), key).unwrap()
    };
    let label = |app: &mut App, key| {
        let r = rect(app, key);
        app.world_mut()
            .query::<(Entity, &SpriteText, &ChildOf, &Visibility, &selection_readouts::SelectionReadout)>()
            .iter(app.world())
            .find_map(|(entity, text, parent, vis, _)| {
                let node = app.world().get::<Node>(parent.parent())?;
                (node.left == Val::Px(r.x) && node.top == Val::Px(r.y))
                    .then(|| (entity, text.text.clone(), *vis))
            })
            .unwrap_or_else(|| panic!("missing selection label for {key}"))
    };
    let icon = |app: &mut App, key| {
        let r = rect(app, key);
        app.world_mut()
            .query::<(&GuiImage, &Node, &Visibility, &selection_readouts::SelectionReadout)>()
            .iter(app.world())
            .find_map(|(image, node, vis, _)| {
                (node.left == Val::Px(r.x) && node.top == Val::Px(r.y))
                    .then(|| (image.names.clone(), *vis))
            })
            .unwrap_or_else(|| panic!("missing selection icon for {key}"))
    };

    let (crew_id, crew, crew_vis) = label(&mut app, "infoCrewNum");
    assert_eq!((crew, crew_vis), ("150".into(), Visibility::Inherited));
    assert_eq!(label(&mut app, "infoOfficers").1, "4");
    let (energy_id, energy, energy_vis) = label(&mut app, "infoEnergy");
    assert_eq!((energy, energy_vis), ("67%".into(), Visibility::Inherited));
    assert_eq!(icon(&mut app, "infoCrewNumIcon"), (vec!["crew_amt".into()], Visibility::Inherited));
    assert_eq!(icon(&mut app, "infoOfficersIcon"), (vec!["officers".into()], Visibility::Inherited));
    assert_eq!(icon(&mut app, "infoEnergyIcon"), (vec!["energy_amt".into()], Visibility::Inherited));
    for readout in [Readout::Crew, Readout::Officers, Readout::Energy] {
        assert_eq!(app.world_mut().query::<&ReadoutTarget>().iter(app.world())
            .filter(|ReadoutTarget(id, found)| *id == EntityId(1) &&
                std::mem::discriminant(found) == std::mem::discriminant(&readout))
            .count(), 2);
    }

    let mut feed = app.world().resource::<HudFeed>().clone();
    let unit = &mut Arc::make_mut(&mut feed.view).units[0];
    unit.crew.as_mut().unwrap()[0] = Fixed::from_int(73);
    unit.energy.as_mut().unwrap()[0] = Fixed::ZERO;
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();
    assert_eq!(label(&mut app, "infoCrewNum"), (crew_id, "73".into(), Visibility::Inherited));
    assert_eq!(label(&mut app, "infoEnergy"), (energy_id, "0%".into(), Visibility::Inherited));

    let mut feed = app.world().resource::<HudFeed>().clone();
    let unit = &mut Arc::make_mut(&mut feed.view).units[0];
    unit.crew = None;
    unit.energy = None;
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();
    assert_eq!(label(&mut app, "infoCrewNum").2, Visibility::Hidden);
    assert_eq!(icon(&mut app, "infoCrewNumIcon").1, Visibility::Hidden);
    assert_eq!(label(&mut app, "infoEnergy").2, Visibility::Hidden);
    assert_eq!(icon(&mut app, "infoEnergyIcon").1, Visibility::Hidden);
    assert_eq!(label(&mut app, "infoOfficers").2, Visibility::Inherited);

    let mut feed = app.world().resource::<HudFeed>().clone();
    let unit = &mut Arc::make_mut(&mut feed.view).units[0];
    unit.crew = Some([Fixed::from_int(73), Fixed::from_int(150)]);
    unit.def = db.key("fx_cruiser_no_officers").unwrap();
    *app.world_mut().resource_mut::<HudFeed>() = feed;
    app.update();
    assert_eq!(label(&mut app, "infoCrewNum").2, Visibility::Inherited);
    assert_eq!(icon(&mut app, "infoCrewNumIcon").1, Visibility::Inherited);
    assert_eq!(label(&mut app, "infoOfficers").2, Visibility::Hidden);
    assert_eq!(icon(&mut app, "infoOfficersIcon").1, Visibility::Hidden);
}

#[test]
fn an_install_formations_menu_replaces_the_shared_formations_opener() {
    let db = Arc::new(sta_content::fake::db_with_formations());
    let mut feed = feed(&db);
    let view = Arc::make_mut(&mut feed.view);
    let mut second = view.units[0].clone();
    second.id = EntityId(2);
    view.units.push(second);
    feed.selected.push(EntityId(2));

    let opener = |native: &NativeCommands| {
        buttons(&feed, Page::Top, native).iter().filter(|b| b.act == Act::OpenFormations).count()
    };
    assert_eq!(opener(&NativeCommands::default()), 1);
    let mut native = NativeCommands { groups: vec!["formations".into()], ..Default::default() };
    native.commands.insert("move".into(), NativeCommand {
        odf: "move.odf".into(),
        command: "GO".into(),
        button: "b_move".into(),
        preferred: Some([0, 0]),
        menu: Some("formations".into()),
        ..Default::default()
    });
    native.commands.insert("arc".into(), NativeCommand {
        odf: "arc.odf".into(),
        command: "SET_FORMATION".into(),
        menu: Some("formations".into()),
        param: Some(1),
        ..Default::default()
    });

    let top = buttons(&feed, Page::Top, &native);
    assert_eq!(opener(&native), 0);
    let menus: Vec<_> = top.iter().filter_map(|b| match b.act {
        Act::OpenNativeMenu(id) => Some(id),
        _ => None,
    }).collect();
    assert_eq!(menus.len(), 1);
    let submenu = buttons(&feed, Page::Native(menus[0]), &native);
    assert!(submenu.iter().any(|b| b.act == Act::Target(TargetMode::Move)));
    let arc = submenu.iter().find(|b| b.sprite_names == ["b_arc"]).expect("authored formation button");
    let kind = sta_sim::group::content_formation_kind(0).unwrap();
    assert_eq!(arc.look, Look::Ready);
    assert_eq!(model::command(&feed, &arc.act).unwrap().0, CommandKind::Order(Order::Formation {
        units: vec![EntityId(1), EntityId(2)],
        kind,
    }));
}

#[test]
fn installed_stock_formation_orders_reach_a_moving_group() {
    use crate::input::orders::{Ground, OrderOut, ground_order};
    use crate::shared::selection::OrderTargets;
    use sta_testkit::{Kind, find};
    use sta_sim::command::Command;
    use sta_sim::group::{GroupFormation, decode_content_formation_kind};
    use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use sta_sim::{Sim, Vec3 as SimVec3};

    for kind in [Kind::StockSecond, Kind::Fo327, Kind::ModFamily] {
        let Some(vfs) = find(kind).and_then(|install| install.mount()) else {
            sta_testkit::skip(&format!("set {} for the stock formation HUD", kind.variable()));
            continue;
        };
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        let db = Arc::new(db);
        let native = NativeCommands::load(&vfs);
        let player = PlayerId(1);
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 37,
            map: Arc::new(sta_content::fake::two_bases()),
            content: db.clone(),
            players: vec![PlayerSetup {
                id: player,
                team: TeamId(1),
                race: "fixture".into(),
                control: Control::Human,
            }],
            options: GameOptions::default(),
        });
        let ship = db.units().find(|def|
            sta_sim::world::EntityKind::orderable_def(def) && def.movement.max_speed > Fixed::ZERO
        ).expect("the installation has a mobile ship");
        let selected = [5000.0, 5080.0].map(|x| sim.spawn_def(
            ship.key, player, SimVec3::from_f32([x, 0.0, 5000.0]), (Fixed::ZERO, Fixed::ONE),
        ).unwrap()).to_vec();
        let feed = HudFeed {
            view: sim.view(),
            player,
            selected: selected.clone(),
            content: Some(db.clone()),
            ..Default::default()
        };

        let openers: Vec<_> = buttons(&feed, Page::Top, &native).into_iter().filter_map(|button| {
            match button.act {
                Act::OpenFormations => Some(Page::Formations),
                Act::OpenNativeMenu(id) if native.menu_name(id) == Some("formations") => Some(Page::Native(id)),
                _ => None,
            }
        }).collect();
        assert_eq!(openers.len(), 1, "{kind:?}: one visible formations opener");
        let (action, formation) = buttons(&feed, openers[0], &native).into_iter().find_map(|button| {
            match button.act {
                Act::Formation(choice) if button.look == Look::Ready =>
                    decode_content_formation_kind(choice).map(|id| (button.act, id)),
                _ => None,
            }
        }).expect("the indicated stock palette offers an installed formation");
        let (choose, _) = model::command(&feed, &action).unwrap();

        let mut queue = CommandQueue::default();
        ground_order(&Ground {
            content: Some(&db),
            view: &feed.view,
            me: player,
            own: &selected,
            queue_mod: false,
            mode_flip: false,
            warp: false,
        }, Vec3::new(5000.0, 0.0, 8000.0), &mut OrderOut {
            queue: &mut queue,
            targets: &mut OrderTargets::default(),
            issued: &mut Vec::new(),
        });
        assert_eq!(queue.0.len(), 1, "one group move command");
        let movement = queue.0.remove(0);
        let output = sim.step(&[
            Command { player, seq: 0, kind: choose },
            Command { player, seq: 1, kind: movement },
        ]);
        assert!(!output.events.iter().any(|e| matches!(e, sta_sim::SimEvent::Rejected { .. })));
        let group = sim.group_of(selected[0]).expect("an active movement group");
        assert_eq!(group.formation, GroupFormation::Content(formation));
        assert_eq!(group.members.len(), selected.len());
        eprintln!("{kind:?} ({:?}): stock formation command reached the movement group", db.profile());
    }
}

/// Install-gated (`STA64_TEST_ROOTS_INSTALL`, no mod: the install's own `Data`): the bars the stock game shows
/// for a starbase and a capital ship, as lists of the commands' own button names and menu names (lookup names,
/// read at run time; evidence: stock play, 2026-12-08).
#[test]
fn installed_roots_bars_for_a_station_and_a_ship_follow_the_install_data() {
    use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use sta_sim::{Sim, Vec3};
    let Some(vfs) = sta_testkit::install_with_mod(sta_testkit::Kind::ModFamily)
        .filter(|install| install.active_mod.is_none())
        .and_then(|install| install.mount()) else { return };
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let db = Arc::new(ContentDb::load(&vfs, &index).unwrap().0);
    let native = NativeCommands::load(&vfs);
    let player = PlayerId(1);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 1, map: Arc::new(sta_content::MapDef::empty()), content: db.clone(),
        players: vec![PlayerSetup { id: player, team: TeamId(1), race: "fed".into(), control: Control::Human }],
        options: GameOptions::default(),
    });
    for (odf, expected) in [
        ("fbase", "RECREW,menu orders,TRANSPORT,BUILD,RALLY,menu ai,ACTIVATE BASTION,BUY DILITHIUM,BUY TRITANIUM,BUY SUPPLIES"),
        ("flbattleship", "REPAIR,STOP,menu orders,TRANSPORT,menu formations,menu ai"),
    ] {
        let Some(def) = db.key(odf) else { continue };
        let id = sim.spawn_def(def, player, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let feed = HudFeed { view: sim.view(), player, selected: vec![id], content: Some(db.clone()), ..default() };
        let bar: Vec<String> = buttons(&feed, Page::Top, &native).iter().map(|b| match &b.act {
            // Known openers deliberately have no text fallback. Check their
            // action and authored icon instead of a label.
            Act::OpenNativeMenu(m) => {
                let name = native.menu_name(*m).expect("installed menu");
                if name == "formations" {
                    assert!(b.sprite_names.iter().any(|s| s == "b_form"));
                }
                format!("menu {name}")
            }
            Act::OpenBuild => {
                assert!(b.sprite_names.iter().any(|s| s == "b_build"));
                "BUILD".into()
            }
            _ => b.label.clone(),
        }).collect();
        assert_eq!(bar.join(","), expected, "{odf}");
    }
}

/// The palette key of unit 1's special at `slot`.
fn special_key(feed: &HudFeed, slot: u8) -> u8 {
    crate::ui::hud::commands::palette_specials(feed).into_iter()
        .find(|s| s.members.contains(&(EntityId(1), slot)))
        .unwrap_or_else(|| panic!("no button for slot {slot}")).key
}

/// The fake content with the replacement weapon `ui_swap`, `built_in` on the cruiser or on no unit.
fn swap_content(profile: sta_content::Profile, built_in: bool, on: bool) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut builder = ContentDb::builder().profile(profile).features(fake.features().clone());
    for weapon in fake.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    let raw = sta_odf::resolve("ui_swap", &mut |_| Some("classLabel = replaceweapon\nreplacement0class0 = fx_frigate\n".to_owned())).unwrap();
    let mut swap = sta_content::WeaponDef::new("ui_swap", "replaceweapon", sta_content::WeaponKind::Beam);
    swap.replace = sta_content::lifecycle::replace_def(&raw);
    swap.base.special = Some(true);
    swap.starts_toggled_on = on;
    builder = builder.weapon(swap);
    for unit in fake.units() {
        let mut unit = unit.clone();
        if built_in && unit.odf == "fx_cruiser" {
            unit.hardpoints.push(sta_content::Hardpoint { weapon: DefRef::new("ui_swap"), node: String::new(), arc: None });
        }
        builder = builder.unit(unit);
    }
    Arc::new(builder.build().unwrap())
}

/// #2021: a replacement weapon whose definition starts it toggled on (`isToggledOn`) shows its button lit from the
/// start; the same weapon without the key does not.
#[test]
fn a_replacement_weapon_that_starts_toggled_on_has_its_button_lit() {
    for on in [false, true] {
        let db = swap_content(sta_content::Profile::Fo4, true, on);
        let feed = feed(&db);
        let cruiser = db.unit(db.key("fx_cruiser").unwrap()).unwrap();
        let slot = sta_sim::specials::specials_indexed(&db, cruiser).position(|(_, _, w)| w.odf == "ui_swap").unwrap() as u8;
        let key = special_key(&feed, slot);
        assert_eq!(special_lit(&feed, key), on, "isToggledOn = {on}");
    }
}

/// #2745: a replacement weapon a hit gave its craft for a while has a button, and its press orders that weapon.
#[test]
fn a_given_replacement_weapon_has_a_button_that_orders_it() {
    use crate::ui::hud::{commands::SpecialPress, model};
    for profile in [sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
        let db = swap_content(profile, false, false);
        let mut feed = feed(&db);
        Arc::make_mut(&mut feed.view).a1_specials.assimilated = vec![(EntityId(1), db.key("ui_swap").unwrap())];
        let cruiser = db.unit(db.key("fx_cruiser").unwrap()).unwrap();
        let slot = sta_sim::specials::specials_indexed(&db, cruiser).count() as u8;
        let key = special_key(&feed, slot);
        assert_eq!(model::special_targeted(&feed, &[(EntityId(1), slot)]), Some(false), "{profile:?}: pressed without a target");
        let orders: Vec<_> = model::special_press(&feed, key, SpecialPress::Plain).into_iter().map(|(kind, _)| kind).collect();
        let order = Order::Special { units: vec![EntityId(1)], slot, target: sta_sim::command::Target::None };
        assert_eq!(orders, [CommandKind::Order(order)], "{profile:?}");
    }
}

/// A yard's repeat-build switch is a special whose on state shows on its own button: lit while any selected unit
/// has it on, in the shared button ODF's tint, and not lit when it is off.
#[test]
fn a_special_switch_button_is_lit_and_tinted_only_while_the_switch_is_on() {
    let db = content();
    let mut feed = feed(&db);
    // Native: the key is the slot.
    let (key, other) = (3, 2);
    assert!(!special_lit(&feed, key), "off: not lit");
    Arc::make_mut(&mut feed.view).a1_specials.active = vec![(EntityId(1), 3)];
    assert!(special_lit(&feed, key), "on: lit");
    assert!(!special_lit(&feed, other), "another slot stays dark");
    feed.selected.clear();
    assert!(!special_lit(&feed, key), "a unit that is not selected lights nothing");

    let blue = Color::srgba(0.5, 0.5, 1.0, 1.0);
    let native = NativeCommands { button_colors: ButtonOdfColors { active: Some(blue), ..default() }, ..default() };
    assert_eq!(button_colors(&native).active, blue);
    assert_eq!(button_colors(&NativeCommands::default()).active, crate::render::gui_sprites::GuiButtonColors::default().active);
}

/// Every grid button (command, build item, special weapon) takes the shared button ODF's state colours, one global set
/// in every game (read from the executables, static); a state the file leaves out keeps STA64's tint.
#[test]
fn every_grid_button_takes_the_shared_button_odfs_state_colours() {
    let red = Color::srgba(0.5, 0.0, 0.0, 1.0);
    let orange = Color::srgba(1.0, 0.75, 0.5, 1.0);
    let native = NativeCommands {
        button_colors: ButtonOdfColors { disabled: Some(red), pressed: Some(orange), ..default() },
        ..default()
    };
    let colors = button_colors(&native);
    assert_eq!(colors.disabled, red);
    assert_eq!(colors.pressed, orange);
    assert_eq!(colors.hovered, crate::render::gui_sprites::GuiButtonColors::default().hovered);
}

/// A recycle command's button shows the selected recycling station's return, `100 / recycleExchangeRate` rounded; no
/// station selected, or another command, shows nothing (read from the executable, static).
#[test]
fn a_recycle_button_shows_the_selected_stations_return() {
    let fake = sta_content::fake::db();
    let mut builder = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
    for weapon in fake.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    for unit in fake.units() {
        let mut unit = unit.clone();
        if unit.odf == "fx_station" {
            unit.repair.recycle_exchange_rate = Some(Fixed::from_int(2) / Fixed::from_int(3));
        }
        builder = builder.unit(unit);
    }
    let db = Arc::new(builder.build().unwrap());
    let mut source = ScriptedSource::from_json5(
        "{ units: [{ id: 1, def: 'fx_cruiser', owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
                   { id: 2, def: 'fx_station', owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 50, y: 0, z: 0 } }] }] }",
        &db,
    )
    .unwrap();
    let view = (*source.step(&[]).view).clone();
    let mut f = HudFeed { view: Arc::new(view), player: PlayerId(1), selected: vec![EntityId(1), EntityId(2)], content: Some(db.clone()), ..Default::default() };
    let recycle = NativeCommand { command: "RECYCLE_METAL".into(), ..default() };
    assert_eq!(recycle_label(&f, &recycle).as_deref(), Some("150"));
    let stop = NativeCommand { command: "STOP".into(), ..default() };
    assert_eq!(recycle_label(&f, &stop), None);
    f.selected = vec![EntityId(1)];
    assert_eq!(recycle_label(&f, &recycle), None, "no recycling station selected");
}

/// The trade and recycle labels span the button, centred, their foot a few pixels above its lower edge.
#[test]
fn rate_labels_are_centred_and_bottom_aligned() {
    let node = rate_label_node();
    assert_eq!((node.left, node.right), (Val::Px(0.0), Val::Px(0.0)));
    assert_eq!(node.bottom, Val::Px(RATE_LABEL_LIFT));
    assert_eq!(node.justify_content, JustifyContent::Center);
}

/// The trade menu opens for a race that trades with a cargo ship or a trading station selected, by class: a craft
/// that only has the `cargo_ship` flag does not open it. Outside the Armada II family it opens by its contents.
#[test]
fn the_trade_menu_needs_a_trading_race_and_a_trader() {
    use sta_content::Profile;
    let opener = |profile: Profile, class: &str, denied: &[&str]| {
        let mut unit = sta_content::UnitDef::new("fx_cruiser", class);
        match class {
            "cargo_ship" => unit.trade_cargo_capacity = Some(Fixed::from_int(10)),
            "trading_station" => unit.trade_station = Some(sta_content::TradeStationDef {
                transfer_rate: Fixed::ONE, profit_share: Fixed::ZERO, goods: Vec::new(),
            }),
            _ => unit.raw = Arc::new(sta_odf::resolve("fx_cruiser", &mut |_| Some("cargo_ship = 1\n".to_owned())).unwrap()),
        }
        let db = ContentDb::builder().profile(profile).unit(unit).build().unwrap();
        let rules = db.rules().clone().with_trade_denied(denied.iter().map(|race| (*race).to_owned()).collect());
        let mut feed = feed(&Arc::new(db.with_rules(rules)));
        Arc::make_mut(&mut feed.view).attrs.seats = vec![sta_sim::attrs::SeatView { player: feed.player, race: Some("alphan".into()), ..Default::default() }];
        fixed_opener(&feed, "trade")
    };
    for profile in Profile::ALL {
        let rule = |shown| profile.is_armada2().then_some(shown);
        for class in ["cargo_ship", "trading_station"] {
            assert_eq!(opener(profile, class, &[]), rule(true), "{profile:?} {class}");
            assert_eq!(opener(profile, class, &["betan"]), rule(true), "{profile:?} {class}");
            assert_eq!(opener(profile, class, &["alphan"]), rule(false), "{profile:?} {class}");
        }
        assert_eq!(opener(profile, "craft", &[]), rule(false), "{profile:?}: the flag alone");
    }
}

/// Install-gated, every Armada II family install that is set: the buttons of each class for each playable race, on
/// every page of the palette, looked up in the race's and the global sprite table. Prints what has no picture. Only a
/// button that the original leaves blank then (no label) may lack one without a text in its place, and no command that
/// the install lists and gives a button name may be left with an empty one.
#[test]
fn installed_palette_buttons_without_art_are_blank_or_labelled() {
    use sta_testkit::Kind;
    let kinds = [Kind::ModFamily, Kind::StockSecond, Kind::Fo327, Kind::DominionWar, Kind::Evolution];
    let mut seen = std::collections::BTreeSet::new();
    for kind in kinds {
        let Some(vfs) = sta_testkit::find(kind).and_then(|found| found.mount()) else { continue };
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let db = Arc::new(ContentDb::load(&vfs, &index).unwrap().0);
        let (races, _) = sta_content::Races::load(&vfs, &index);
        let native = NativeCommands::load(&vfs);
        let pages: Vec<Page> = [Page::Top, Page::Build, Page::Formations].into_iter()
            .chain((0..native.groups.len() as u32).map(Page::Native)).collect();
        let player = PlayerId(1);
        for race in races.playable() {
            // One entry per picture: its act as text, its names, whether it has a label.
            let mut found = std::collections::BTreeMap::new();
            for def in db.units() {
                let Some(key) = db.key(&def.odf) else { continue };
                let unit = sta_sim::UnitView {
                    id: EntityId(1), def: key, owner: player, pos: sta_sim::Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
                    hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4], crew: Some([Fixed::ONE; 2]), energy: None, autonomy: None,
                    flags: sta_sim::view::UnitFlags::SELECTABLE, progress: None,
                };
                let mut view = sta_sim::WorldView { units: vec![unit], ..Default::default() };
                view.attrs.seats = vec![sta_sim::attrs::SeatView { player, race: Some(race.name.clone()), ..Default::default() }];
                let feed = HudFeed { view: Arc::new(view), player, selected: vec![EntityId(1)], content: Some(db.clone()), ..default() };
                for &page in &pages {
                    for button in buttons(&feed, page, &native) {
                        let what = match &button.act {
                            Act::Build { .. } => "item",
                            Act::Special(_) | Act::Target(TargetMode::Special(_)) => "special",
                            Act::OpenNativeMenu(_) | Act::OpenBuild | Act::OpenFormations => "opener",
                            _ => "command",
                        };
                        found.entry(button.sprite_names.clone()).or_insert((what, button.label.is_empty()));
                    }
                }
            }
            let names: Vec<_> = found.keys().cloned().collect();
            let missing = crate::render::gui_sprites::without_art(&vfs, race.interface_sprites.as_deref(), &names);
            for (names, _) in names.iter().zip(missing).filter(|(_, missing)| *missing) {
                let (what, unlabelled) = found[names];
                eprintln!("{kind:?} {}: {what} {names:?} has no picture, label {}", race.name, !unlabelled);
                assert!(!unlabelled || what == "opener", "{kind:?} {}: {names:?}", race.name);
            }
            seen.insert(format!("{kind:?}"));
        }
    }
    if seen.is_empty() {
        eprintln!("SKIP: set STA64_TEST_ROOTS_INSTALL or another Armada II family install (docs/GATED_TESTS.md)");
    }
}

/// The Armada II family gives the builder card to shipyards and starbases only. A planet, a research station or a
/// module yard that builds keeps the single card, and every part of the card follows the same choice.
#[test]
fn only_yards_and_starbases_take_the_builder_card() {
    use crate::shared::ui_profile::UiProfile;
    use sta_sim::production::view::{ProductionJobView, ProductionView};

    let base = content();
    let cases = [("planet", 1), ("research", 1), ("buildyard", 1), ("shipyard", 2), ("starbase", 2)];
    let mut db = ContentDb::builder().profile(sta_content::Profile::Fo4).features(base.features().clone());
    for weapon in base.weapons() {
        db = db.weapon(weapon.clone());
    }
    for def in base.units() {
        db = db.unit(def.clone());
    }
    for (class, _) in cases {
        let mut def = base.units().find(|d| d.odf == "fx_yard").unwrap().clone();
        def.odf = format!("fx_card_{class}");
        def.class = sta_content::ClassLabel(class.into());
        def.build.list = vec![DefRef::new("fx_cruiser")];
        if class == "planet" {
            def.planet_role = Some(sta_content::PlanetRole::Producer);
            def.resource = Some(2);
        }
        db = db.unit(def);
    }
    let db = Arc::new(db.build().unwrap());
    let config = || inherited_config("", "\
infoSingleWireframeIconArea = 300 60 90 90
infoBuildWireframe = 30 60 90 90
");
    for profile in [UiProfile::Armada2, UiProfile::FleetOps] {
        for (class, variant) in cases {
            for (owner, producing) in [(0, false), (1, false), (1, true)] {
                let mut app = app_with_content_and_config(db.clone(), config(), profile);
                let mut feed = app.world().resource::<HudFeed>().clone();
                let unit = &mut Arc::make_mut(&mut feed.view).units[0];
                unit.def = db.key(&format!("fx_card_{class}")).unwrap();
                unit.owner = PlayerId(owner);
                if producing {
                    feed.production = vec![ProductionView {
                        portal: None, research: None, officer_upgrades: None, builder: EntityId(1), site: None,
                        jobs: vec![ProductionJobView {
                            queue_id: Some(sta_sim::command::BuildQueueId(1)), def: db.key("fx_cruiser").unwrap(),
                            progress: Fixed::ZERO, paid: true, started: true,
                        }],
                    }];
                }
                let info = super::super::model::info(&feed);
                let super::super::model::Info::Single(single) = &info else { panic!("single selection") };
                let name = single.name.clone();
                *app.world_mut().resource_mut::<HudFeed>() = feed;
                app.update();
                let case = format!("{profile:?} {class} owner {owner} producing {producing}");
                let layout = app.world().resource::<StockState>().layout.clone().unwrap();
                assert_eq!(layout.info_variant(&info), variant, "{case}: panel height");
                let (name_key, picture_key) = if variant == 2 { ("infoBuildName", "infoBuildWireframe") } else { ("infoSingleNameTextArea", "infoSingleWireframeIconArea") };
                let origin = layout.info_origin(variant);
                let name_at = layout.at(origin, name_key).unwrap();
                let places: Vec<_> = app.world_mut().query::<(&SpriteText, &ChildOf)>().iter(app.world())
                    .filter(|(text, _)| text.text == name)
                    .filter_map(|(_, parent)| app.world().get::<Node>(parent.parent()).map(|n| (n.left, n.top)))
                    .collect();
                assert!(places.contains(&(Val::Px(name_at.x), Val::Px(name_at.y))), "{case}: name at {places:?}");
                assert_eq!(info::wireframe_rect(&layout, origin, layout.info_uses_builder(single)), layout.at(origin, picture_key), "{case}: picture");
            }
        }
    }
}

/// The unit panel under every profile with the Fleet Operations look: the two bars' colours and values, at spawn
/// and live, and the special-energy text of the unit's display mode. Every hook has the same bars (read from the
/// hooks, static; Roots measured); another game's content keeps its own.
#[test]
fn the_fleet_operations_panel_has_its_own_bar_colours_and_the_energy_display_mode() {
    use sta_content::Profile;
    let base = content();
    let extra = "\
infoSingleShieldBarArea = 10 200 200 8
infoEnergy = 37 95 57 24
";
    for (profile, fo) in [(Profile::Fo3, true), (Profile::FleetOps4, true), (Profile::Fo4, true), (Profile::Sta2Classic, false)] {
        let mut db = ContentDb::builder().profile(profile).features(base.features().clone());
        for weapon in base.weapons() {
            db = db.weapon(weapon.clone());
        }
        for def in base.units() {
            let mut def = def.clone();
            if def.odf == "fx_cruiser" {
                def.build.list.clear();
                def.special_energy_max = Fixed::from_int(600);
                def.raw = Arc::new(sta_odf::resolve("fx_cruiser.odf", &mut |_| Some("specialEnergyDisplayMode = 2\n".to_owned())).unwrap());
            }
            db = db.unit(def);
        }
        let db = Arc::new(db.build().unwrap());
        let mut app = app_with_content_and_config(db, inherited_config("", extra), UiProfile::FleetOps);
        // The unit with these shares of hull and shields; `None`: a unit without shields.
        let mut show = |hull: i32, shield: Option<i32>| {
            let mut feed = app.world().resource::<HudFeed>().clone();
            feed.texts = Arc::new(sta_content::strings::StringTable::parse("\"GUI_SD_SPE_READY\", \"Charged\""));
            let unit = &mut Arc::make_mut(&mut feed.view).units[0];
            unit.energy = Some([Fixed::from_int(600); 2]);
            unit.hull = [Fixed::from_int(hull), Fixed::from_int(4)];
            unit.shields = [shield.map_or([Fixed::ZERO; 2], |s| [Fixed::from_int(s), Fixed::from_int(4)]); 4];
            *app.world_mut().resource_mut::<HudFeed>() = feed;
            app.update();
            app.update();
            let origin = {
                let layout = app.world().resource::<StockState>().layout.as_ref().unwrap();
                layout.info_origin(layout.info_variant(&model::info(app.world().resource::<HudFeed>())))
            };
            let mut at = |key: &str| {
                let top = app.world().resource::<StockState>().layout.as_ref().unwrap().at(origin, key).unwrap().y;
                app.world_mut().query::<(&info::StockBar, &Node, &BackgroundColor, &ChildOf)>().iter(app.world())
                    .find(|(.., parent)| app.world().get::<Node>(parent.parent()).is_some_and(|n| n.top == Val::Px(top)))
                    .map(|(_, node, colour, _)| (node.width, colour.0))
            };
            let bars = (at("infoSingleShieldBarArea"), at("infoSingleHullBarArea"));
            let energy = app.world_mut().query_filtered::<&SpriteText, With<selection_readouts::SelectionReadout>>().iter(app.world())
                .map(|t| t.text.clone()).find(|t| !t.is_empty() && !t.chars().all(|c| c.is_ascii_digit()));
            (bars, energy)
        };
        let (green, blue) = (Color::srgb(0.0, 1.0, 0.0), Color::srgb(0.0, 0.0, 1.0));
        // 200 canvas units of a 1200 line sheet on 1080 lines.
        let wide = |share: f32| Val::Px(180.0 * share);
        let (bars, energy) = show(4, Some(4));
        if fo {
            assert_eq!(bars, (Some((wide(1.0), green)), Some((wide(1.0), blue))), "{profile:?}");
            assert_eq!(energy.as_deref(), Some("Charged"), "{profile:?}: the word of the game's string table");
            let low = (Some((wide(0.25), Color::srgb(0.75, 0.25, 0.0))), Some((wide(0.5), Color::srgb(0.5, 0.5, 0.5))));
            assert_eq!(show(2, Some(1)).0, low, "{profile:?}");
            let bare = Some((wide(0.75), Color::srgb(0.25, 0.25, 0.75)));
            assert_eq!(show(3, None).0, (bare, bare), "{profile:?}: without shields both places show the hull");
        } else {
            assert_eq!(bars, (Some((wide(1.0), blue)), Some((wide(1.0), green))), "{profile:?}");
            assert_eq!(energy.as_deref(), Some("100%"), "{profile:?}");
            assert_eq!(show(3, None).0.0, None, "{profile:?}");
        }
    }
}
