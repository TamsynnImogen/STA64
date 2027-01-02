//! The Armada II stock tooltip on authored data: placement, box, delays, hover clock, looks.
use super::*;
use crate::app::configure_sets;
use crate::ui::hud::HudConfig;
use crate::shared::settings::HudFit;
use crate::ui::hud::stock::tooltip_text::WorldTipParts;
use crate::shared::ui_profile::UiProfile;
use crate::render::sprite_font::{LoadedFont, SpriteFont, SpriteFonts};
use crate::render::stock_font::{FontRule, StockCanvas, StockTextCanvas};
use crate::ui::stock_tooltip::*;
use bevy::window::PrimaryWindow;

/// An authored font: ASCII glyphs `w` texels wide, `h` texels tall.
fn authored_font(w: u32, h: u32) -> SpriteFont {
    let n = 95;
    let mut t = String::from("sprite_table\n@referenceWidth=256\n@referenceHeight=256\n\n@animation f_uv\n");
    t += &format!("offset {n} 0.0 step\n@keyframes\n");
    for i in 0..n {
        t += &format!("{}\t0\t#{}\n", (i * w) % 250, (0x20 + i as u8) as char);
    }
    t += &format!("\n@animation f_w\nwidth {n} 0.0 step\n@keyframes\n");
    for _ in 0..n {
        t += &format!("{w}\n");
    }
    t += &format!("\npagea\ttex\t\t0\t0\t0\t{h}\t@anim=f_uv\t@anim=f_w\n");
    SpriteFont::parse("f", &t).expect("authored font")
}

fn fonts() -> SpriteFonts {
    let mut f = SpriteFonts { rule: Some(FontRule::Stock), ..default() };
    f.fonts.insert("fontfinal4_10".into(), LoadedFont::new(authored_font(10, 14), vec![(Handle::default(), UVec2::new(256, 256))]));
    f
}

fn canvas(hud: Vec2, window: Vec2, fit: HudFit) -> StockTextCanvas {
    StockTextCanvas(Some(StockCanvas { hud, window, sheet: Vec2::new(1600.0, 1200.0), fit }))
}

const BG: &str = "screenWidth = 800\nscreenHeight = 600\ntooltipBackgroundColor = 0.25 0.5 0.75\ntooltipTextColor = 1 1 0\n";

fn rig(profile: UiProfile, canvas: StockTextCanvas, window: Vec2, cursor: Vec2) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_sets(&mut app);
    app.insert_resource(profile).insert_resource(fonts()).insert_resource(canvas).add_plugins(NoticePlugin);
    let (cfg, _) = sta_content::GuiCfg::parse("t.cfg", BG);
    app.insert_resource(HudConfig { gui: Some(cfg.layout_auto()), ..default() });
    let mut w = Window::default();
    w.resolution.set(window.x, window.y);
    w.set_cursor_position(Some(cursor));
    app.world_mut().spawn((w, PrimaryWindow));
    app.update();
    app
}

fn show(app: &mut App, text: &str) {
    let e = app.world_mut().spawn(Tooltip::new(text)).id();
    *app.world_mut().resource_mut::<TipHover>() = TipHover { target: Some(e), rest: 10.0 };
    app.update();
}

fn node(app: &mut App) -> Node {
    app.world_mut().query_filtered::<&Node, With<TipBox>>().single(app.world()).unwrap().clone()
}

fn px(v: Val) -> f32 {
    let Val::Px(p) = v else { panic!("{v:?}") };
    p
}

#[test]
fn placement_goldens_with_authored_numbers() {
    let s = Vec2::splat(0.5);
    let text = Vec2::new(200.0, 60.0);
    // Below the pointer by the offset, text on the pixel grid.
    let p = tooltip_place(Vec2::new(300.0, 400.0), text, s);
    assert_eq!(p.text, Vec2::new(300.0, 456.0));
    assert_eq!(p.rect, Rect { min: Vec2::new(294.0, 454.0), max: Vec2::new(506.0, 522.0) });
    // Snap: an odd unit rounds to the next whole pixel (halves up).
    assert_eq!(tooltip_place(Vec2::new(301.0, 401.0), text, s).text, Vec2::new(302.0, 458.0));
    // Left clamp.
    assert_eq!(tooltip_place(Vec2::new(4.0, 300.0), text, s).text.x, 12.0);
    // Right clamp to the viewport: the box ends short of the right edge.
    let r = tooltip_place(Vec2::new(1500.0, 300.0), Vec2::new(300.0, 60.0), s);
    assert_eq!((r.text.x, r.rect.max.x), (1288.0, 1594.0));
    // Flip above near the bottom; the box bottom sits just below the pointer.
    let f = tooltip_place(Vec2::new(300.0, 1100.0), text, s);
    assert_eq!(f.text.y, 1036.0);
    assert_eq!(f.rect.max.y, 1102.0);
    // The flip starts where the text and its margin reach the bottom.
    assert_eq!(tooltip_place(Vec2::new(300.0, 1075.0), text, s).text.y, 1132.0);
    assert_eq!(tooltip_place(Vec2::new(300.0, 1076.0), text, s).text.y, 1012.0);
    // Top clamp.
    assert_eq!(tooltip_place(Vec2::new(300.0, -100.0), text, s).text.y, 0.0);
    assert_eq!(tooltip_place(Vec2::new(300.0, 1190.0), Vec2::new(200.0, 1300.0), s).text.y, 0.0);
}

#[test]
fn the_box_is_the_text_block_with_its_padding_on_whole_pixels() {
    let s = Vec2::splat(0.5);
    let place = tooltip_place(Vec2::new(500.0, 200.0), Vec2::new(400.0, 60.0), s);
    let at = physical_box(&place, Vec2::new(200.0, 28.0), s, Vec2::ZERO);
    assert_eq!(at.pen, Vec2::new(251.0, 129.0));
    assert_eq!(at.rect.size(), Vec2::new(206.0, 32.0));
    assert_eq!((at.rect.min.x, at.rect.min.y), (247.0, 128.0));
}

#[test]
fn text_measures_and_wraps_at_the_width_with_authored_advances() {
    let f = fonts();
    let c = canvas(Vec2::new(800.0, 600.0), Vec2::new(800.0, 600.0), HudFit::Centred);
    assert_eq!(measure(&f, &c, 1.0, "Hello"), Some(Vec2::new(50.0, 14.0)));
    // 550 units are 275 px: 27 glyphs of 10 px.
    let long = "aaaaaaaaaa bbbbbbbbbb cccccccccc dddddddddd";
    let m = measure(&f, &c, 1.0, long).unwrap();
    assert_eq!(m.y, 28.0);
    assert!(m.x <= 275.0 && m.x >= 200.0, "{m:?}");
    // Explicit breaks stay.
    assert_eq!(measure(&f, &c, 1.0, "a\nb\nc").unwrap().y, 42.0);
    // A character the font lacks leaves the plain path.
    assert_eq!(measure(&f, &c, 1.0, "caf\u{4e2d}"), None);
    // No stock rule without a HUD or outside the family.
    assert_eq!(measure(&f, &StockTextCanvas::default(), 1.0, "a"), None);
}

#[test]
fn the_stock_box_has_no_border_the_cfg_colours_and_sits_below_the_pointer() {
    let size = Vec2::new(800.0, 600.0);
    let mut app = rig(UiProfile::Armada2, canvas(size, size, HudFit::Centred), size, Vec2::new(250.0, 180.0));
    show(&mut app, "Hello");
    let n = node(&mut app);
    assert_eq!(n.display, Display::Flex);
    assert_eq!((px(n.left), px(n.top)), (247.0, 208.0));
    assert_eq!((px(n.width), px(n.height)), (56.0, 18.0));
    assert_eq!(n.border, UiRect::ZERO);
    assert_eq!((px(n.padding.left), px(n.padding.top)), (4.0, 1.0));
    let bg = app.world_mut().query_filtered::<&BackgroundColor, With<TipBox>>().single(app.world()).unwrap().0;
    assert_eq!(bg, Color::srgba(0.25, 0.5, 0.75, 1.0));
    let words = app.world_mut().query_filtered::<&SpriteText, With<TipText>>().single(app.world()).unwrap().color;
    assert_eq!(words, Color::srgba(1.0, 1.0, 0.0, 1.0));
    assert!(app.world().resource::<TipStock>().0);
    // It follows the pointer.
    app.world_mut().query::<&mut Window>().single_mut(app.world_mut()).unwrap().set_cursor_position(Some(Vec2::new(300.0, 100.0)));
    app.update();
    let n = node(&mut app);
    assert_eq!((px(n.left), px(n.top)), (297.0, 128.0));
}

#[test]
fn a_centred_wide_hud_keeps_the_box_inside_the_hud_area_and_a_stretched_one_inside_the_window() {
    // 4:3 HUD of 1440x1080 centred in 2520x1080: the HUD spans x 540..1980.
    let (hud, window) = (Vec2::new(1440.0, 1080.0), Vec2::new(2520.0, 1080.0));
    let mut app = rig(UiProfile::Armada2, canvas(hud, window, HudFit::Centred), window, Vec2::new(2500.0, 300.0));
    show(&mut app, "Hello");
    let n = node(&mut app);
    let right = px(n.left) + px(n.width);
    assert!((1980.0 - 6.0 * 0.9 - 1.0..=1980.0).contains(&right), "right edge {right}");
    // Left of the HUD area: the left clamp, 12 units in from the HUD's own edge.
    app.world_mut().query::<&mut Window>().single_mut(app.world_mut()).unwrap().set_cursor_position(Some(Vec2::new(10.0, 300.0)));
    app.update();
    let n = node(&mut app);
    assert!(px(n.left) >= 540.0 + (12.0 - 6.0) * 0.9 - 1.0, "left edge {}", px(n.left));
    // Stretched: the HUD is the window, one unit is 0.8 px across and 0.6 px down.
    let w = Vec2::new(1280.0, 720.0);
    let mut app = rig(UiProfile::Armada2, canvas(w, w, HudFit::Stretched), w, Vec2::new(1270.0, 100.0));
    show(&mut app, "Hello");
    let n = node(&mut app);
    let right = px(n.left) + px(n.width);
    assert!((1280.0 - 6.0 * 0.8 - 1.0..=1280.0).contains(&right), "right edge {right}");
    // Near the bottom it flips above the pointer.
    app.world_mut().query::<&mut Window>().single_mut(app.world_mut()).unwrap().set_cursor_position(Some(Vec2::new(600.0, 700.0)));
    app.update();
    let n = node(&mut app);
    assert!(px(n.top) + px(n.height) < 700.0 + 5.0, "{:?}", n.top);
}

#[test]
fn other_looks_and_profiles_keep_the_plain_box() {
    let size = Vec2::new(800.0, 600.0);
    for profile in [UiProfile::Lcars, UiProfile::Armada1, UiProfile::FleetOps] {
        let mut app = rig(profile, canvas(size, size, HudFit::Centred), size, Vec2::new(250.0, 180.0));
        show(&mut app, "Hello");
        let n = node(&mut app);
        assert!(!app.world().resource::<TipStock>().0, "{profile:?}");
        assert_eq!(n.border, UiRect::left(Val::Px(4.0)), "{profile:?}");
        assert_eq!(n.width, Val::Auto);
        // The plain rule: 16 and 20 UI units off the pointer. Armada I's: under it, 26 of 480 lines down.
        let want = if profile == UiProfile::Armada1 { (250.0, 212.5) } else { (266.0, 200.0) };
        assert_eq!((px(n.left), px(n.top)), want, "{profile:?}");
    }
    // The Armada II look without a HUD canvas keeps it too.
    let mut app = rig(UiProfile::Armada2, StockTextCanvas::default(), size, Vec2::new(250.0, 180.0));
    show(&mut app, "Hello");
    assert!(!app.world().resource::<TipStock>().0);
    assert_eq!(node(&mut app).border, UiRect::left(Val::Px(4.0)));
}

/// The Fleet Operations look on its own engine's font rule takes the stock box, partly transparent, with the
/// hotkey markers consumed and the framed mode; a unit's texts follow the delays as Armada II's do.
#[test]
fn the_fleet_operations_look_takes_the_stock_box() {
    use crate::ui::tooltip_frame::TooltipMode;
    let mut app = frame_rig(UiProfile::FleetOps, TooltipMode::Pointer);
    {
        let mut fonts = app.world_mut().resource_mut::<SpriteFonts>();
        fonts.rule = Some(FontRule::Roots);
        fonts.fonts.insert("fontfinal4_9".into(), LoadedFont::new(authored_font(10, 14), vec![(Handle::default(), UVec2::new(256, 256))]));
    }
    hover(&mut app, Tooltip::new("^Halt <^H>").verbose("Long words"), 1.0);
    assert_eq!(words(&mut app), "Halt <H>");
    assert!(app.world().resource::<TipStock>().0);
    assert_eq!(node(&mut app).border, UiRect::ZERO);
    let fill = |app: &mut App| app.world_mut().query_filtered::<&BackgroundColor, With<TipBox>>().single(app.world()).unwrap().0.alpha();
    assert_eq!(fill(&mut app), 0.7);
    app.insert_resource(TooltipMode::Framed);
    hover(&mut app, Tooltip::new("Short").verbose("Long words"), 10.0);
    app.update();
    assert_eq!((words(&mut app), frame_text(&app)), ("Short".to_owned(), Some("Long words".to_owned())));
    assert_eq!(frame_drawn(&mut app).0, Display::Flex);
    app.insert_resource(TooltipMode::Pointer);
    *app.world_mut().resource_mut::<TipHover>() = TipHover::default();
    app.world_mut().insert_resource(UnitTip { target: Some(sta_sim::EntityId(1).into()), plain: "Plain".into(), parts: parts(), rest: 0.0 });
    for (rest, shown) in [(0.0, None), (TipDelays::STOCK.short, Some("N - C")), (TipDelays::STOCK.verbose, Some("N - T:\nVT"))] {
        app.world_mut().resource_mut::<UnitTip>().rest = rest;
        app.update();
        assert_eq!((node(&mut app).display == Display::Flex).then(|| words(&mut app)).as_deref(), shown, "{rest}");
    }
    // Without a stock HUD on screen the plain box shows, opaque.
    app.world_mut().resource_mut::<StockTextCanvas>().0 = None;
    app.update();
    assert_eq!(fill(&mut app), 1.0);
    // Armada II's own box stays opaque.
    let mut stock = stock_rig();
    hover(&mut stock, Tooltip::new("Short"), 1.0);
    assert_eq!(fill(&mut stock), 1.0);
}

/// The Armada II look without the stock font rule (another engine's install)
/// keeps the plain box and the name-only unit tooltip at once; its delays are the game's.
#[test]
fn the_armada_ii_look_without_the_stock_font_rule_changes_nothing() {
    let size = Vec2::new(800.0, 600.0);
    let mut app = rig(UiProfile::Armada2, canvas(size, size, HudFit::Centred), size, Vec2::new(250.0, 180.0));
    app.world_mut().resource_mut::<SpriteFonts>().rule = None;
    app.update();
    assert_eq!(*app.world().resource::<TipDelays>(), TipDelays::STOCK);
    // A unit under the pointer: the plain name at once, not the composed text.
    app.world_mut().insert_resource(UnitTip { target: Some(sta_sim::EntityId(1).into()), plain: "Plain".into(), parts: parts(), rest: 0.0 });
    app.update();
    let words = app.world_mut().query_filtered::<&SpriteText, With<TipText>>().single(app.world()).unwrap().text.clone();
    assert_eq!(words, "Plain");
    let n = node(&mut app);
    assert_eq!(n.display, Display::Flex);
    assert!(!app.world().resource::<TipStock>().0);
    assert_eq!(n.border, UiRect::left(Val::Px(4.0)));
    assert_eq!((px(n.left), px(n.top)), (266.0, 200.0));
    // A button's tooltip waits for the game's delay.
    *app.world_mut().resource_mut::<UnitTip>() = UnitTip::default();
    let e = app.world_mut().spawn(Tooltip::new("Btn")).id();
    *app.world_mut().resource_mut::<TipHover>() = TipHover { target: Some(e), rest: 0.4 };
    app.update();
    assert_eq!(node(&mut app).display, Display::None);
    app.world_mut().resource_mut::<TipHover>().rest = TipDelays::STOCK.short;
    app.update();
    assert_eq!(node(&mut app).display, Display::Flex);
}

#[test]
fn no_stock_tooltip_during_a_cutscene() {
    let size = Vec2::new(800.0, 600.0);
    let mut app = rig(UiProfile::Armada2, canvas(size, size, HudFit::Centred), size, Vec2::new(250.0, 180.0));
    app.init_resource::<crate::shared::run::CineractiveState>();
    show(&mut app, "Hello");
    assert_eq!(node(&mut app).display, Display::Flex);
    app.world_mut().resource_mut::<crate::shared::run::CineractiveState>().on = true;
    app.update();
    assert_eq!(node(&mut app).display, Display::None);
}

#[test]
fn the_delays_come_from_the_component_definition_with_the_defaults_for_absent_keys() {
    let odf = |t: &str| sta_odf::resolve("component", &mut |_| Some(t.to_owned())).unwrap();
    let stock = TipDelays::STOCK;
    assert_eq!(delays_from(None, stock), TipDelays::STOCK);
    assert_eq!(delays_from(Some(&odf("other = 1\n")), stock), TipDelays::STOCK);
    assert_eq!(delays_from(Some(&odf("tooltipDelay = 0.25\n")), stock), TipDelays { short: 0.25, verbose: TipDelays::STOCK.verbose });
    assert_eq!(delays_from(Some(&odf("tooltipDelay = 0.1\nverboseTooltipDelay = 1.5\n")), stock), TipDelays { short: 0.1, verbose: 1.5 });
    assert_eq!(delays_from(Some(&odf("tooltipDelay = -2\n")), stock).short, TipDelays::STOCK.short);
    const { assert!(TipDelays::STOCK.short > 0.0 && TipDelays::STOCK.short < TipDelays::STOCK.verbose); }
    // Armada I's own verbose default.
    assert_eq!(delays_from(Some(&odf("tooltipDelay = 0.25\n")), TipDelays::ARMADA1), TipDelays { short: 0.25, verbose: 2.0 });
}

#[test]
fn the_delays_resource_follows_the_look() {
    let size = Vec2::new(800.0, 600.0);
    let app = rig(UiProfile::Armada2, canvas(size, size, HudFit::Centred), size, Vec2::ZERO);
    assert_eq!(*app.world().resource::<TipDelays>(), TipDelays::STOCK);
    // Every stock look takes the game's delays; STA64's own look keeps its own.
    let app = rig(UiProfile::FleetOps, canvas(size, size, HudFit::Centred), size, Vec2::ZERO);
    assert_eq!(*app.world().resource::<TipDelays>(), TipDelays::STOCK);
    let app = rig(UiProfile::Armada1, canvas(size, size, HudFit::Centred), size, Vec2::ZERO);
    assert_eq!(*app.world().resource::<TipDelays>(), TipDelays::ARMADA1);
    let app = rig(UiProfile::Lcars, canvas(size, size, HudFit::Centred), size, Vec2::ZERO);
    assert_eq!(*app.world().resource::<TipDelays>(), TipDelays::default());
}

/// Each game reads its component definition for the delays under its own look, an absent key taking
/// that engine's default; Native content keeps STA64's delays.
#[test]
fn every_game_profile_reads_the_component_definitions_delays() {
    use sta_content::Profile;
    let size = Vec2::new(800.0, 600.0);
    for (profile, look, component, expected) in [
        (Profile::Fo3, UiProfile::FleetOps, "tooltipDelay = 0.75\nverboseTooltipDelay = 0.8\n", TipDelays { short: 0.75, verbose: 0.8 }),
        (Profile::FleetOps4, UiProfile::FleetOps, "tooltipDelay = 0.75\n", TipDelays { short: 0.75, verbose: TipDelays::STOCK.verbose }),
        (Profile::Fo4, UiProfile::FleetOps, "verboseTooltipDelay = 1.25\n", TipDelays { short: TipDelays::STOCK.short, verbose: 1.25 }),
        (Profile::Sta2Classic, UiProfile::Armada2, "tooltipDelay = 0.75\n", TipDelays { short: 0.75, verbose: TipDelays::STOCK.verbose }),
        (Profile::Sta1Classic, UiProfile::Armada1, "tooltipDelay = 0.75\n", TipDelays { short: 0.75, verbose: TipDelays::ARMADA1.verbose }),
        (Profile::Native, UiProfile::FleetOps, "tooltipDelay = 0.75\n", TipDelays::default()),
    ] {
        let dir = std::env::temp_dir().join(format!("sta64-tip-profile-{}-{}", std::process::id(), profile.name()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("Data/odf/other/component.odf");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, component).unwrap();
        std::fs::write(dir.join("Data/info.ini"), format!("[Mod]\nProfile={}\n", profile.name())).unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&dir, None).unwrap();
        assert_eq!(Profile::detect(&vfs), profile);
        let mut app = rig(look, canvas(size, size, HudFit::Centred), size, Vec2::ZERO);
        app.insert_resource(crate::shared::mounted::Mounted(vfs));
        app.update();
        assert_eq!(*app.world().resource::<TipDelays>(), expected, "{profile:?}");
        // STA64's own look keeps its delays on any content.
        app.insert_resource(UiProfile::Lcars);
        app.update();
        assert_eq!(*app.world().resource::<TipDelays>(), TipDelays::default(), "{profile:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn the_two_steps_count_from_the_start_of_the_hover_and_the_verbose_replaces_the_short() {
    let d = TipDelays { short: 0.5, verbose: 3.0 };
    let t = Tooltip::new("S").verbose("V");
    let mut seen = Vec::new();
    for rest in [0.0, 0.49, 0.5, 2.99, 3.0, 9.0] {
        seen.push(t.text_at_with(rest, &d));
    }
    assert_eq!(seen, [None, None, Some("S"), Some("S"), Some("V"), Some("V")]);
    // No verbose text: the short one stays.
    assert_eq!(Tooltip::new("S").text_at_with(9.0, &d), Some("S"));
}

fn parts() -> WorldTipParts {
    WorldTipParts { craft: true, short_tooltip: false, name: Some("N".into()), class_name: "C".into(), tooltip: Some("T".into()), verbose: Some("VT".into()) }
}

#[test]
fn the_world_clock_resets_on_a_new_target_and_not_on_movement_within_it() {
    let d = TipDelays { short: 0.5, verbose: 3.0 };
    let look = |k: &str| k.to_owned();
    let id = |n| sta_sim::EntityId(n);
    let mut tip = UnitTip::default();
    tip.step(Some((id(1).into(), "N".into(), parts())), 0.1);
    assert_eq!(tip.rest, 0.0, "the first frame of a hover starts at zero");
    assert_eq!(tip.text(true, &d, &look), None);
    tip.step(Some((id(1).into(), "N".into(), parts())), 0.5);
    assert_eq!(tip.text(true, &d, &look).as_deref(), Some("N - C"));
    tip.step(Some((id(1).into(), "N".into(), parts())), 2.6);
    assert_eq!(tip.text(true, &d, &look), Some("N - T:\nVT".to_owned()));
    // Another unit restarts both steps.
    tip.step(Some((id(2).into(), "M".into(), parts())), 0.1);
    assert_eq!(tip.text(true, &d, &look), None);
    // Leaving the unit clears the tooltip.
    tip.step(None, 0.1);
    assert_eq!(tip, UnitTip::default());
    assert_eq!(tip.text(true, &d, &look), None);
}

#[test]
fn a_world_target_without_verbose_text_keeps_its_short_text_and_other_looks_show_the_name_at_once() {
    let d = TipDelays { short: 0.5, verbose: 3.0 };
    let look = |k: &str| k.to_owned();
    let bare = WorldTipParts { tooltip: None, verbose: None, ..parts() };
    let mut tip = UnitTip { target: Some(sta_sim::EntityId(3).into()), plain: "Plain".into(), parts: bare, rest: 9.0 };
    assert_eq!(tip.text(true, &d, &look).as_deref(), Some("N - C"));
    tip.rest = 0.0;
    assert_eq!(tip.text(false, &d, &look).as_deref(), Some("Plain"));
}

fn words(app: &mut App) -> String {
    app.world_mut().query_filtered::<&SpriteText, With<TipText>>().single(app.world()).unwrap().text.clone()
}

fn style(app: &mut App) -> SpriteTextStyle {
    app.world_mut().query_filtered::<&SpriteTextStyle, With<TipText>>().single(app.world()).unwrap().clone()
}

fn hover(app: &mut App, tip: Tooltip, rest: f32) {
    let e = app.world_mut().spawn(tip).id();
    *app.world_mut().resource_mut::<TipHover>() = TipHover { target: Some(e), rest };
    app.update();
}

fn stock_rig() -> App {
    let size = Vec2::new(800.0, 600.0);
    rig(UiProfile::Armada2, canvas(size, size, HudFit::Centred), size, Vec2::new(250.0, 180.0))
}

#[test]
fn hovering_between_children_keeps_the_hud_tooltip_clock() {
    use bevy::picking::backend::HitData;
    use bevy::picking::events::{Pointer, PointerEnter, PointerLeave, PointerOut, PointerOver};
    use bevy::picking::pointer::{Location, PointerId};

    let mut app = stock_rig();
    let parent = app.world_mut().spawn(Tooltip::new("Short").verbose("Verbose")).id();
    let child = app.world_mut().spawn(ChildOf(parent)).id();
    let camera = app.world_mut().spawn_empty().id();
    let pointer = Pointer::new(
        PointerId::Mouse,
        Location { target: bevy::camera::NormalizedRenderTarget::None { width: 1, height: 1 }, position: Vec2::ZERO },
    );
    let hit = HitData::new(camera, 0.0, None, None);
    app.world_mut().trigger(PointerEnter { entity: parent, pointer: pointer.clone(), hit: hit.clone(), is_in_bounds: true });
    assert_eq!(app.world().resource::<TipHover>().target, Some(parent));
    app.world_mut().resource_mut::<TipHover>().rest = TipDelays::STOCK.short;
    app.update();
    assert_eq!(words(&mut app), "Short");
    let before = app.world().resource::<TipHover>().rest;

    // Out/Over from the child bubble through the parent on internal movement.
    // The backend does not send a Leave for their shared parent.
    app.world_mut().trigger(PointerOut { entity: child, pointer: pointer.clone(), hit: hit.clone() });
    app.world_mut().trigger(PointerOver { entity: child, pointer: pointer.clone(), hit: hit.clone() });
    assert_eq!(app.world().resource::<TipHover>().target, Some(parent));
    assert_eq!(app.world().resource::<TipHover>().rest, before);
    app.world_mut().resource_mut::<TipHover>().rest = TipDelays::STOCK.verbose;
    app.update();
    assert_eq!(words(&mut app), "Verbose");

    app.world_mut().trigger(PointerLeave { entity: parent, pointer, hit, was_in_bounds: true });
    assert!(app.world().resource::<TipHover>().target.is_none());
    app.update();
    assert_eq!(node(&mut app).display, Display::None);
}

#[test]
fn plain_box_keeps_build_composition_and_an_existing_verbose_lock_reason() {
    use crate::ui::hud::stock::tooltip_text::{BuildTipParts, CostPart, Shown};
    let size = Vec2::new(800.0, 600.0);
    let mut app = rig(UiProfile::FleetOps, canvas(size, size, HudFit::Centred), size, Vec2::ZERO);
    let parts = BuildTipParts {
        tooltip: "BUILD_KEY".into(),
        cost: vec![CostPart { key: "DIL".into(), fallback: "dilithium".into(), amount: 125.0, shown: Shown::AboveZero }],
        ..default()
    };
    app.insert_resource(crate::shared::i18n::Strings::from_game("english", "\"BUILD_KEY\", \"Native build\""));
    // The Fleet Operations look takes the game's delays.
    let delays = *app.world().resource::<TipDelays>();
    hover(&mut app, Tooltip::new("BUILD_KEY").verbose("Locked: missing tech").stock_build(parts), delays.short);
    let short = words(&mut app);
    assert!(short.starts_with("Native build:") && short.contains("125"), "{short:?}");
    app.world_mut().resource_mut::<TipHover>().rest = delays.verbose;
    app.update();
    assert_eq!(words(&mut app), "Locked: missing tech");
}

#[test]
fn the_underline_rules_sit_on_the_marked_glyph_cells_across_wraps_and_alignment() {
    let f = fonts();
    let font = &f.fonts["fontfinal4_10"].font;
    let at = |text: &str, marks: &[usize], wrap: Option<f32>, align| font.underline_rects(text, marks, Vec2::ONE, crate::render::stock_font::Pen::Float, wrap, align);
    // Glyphs 10 wide and 14 high: one pixel on the bottom row of each marked cell.
    assert_eq!(at("Hi there", &[0, 3], None, crate::render::sprite_font::Align::Left), [[0.0, 13.0, 10.0, 1.0], [30.0, 13.0, 10.0, 1.0]]);
    // A wrap drops the space it breaks at: the mark on it gives no rule, the next line's marks count from its start.
    assert_eq!(at("aaa bbb", &[3, 4, 6], Some(35.0), crate::render::sprite_font::Align::Left), [[0.0, 27.0, 10.0, 1.0], [20.0, 27.0, 10.0, 1.0]]);
    // An explicit break likewise.
    assert_eq!(at("a\nb", &[2], None, crate::render::sprite_font::Align::Left), [[0.0, 27.0, 10.0, 1.0]]);
    // Centred text is aligned inside the wrap width first.
    assert_eq!(at("ab", &[0], Some(100.0), crate::render::sprite_font::Align::Center), [[40.0, 13.0, 10.0, 1.0]]);
    // No marks, or marks past the text: none; thicker at a larger scale.
    assert!(at("ab", &[], None, crate::render::sprite_font::Align::Left).is_empty() && at("ab", &[9], None, crate::render::sprite_font::Align::Left).is_empty());
    assert_eq!(font.underline_rects("a", &[0], Vec2::splat(2.0), crate::render::stock_font::Pen::Float, None, crate::render::sprite_font::Align::Left), [[0.0, 26.0, 20.0, 2.0]]);
}

#[test]
fn under_the_stock_look_a_button_text_drops_the_marker_and_the_marked_glyphs_are_handed_to_the_text() {
    let mut app = stock_rig();
    hover(&mut app, Tooltip::new("^Zap <^Z>"), 10.0);
    assert_eq!(words(&mut app), "Zap <Z>");
    assert_eq!(app.world().resource::<TipMarks>().0, [0, 5]);
    assert_eq!(style(&mut app).underline, [0, 5]);
    // A text without a marker is untouched and marks nothing.
    hover(&mut app, Tooltip::new("Plain <F2>"), 10.0);
    assert_eq!(words(&mut app), "Plain <F2>");
    assert!(app.world().resource::<TipMarks>().0.is_empty());
    assert!(style(&mut app).underline.is_empty());
}

/// A letter the stock font lacks takes the tooltip off the stock placement, not its underlines: each marked
/// character still gets its rule on the screen.
#[test]
fn a_text_with_a_letter_the_font_lacks_keeps_the_underlines() {
    let mut app = stock_rig();
    if !app.is_plugin_added::<crate::render::sprite_font::SpriteFontPlugin>() {
        app.add_plugins(crate::render::sprite_font::SpriteFontPlugin);
    }
    let rules = |app: &mut App| app.world_mut().query_filtered::<(), With<crate::render::sprite_font::UnderlineRule>>().iter(app.world()).count();
    hover(&mut app, Tooltip::new("^Z\u{e5}p <^Z>"), 10.0);
    app.update();
    assert!(!app.world().resource::<TipStock>().0, "placed plainly");
    assert_eq!(style(&mut app).underline, [0, 5]);
    assert_eq!(rules(&mut app), 2);
    hover(&mut app, Tooltip::new("Pl\u{e5}in"), 10.0);
    app.update();
    assert_eq!(rules(&mut app), 0);
}

#[test]
fn a_bound_key_fills_the_slot_and_the_string_keeps_its_letter_where_there_is_no_binding() {
    use crate::shared::keys::{Action, KeyBindings};
    let mut app = stock_rig();
    app.insert_resource(KeyBindings::default());
    // Stop's default is S: the string's letter is replaced by the binding.
    hover(&mut app, Tooltip::new("^Halt <^H>").bound_to(Action::Stop), 10.0);
    assert_eq!(words(&mut app), "Halt <S>");
    assert_eq!(app.world().resource::<TipMarks>().0, [0, 6]);
    app.world_mut().resource_mut::<KeyBindings>().rebind(Action::Stop, KeyCode::Digit4);
    app.update();
    assert_eq!(words(&mut app), "Halt <4>");
    // A key that is no letter or digit leaves the string's own letter.
    app.world_mut().resource_mut::<KeyBindings>().rebind(Action::Stop, KeyCode::F5);
    app.update();
    assert_eq!(words(&mut app), "Halt <H>");
    // S given to another action leaves stop with Space, which is no letter.
    let mut given = KeyBindings::default();
    given.rebind(Action::SelectType, KeyCode::KeyS);
    app.insert_resource(given);
    app.update();
    assert_eq!(words(&mut app), "Halt <H>");
    // The install's input map gives stop its key until the player rebinds it; a chord leaves the string's letter.
    let map = |text: &str| crate::input::input_map::StopControls(crate::input::input_map::InputMap::parse(text).0.controls().to_vec());
    for (text, rebound, shown) in [
        ("stop {\n+ keyboard N\n}\n", false, "Halt <N>"), ("stop {\n+ keyboard N\n+ keyboard Shift\n}\n", false, "Halt <H>"),
        ("stop {\n+ keyboard N\n}\n", true, "Halt <4>"),
    ] {
        let mut keys = KeyBindings::default();
        if rebound { keys.rebind(Action::Stop, KeyCode::Digit4) }
        app.insert_resource(keys).insert_resource(map(text));
        app.update();
        assert_eq!(words(&mut app), shown);
    }
    // No action named: the string's letter.
    hover(&mut app, Tooltip::new("^Halt <^H>"), 10.0);
    assert_eq!(words(&mut app), "Halt <H>");
}

#[test]
fn a_build_item_is_composed_from_the_table_under_the_stock_look() {
    use crate::ui::hud::stock::tooltip_text::{BuildTipParts, CostPart, Shown};
    use crate::shared::i18n::Strings;
    let mut app = stock_rig();
    app.insert_resource(Strings::from_pairs(
        "english",
        &[("K_TIP", "Zed Class"), ("K_VERB", "About zeds."), ("K_LABEL", "<F9>"), ("GUI_CP_DILITHIUM_RES", "dust"), ("GUI_CP_CREW_RES", "hands"), ("K_LAB", "Science Lab"), ("GUI_CP_REQUIRE", "requires:")],
    ));
    let parts = BuildTipParts {
        tooltip: "K_TIP".into(),
        verbose: Some("K_VERB".into()),
        hotkey: Some("K_LABEL".into()),
        build_seconds: None,
        requirements: vec![sta_content::techtree::Unmet::Missing("K_LAB".into())],
        cost: vec![
            CostPart { key: "GUI_CP_DILITHIUM_RES".into(), fallback: "dilithium".into(), amount: 30.0, shown: Shown::AboveZero },
            CostPart { key: "GUI_CP_METAL_RES".into(), fallback: "metal".into(), amount: 0.0, shown: Shown::AboveZero },
            CostPart { key: "GUI_CP_CREW_RES".into(), fallback: "crew".into(), amount: 5.0, shown: Shown::AboveZero },
        ],
        fleet_cap: None,
    };
    let tip = || Tooltip::new("K_TIP").stock_build(parts.clone());
    hover(&mut app, tip(), 1.0);
    assert_eq!(words(&mut app), "Zed Class: <F9>\n( 30 d / 5 h )");
    hover(&mut app, tip(), 10.0);
    assert_eq!(words(&mut app), "Zed Class: <F9>\nAbout zeds.\n( 30 dust / 5 hands )\nrequires: Science Lab");
    // Before the short delay nothing shows, as for every tooltip.
    hover(&mut app, tip(), 0.1);
    assert_eq!(node(&mut app).display, Display::None);
}

/// Every other look keeps the text as the button gave it: no marker handling, no hotkey slot, no
/// string-table keys, no build composition.
#[test]
fn other_looks_keep_the_buttons_text_markers_and_keys_as_they_are() {
    use crate::shared::keys::{Action, KeyBindings};
    use crate::ui::hud::stock::tooltip_text::BuildTipParts;
    use crate::shared::i18n::Strings;
    let size = Vec2::new(800.0, 600.0);
    let mut cases: Vec<App> = [UiProfile::Lcars, UiProfile::Armada1, UiProfile::FleetOps]
        .into_iter()
        .map(|p| rig(p, canvas(size, size, HudFit::Centred), size, Vec2::new(250.0, 180.0)))
        .collect();
    let mut no_rule = stock_rig();
    no_rule.world_mut().resource_mut::<SpriteFonts>().rule = None;
    cases.push(no_rule);
    for app in &mut cases {
        app.insert_resource(KeyBindings::default());
        app.insert_resource(Strings::from_pairs("english", &[("K_TIP", "Zed Class")]));
        hover(app, Tooltip::new("^Halt <^H>").bound_to(Action::Stop), 10.0);
        assert_eq!(words(app), "^Halt <^H>");
        assert!(app.world().resource::<TipMarks>().0.is_empty());
        let parts = BuildTipParts { tooltip: "K_TIP".into(), ..default() };
        hover(app, Tooltip::new("K_TIP").stock_build(parts), 10.0);
        assert_eq!(words(app), "Zed Class");
        assert!(!app.world().resource::<TipStock>().0 && style(app).underline.is_empty());
    }
}

fn scratch_install(name: &str, delay: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("sta64-tip-{}-{name}", std::process::id()));
    let file = dir.join("Data/odf/other/component.odf");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, format!("tooltipDelay = {delay}\n")).unwrap();
    dir
}

/// A rebuild of the stock HUD or a live resize changes the canvas, not the content: the component
/// definition is read again only when the mounted content changes.
#[test]
fn the_delays_are_read_once_per_mount_not_on_every_hud_rebuild() {
    let (a, b) = (scratch_install("a", "0.25"), scratch_install("b", "0.75"));
    let mut app = stock_rig();
    assert_eq!(app.world().resource::<TipDelayCache>().reads, 0, "no mount, no read");
    app.insert_resource(crate::shared::mounted::Mounted(sta_vfs::Vfs::mount_install(&a, None).unwrap()));
    app.update();
    assert_eq!(app.world().resource::<TipDelayCache>().reads, 1);
    assert_eq!(app.world().resource::<TipDelays>().short, 0.25);
    // The HUD rebuilds (a new canvas value each time), the window resizes: no further read.
    for w in [1280.0, 1920.0, 800.0] {
        let hud = Vec2::new(w, w * 0.75);
        app.insert_resource(canvas(hud, hud, HudFit::Centred));
        app.update();
    }
    assert_eq!(app.world().resource::<TipDelayCache>().reads, 1, "a rebuild without a content change re-reads nothing");
    assert_eq!(app.world().resource::<TipDelays>().short, 0.25);
    // The look leaving the stock gate and returning does not read again either.
    app.insert_resource(UiProfile::Lcars);
    app.update();
    assert_eq!(*app.world().resource::<TipDelays>(), TipDelays::default());
    app.insert_resource(UiProfile::Armada2);
    app.update();
    assert_eq!(app.world().resource::<TipDelayCache>().reads, 1);
    assert_eq!(app.world().resource::<TipDelays>().short, 0.25);
    // New content: read again.
    app.insert_resource(crate::shared::mounted::Mounted(sta_vfs::Vfs::mount_install(&b, None).unwrap()));
    app.update();
    assert_eq!(app.world().resource::<TipDelayCache>().reads, 2);
    assert_eq!(app.world().resource::<TipDelays>().short, 0.75);
    for dir in [a, b] {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Measured at one window size: a click on the hovered button, or a key press, neither dismisses its
/// tooltip nor restarts its clock. The stock look draws the tooltip from the hover alone: no system
/// of it reads the buttons or the keys.
#[test]
fn a_click_or_a_key_press_neither_dismisses_the_tooltip_nor_restarts_its_clock() {
    use bevy::input::ButtonInput;
    let mut app = stock_rig();
    app.init_resource::<ButtonInput<KeyCode>>().init_resource::<ButtonInput<MouseButton>>();
    let tip = || Tooltip::new("Short").verbose("Long");
    hover(&mut app, tip(), 1.0);
    let target = app.world().resource::<TipHover>().target;
    assert_eq!(words(&mut app), "Short");
    app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyZ);
    app.update();
    {
        let h = app.world().resource::<TipHover>();
        assert_eq!(h.target, target, "the hover target is kept");
        assert!(h.rest >= 1.0, "the clock is not restarted: {}", h.rest);
    }
    assert_eq!(node(&mut app).display, Display::Flex);
    assert_eq!(words(&mut app), "Short");
    app.world_mut().resource_mut::<ButtonInput<MouseButton>>().release(MouseButton::Left);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::KeyZ);
    app.world_mut().resource_mut::<ButtonInput<MouseButton>>().clear();
    app.update();
    assert_eq!(node(&mut app).display, Display::Flex);
    // The verbose step still arrives on the unchanged clock.
    app.world_mut().resource_mut::<TipHover>().rest = 3.5;
    app.update();
    assert_eq!(words(&mut app), "Long");
}

/// Installed assets are local-only: the mounted component definition gives the two delays and the
/// string table resolves a class's world tooltip keys and the two separators. Compares structure,
/// commits no text. Set an install variable (docs/GATED_TESTS.md).
#[test]
fn installed_delays_and_world_tooltip_strings_resolve() {
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
    let install = found.root_string();
    let active_mod = found.active_mod.clone();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&install), active_mod.as_deref()).unwrap();
    let component = read_component(&vfs).expect("the mounted component definition");
    let d = mount_delays(&vfs);
    assert_eq!(d, delays_from(Some(&component), TipDelays::engine(sta_content::Profile::detect(&vfs)).unwrap_or_default()));
    eprintln!("mounted delays: short {} verbose {}", d.short, d.verbose);
    assert!(d.short > 0.0 && d.verbose > 0.0 && d.short < d.verbose, "{d:?}");

    let strings = crate::shared::i18n::Strings::load(&vfs, "english");
    let look = |k: &str| strings.tooltip_text(k).to_owned();
    for key in [crate::ui::hud::stock::tooltip_text::CLASS_SEPARATE_KEY, crate::ui::hud::stock::tooltip_text::TOOLTIP_SEPARATE_KEY] {
        assert_ne!(look(key), key, "the table has the separator {key}");
    }
    if sta_content::Profile::detect(&vfs) == sta_content::Profile::Sta1Classic {
        sta_testkit::skip("Armada I's classes have no verbose tooltip key; its delays and separators are checked");
        return;
    }
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let mut found = None;
    for (stem, _) in index.iter() {
        let Ok(odf) = sta_odf::resolve_layered(stem, &mut |n, v| index.load(&vfs, n, v)) else { continue };
        let key = |k: &str| odf.str(k).map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned);
        if let (Some(class_name), Some(tooltip), Some(verbose)) = (key("unitName"), key("tooltip"), key("verboseTooltip"))
            && [&tooltip, &verbose].iter().all(|k| look(k) != **k)
        {
            found = Some(WorldTipParts { craft: true, short_tooltip: false, name: Some("Authored Name".into()), class_name, tooltip: Some(tooltip), verbose: Some(verbose) });
            break;
        }
    }
    let p = found.expect("an installed class whose unitName, tooltip and verboseTooltip keys all resolve");
    use crate::ui::hud::stock::tooltip_text::*;
    let sep = look(CLASS_SEPARATE_KEY);
    assert_eq!(world_short(&p, &look), format!("Authored Name {sep} {}", look(&p.class_name)));
    let verbose = world_verbose(&p, &look);
    let want = format!("Authored Name {sep} {}{}\n{}", look(p.tooltip.as_deref().unwrap()), look(TOOLTIP_SEPARATE_KEY), look(p.verbose.as_deref().unwrap()));
    assert_eq!(verbose, want);
    assert!(verbose.lines().count() >= 2);
}

/// Installed assets are local-only: the mounted table resolves the pieces of a command's tooltip, the
/// cost line's keys and a build item's composition. Compares structure only and
/// commits no text. Set an install variable (docs/GATED_TESTS.md).
#[test]
fn installed_command_and_build_item_pieces_resolve() {
    use crate::ui::hud::stock::tooltip_text::*;
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
    let install = found.root_string();
    let active_mod = found.active_mod.clone();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&install), active_mod.as_deref()).unwrap();
    let strings = crate::shared::i18n::Strings::load(&vfs, "english");
    let look = |k: &str| strings.tooltip_text(k).to_owned();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let load = |stem: &str| sta_odf::resolve_layered(stem, &mut |n, v| index.load(&vfs, n, v)).ok();

    // One command: its short and verbose keys resolve, the marker is consumed and the letter in the
    // brackets is the bound one.
    let Some(stop) = load("stop") else {
        assert_eq!(sta_content::Profile::detect(&vfs), sta_content::Profile::Sta1Classic, "the installed stop command");
        sta_testkit::skip("no command files in this install (Armada I)");
        return;
    };
    for key in ["tooltip", "verbose"] {
        let k = stop.str(key).expect("command key").to_owned();
        let text = look(&k);
        assert_ne!(text, k, "{key} resolves");
        let (shown, marks) = hotkey_text(&text, Some('x'));
        assert!(!shown.contains(HOTKEY_MARK), "the marker is consumed");
        eprintln!("command {key}: {} marked glyph(s), slot filled: {}", marks.len(), shown.contains("<X>"));
        // The mods word their tooltips without marks; stock Armada II's have both.
        if text.contains(HOTKEY_MARK) || sta_content::Profile::detect(&vfs) == sta_content::Profile::Sta2Classic {
            assert!(!marks.is_empty() && shown.contains("<X>"), "the name and the slot are marked and the bound letter is in the slot");
        } else {
            assert!(marks.is_empty() && shown == text, "a text without marks is shown as it is");
        }
    }

    // The cost line's pieces.
    for key in [COST_START_KEY, COST_SEPARATE_KEY, COST_END_KEY, "GUI_CP_DILITHIUM_RES", "GUI_CP_METAL_RES", "GUI_CP_CREW_RES"] {
        assert_ne!(look(key), key, "{key}");
    }
    // A mod may leave the officer word out; the cost line then says it in STA64's own words.
    if sta_content::Profile::detect(&vfs) == sta_content::Profile::Sta2Classic {
        assert_ne!(look("GUI_CP_OFFICERS_RES"), "GUI_CP_OFFICERS_RES");
    }

    // One build item: a class with a tooltip key, a hotkey label and a dilithium cost. The mods write the texts
    // themselves into the class where stock Armada II names an entry of the table.
    let stock = sta_content::Profile::detect(&vfs) == sta_content::Profile::Sta2Classic;
    let mut found = None;
    for (stem, _) in index.iter() {
        let Some(odf) = load(stem) else { continue };
        let key = |k: &str| odf.str(k).map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned);
        if let (Some(tooltip), Some(hotkey)) = (key("tooltip"), key("hotkeyLabel"))
            && odf.f32("dilithiumCost").is_some_and(|c| c > 0.0)
            && (!stock || look(&tooltip) != tooltip && look(&hotkey) != hotkey)
        {
            found = Some(BuildTipParts {
                tooltip,
                verbose: key("verboseTooltip"),
                hotkey: Some(hotkey),
                cost: vec![CostPart { key: "GUI_CP_DILITHIUM_RES".into(), fallback: "dilithium".into(), amount: 7.0, shown: Shown::AboveZero }],
                build_seconds: None,
                requirements: Vec::new(),
                fleet_cap: None,
            });
            break;
        }
    }
    let p = found.expect("an installed class with tooltip, hotkeyLabel and a dilithium cost");
    let short = build_short(&p, &look);
    let verbose = build_verbose(&p, &look);
    let (open, close) = (look(COST_START_KEY), look(COST_END_KEY));
    // A mod's name or label may itself run over several lines; the cost line is the last one.
    let (name, cost) = short.rsplit_once('\n').expect("name line and cost line");
    let label = look(p.hotkey.as_deref().unwrap());
    assert_eq!(name.lines().count(), format!("{}{label}", look(&p.tooltip)).lines().count(), "nothing between the name and the cost");
    assert!(name.contains(&label), "the hotkey label follows the name");
    assert!(cost.starts_with(&open) && cost.ends_with(&close) && cost.contains(" 7 "), "the cost line is bracketed");
    assert!(verbose.starts_with(&format!("{name}\n")), "the verbose text starts with the same name");
    let full = look("GUI_CP_DILITHIUM_RES");
    assert!(verbose.lines().last().unwrap().contains(&full), "the verbose cost line has the full name");
    assert!(!cost.contains(&full) || full.chars().count() == 1, "the short one has only the first letter");
}

/// The box on a GPU frame: a flat colour of the layout key, no border, the size the rule gives.
/// `STA64_GPU_TESTS=1`; no game art (authored fonts, no glyph pictures).
#[test]
fn gpu_frame_of_the_box_is_flat_and_borderless() {
    use bevy::asset::RenderAssetUsages;
    use bevy::camera::RenderTarget;
    use bevy::render::{RenderPlugin, view::screenshot::{Screenshot, ScreenshotCaptured}};
    use bevy::window::ExitCondition;
    use std::sync::{Arc, Mutex};
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1");
        return;
    }
    let size = UVec2::new(800, 600);
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .disable::<bevy::gilrs::GilrsPlugin>()
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>(),
    );
    configure_sets(&mut app);
    let (cfg, _) = sta_content::GuiCfg::parse("t.cfg", BG);
    let hud = size.as_vec2();
    app.insert_resource(UiProfile::Armada2)
        .insert_resource(fonts())
        .insert_resource(canvas(hud, hud, HudFit::Centred))
        .insert_resource(HudConfig { gui: Some(cfg.layout_auto()), ..default() })
        .add_plugins(NoticePlugin);
    let mut w = Window::default();
    w.resolution.set(hud.x, hud.y);
    w.set_cursor_position(Some(Vec2::new(250.0, 180.0)));
    app.world_mut().spawn((w, PrimaryWindow));
    let mut image = Image::new_target_texture(size.x, size.y, bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb, None);
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    app.world_mut().spawn((Camera2d, bevy::ui::IsDefaultUiCamera, Camera { clear_color: ClearColorConfig::Custom(Color::srgb(0.2, 0.25, 0.3)), ..default() }, RenderTarget::from(target.clone()), Msaa::Off));
    app.finish();
    app.cleanup();
    for _ in 0..4 {
        app.update();
    }
    show(&mut app, "Hello");
    for _ in 0..6 {
        app.update();
    }
    let frames = Arc::new(Mutex::new(Vec::<Image>::new()));
    let output = Arc::clone(&frames);
    app.world_mut().spawn(Screenshot::image(target)).observe(move |shot: On<ScreenshotCaptured>| {
        output.lock().unwrap().push(shot.image.clone());
    });
    for _ in 0..90 {
        app.update();
        if !frames.lock().unwrap().is_empty() {
            break;
        }
    }
    let image = frames.lock().unwrap().first().cloned().expect("GPU capture");
    let rgba = image.try_into_dynamic().expect("GPU image").to_rgba8();
    let near = |x: u32, y: u32, want: [f32; 3]| {
        let p = rgba.get_pixel(x, y);
        (0..3).all(|i| (f32::from(p[i]) - want[i] * 255.0).abs() <= 2.0)
    };
    let fill = [0.25, 0.5, 0.75];
    let clear = [0.2, 0.25, 0.3];
    // The box is 56 x 18 px at (247, 208) (the placement rule at this window; authored 10 px glyphs).
    let (l, t, r, b) = (247u32, 208u32, 247 + 56, 208 + 18);
    for (x, y) in [(l, t), (r - 1, t), (l, b - 1), (r - 1, b - 1), (l + 2, t + 9), (l + 28, t + 9)] {
        assert!(near(x, y, fill), "({x},{y}) is not the fill: {:?}", rgba.get_pixel(x, y));
    }
    // No border: the first column and row are the fill too, and just outside is the clear colour.
    for (x, y) in [(l - 1, t + 9), (r, t + 9), (l + 28, t - 1), (l + 28, b)] {
        assert!(near(x, y, clear), "({x},{y}) is not clear: {:?}", rgba.get_pixel(x, y));
    }
    let flat = (t..b).flat_map(|y| (l..r).map(move |x| (x, y))).filter(|&(x, y)| near(x, y, fill)).count();
    assert_eq!(flat, 56 * 18, "the box is one flat colour");
}

/// The stock rig with the authored frame sheet ([`FRAME_CFG`](crate::ui::tooltip_frame)) and a tooltip mode.
fn frame_rig(profile: UiProfile, mode: crate::ui::tooltip_frame::TooltipMode) -> App {
    let size = Vec2::new(800.0, 600.0);
    let mut app = rig(profile, canvas(size, size, HudFit::Centred), size, Vec2::new(250.0, 180.0));
    let text = format!("{}tooltipTextColor = 0 1 0\n", crate::ui::tooltip_frame::tests::FRAME_CFG);
    let (cfg, _) = sta_content::GuiCfg::parse("frame.cfg", &text);
    app.insert_resource(HudConfig { gui: Some(cfg.layout_auto()), ..default() });
    app.insert_resource(mode);
    app.update();
    app
}

fn frame_text(app: &App) -> Option<String> {
    app.world().resource::<crate::ui::tooltip_frame::TipFrameText>().text.clone()
}

/// The frame root's display and the sprites of its pictures, in draw order.
fn frame_drawn(app: &mut App) -> (Display, Vec<String>) {
    use crate::ui::tooltip_frame::TipFrameRoot;
    let (root, display) = app.world_mut().query_filtered::<(Entity, &Node), With<TipFrameRoot>>().single(app.world()).map(|(e, n)| (e, n.display)).unwrap();
    let children: Vec<Entity> = app.world().get::<Children>(root).map(|c| c.to_vec()).unwrap_or_default();
    let names = children.iter().filter_map(|c| app.world().get::<crate::render::gui_sprites::GuiImage>(*c)).map(|g| format!("{}.{}", g.names[0], g.frame)).collect();
    (display, names)
}

#[test]
fn framed_keeps_the_short_text_at_the_pointer_and_puts_the_verbose_text_in_the_frame() {
    use crate::ui::tooltip_frame::TooltipMode;
    let mut app = frame_rig(UiProfile::Armada2, TooltipMode::Framed);
    // Before the verbose delay: the short text at the pointer, no frame.
    hover(&mut app, Tooltip::new("Short").verbose("Long words"), 1.0);
    assert_eq!((node(&mut app).display, words(&mut app)), (Display::Flex, "Short".to_owned()));
    assert_eq!(frame_text(&app), None);
    assert_eq!(frame_drawn(&mut app).0, Display::None);
    // After it: the short text stays, the verbose text is framed.
    hover(&mut app, Tooltip::new("Short").verbose("Long words"), 10.0);
    app.update();
    assert_eq!(words(&mut app), "Short");
    assert_eq!(frame_text(&app).as_deref(), Some("Long words"));
    let (display, pictures) = frame_drawn(&mut app);
    assert_eq!(display, Display::Flex);
    // One line of the authored font is 14 px, 28 units at this window: with the pad it needs two side pairs of 30.
    assert_eq!(pictures, ["tooltipFrameBottom.0", "tooltipFrameBottom.1", "tooltipFrameLeft.0", "tooltipFrameRight.0", "tooltipFrameLeft.0", "tooltipFrameRight.0", "tooltipFrameTop.0", "tooltipFrameTop.1"]);
    // The frame's text is the default stock role in the cfg's text colour.
    let (text, colour) = app
        .world_mut()
        .query_filtered::<&SpriteText, With<crate::ui::tooltip_frame::TipFrameWords>>()
        .single(app.world())
        .map(|t| (t.text.clone(), t.color))
        .unwrap();
    assert_eq!((text.as_str(), colour), ("Long words", Color::srgba(0.0, 1.0, 0.0, 1.0)));
    // A target without verbose text frames its short text.
    hover(&mut app, Tooltip::new("Only"), 10.0);
    assert_eq!((words(&mut app), frame_text(&app)), ("Only".to_owned(), Some("Only".to_owned())));
    // Back at the pointer mode, the verbose text replaces the short one there and the frame goes.
    app.insert_resource(TooltipMode::Pointer);
    hover(&mut app, Tooltip::new("Short").verbose("Long words"), 10.0);
    app.update();
    assert_eq!((words(&mut app), frame_text(&app)), ("Long words".to_owned(), None));
    assert_eq!(frame_drawn(&mut app).0, Display::None);
}

#[test]
fn a_verbose_text_the_stock_font_cannot_draw_stays_at_the_pointer_in_the_framed_mode() {
    use crate::ui::tooltip_frame::TooltipMode;
    let mut app = frame_rig(UiProfile::Armada2, TooltipMode::Framed);
    // The authored font lacks the character: no frame, the verbose text replaces the short one at the pointer.
    hover(&mut app, Tooltip::new("Short").verbose("Long \u{4e2d}"), 10.0);
    app.update();
    assert_eq!((words(&mut app), frame_text(&app)), ("Long \u{4e2d}".to_owned(), None));
    assert_eq!(frame_drawn(&mut app).0, Display::None);
    // Before the verbose delay the short text shows as usual.
    hover(&mut app, Tooltip::new("Short").verbose("Long \u{4e2d}"), 1.0);
    assert_eq!(words(&mut app), "Short");
}

#[test]
fn off_shows_no_tooltip_of_an_element_or_a_unit() {
    use crate::ui::tooltip_frame::TooltipMode;
    let mut app = frame_rig(UiProfile::Armada2, TooltipMode::Off);
    hover(&mut app, Tooltip::new("Short").verbose("Long words"), 10.0);
    assert_eq!(node(&mut app).display, Display::None);
    assert_eq!(frame_text(&app), None);
    // The unit under the pointer has none either.
    *app.world_mut().resource_mut::<TipHover>() = TipHover::default();
    *app.world_mut().resource_mut::<UnitTip>() = UnitTip { target: Some(sta_sim::EntityId(7).into()), plain: "Unit".into(), parts: parts(), rest: 10.0 };
    app.update();
    assert_eq!(node(&mut app).display, Display::None);
    // Back on: the unit's tooltip shows.
    app.insert_resource(TooltipMode::Pointer);
    app.update();
    assert_eq!(node(&mut app).display, Display::Flex);
}

#[test]
fn looks_without_the_frame_keep_the_verbose_text_at_the_pointer_and_others_ignore_the_mode() {
    use crate::ui::tooltip_frame::TooltipMode;
    // The Fleet Operations look on another engine's font rule: framed shows as the pointer mode, off still hides.
    let mut app = frame_rig(UiProfile::FleetOps, TooltipMode::Framed);
    hover(&mut app, Tooltip::new("Short").verbose("Long words"), 10.0);
    assert_eq!((words(&mut app), frame_text(&app)), ("Long words".to_owned(), None));
    app.insert_resource(TooltipMode::Off);
    app.update();
    assert_eq!(node(&mut app).display, Display::None);
    // A sheet without the frame keys under the Armada II look: the same fallback.
    let mut app = stock_rig();
    app.insert_resource(TooltipMode::Framed);
    hover(&mut app, Tooltip::new("Short").verbose("Long words"), 10.0);
    assert_eq!((words(&mut app), frame_text(&app)), ("Long words".to_owned(), None));
    // STA64's own look and Armada I always show tooltips.
    for look in [UiProfile::Lcars, UiProfile::Armada1] {
        let mut app = frame_rig(look, TooltipMode::Off);
        hover(&mut app, Tooltip::new("Short"), 10.0);
        assert_eq!(node(&mut app).display, Display::Flex, "{look:?}");
    }
}

/// The framed mode on a GPU frame with the installed Armada II sheet and its frame pictures (authored glyphs):
/// `STA64_GPU_TESTS=1 STA64_TEST_A2_STOCK_INSTALL=<install>`; `STA64_UI_CAPTURE_DIR` keeps the PNG, which shows
/// game art and is never committed.
#[test]
fn gpu_frame_of_the_framed_mode_with_the_installed_sheet() {
    use crate::app::GameSet;
    use crate::render::gui_sprites::{GuiSkin, GuiSprites};
    use crate::ui::tooltip_frame::{TipFrameRoot, TooltipMode};
    use bevy::asset::RenderAssetUsages;
    use bevy::camera::RenderTarget;
    use bevy::render::{RenderPlugin, view::screenshot::{Screenshot, ScreenshotCaptured}};
    use bevy::window::ExitCondition;
    use std::sync::{Arc, Mutex};
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1");
        return;
    }
    let Ok(root) = std::env::var("STA64_TEST_A2_STOCK_INSTALL") else {
        eprintln!("SKIP: set STA64_TEST_A2_STOCK_INSTALL");
        return;
    };
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), None).expect("the install mounts");
    let gui = crate::ui::hud::gui_sheet::gui_layout(&vfs, "gui_fed.cfg").expect("the race sheet");
    assert!(crate::ui::tooltip_frame::FrameKeys::from_layout(&gui).is_some(), "the sheet has the frame keys");
    let size = UVec2::new(800, 600);
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .disable::<bevy::gilrs::GilrsPlugin>()
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>(),
    );
    configure_sets(&mut app);
    let hud = size.as_vec2();
    app.insert_resource(UiProfile::Armada2)
        .insert_resource(fonts())
        .insert_resource(canvas(hud, hud, HudFit::Centred))
        .insert_resource(crate::shared::mounted::Mounted(vfs))
        .insert_resource(GuiSkin { table: Some("gui_federation.spr".into()) })
        .insert_resource(HudConfig { gui: Some(gui), ..default() })
        .insert_resource(TooltipMode::Framed)
        .init_resource::<GuiSprites>()
        .add_plugins(NoticePlugin)
        .add_systems(Update, crate::render::gui_sprites::paint.in_set(GameSet::Ui));
    let mut w = Window::default();
    w.resolution.set(hud.x, hud.y);
    w.set_cursor_position(Some(Vec2::new(400.0, 150.0)));
    app.world_mut().spawn((w, PrimaryWindow));
    let mut image = Image::new_target_texture(size.x, size.y, bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb, None);
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    app.world_mut().spawn((Camera2d, bevy::ui::IsDefaultUiCamera, Camera { clear_color: ClearColorConfig::Custom(Color::srgb(0.2, 0.25, 0.3)), ..default() }, RenderTarget::from(target.clone()), Msaa::Off));
    app.finish();
    app.cleanup();
    for _ in 0..4 {
        app.update();
    }
    let long = "Authored verbose text that runs over several lines of the frame so that the side stack grows upward with it.";
    let e = app.world_mut().spawn(Tooltip::new("Authored short").verbose(long)).id();
    *app.world_mut().resource_mut::<TipHover>() = TipHover { target: Some(e), rest: 10.0 };
    for _ in 0..30 {
        app.update();
    }
    let root = app.world_mut().query_filtered::<Entity, With<TipFrameRoot>>().single(app.world()).unwrap();
    let painted = app.world().get::<Children>(root).map_or(0, |c| c.iter().filter(|c| app.world().get::<ImageNode>(*c).is_some()).count());
    eprintln!("frame pictures painted: {painted}");
    assert!(painted >= 6, "bottom, one side pair and top at least: {painted}");
    let frames = Arc::new(Mutex::new(Vec::<Image>::new()));
    let output = Arc::clone(&frames);
    app.world_mut().spawn(Screenshot::image(target)).observe(move |shot: On<ScreenshotCaptured>| {
        output.lock().unwrap().push(shot.image.clone());
    });
    for _ in 0..90 {
        app.update();
        if !frames.lock().unwrap().is_empty() {
            break;
        }
    }
    let rgba = frames.lock().unwrap().first().cloned().expect("GPU capture").try_into_dynamic().expect("GPU image").to_rgba8();
    if let Ok(dir) = std::env::var("STA64_UI_CAPTURE_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        rgba.save(std::path::Path::new(&dir).join("tooltip-frame-a2-800x600.png")).unwrap();
    }
}

/// A hovered nebula reads the game's tooltip under both stock looks: the class's text (its name without one) after
/// the short delay, the longer form after the verbose one, and no craft name.
#[test]
fn a_hovered_nebula_follows_the_delays_and_keys_in_both_stock_looks() {
    use crate::shared::selection::{HoveredNebula, HoveredUnit};
    for (tooltip, verbose, short, long) in [
        (None, None, "Invented Haze", "Invented Haze"),
        (Some("A haze"), Some("It hides."), "A haze", "A haze:\nIt hides."),
    ] {
        let mut app = stock_rig();
        app.init_resource::<HoveredUnit>().init_resource::<crate::ui::hud::model::HudFeed>();
        let cloud = crate::render::stock::nebula::NebulaPick {
            bounds: crate::render::overlays::ModelBounds::fallback(1.0),
            class_name: "Invented Haze".into(),
            tooltip: tooltip.map(str::to_owned),
            verbose: verbose.map(str::to_owned),
        };
        let cloud = app.world_mut().spawn(cloud).id();
        app.insert_resource(HoveredNebula(Some(cloud)));
        app.update();
        assert_eq!(node(&mut app).display, Display::None, "before the delay");
        app.world_mut().resource_mut::<UnitTip>().rest = TipDelays::STOCK.short;
        app.update();
        assert_eq!((words(&mut app).as_str(), node(&mut app).display), (short, Display::Flex));
        app.world_mut().resource_mut::<UnitTip>().rest = TipDelays::STOCK.verbose;
        app.update();
        assert_eq!(words(&mut app), long);
        app.insert_resource(HoveredNebula(None));
        app.update();
        assert_eq!(node(&mut app).display, Display::None);
    }
    // The Fleet Operations look too.
    let mut app = frame_rig(UiProfile::FleetOps, crate::ui::tooltip_frame::TooltipMode::Pointer);
    {
        let mut fonts = app.world_mut().resource_mut::<SpriteFonts>();
        fonts.rule = Some(FontRule::Roots);
        fonts.fonts.insert("fontfinal4_9".into(), LoadedFont::new(authored_font(10, 14), vec![(Handle::default(), UVec2::new(256, 256))]));
    }
    let tip = |rest| UnitTip { target: Some(TipTarget::Nebula(Entity::PLACEHOLDER)), plain: String::new(), parts: WorldTipParts { craft: false, name: None, ..parts() }, rest };
    for (rest, shown) in [(0.0, None), (TipDelays::STOCK.short, Some("T")), (TipDelays::STOCK.verbose, Some("T:\nVT"))] {
        *app.world_mut().resource_mut::<UnitTip>() = tip(rest);
        app.update();
        assert_eq!((node(&mut app).display == Display::Flex).then(|| words(&mut app)).as_deref(), shown, "{rest}");
    }
}
