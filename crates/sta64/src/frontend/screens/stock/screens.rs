//! The stock-layout screens: each control stands in the region the stock screen
//! keeps it in ([`layout`](super::layout)), in the theme's own widgets (UI-21).
//! Texts come from the mounted `label.map` where it has a key for them, the
//! translated English otherwise.

use bevy::ecs::relationship::RelatedSpawnerCommands;
use bevy::math::{Rect, Vec2};
use bevy::prelude::*;
use bevy::ui::UiTargetCamera;
use sta_content::StartingResources;
use sta_sim::PlayerId;

use super::layout::{self, Slot, region};
use crate::app::AppState;
use crate::frontend::screens::data::SeatControl;
use crate::frontend::screens::preview::AuthoredPreview;
use crate::frontend::screens::view::{self, Ctx, MapList, ScreenRoot, SettingSlider, SettingToggle};
use crate::frontend::screens::{Act, Col, OptionsPage, Screen, SettingKey};
use crate::ui::i18n::{tr, trf};
use crate::ui::theme::{UiButton, WidgetState, disabled_button, dropdown, kit_button, kit_text, label, slider_focusable, tab_bar, tab_panel};

/// A control placed by the layout: which slot, so tests and systems find it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed(pub Slot);

/// Fit the measured caption to the space left by its button or panel.
/// Recompute after a font, translation or window change. The hit area,
/// stock button art and any dropdown popup keep their original sizes.
#[derive(Component)]
pub(crate) enum CaptionBox {
    Plain,
    LeadingIcon,
    ArmadaOneButton,
}

pub(crate) fn fit_captions(
    boxes: Query<(Ref<ComputedNode>, &Children, &CaptionBox)>,
    mut captions: Query<(Ref<ComputedNode>, &mut UiTransform), With<crate::ui::sprite_font::SpriteText>>,
) {
    for (area, children, style) in &boxes {
        let mut space = area.content_box().size();
        // Padding also changes the background's drawing area. Move only
        // the caption so the square in the mounted image stays in place.
        let leading = match style {
            CaptionBox::Plain | CaptionBox::ArmadaOneButton => 0.0,
            CaptionBox::LeadingIcon => space.y.min(space.x * 0.5),
        };
        space.x -= leading;
        if space.min_element() <= 0.0 { continue; }
        for child in children {
            let Ok((run, mut transform)) = captions.get_mut(*child) else { continue };
            if !area.is_changed() && !run.is_changed() { continue; }
            let size = run.size();
            if size.min_element() <= 0.0 { continue; }
            // The Armada I button art has a bevel inside the content
            // box. Keep a quarter of a line clear at each end so that
            // the outer glyphs do not run into its dark edge.
            let mut room = space;
            if matches!(style, CaptionBox::ArmadaOneButton) {
                room.x -= (size.y.min(room.y) * 0.5).min(room.x * 0.25);
            }
            let fit = Vec2::splat((room / size).min_element().min(1.0));
            if transform.scale != fit { transform.scale = fit; }
            if leading > 0.0 {
                let x = Val::Px(leading * 0.5 * area.inverse_scale_factor());
                if transform.translation.x != x { transform.translation.x = x; }
            }
        }
    }
}

/// A seat's dropdown: which row and column of the setup table it is.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeatDrop {
    pub row: usize,
    pub col: Col,
}

/// The box a screen's regions are fractions of.
#[derive(Component, Debug, Clone, Copy)]
pub struct StockBoxNode;

/// The races a seat's side dropdown lists, in the install's skirmish order. A race the
/// map's game type bars stays listed, as in the original (executable, static).
pub fn race_ids(ctx: &Ctx) -> Vec<String> {
    ctx.data.races()
}

/// A caption: the mounted `label.map`'s text for `key`, else the translated `fallback`.
pub fn cap(ctx: &Ctx, key: &str, fallback: &str) -> String {
    ctx.strings.and_then(|s| s.native_label(key)).filter(|t| !t.trim().is_empty()).map_or_else(|| tr(fallback), str::to_owned)
}

pub fn spawn(commands: &mut Commands, screen: Screen, ctx: &Ctx, camera: Option<Entity>) {
    let mut root = commands.spawn((
        ScreenRoot(screen),
        DespawnOnExit(AppState::FrontEnd),
        // Clear: the menu scene (UI-06) shows through.
        Node { width: Val::Percent(100.0), height: Val::Percent(100.0), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() },
    ));
    if let Some(c) = camera {
        root.insert(UiTargetCamera(c));
    }
    let art_4x3 = (ctx.armada_ii() && matches!(screen, Screen::Setup | Screen::Advanced | Screen::Settings | Screen::SettingsPage(_) | Screen::MapSelect))
        || (ctx.fleet_ops() && matches!(screen, Screen::Setup | Screen::Advanced | Screen::Settings | Screen::SettingsPage(_) | Screen::MapSelect))
        || (ctx.armada_i() && matches!(screen, Screen::Setup | Screen::Advanced | Screen::MapSelect | Screen::Settings | Screen::SettingsPage(_)));
    let b = if art_4x3 { layout::art_box(ctx.stock_box) } else { ctx.stock_box };
    root.with_children(|p| {
        p.spawn((StockBoxNode, Node { width: Val::Px(b.x), height: Val::Px(b.y), ..default() })).with_children(|p| match screen {
            Screen::Main => super::main_menu::spawn(p, ctx, b),
            Screen::SinglePlayer => single_player(p, ctx, b),
            Screen::Setup => setup(p, ctx, b),
            Screen::Advanced => advanced(p, ctx, b),
            Screen::MapSelect => map_picker(p, ctx, b),
            Screen::Settings => settings(p, ctx, b, None),
            Screen::SettingsPage(page) => settings(p, ctx, b, Some(page)),
            _ => {}
        });
    });
}

type Box_<'a> = RelatedSpawnerCommands<'a, ChildOf>;

/// `content` in the rectangle `r` (logical px in the box), centred vertically in it.
fn put(p: &mut Box_, slot: Slot, r: Rect, content: impl Bundle) {
    let justify_content = match slot {
        Slot::SetupTitle | Slot::OptionsTitle | Slot::AdvancedTitle => JustifyContent::Center,
        _ => JustifyContent::default(),
    };
    p.spawn((
        Placed(slot),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(r.min.x),
            top: Val::Px(r.min.y),
            width: Val::Px(r.width()),
            height: Val::Px(r.height()),
            align_items: AlignItems::Center,
            justify_content,
            ..default()
        },
        children![content],
    ));
}

fn position(ctx: &Ctx, b: Vec2, slot: Slot) -> Rect {
    if ctx.armada_ii() {
        layout::armada_ii_region(slot).px(b)
    } else if ctx.fleet_ops() {
        layout::fleet_ops_region(slot).px(b)
    } else if ctx.armada_i() {
        layout::armada_i_region(slot).px(b)
    } else {
        region(slot).px(b)
    }
}

fn art_sized(ctx: &Ctx) -> bool {
    ctx.armada_ii() || ctx.fleet_ops() || ctx.armada_i()
}

fn at_height(t: &crate::ui::theme::Theme, height: f32) -> crate::ui::theme::Theme {
    let mut t = t.clone();
    t.button_h = height;
    t.text_size = t.text_size.min(height * 0.72);
    t.micro_size = t.micro_size.min(height * 0.72);
    t.pad = t.pad.min(height * 0.32);
    t
}

/// Artwork-sized controls use the same rectangle for the widget and its hit box.
fn act_button(p: &mut Box_, ctx: &Ctx, b: Vec2, slot: Slot, text: &str, act: Act) {
    let r = position(ctx, b, slot);
    let mut theme = at_height(ctx.theme, if art_sized(ctx) { r.height() } else { ctx.theme.button_h });
    if ctx.armada_i() {
        theme.caps_buttons = false;
    }
    // The map picker and the hook's Advanced button have a square on the left.
    let style = if slot == Slot::Advanced && ctx.fleet_ops() { CaptionBox::LeadingIcon } else { CaptionBox::Plain };
    let style = if ctx.armada_i() { CaptionBox::ArmadaOneButton } else { style };
    put(p, slot, r, (style, kit_button(&theme, text, r.width()), act));
}

fn compact_button(p: &mut Box_, ctx: &Ctx, b: Vec2, slot: Slot, text: &str, act: Act) {
    let r = position(ctx, b, slot);
    let mut theme = at_height(ctx.theme, if art_sized(ctx) { r.height() } else { ctx.theme.button_h });
    if ctx.armada_i() {
        theme.caps_buttons = false;
    }
    theme.text_size = theme.micro_size;
    let style = if slot == Slot::SelectMap && (ctx.armada_ii() || ctx.fleet_ops()) { CaptionBox::LeadingIcon } else { CaptionBox::Plain };
    let style = if ctx.armada_i() { CaptionBox::ArmadaOneButton } else { style };
    put(p, slot, r, (style, kit_button(&theme, text, r.width()), act));
}

fn off_button(p: &mut Box_, ctx: &Ctx, b: Vec2, slot: Slot, text: &str) {
    let r = position(ctx, b, slot);
    let mut theme = at_height(ctx.theme, if art_sized(ctx) { r.height() } else { ctx.theme.button_h });
    if ctx.armada_i() {
        theme.caps_buttons = false;
    }
    let style = if ctx.armada_i() { CaptionBox::ArmadaOneButton } else { CaptionBox::Plain };
    put(p, slot, r, (style, disabled_button(&theme, text, r.width())));
}

/// Dark framed regions keep the setup's table and map readable over the menu scene.
/// They are inert; interactive children are placed separately above them.
fn frame<'a>(p: &'a mut Box_<'_>, r: Rect, colour: Color, border: Color) -> bevy::ecs::system::EntityCommands<'a> {
    p.spawn((
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(r.min.x), top: Val::Px(r.min.y),
            width: Val::Px(r.width()), height: Val::Px(r.height()),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(colour), BorderColor::all(border),
    ))
}

fn static_label(p: &mut Box_, r: Rect, theme: &crate::ui::theme::Theme, text: String) {
    p.spawn((
        Pickable::IGNORE,
        Node { position_type: PositionType::Absolute, left: Val::Px(r.min.x), top: Val::Px(r.min.y), width: Val::Px(r.width()), height: Val::Px(r.height()), align_items: AlignItems::Center, ..default() },
        children![kit_text(theme, text, theme.heading_size, theme.text)],
    ));
}

fn setup_frames(p: &mut Box_, ctx: &Ctx, b: Vec2) {
    let k = b / layout::DESIGN;
    let scaled = |x: f32, y: f32, w: f32, h: f32| Rect::new(x * k.x, y * k.y, (x + w) * k.x, (y + h) * k.y);
    let body = Color::srgba(0.02, 0.025, 0.055, 0.76);
    if art_sized(ctx) {
        for r in [scaled(9.0, 39.0, 454.0, 259.0), scaled(475.0, 42.0, 316.0, 248.0), scaled(585.0, 314.0, 205.0, 236.0)] {
            frame(p, r, body, ctx.theme.accent2).insert(crate::frontend::shell_art::ShellFallbackFrame);
        }
        return;
    }

    let left_bottom = layout::setup_region(Slot::RandomColour, ctx.draft.seats.len()).y + 56.0;
    frame(p, scaled(24.0, 54.0, 430.0, left_bottom - 54.0), body, ctx.theme.accent2);
    frame(p, scaled(466.0, 54.0, 310.0, 412.0), body, ctx.theme.accent2);
    frame(p, scaled(24.0, 54.0, 430.0, 9.0), ctx.theme.accent2, ctx.theme.accent2);
    frame(p, scaled(466.0, 54.0, 310.0, 9.0), ctx.theme.accent3, ctx.theme.accent3);
}

fn map_preview(p: &mut Box_, ctx: &Ctx, b: Vec2, placed: bool) {
    let t = ctx.theme;
    let pv = if art_sized(ctx) { position(ctx, b, Slot::Preview) } else { layout::placed_rect(Slot::Preview, b) };
    let mut preview = p.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(pv.min.x), top: Val::Px(pv.min.y),
            width: Val::Px(pv.width()), height: Val::Px(pv.height()),
            border: UiRect::all(Val::Px(1.0)), ..default()
        },
        BackgroundColor(t.track), BorderColor::all(t.accent2),
    ));
    if placed { preview.insert(Placed(Slot::Preview)); }
    preview.with_children(|c| {
        c.spawn((
            AuthoredPreview,
            if ctx.draft.preview_visible { Visibility::Inherited } else { Visibility::Hidden },
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
        )).with_children(|c| {
            for (i, (fx, fy)) in preview_dots(ctx).into_iter().enumerate() {
                if ctx.draft.show_start_marker(i) {
                    c.spawn((
                        Node { position_type: PositionType::Absolute, left: Val::Percent(fx * 100.0), top: Val::Percent(fy * 100.0), ..default() },
                        children![kit_text(t, (i + 1).to_string(), t.small_size, t.accent)],
                    ));
                }
            }
        });
    });
}

fn single_player(p: &mut Box_, ctx: &Ctx, b: Vec2) {
    // The cards stand where the stock panels do, in the stock order of the label keys. With the
    // installed campaigns (UI-25) each is the shell's slot: it opens its mission list, or stays off
    // with the locked text while the campaign before it is not complete.
    let cards = [("tutorials", "Tutorials"), ("federation_campaign", "Federation campaign"), ("klingon_campaign", "Klingon campaign"), ("borg_campaign", "Borg campaign")];
    let n = ctx.campaigns.map_or(cards.len(), |c| c.book.campaigns.len().max(1));
    // Roots, stock Armada II, and stock Armada I: the picture's 4:3 tiles are the buttons;
    // nothing is drawn on the artwork itself, and hovering a tile shows its campaign name.
    let roots_picture = super::main_menu::on_roots_picture(ctx);
    let a2_picture = super::main_menu::on_a2_picture(ctx);
    let a1_picture = super::main_menu::on_a1_picture(ctx);
    let picture = roots_picture || a2_picture || a1_picture;
    let pic = super::main_menu::picture_rect(b);
    if a1_picture {
        // Title bitmap (128x16 at 256,12 in 640x480; executable, static).
        let sx = pic.width() / 640.0;
        let sy = pic.height() / 480.0;
        p.spawn((
            crate::frontend::shell_art::A2SingleOverlay(crate::frontend::shell_art::A1_SP_TITLE),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(pic.min.x + 256.0 * sx),
                top: Val::Px(pic.min.y + 12.0 * sy),
                width: Val::Px(128.0 * sx),
                height: Val::Px(16.0 * sy),
                ..default()
            },
        ));
    } else if a2_picture {
        // Centre emblem panel (150x110 at 323,241) and faction emblem Bink slot (84x84 at 358,244; SingleDlgProc, static).
        let sx = pic.width() / 800.0;
        let sy = pic.height() / 600.0;
        p.spawn((
            crate::frontend::shell_art::A2SingleOverlay(crate::frontend::shell_art::A2_SP_CENTER),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(pic.min.x + 323.0 * sx),
                top: Val::Px(pic.min.y + 241.0 * sy),
                width: Val::Px(150.0 * sx),
                height: Val::Px(110.0 * sy),
                ..default()
            },
        ));
        p.spawn((
            crate::frontend::shell_art::A2SingleEmblemOverlay,
            Pickable::IGNORE,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(pic.min.x + 358.0 * sx),
                top: Val::Px(pic.min.y + 244.0 * sy),
                width: Val::Px(84.0 * sx),
                height: Val::Px(84.0 * sy),
                ..default()
            },
        ));
    }
    for i in 0..n {
        if picture {
            let local = if a1_picture {
                // Five Armada I campaign regions in 640x480 (executable, static).
                let (x, y, w, h) = match i {
                    0 => (0.0, 30.0, 280.0, 190.0),
                    1 => (360.0, 30.0, 280.0, 190.0),
                    2 => (0.0, 250.0, 280.0, 190.0),
                    3 => (360.0, 250.0, 280.0, 190.0),
                    _ => (280.0, 130.0, 80.0, 220.0),
                };
                let sx = pic.width() / 640.0;
                let sy = pic.height() / 480.0;
                Rect::new(x * sx, y * sy, (x + w) * sx, (y + h) * sy)
            } else if a2_picture {
                layout::armada_ii_region(Slot::Card(i)).px(pic.size())
            } else {
                crate::frontend::campaign::layout::card_region(i, n).px(pic.size())
            };
            let r = Rect::from_corners(pic.min + local.min, pic.min + local.max);
            let named = crate::frontend::campaign::card(ctx.campaigns, i).map(|(t, open)| (t, open.then_some(crate::frontend::campaign::CampaignAct::Card(i))));
            let (text, act) = named.unwrap_or_else(|| {
                let (key, fallback) = cards[i.min(cards.len() - 1)];
                (cap(ctx, key, fallback), None)
            });
            if a1_picture {
                use crate::frontend::shell_art::{
                    A1_SP_BORG_HOVER, A1_SP_BORG_IDLE, A1_SP_FED_HOVER, A1_SP_FED_IDLE,
                    A1_SP_KLING_HOVER, A1_SP_KLING_IDLE, A1_SP_OMEGA_HOVER, A1_SP_OMEGA_IDLE,
                    A1_SP_ROM_HOVER, A1_SP_ROM_IDLE, A2HoverBik, A2SingleOverlay,
                };
                let (idle, hover) = match i {
                    0 => (A1_SP_FED_IDLE, A1_SP_FED_HOVER),
                    1 => (A1_SP_KLING_IDLE, A1_SP_KLING_HOVER),
                    2 => (A1_SP_ROM_IDLE, A1_SP_ROM_HOVER),
                    3 => (A1_SP_BORG_IDLE, A1_SP_BORG_HOVER),
                    _ => (A1_SP_OMEGA_IDLE, A1_SP_OMEGA_HOVER),
                };
                if act.is_some() {
                    p.spawn((
                        A2SingleOverlay(idle),
                        Pickable::IGNORE,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(r.min.x),
                            top: Val::Px(r.min.y),
                            width: Val::Px(r.width()),
                            height: Val::Px(r.height()),
                            ..default()
                        },
                    ));
                }
                let bik = act.is_some().then_some(A2HoverBik { path: hover, emblem: None });
                super::main_menu::picture_card_with_bik(p, Slot::Card(i), r, ctx.theme.caps(&text, ctx.theme.caps_buttons), act, bik);
                continue;
            }
            // Stock Armada II leaves the lower two quadrants blank in singleplay.bmp and draws
            // separate locked/unlocked campaign art into them (SingleDlgProc, static).
            if a1_picture {
        let sx = pic.width() / 640.0;
        let sy = pic.height() / 480.0;
        let label_r = Rect::new(pic.min.x + 160.0 * sx, pic.min.y + 444.0 * sy, pic.min.x + 480.0 * sx, pic.min.y + 472.0 * sy);
        super::main_menu::picture_hover_label_in(p, label_r, 15.0 * sy, false);
        // Stock Armada I graphical footer buttons (SPprev1/2/3 at 28,451 152x20; SPload1/2/3 at 507,452 104x20; static).
        let prev_r = Rect::new(pic.min.x + 28.0 * sx, pic.min.y + 451.0 * sy, pic.min.x + 180.0 * sx, pic.min.y + 471.0 * sy);
        p.spawn((
            Placed(Slot::SpBack),
            crate::frontend::screens::stock::PictureCard,
            UiButton, WidgetState::Normal, BackgroundColor(Color::NONE),
            crate::frontend::shell_art::A1SpriteButton(crate::frontend::shell_art::A1_BTN_SP_PREV),
            Act::Goto(Screen::Main),
            crate::ui::theme::Focusable,
            Node { position_type: PositionType::Absolute, left: Val::Px(prev_r.min.x), top: Val::Px(prev_r.min.y), width: Val::Px(prev_r.width()), height: Val::Px(prev_r.height()), ..default() },
        ));
        let load_r = Rect::new(pic.min.x + 507.0 * sx, pic.min.y + 452.0 * sy, pic.min.x + 611.0 * sx, pic.min.y + 472.0 * sy);
        p.spawn((
            Placed(Slot::SpLoad),
            crate::frontend::screens::stock::PictureCard,
            UiButton, WidgetState::Normal, BackgroundColor(Color::NONE),
            crate::frontend::shell_art::A1SpriteButton(crate::frontend::shell_art::A1_BTN_SP_LOAD),
            crate::ui::save_menu::OpenSaveButton(crate::ui::save_menu::SaveMode::Load),
            crate::ui::theme::Focusable,
            Node { position_type: PositionType::Absolute, left: Val::Px(load_r.min.x), top: Val::Px(load_r.min.y), width: Val::Px(load_r.width()), height: Val::Px(load_r.height()), ..default() },
        ));
        return;
    } else if a2_picture {
                let art_stem = match (i, act.is_some()) {
                    (2, true) => Some(crate::frontend::shell_art::A2_SP_CARD2_OPEN),
                    (2, false) => Some(crate::frontend::shell_art::A2_SP_CARD2_LOCKED),
                    (3, true) => Some(crate::frontend::shell_art::A2_SP_CARD3_OPEN),
                    (3, false) => Some(crate::frontend::shell_art::A2_SP_CARD3_LOCKED),
                    _ => None,
                };
                if let Some(stem) = art_stem {
                    p.spawn((
                        crate::frontend::shell_art::A2SingleOverlay(stem),
                        Pickable::IGNORE,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(r.min.x),
                            top: Val::Px(r.min.y),
                            width: Val::Px(r.width()),
                            height: Val::Px(r.height()),
                            ..default()
                        },
                    ));
                }
            }
            let hover_bik = if a2_picture && act.is_some() {
                use crate::frontend::shell_art::{
                    A2_SP_CARD0_HOVER_BIK, A2_SP_CARD1_HOVER_BIK, A2_SP_CARD2_HOVER_BIK,
                    A2_SP_CARD3_HOVER_BIK, A2_SP_EMBLEM0_BIK, A2_SP_EMBLEM1_BIK,
                    A2_SP_EMBLEM2_BIK, A2_SP_EMBLEM3_BIK, A2HoverBik,
                };
                match i {
                    0 => Some(A2HoverBik { path: A2_SP_CARD0_HOVER_BIK, emblem: Some(A2_SP_EMBLEM0_BIK) }),
                    1 => Some(A2HoverBik { path: A2_SP_CARD1_HOVER_BIK, emblem: Some(A2_SP_EMBLEM1_BIK) }),
                    2 => Some(A2HoverBik { path: A2_SP_CARD2_HOVER_BIK, emblem: Some(A2_SP_EMBLEM2_BIK) }),
                    3 => Some(A2HoverBik { path: A2_SP_CARD3_HOVER_BIK, emblem: Some(A2_SP_EMBLEM3_BIK) }),
                    _ => None,
                }
            } else {
                None
            };
            super::main_menu::picture_card_with_bik(p, Slot::Card(i), r, ctx.theme.caps(&text, ctx.theme.caps_buttons), act, hover_bik);
            continue;
        }
        let r = crate::frontend::campaign::layout::card_region(i, n).px(b);
        match crate::frontend::campaign::card(ctx.campaigns, i) {
            Some((text, true)) => put(p, Slot::Card(i), r, (kit_button(ctx.theme, &text, r.width()), crate::frontend::campaign::CampaignAct::Card(i))),
            Some((text, false)) => put(p, Slot::Card(i), r, disabled_button(ctx.theme, &text, r.width())),
            None => {
                let (key, fallback) = cards[i.min(cards.len() - 1)];
                put(p, Slot::Card(i), r, disabled_button(ctx.theme, &cap(ctx, key, fallback), r.width()));
            }
        }
    }
    if a1_picture {
        let sx = pic.width() / 640.0;
        let sy = pic.height() / 480.0;
        let label_r = Rect::new(pic.min.x + 160.0 * sx, pic.min.y + 444.0 * sy, pic.min.x + 480.0 * sx, pic.min.y + 472.0 * sy);
        super::main_menu::picture_hover_label_in(p, label_r, 15.0 * sy, false);
        // Stock Armada I graphical footer buttons (SPprev1/2/3 at 28,451 152x20; SPload1/2/3 at 507,452 104x20; static).
        let prev_r = Rect::new(pic.min.x + 28.0 * sx, pic.min.y + 451.0 * sy, pic.min.x + 180.0 * sx, pic.min.y + 471.0 * sy);
        p.spawn((
            Placed(Slot::SpBack),
            crate::frontend::screens::stock::PictureCard,
            UiButton, WidgetState::Normal, BackgroundColor(Color::NONE),
            crate::frontend::shell_art::A1SpriteButton(crate::frontend::shell_art::A1_BTN_SP_PREV),
            Act::Goto(Screen::Main),
            crate::ui::theme::Focusable,
            Node { position_type: PositionType::Absolute, left: Val::Px(prev_r.min.x), top: Val::Px(prev_r.min.y), width: Val::Px(prev_r.width()), height: Val::Px(prev_r.height()), ..default() },
        ));
        let load_r = Rect::new(pic.min.x + 507.0 * sx, pic.min.y + 452.0 * sy, pic.min.x + 611.0 * sx, pic.min.y + 472.0 * sy);
        p.spawn((
            Placed(Slot::SpLoad),
            crate::frontend::screens::stock::PictureCard,
            UiButton, WidgetState::Normal, BackgroundColor(Color::NONE),
            crate::frontend::shell_art::A1SpriteButton(crate::frontend::shell_art::A1_BTN_SP_LOAD),
            crate::ui::save_menu::OpenSaveButton(crate::ui::save_menu::SaveMode::Load),
            crate::ui::theme::Focusable,
            Node { position_type: PositionType::Absolute, left: Val::Px(load_r.min.x), top: Val::Px(load_r.min.y), width: Val::Px(load_r.width()), height: Val::Px(load_r.height()), ..default() },
        ));
        return;
    } else if a2_picture {
        // SingleDlgProc hover TextLabel at (200, 332, 400, 16) in 800x600 (executable, static).
        let sx = pic.width() / 800.0;
        let sy = pic.height() / 600.0;
        let label_r = Rect::new(pic.min.x + 200.0 * sx, pic.min.y + 328.0 * sy, pic.min.x + 600.0 * sx, pic.min.y + 352.0 * sy);
        super::main_menu::picture_hover_label_in(p, label_r, 16.0 * sy, ctx.theme.scalable_text);
    } else if roots_picture {
        super::main_menu::picture_hover_label(p, pic, ctx.theme.scalable_text);
    }
    let footer_rect = |slot: Slot| {
        if picture || ctx.fleet_ops() || ctx.armada_ii() {
            let local = position(ctx, pic.size(), slot);
            Rect::from_corners(pic.min + local.min, pic.min + local.max)
        } else {
            position(ctx, b, slot)
        }
    };
    if ctx.admirals_log {
        let log = footer_rect(Slot::SpLog);
        let theme = at_height(ctx.theme, if art_sized(ctx) { log.height() } else { ctx.theme.button_h });
        put(p, Slot::SpLog, log, (kit_button(&theme, &tr("Admiral’s Log"), log.width()), crate::ui::admirals_log::OpenLog::Last));
    }
    let load = footer_rect(Slot::SpLoad);
    let load_theme = at_height(ctx.theme, if art_sized(ctx) { load.height() } else { ctx.theme.button_h });
    put(p, Slot::SpLoad, load, (kit_button(&load_theme, &cap(ctx, "load_game", "Load game"), load.width()), crate::ui::save_menu::OpenSaveButton(crate::ui::save_menu::SaveMode::Load)));
    let back = footer_rect(Slot::SpBack);
    let back_theme = at_height(ctx.theme, if art_sized(ctx) { back.height() } else { ctx.theme.button_h });
    put(p, Slot::SpBack, back, (kit_button(&back_theme, &cap(ctx, "previous_menu", "Previous menu"), back.width()), Act::Goto(Screen::Main)));
}

fn map_caption(ctx: &Ctx, r: Rect) -> impl Bundle {
    let caption = match ctx.data.maps.get(ctx.draft.map) {
        Some(map) if art_sized(ctx) => trf("{0}\n{1} players", &[&map.title(), &map.slots()]),
        Some(map) => trf("Map: {0}  ({1} players)", &[&map.title(), &map.slots()]),
        None => tr("No maps found."),
    };
    let caption = match view::barred_side(ctx) {
        Some(why) => format!("{caption}\n{why}"),
        None => caption,
    };
    (
        CaptionBox::Plain, Pickable::IGNORE,
        Node {
            width: Val::Px(r.width()), height: Val::Px(r.height()),
            justify_content: JustifyContent::Center, align_items: AlignItems::Center,
            overflow: Overflow::clip(), ..default()
        },
        children![kit_text(ctx.theme, caption, ctx.theme.text_size, ctx.theme.text)],
    )
}

fn setup(p: &mut Box_, ctx: &Ctx, b: Vec2) {
    setup_frames(p, ctx, b);
    let t = ctx.theme;
    let draft = ctx.draft;
    let races = race_ids(ctx);
    let race_labels: Vec<String> = std::iter::once(tr("Random")).chain(races.iter().map(|r| ctx.data.race_label(r, ctx.strings))).collect();
    let race_refs: Vec<&str> = race_labels.iter().map(String::as_str).collect();
    let control_choices = SeatControl::choices(draft.observing);
    let controls: Vec<String> = control_choices.iter().map(|c| c.label(ctx.strings)).collect();
    let control_refs: Vec<&str> = controls.iter().map(String::as_str).collect();
    let teams: Vec<String> = (0..draft.seats.len().max(1)).map(|i| cap(ctx, &format!("team_{}", i + 1), &trf("Team {0}", &[&(i + 1)]))).collect();
    let team_refs: Vec<&str> = teams.iter().map(String::as_str).collect();
    let colours = draft.effective_colours(ctx.data);
    let starts = ctx.data.maps.get(draft.map).map(|m| m.playable_starts()).unwrap_or_default();

    let title = position(ctx, b, Slot::SetupTitle);
    let title_size = (t.title_size * 1.15).min(title.height() * 0.86);
    if ctx.fleet_ops() {
        put(p, Slot::SetupTitle, title, (kit_text(t, t.caps(&cap(ctx, "game_setup", "Game setup"), t.caps_titles), title_size, t.title), crate::frontend::shell_art::ShellFallbackFrame));
        for (slot, text) in [(Slot::HeadControl, tr("Player")), (Slot::HeadSide, tr("Side")), (Slot::HeadTeam, tr("Team"))] {
            let r = position(ctx, b, slot);
            put(p, slot, r, (
                crate::frontend::shell_art::ShellFallbackFrame,
                crate::frontend::shell_art::SetupHeading,
                CaptionBox::Plain,
                Node {
                    width: Val::Px(r.width()), height: Val::Px(r.height()),
                    align_items: AlignItems::Center, ..default()
                },
                children![kit_text(t, text, t.micro_size, t.text)],
            ));
        }
    } else {
        put(p, Slot::SetupTitle, title, kit_text(t, t.caps(&cap(ctx, "game_setup", "Game setup"), t.caps_titles), title_size, t.title));
        for (slot, text) in [(Slot::HeadControl, tr("Player")), (Slot::HeadSide, tr("Side")), (Slot::HeadTeam, tr("Team"))] {
            put(p, slot, position(ctx, b, slot), label(t, &text));
        }
    }
    for (i, seat) in draft.seats.iter().enumerate().take(layout::TABLE_ROWS) {
        let at = |slot: Slot| position(ctx, b, slot);
        let field = at(Slot::SeatControl(i));
        let field_theme = at_height(t, if art_sized(ctx) { field.height() } else { t.button_h });
        if let Some(start) = starts.get(i) {
            let chip = if art_sized(ctx) { at(Slot::SeatColour(i)) } else { layout::placed_rect(Slot::SeatColour(i), b) };
            let colour = colours.owner_colour(PlayerId(start.slot)).unwrap_or(t.text_dim);
            put(p, Slot::SeatColour(i), chip, (
                Node { width: Val::Px(chip.width()), height: Val::Px(chip.height()), border: UiRect::all(Val::Px(1.0)), ..default() },
                BackgroundColor(colour), BorderColor::all(t.accent2),
            ));
        }
        let control = control_choices.iter().position(|c| *c == seat.control).unwrap_or(0);
        let r = at(Slot::SeatControl(i));
        put(p, Slot::SeatControl(i), r, (dropdown(&field_theme, &control_refs, control, r.width()), SeatDrop { row: i, col: Col::Control }));
        let r = at(Slot::SeatSide(i));
        let field = if let Some(race) = draft.assault_lock(ctx.data, i).and_then(|lock| lock.race.as_deref()) {
            let caption = ctx.data.race_label(race, ctx.strings);
            dropdown(&field_theme, &[&caption], 0, r.width())
        } else {
            let side = races.iter().position(|id| id.eq_ignore_ascii_case(&seat.race)).map_or(0, |i| i + 1);
            dropdown(&field_theme, &race_refs, side, r.width())
        };
        put(p, Slot::SeatSide(i), r, (field, SeatDrop { row: i, col: Col::Race }));
        let r = at(Slot::SeatTeam(i));
        if seat.control == SeatControl::Human || draft.observer_row() == Some(i) {
            let mut choices = team_refs.clone();
            let observer = tr("Observer");
            choices.push(observer.as_str());
            let selected = if draft.observing { choices.len() - 1 } else { usize::from(seat.team) };
            put(p, Slot::SeatTeam(i), r, (dropdown(&field_theme, &choices, selected, r.width()), SeatDrop { row: i, col: Col::Team }));
        } else {
            put(p, Slot::SeatTeam(i), r, (dropdown(&field_theme, &team_refs, usize::from(seat.team), r.width()), SeatDrop { row: i, col: Col::Team }));
        }
    }
    let random = if art_sized(ctx) { position(ctx, b, Slot::RandomColour) } else { layout::setup_region(Slot::RandomColour, draft.seats.len()).px(b) };
    let random_label = cap(ctx, "random_color", "Random Color");
    let mut compact = at_height(t, if art_sized(ctx) { random.height() } else { t.button_h });
    compact.text_size = compact.micro_size;
    compact.caps_buttons = false;
    if draft.colour_enabled() {
        put(p, Slot::RandomColour, random, (CaptionBox::Plain, kit_button(&compact, &random_label, random.width()), Act::RandomTeamColour));
    } else {
        put(p, Slot::RandomColour, random, (CaptionBox::Plain, disabled_button(&compact, &random_label, random.width())));
    }
    let selected = draft.active_swatch(ctx.data);
    for (i, colour) in ctx.data.colours.swatches().into_iter().enumerate() {
        let r = if art_sized(ctx) { position(ctx, b, Slot::Palette(i)) } else { layout::setup_rect(Slot::Palette(i), b, draft.seats.len()) };
        let edge = if selected == Some(i) { t.accent } else { t.accent2 };
        let mut chip = p.spawn((
            Name::new(trf("Player colour {0}", &[&(i + 1)])),
            Placed(Slot::Palette(i)),
            Node { position_type: PositionType::Absolute, left: Val::Px(r.min.x), top: Val::Px(r.min.y), width: Val::Px(r.width()), height: Val::Px(r.height()), border: UiRect::all(Val::Px(1.0)), ..default() },
            BorderColor::all(edge),
            children![(Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(colour), Pickable::IGNORE)],
        ));
        if draft.colour_enabled() { chip.insert((UiButton, WidgetState::Normal, Act::PickTeamColour(i))); }
    }

    // The map window: its labels above the preview, the preview, the settings beside it.
    let map = ctx.data.maps.get(draft.map);
    let info = position(ctx, b, Slot::MapInfo);
    put(p, Slot::MapInfo, info, map_caption(ctx, info));
    map_preview(p, ctx, b, true);
    if map.is_some() {
        compact_button(p, ctx, b, Slot::SelectMap, &cap(ctx, "select_map", "Select map"), Act::PickMap);
    } else {
        off_button(p, ctx, b, Slot::SelectMap, &cap(ctx, "select_map", "Select map"));
    }
    let visibility = if draft.preview_visible { "Minimap Shown" } else { "Minimap Hidden" };
    if map.is_some() {
        compact_button(p, ctx, b, Slot::PreviewVisibility, &tr(visibility), Act::TogglePreview);
        compact_button(p, ctx, b, Slot::StartMarkers, &tr(draft.start_markers.label()), Act::CycleStartMarkers);
    } else {
        off_button(p, ctx, b, Slot::PreviewVisibility, &tr(visibility));
        off_button(p, ctx, b, Slot::StartMarkers, &tr(draft.start_markers.label()));
    }
    if let Some(rows) = crate::frontend::a1_start::rows(&ctx.data.content, &draft.options, ctx.strings) {
        for row in rows {
            let slot = Slot::ArmadaOneStart(row.field);
            if row.enabled {
                compact_button(p, ctx, b, slot, &row.caption, Act::ArmadaOneStart(row.field));
            } else {
                off_button(p, ctx, b, slot, &row.caption);
            }
        }
        let tech = crate::frontend::tech_level::armada_one_choice(draft.options.tech_level, ctx.strings);
        compact_button(p, ctx, b, Slot::ArmadaOneTech, &tech, Act::CycleTechLevel);
    } else {
        let (key, fallback) = match draft.options.starting_resources {
            StartingResources::Normal => ("sr_normal", "Resources: Normal"),
            StartingResources::Lots => ("sr_lots", "Resources: Lots"),
        };
        compact_button(p, ctx, b, Slot::Resources, &cap(ctx, key, fallback), Act::CycleResources);
    }
    compact_button(p, ctx, b, Slot::DefaultSettings, &tr("Default Settings"), Act::DefaultOptions);
    compact_button(p, ctx, b, Slot::SaveSettings, &tr("Save Settings"), Act::SaveSetup);
    compact_button(p, ctx, b, Slot::LoadSettings, &tr("Load Settings"), Act::LoadSetup);
    let placement = if draft.random_placement { "Random Placement" } else { "Fixed Placement" };
    if map.is_some() {
        compact_button(p, ctx, b, Slot::Fog, &tr(draft.fog.label()), Act::CycleFog);
        compact_button(p, ctx, b, Slot::RandomPlacement, &tr(placement), Act::ToggleRandomPlacement);
    } else {
        off_button(p, ctx, b, Slot::Fog, &tr(draft.fog.label()));
        off_button(p, ctx, b, Slot::RandomPlacement, &tr(placement));
    }
    act_button(p, ctx, b, Slot::Advanced, &tr("Advanced"), Act::Goto(Screen::Advanced));

    if ctx.armada_ii() {
        let r = position(ctx, b, Slot::SetupLoad);
        let theme = at_height(t, r.height());
        put(p, Slot::SetupLoad, r, (
            CaptionBox::Plain, kit_button(&theme, &cap(ctx, "load_game", "Load game"), r.width()),
            crate::ui::save_menu::OpenSaveButton(crate::ui::save_menu::SaveMode::Load),
        ));
    }
    act_button(p, ctx, b, Slot::SetupBack, &cap(ctx, "previous_menu", "Previous menu"), Act::Goto(Screen::Main));
    if draft.to_setup(ctx.data).is_some() {
        act_button(p, ctx, b, Slot::Launch, &cap(ctx, "launch", "Launch"), Act::Launch);
    } else {
        off_button(p, ctx, b, Slot::Launch, &cap(ctx, "launch", "Launch"));
    }
}

fn advanced(p: &mut Box_, ctx: &Ctx, b: Vec2) {
    // Static setup context behind the modal. It has no actions or focusable
    // dropdowns, so pointer and keyboard input cannot reach setup controls.
    setup_frames(p, ctx, b);
    let t = ctx.theme;
    map_preview(p, ctx, b, false);
    let k = b / layout::DESIGN;
    let scaled = |x: f32, y: f32, w: f32, h: f32| Rect::new(x * k.x, y * k.y, (x + w) * k.x, (y + h) * k.y);
    if !art_sized(ctx) {
        static_label(p, scaled(27.0, 8.0, 430.0, 40.0), t, tr("Game setup"));
        static_label(p, scaled(42.0, 75.0, 390.0, 35.0), t, tr("Players"));
    }
    let info = position(ctx, b, Slot::MapInfo);
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(info.min.x), top: Val::Px(info.min.y),
            ..default()
        },
        children![map_caption(ctx, info)],
    ));
    let adv_panel = if ctx.fleet_ops() {
        layout::FO_ADVANCED_PANEL
    } else if ctx.armada_i() {
        layout::A1_ADVANCED_PANEL
    } else {
        layout::ADVANCED_PANEL
    };
    frame(p, adv_panel.px(b), t.panel, t.accent)
        .insert(crate::frontend::shell_art::AdvancedBackdrop(t.panel));
    if !art_sized(ctx) {
        frame(p, scaled(168.0, 177.0, 225.0, 232.0), t.panel.with_alpha(0.55), t.accent2);
        frame(p, scaled(407.0, 177.0, 225.0, 232.0), t.panel.with_alpha(0.55), t.accent2);
        static_label(p, scaled(177.0, 162.0, 205.0, 31.0), t, tr("Match settings"));
        static_label(p, scaled(415.0, 162.0, 205.0, 31.0), t, tr("Game speed"));
    } else if ctx.fleet_ops() {
        // Fallback inner blue-bordered panes when AdvoptBG.png is not mounted.
        frame(p, scaled(118.0, 108.0, 250.0, 376.0), Color::srgba_u8(0, 0, 0, 210), t.accent2)
            .insert(crate::frontend::shell_art::ShellFallbackFrame);
        frame(p, scaled(408.0, 108.0, 260.0, 376.0), Color::srgba_u8(0, 0, 0, 210), t.accent2)
            .insert(crate::frontend::shell_art::ShellFallbackFrame);
    }
    let title = position(ctx, b, Slot::AdvancedTitle);
    if ctx.fleet_ops() {
        put(p, Slot::AdvancedTitle, title, (kit_text(t, t.caps(&tr("Advanced"), t.caps_titles), t.title_size, t.title), crate::frontend::shell_art::ShellFallbackFrame));
    } else {
        put(p, Slot::AdvancedTitle, title, kit_text(t, t.caps(&tr("Advanced"), t.caps_titles), t.title_size, t.title));
    }
    if let Some(rows) = crate::frontend::a1_start::rows(&ctx.data.content, &ctx.draft.options, ctx.strings) {
        for row in rows {
            let slot = Slot::AdvancedArmadaOneStart(row.field);
            if row.enabled {
                act_button(p, ctx, b, slot, &row.caption, Act::ArmadaOneStart(row.field));
            } else {
                off_button(p, ctx, b, slot, &row.caption);
            }
        }
    } else {
        let (key, fallback) = match ctx.draft.options.starting_resources {
            StartingResources::Normal => ("sr_normal", "Resources: Normal"),
            StartingResources::Lots => ("sr_lots", "Resources: Lots"),
        };
        act_button(p, ctx, b, Slot::AdvancedResources, &cap(ctx, key, fallback), Act::CycleResources);
    }
    if !ctx.armada_i() && ctx.data.show_officer_limit {
        match super::super::view::officer_caption(ctx) {
            Some(caption) => act_button(p, ctx, b, Slot::AdvancedOfficers, &caption, Act::CycleOfficerLimit),
            None => off_button(p, ctx, b, Slot::AdvancedOfficers, &tr("Officer limit unavailable")),
        }
    }
    let profile = ctx.data.content.profile();
    if crate::frontend::tech_level::count(profile) > 1 {
        let caption = crate::frontend::tech_level::caption(
            profile,
            ctx.draft.options.tech_level,
            ctx.strings,
        );
        act_button(
            p,
            ctx,
            b,
            Slot::AdvancedTechLevel,
            &caption,
            Act::CycleTechLevel,
        );
    }
    act_button(p, ctx, b, Slot::AdvancedSpeed, &trf("Game speed: {0}", &[&ctx.draft.speed.label()]), Act::CycleMatchSpeed);
    let r = position(ctx, b, Slot::AdvancedBuildTime);
    if let Some(control) = crate::frontend::build_time::control(
        t, r.size(), profile, ctx.draft.options.build_time_percent, true, Act::SetBuildTime,
    ) {
        put(p, Slot::AdvancedBuildTime, r, control);
    }
    for slider in sta_content::setup_sliders::Slider::ALL {
        let r = position(ctx, b, Slot::AdvancedSlider(slider));
        if let Some(control) = crate::frontend::build_time::slider_control(
            t, r.size(), profile, slider, ctx.draft.options.slider_percent(slider), true, Act::SetSlider,
        ) {
            put(p, Slot::AdvancedSlider(slider), r, control);
        }
    }
    if let Some(caption) = super::super::view::directors_caption(ctx) {
        act_button(p, ctx, b, Slot::AdvancedDirectorsCut, &caption, Act::ToggleDirectorsCut);
    }
    // The same slot: Director's Cut and warp belong to different profiles and never show together.
    if let Some(caption) = super::super::view::warp_caption(ctx) {
        act_button(p, ctx, b, Slot::AdvancedDirectorsCut, &caption, Act::ToggleWarp);
    }
    if let Some(caption) = super::super::view::map_depth_caption(ctx) {
        act_button(p, ctx, b, Slot::AdvancedMapDepth, &caption, Act::CycleMapDepth);
    }
    act_button(p, ctx, b, Slot::AdvancedDefault, &tr("Default"), Act::DefaultOptions);
    act_button(p, ctx, b, Slot::AdvancedClose, &tr("OK"), Act::CloseAdvanced(true));
    act_button(p, ctx, b, Slot::AdvancedCancel, &tr("Cancel"), Act::CloseAdvanced(false));
}

/// The picked map's start positions as fractions of the preview frame.
pub fn preview_dots(ctx: &Ctx) -> Vec<(f32, f32)> {
    let Some(m) = ctx.data.maps.get(ctx.draft.map) else { return Vec::new() };
    let f = |v: sta_content::Fixed| v.to_f32();
    let (lo, hi) = (&m.def.bounds.0, &m.def.bounds.1);
    m.playable_starts()
        .iter()
        .take(layout::TABLE_ROWS)
        .map(|s| layout::preview_point((f(s.pos.x), f(s.pos.z)), (f(lo.x), f(lo.z)), (f(hi.x), f(hi.z))))
        .collect()
}

fn settings(p: &mut Box_, ctx: &Ctx, b: Vec2, page: Option<OptionsPage>) {
    if ctx.fleet_ops() {
        if let Some(page) = page {
            super::fo_options::page(p, ctx, b, page);
        } else {
            super::fo_options::hub(p, ctx, b);
        }
        return;
    }
    if ctx.armada_i() {
        a1_settings(p, ctx, b, page);
        return;
    }
    let t = ctx.theme;
    let caption = |page: OptionsPage| {
        if ctx.armada_ii() {
            match page {
                OptionsPage::Graphics => cap(ctx, "graphics", "Graphics Settings"),
                OptionsPage::Sound => cap(ctx, "sound", "Sound Settings"),
                OptionsPage::Game => cap(ctx, "game", "Game Settings"),
                OptionsPage::Controls => page.title(),
            }
        } else {
            page.title()
        }
    };
    let title = page.map_or_else(|| cap(ctx, "options", "Options"), caption);
    let title_slot = if ctx.armada_ii() && page.is_some() { Slot::OptionsPageTitle } else { Slot::OptionsTitle };
    let title_rect = position(ctx, b, title_slot);
    let title_size = t.title_size.min(title_rect.height() * 0.86);
    put(p, title_slot, title_rect, kit_text(t, t.caps(&title, t.caps_titles), title_size, t.title));
    let body = position(ctx, b, Slot::OptionsBody);
    let back = if let Some(page) = page {
        if ctx.armada_ii() {
            super::a2_options::page(p, ctx, b, page);
        } else {
            p.spawn((Placed(Slot::OptionsBody), options_node(t, body))).with_children(|p| {
                options_page(p, t, ctx.settings, ctx.controls, ctx.graphics, body.width(), page);
            });
        }
        Screen::Settings
    } else {
        if ctx.armada_ii() {
            // The executable opens Graphics, Sound and Game in this order.
            // Controls is STA64's own key binding page.
            for (i, page) in [OptionsPage::Graphics, OptionsPage::Sound, OptionsPage::Game, OptionsPage::Controls].into_iter().enumerate() {
                act_button(p, ctx, b, Slot::OptionsEntry(i), &caption(page), Act::Goto(Screen::SettingsPage(page)));
            }
            // The stock main menu has no Mod manager button; the entry lives here instead.
            if ctx.stock_look() {
                act_button(p, ctx, b, Slot::OptionsEntry(4), &cap(ctx, "mod_manager", "Mod manager"), Act::PickMod);
            }
        } else {
            p.spawn((Placed(Slot::OptionsBody), Node {
                align_items: AlignItems::Center,
                padding: UiRect::top(Val::Px(body.height() * 0.13)),
                row_gap: Val::Px(t.gap * 2.0),
                ..options_node(t, body)
            })).with_children(|p| {
                for page in OptionsPage::ALL {
                    p.spawn((kit_button(t, &page.title(), body.width() * 0.55), Act::Goto(Screen::SettingsPage(page))));
                }
                if ctx.stock_look() {
                    p.spawn((kit_button(t, &cap(ctx, "mod_manager", "Mod manager"), body.width() * 0.55), Act::PickMod));
                }
            });
        }
        Screen::Main
    };
    act_button(p, ctx, b, Slot::OptionsBack, &cap(ctx, "previous_menu", "Previous menu"), Act::Goto(back));
}

/// Stock Armada I Options hub and subpages on the 4:3 `loadbg.bmp` backdrop (executable, static + arranged).
fn a1_settings(p: &mut Box_, ctx: &Ctx, b: Vec2, page: Option<OptionsPage>) {
    let t = ctx.theme;
    let k = b / layout::DESIGN;
    let r_px = |x: f32, y: f32, w: f32, h: f32| Rect::new(x * k.x, y * k.y, (x + w) * k.x, (y + h) * k.y);
    let title = page.map_or_else(|| cap(ctx, "options", "Options"), |pg| pg.title());
    let title_rect = r_px(20.0, 7.5, 760.0, 25.0);
    let title_size = (title_rect.height() * 0.72).clamp(11.0, t.title_size);
    put(p, Slot::OptionsTitle, title_rect, kit_text(t, t.caps(&title, t.caps_titles), title_size, Color::BLACK));

    let back = if let Some(page) = page {
        let body = r_px(60.0, 74.0, 660.0, 430.0);
        let mut page_theme = t.clone();
        page_theme.caps_buttons = false;
        p.spawn((Placed(Slot::OptionsBody), options_node(&page_theme, body))).with_children(|p| {
            options_page(p, &page_theme, ctx.settings, ctx.controls, ctx.graphics, body.width(), page);
        });
        Screen::Settings
    } else {
        let mut entries: Vec<(String, Act)> = [OptionsPage::Graphics, OptionsPage::Sound, OptionsPage::Game, OptionsPage::Controls]
            .into_iter()
            .map(|pg| (pg.title(), Act::Goto(Screen::SettingsPage(pg))))
            .collect();
        if ctx.stock_look() {
            entries.push((cap(ctx, "mod_manager", "Mod manager"), Act::PickMod));
        }
        for (i, (label, act)) in entries.into_iter().enumerate() {
            let r = r_px(280.0, 140.0 + i as f32 * 52.0, 240.0, 36.0);
            let mut bt = at_height(t, r.height());
            bt.caps_buttons = false;
            bt.text_size = (r.height() * 0.54).clamp(11.0, t.text_size);
            put(p, Slot::OptionsEntry(i), r, (kit_button(&bt, &label, r.width()), crate::frontend::shell_art::ShellButton::Main, act));
        }
        Screen::Main
    };

    let back_rect = r_px(16.0, 555.0, 165.0, 37.5);
    let mut back_theme = at_height(t, back_rect.height());
    back_theme.caps_buttons = false;
    back_theme.text_size = (back_rect.height() * 0.46).clamp(10.0, t.text_size);
    put(p, Slot::OptionsBack, back_rect, (
        kit_button(&back_theme, &cap(ctx, "previous_menu", "Previous menu"), back_rect.width()),
        crate::frontend::shell_art::ShellButton::OptionsBack,
        Act::Goto(back),
    ));
}

const SOUND_SLIDERS: [(&str, SettingKey); 4] = [
    ("Master volume", SettingKey::MasterVolume),
    ("Music", SettingKey::MusicVolume),
    ("Effects", SettingKey::EffectsVolume),
    ("Voices", SettingKey::VoiceVolume),
];

const GAME_SLIDER: (&str, SettingKey) = ("Scroll speed", SettingKey::ScrollSpeed);

fn map_picker(p: &mut Box_, ctx: &Ctx, b: Vec2) {
    if ctx.armada_i() {
        let k = b / layout::DESIGN;
        let title_rect = Rect::new(20.0 * k.x, 7.5 * k.y, 780.0 * k.x, 32.5 * k.y);
        let title_size = (title_rect.height() * 0.72).clamp(11.0, ctx.theme.title_size);
        put(p, Slot::OptionsTitle, title_rect, kit_text(ctx.theme, ctx.theme.caps(&tr("Select Map"), ctx.theme.caps_titles), title_size, Color::BLACK));
    } else {
        let rect = (if ctx.fleet_ops() { layout::FO_MAP_PANEL } else { layout::A2_MAP_PANEL }).px(b);
        frame(p, rect, ctx.theme.panel, ctx.theme.accent2).insert(crate::frontend::shell_art::ShellFallbackFrame);
    }
    let r = position(ctx, b, Slot::MapPickerList);
    let mut theme = ctx.theme.clone();
    theme.list_row_h = (r.height() / 10.0).max(theme.small_size + 4.0);
    let (titles, picked) = view::map_choices(ctx);
    let rows: Vec<_> = titles.iter().map(String::as_str).collect();
    let list = view::bounded_list(&theme, &rows, picked, ctx.scroll.offset, MapList, Val::Px(r.height()), true);
    put(p, Slot::MapPickerList, r, list);
    if picked.is_some() {
        act_button(p, ctx, b, Slot::MapPickerAccept, &tr("Select map"), Act::TakeMap);
    } else {
        off_button(p, ctx, b, Slot::MapPickerAccept, &tr("Select map"));
    }
    act_button(p, ctx, b, Slot::MapPickerCancel, &tr("Cancel"), Act::Goto(Screen::Setup));
}

fn options_node(theme: &crate::ui::theme::Theme, body: Rect) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(body.min.x), top: Val::Px(body.min.y),
        width: Val::Px(body.width()), height: Val::Px(body.height()),
        flex_direction: FlexDirection::Column, row_gap: Val::Px(theme.gap),
        ..default()
    }
}

/// The settings controls are shared with the tabbed panel in the in-game menu.
fn options_page(
    p: &mut Box_,
    t: &crate::ui::theme::Theme,
    s: &crate::frontend::screens::Settings,
    controls: &super::controls::ControlsDraft,
    info: Option<&super::GraphicsInfo>,
    width: f32,
    page: OptionsPage,
) {
    let mut slider = |name: &str, key: SettingKey| {
        p.spawn(Node { column_gap: Val::Px(t.gap), align_items: AlignItems::Center, ..default() }).with_children(|r| {
            r.spawn((Node { width: Val::Px(width * 0.35), ..default() }, children![label(t, &tr(name))]));
            r.spawn((slider_focusable(t, width * 0.5, 0.0, 100.0, s.number(key).unwrap_or(0.0), 5.0), SettingSlider(key)));
        });
    };
    match page {
        OptionsPage::Sound => {
            for (name, key) in SOUND_SLIDERS {
                slider(name, key);
            }
        }
        OptionsPage::Game => slider(GAME_SLIDER.0, GAME_SLIDER.1),
        OptionsPage::Graphics => super::graphics::body(p, t, s, &info.cloned().unwrap_or_default(), width),
        OptionsPage::Controls => super::controls::body(p, t, controls, width),
    }
}

/// The tabbed options panel used in the in-game menu.
#[allow(clippy::too_many_arguments)]
pub fn options_body(p: &mut Box_, t: &crate::ui::theme::Theme, settings: &crate::frontend::screens::Settings, controls: &super::controls::ControlsDraft, tab: usize, info: Option<&super::GraphicsInfo>, body: Rect, mark: impl Bundle) {
    let titles = OptionsPage::ALL.map(OptionsPage::title);
    let refs = titles.each_ref().map(String::as_str);
    p.spawn((mark, options_node(t, body))).with_children(|p| {
        let tab = tab.min(refs.len() - 1);
        let bar = p.spawn(tab_bar(t, &refs, tab)).id();
        for (index, page) in OptionsPage::ALL.into_iter().enumerate() {
            p.spawn(tab_panel(bar, index)).insert(Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(t.gap),
                display: if index == tab { Display::Flex } else { Display::None },
                ..default()
            }).with_children(|p| {
                options_page(p, t, settings, controls, info, body.width(), page);
            });
        }
    });
}
