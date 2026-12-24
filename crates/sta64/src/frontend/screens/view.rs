//! The screens' layouts, built from the UI-03 kit. Each screen is one LCARS
//! panel over the menu backdrop; the controls carry an [`Act`] (what a click
//! does) or a marker the systems in `mod.rs` read.

use bevy::ecs::hierarchy::ChildSpawner;
use bevy::ecs::spawn::SpawnWith;
use bevy::prelude::*;
use bevy::ui::UiTargetCamera;
use sta_content::StartingResources;

use super::data::{ActiveMod, Browse, ScreenData, SeatControl, SelectedMod, SettingKey, SetupDraft, Settings};
#[cfg(not(target_os = "android"))]
use super::data::WindowSize;
use super::{Col, ListScroll, Screen};
use crate::app::AppState;
use crate::frontend::shell_art::ShellButton;
use crate::ui::i18n::{tr, trf};
use crate::ui::theme::{Theme, UiButton, WidgetState, button, disabled_button, dropdown, kit_panel, label, list, slider, toggle};

/// A screen's root node: everything of the screen hangs under it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRoot(pub Screen);

/// What a click on a button does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Goto(Screen),
    /// Open the map editor's installed-map picker.
    PickEditorMap,
    /// Open the selected editor map through `EditorPlugin`.
    OpenEditorMap,
    CreateEditorMap,
    /// Open map select with the draft's map picked.
    PickMap,
    /// Open mod select with the chosen mod picked.
    PickMod,
    /// Map select's Select Map: take the picked map into the draft.
    TakeMap,
    /// Launch the selected mod.
    UseMod,
    ToggleModNoIntro,
    ToggleModNoAi,
    CreateModShortcut,
    VisitModWebsite,
    Cycle(usize, Col),
    CycleResources,
    ArmadaOneStart(crate::frontend::a1_start::Field),
    CycleTechLevel,
    CycleFog,
    ToggleRandomPlacement,
    TogglePreview,
    CycleStartMarkers,
    SaveSetup,
    LoadSetup,
    CycleOfficerLimit,
    ToggleDirectorsCut,
    /// The match option "warp allowed" (#1102, #1402): shown only where the content offers it.
    ToggleWarp,
    /// The match's map depth (Armada II family): skinny, normal, deep; shown only where the setup offers it.
    CycleMapDepth,
    CycleMatchSpeed,
    SetBuildTime(u16),
    /// One of the game setup's cost and computer-player sliders (Armada II family), to a percent.
    SetSlider(sta_content::setup_sliders::Slider, u16),
    PickTeamColour(usize),
    RandomTeamColour,
    CloseAdvanced(bool),
    DefaultOptions,
    Launch,
    Exit,
}

/// The slider of a setting.
#[derive(Component, Debug, Clone, Copy)]
pub struct SettingSlider(pub SettingKey);

/// The toggle of a setting.
#[derive(Component, Debug, Clone, Copy)]
pub struct SettingToggle(pub SettingKey);

/// The Graphics tab's windowed size dropdown.
#[derive(Component, Debug, Clone, Copy)]
pub struct WindowSizeSelect;

/// The Graphics tab's multisampling choice.
#[derive(Component, Debug, Clone, Copy)]
pub struct MsaaSelect;

/// The Graphics tab's 3D render scale choice (#1141).
#[derive(Component, Debug, Clone, Copy)]
pub struct RenderScaleSelect;

/// The Graphics tab's stock HUD layout choice (centred or stretched).
#[derive(Component, Debug, Clone, Copy)]
pub struct HudFitSelect;

/// Windowed mode is the inverse of the stored fullscreen preference.
#[derive(Component, Debug, Clone, Copy)]
pub struct WindowedMode;

/// Map select's list.
#[derive(Component, Debug, Clone, Copy)]
pub struct MapList;

/// Mod select's list.
#[derive(Component, Debug, Clone, Copy)]
pub struct ModList;

/// The map editor picker's list.
#[derive(Component, Debug, Clone, Copy)]
pub struct EditorMapList;

/// The scrolling box a long list sits in: it is as tall as the list up to a
/// share of the window, and the rest scrolls. Carries what the list shows so
/// the scroll systems can keep the picked row in view.
#[derive(Component, Debug, Clone, Copy)]
pub struct ScrollBox {
    pub selected: Option<usize>,
    pub count: usize,
    pub row_h: f32,
}

/// The share of the window height (percent) a list's box may take; the title
/// bar, the buttons and the details beside it fit in the rest.
pub const LIST_MAX_VH: f32 = 55.0;

/// A [`list`] in a [`ScrollBox`] that scrolls to `scroll`.
fn scroll_list(theme: &Theme, rows: &[&str], picked: Option<usize>, scroll: f32, marker: impl Component) -> impl Bundle {
    bounded_list(theme, rows, picked, scroll, marker, Val::Vh(LIST_MAX_VH), false)
}

pub(super) fn bounded_list(theme: &Theme, rows: &[&str], picked: Option<usize>, scroll: f32, marker: impl Component, limit: Val, fill: bool) -> impl Bundle {
    (
        ScrollBox { selected: picked, count: rows.len(), row_h: theme.list_row_h },
        Node {
            flex_direction: FlexDirection::Column,
            width: if fill { Val::Percent(100.0) } else { Val::Auto },
            height: if fill { limit } else { Val::Auto },
            max_height: limit,
            overflow: Overflow::scroll_y(),
            ..default()
        },
        ScrollPosition(Vec2::new(0.0, scroll)),
        children![(list(theme, rows, picked), marker)],
    )
}

impl Ctx<'_> {
    /// The look of a stock profile: their themes ([`UiProfile::theme`](crate::ui::profile::UiProfile::theme))
    /// set no capitals; LCARS and Armada I keep them.
    pub(super) fn stock_look(&self) -> bool {
        !self.theme.caps_buttons
    }

    pub(super) fn armada_i(&self) -> bool {
        self.data.content.profile() == sta_content::Profile::Sta1Classic
    }

    pub(super) fn armada_ii(&self) -> bool {
        self.data.content.profile() == sta_content::Profile::Sta2Classic
    }

    pub(super) fn fleet_ops(&self) -> bool {
        self.stock_look()
            && matches!(
                self.data.content.profile(),
                sta_content::Profile::Fo3 | sta_content::Profile::FleetOps4 | sta_content::Profile::Fo4
            )
    }
}

/// What a screen is drawn from.
pub struct Ctx<'a> {
    pub theme: &'a Theme,
    pub data: &'a ScreenData,
    pub strings: Option<&'a crate::ui::i18n::Strings>,
    pub draft: &'a SetupDraft,
    pub browse: &'a Browse,
    pub settings: &'a Settings,
    pub controls: &'a super::stock::controls::ControlsDraft,
    pub selected: &'a SelectedMod,
    pub active_mod: &'a ActiveMod,
    pub scroll: &'a ListScroll,
    pub layout: super::stock::ScreenLayout,
    /// The box the stock screens are laid out in, logical px.
    pub stock_box: Vec2,
    pub graphics: Option<&'a super::stock::GraphicsInfo>,
    /// The installed campaigns (UI-25), for Single Player's cards.
    pub campaigns: Option<&'a crate::frontend::campaign::Campaigns>,
    pub editor_maps: &'a [String],
    pub editor_map_selected: usize,
    pub admirals_log: bool,
}

/// Spawn `screen`; `camera` is the UI camera when the host has one of its own.
pub fn spawn(commands: &mut Commands, screen: Screen, ctx: &Ctx, camera: Option<Entity>) {
    if ctx.layout == super::stock::ScreenLayout::Stock
        && (super::stock::covers(screen) || (screen == Screen::MapSelect && (ctx.armada_ii() || ctx.fleet_ops()) && !ctx.browse.lobby_maps))
    {
        return super::stock::spawn(commands, screen, ctx, camera);
    }
    match screen {
        Screen::Main => frame(commands, ctx, screen, camera, &tr("Star Trek Armada"), 520.0, main_menu(ctx)),
        Screen::SinglePlayer => frame(commands, ctx, screen, camera, &tr("Single player"), 620.0, single_player(ctx)),
        Screen::Setup => frame(commands, ctx, screen, camera, &tr("Instant action"), 960.0, setup(ctx)),
        Screen::Advanced => frame(commands, ctx, screen, camera, &tr("Advanced"), 760.0, advanced(ctx)),
        Screen::MapSelect => frame(commands, ctx, screen, camera, &tr("Select map"), 760.0, map_select(ctx)),
        Screen::MapEditorPicker => frame(commands, ctx, screen, camera, &tr("Map editor"), 760.0, editor_map_select(ctx)),
        Screen::Settings => frame(commands, ctx, screen, camera, &tr("Options"), 760.0, settings(ctx)),
        Screen::SettingsPage(_) => super::stock::spawn(commands, screen, ctx, camera),
        Screen::ModSelect => super::mod_manager::spawn(commands, ctx, camera),
        // Drawn by `frontend::campaign` (UI-25) and `frontend::lobby` (UI-11), which have their own systems.
        Screen::Missions | Screen::Briefing | Screen::Debrief | Screen::Multiplayer | Screen::HostGame | Screen::JoinGame | Screen::Lobby => {}
    }
}

fn frame(commands: &mut Commands, ctx: &Ctx, screen: Screen, camera: Option<Entity>, title: &str, width: f32, content: impl Bundle) {
    let mut root = commands.spawn((
        ScreenRoot(screen),
        DespawnOnExit(AppState::FrontEnd),
        // Clear: the menu scene (UI-06) shows through.
        Node { width: Val::Percent(100.0), height: Val::Percent(100.0), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() },
        children![(Node { width: Val::Px(width), flex_direction: FlexDirection::Column, ..default() }, children![kit_panel(ctx.theme, title, content)])],
    ));
    if let Some(c) = camera {
        root.insert(UiTargetCamera(c));
    }
}

fn column(gap: f32) -> Node {
    Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(gap), ..default() }
}

fn row(gap: f32) -> Node {
    Node { column_gap: Val::Px(gap), align_items: AlignItems::Center, ..default() }
}

/// A label in a fixed-width cell.
fn cell(theme: &Theme, w: f32, s: &str) -> impl Bundle {
    (Node { width: Val::Px(w), ..default() }, children![label(theme, s)])
}

/// A column of content: `fill` puts the rows in.
fn content(theme: &Theme, fill: impl FnOnce(&mut ChildSpawner) + Send + Sync + 'static) -> impl Bundle {
    (column(theme.gap), Children::spawn(SpawnWith(fill)))
}

fn main_menu(ctx: &Ctx) -> impl Bundle {
    let t = ctx.theme.clone();
    let w = 440.0;
    content(ctx.theme, move |p| {
        p.spawn((button(&t, &tr("Single player"), w), Act::Goto(Screen::SinglePlayer)));
        p.spawn((button(&t, &tr("Instant action"), w), Act::Goto(Screen::Setup)));
        p.spawn((button(&t, &tr("Multiplayer"), w), Act::Goto(Screen::Multiplayer)));
        p.spawn((button(&t, &tr("Map editor"), w), Act::PickEditorMap));
        p.spawn((button(&t, &tr("Mods"), w), Act::PickMod));
        p.spawn((button(&t, &tr("Options"), w), Act::Goto(Screen::Settings)));
        p.spawn((button(&t, &tr("Exit"), w), Act::Exit));
    })
}

fn single_player(ctx: &Ctx) -> impl Bundle {
    let has_log = ctx.admirals_log;
    let t = ctx.theme.clone();
    let cards: Vec<Option<(String, bool)>> = (0..4).map(|i| crate::frontend::campaign::card(ctx.campaigns, i)).collect();
    let w = 520.0;
    content(ctx.theme, move |p| {
        // The cards stand where Refit's `single_player.rs` has them; with the installed
        // campaigns (UI-25) each opens its mission list, else they stay off.
        for (i, name) in ["Tutorials", "Federation campaign", "Klingon campaign", "Borg campaign"].into_iter().enumerate() {
            match cards[i].clone() {
                Some((text, true)) => {
                    p.spawn((button(&t, &text, w), crate::frontend::campaign::CampaignAct::Card(i)));
                }
                Some((text, false)) => {
                    p.spawn(disabled_button(&t, &text, w));
                }
                None => {
                    p.spawn(disabled_button(&t, &tr(name), w));
                }
            }
        }
        if has_log {
            p.spawn((button(&t, &tr("Admiral’s Log"), w), crate::ui::admirals_log::OpenLog::Last));
        }
        p.spawn((button(&t, &tr("Load game"), w), crate::ui::save_menu::OpenSaveButton(crate::ui::save_menu::SaveMode::Load)));
        p.spawn((button(&t, &tr("Previous menu"), w), Act::Goto(Screen::Main)));
    })
}

/// Why the launch is refused when a chosen side may not play the map's game type.
pub(super) fn barred_side(ctx: &Ctx) -> Option<String> {
    let race = ctx.draft.barred_race(ctx.data)?;
    Some(trf("{0} cannot be played on this type of map.", &[&ctx.data.race_label(race, ctx.strings)]))
}

fn setup(ctx: &Ctx) -> impl Bundle {
    let t = ctx.theme.clone();
    let draft = ctx.draft.clone();
    let map = ctx.data.maps.get(draft.map).map(|m| (m.title().to_owned(), m.slots()));
    let can_launch = draft.to_setup(ctx.data).is_some();
    let barred = barred_side(ctx);
    let load_game = ctx.armada_ii();
    let race_labels: Vec<_> = draft.seats.iter().map(|seat| if seat.race == super::data::RANDOM_SIDE { tr("Random") } else { ctx.data.race_label(&seat.race, ctx.strings) }).collect();
    let control_choices = SeatControl::choices(draft.observing);
    let control_labels: Vec<String> = control_choices.iter().map(|control| control.label(ctx.strings)).collect();
    let palette = draft.effective_colours(ctx.data);
    let row_colours: Vec<_> = ctx.data.maps.get(draft.map).into_iter().flat_map(|map| map.playable_starts())
        .map(|start| palette.owner_colour(sta_sim::PlayerId(start.slot)).unwrap_or(t.text_off)).collect();
    let swatches = ctx.data.colours.swatches();
    let current_colour = draft.active_swatch(ctx.data);
    let starts = crate::frontend::a1_start::rows(&ctx.data.content, &draft.options, ctx.strings);
    let tech = starts.as_ref().map(|_| super::super::tech_level::caption(
        ctx.data.content.profile(), draft.options.tech_level, ctx.strings));
    let (resource_key, resource_fallback) = match draft.options.starting_resources {
        StartingResources::Normal => ("sr_normal", "Resources: Normal"),
        StartingResources::Lots => ("sr_lots", "Resources: Lots"),
    };
    let resources = ctx.strings.and_then(|strings| strings.native_label(resource_key))
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| tr(resource_fallback));
    content(ctx.theme, move |p| {
        let control_refs: Vec<&str> = control_labels.iter().map(String::as_str).collect();
        p.spawn((
            row(t.gap),
            children![cell(&t, 130.0, &tr("Seat")), cell(&t, 200.0, &tr("Control")), cell(&t, 260.0, &tr("Side")), cell(&t, 160.0, &tr("Team"))],
        ));
        for (i, seat) in draft.seats.iter().enumerate() {
            p.spawn((
                row(t.gap),
                children![
                    (Node { width: Val::Px(130.0), column_gap: Val::Px(t.gap), align_items: AlignItems::Center, ..default() },
                        children![
                            (Node { width: Val::Px(15.0), height: Val::Px(15.0), ..default() }, BackgroundColor(row_colours.get(i).copied().unwrap_or(t.text_off))),
                            label(&t, &trf("Player {0}", &[&(i + 1)])),
                        ]),
                    (dropdown(&t, &control_refs, control_choices.iter().position(|control| *control == seat.control).unwrap_or(0), 200.0 - t.gap), super::stock::SeatDrop { row: i, col: Col::Control }),
                    (button(&t, &race_labels[i], 260.0 - t.gap), Act::Cycle(i, Col::Race)),
                    (button(&t, &if draft.observer_row() == Some(i) { tr("Observer") } else { trf("Team {0}", &[&(seat.team + 1)]) }, 160.0 - t.gap), Act::Cycle(i, Col::Team)),
                ],
            ));
        }
        if draft.colour_enabled() && !swatches.is_empty() {
            p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(8.0), row_gap: Val::Px(6.0), align_items: AlignItems::Center, ..default() }).with_children(|r| {
                r.spawn((button(&t, &tr("Random colour"), 200.0), Act::RandomTeamColour));
                for (i, colour) in swatches.iter().copied().enumerate() {
                    r.spawn((
                        Name::new(trf("Player colour {0}", &[&(i + 1)])),
                        UiButton,
                        WidgetState::Normal,
                        Node { width: Val::Px(16.0), height: Val::Px(16.0), border: UiRect::all(Val::Px(2.0)), ..default() },
                        BorderColor::all(if current_colour == Some(i) { t.title } else { t.track }),
                        children![(Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(colour), Pickable::IGNORE)],
                        Act::PickTeamColour(i),
                    ));
                }
            });
        }
        match &map {
            Some((title, slots)) => {
                p.spawn((row(t.gap), children![label(&t, &trf("Map: {0}  ({1} players)", &[&title, &slots])), (button(&t, &tr("Select map"), 220.0), Act::PickMap)]));
            }
            None => {
                p.spawn(label(&t, &tr("No maps found.")));
            }
        }
        if let Some(why) = &barred {
            p.spawn(label(&t, why));
        }
        if let Some(fields) = &starts {
            p.spawn(row(t.gap)).with_children(|r| {
                for field in fields {
                    if field.enabled {
                        r.spawn((button(&t, &field.caption, 200.0 - t.gap), Act::ArmadaOneStart(field.field)));
                    } else {
                        r.spawn(disabled_button(&t, &field.caption, 200.0 - t.gap));
                    }
                }
            });
        }
        p.spawn(row(t.gap)).with_children(|r| {
            if let Some(caption) = &tech {
                r.spawn((button(&t, caption, 280.0), Act::CycleTechLevel));
            } else {
                r.spawn((button(&t, &resources, 280.0), Act::CycleResources));
            }
            r.spawn((button(&t, &tr(draft.fog.label()), 290.0), Act::CycleFog));
            r.spawn((button(&t, &tr(if draft.random_placement { "Random Placement" } else { "Fixed Placement" }), 235.0), Act::ToggleRandomPlacement));
        });
        p.spawn(row(t.gap)).with_children(|r| {
            r.spawn((button(&t, &tr("Default Settings"), 220.0), Act::DefaultOptions));
            r.spawn((button(&t, &tr("Save Settings"), 220.0), Act::SaveSetup));
            r.spawn((button(&t, &tr("Load Settings"), 220.0), Act::LoadSetup));
        });
        p.spawn((button(&t, &tr("Advanced"), 220.0), Act::Goto(Screen::Advanced)));
        p.spawn(row(t.gap)).with_children(|r| {
            if load_game {
                r.spawn((button(&t, &tr("Load game"), 220.0), crate::ui::save_menu::OpenSaveButton(crate::ui::save_menu::SaveMode::Load)));
            }
            if can_launch {
                r.spawn((button(&t, &tr("Launch"), 220.0), Act::Launch));
            } else {
                r.spawn(disabled_button(&t, &tr("Launch"), 220.0));
            }
            r.spawn((button(&t, &tr("Previous menu"), 220.0), Act::Goto(Screen::Main)));
        });
    })
}

pub(super) fn officer_caption(ctx: &Ctx) -> Option<String> {
    let choice = ctx.data.content.rules().officer_limits.get(ctx.draft.options.officer_limit as usize)?;
    let fallback = match choice.key.as_str() {
        "ol_normal" => "Officer Limit: Normal",
        "ol_restricted" => "Officer Limit: Restricted",
        "ol_more" => "Officer Limit: More",
        "ol_max" => "Officer Limit: Max",
        "" => "Officer limit",
        custom => custom,
    };
    let caption = ctx.strings.and_then(|strings| strings.native_label(&choice.key))
        .filter(|label| !label.trim().is_empty()).map_or_else(|| tr(fallback), str::to_owned);
    Some(format!("{caption} ({})", choice.value))
}

fn advanced(ctx: &Ctx) -> impl Bundle {
    let t = ctx.theme.clone();
    let draft = ctx.draft.clone();
    let profile = ctx.data.content.profile();
    let tech = (super::super::tech_level::count(profile) > 1)
        .then(|| super::super::tech_level::caption(profile, draft.options.tech_level, ctx.strings));
    let speed = trf("Game speed: {0}", &[&draft.speed.label()]);
    let resources = match draft.options.starting_resources {
        StartingResources::Normal => ("sr_normal", "Resources: Normal"),
        StartingResources::Lots => ("sr_lots", "Resources: Lots"),
    };
    let resources = ctx.strings.and_then(|s| s.native_label(resources.0))
        .filter(|s| !s.trim().is_empty()).map(str::to_owned).unwrap_or_else(|| tr(resources.1));
    let starts = crate::frontend::a1_start::rows(&ctx.data.content, &draft.options, ctx.strings);
    let show_officer = starts.is_none() && ctx.data.show_officer_limit;
    let officer = officer_caption(ctx);
    let directors = directors_caption(ctx);
    let warp = warp_caption(ctx);
    let map_depth = map_depth_caption(ctx);
    content(ctx.theme, move |p| {
        if let Some(fields) = &starts {
            for pair in fields.chunks(2) {
                p.spawn(row(t.gap)).with_children(|r| {
                    for field in pair {
                        if field.enabled {
                            r.spawn((button(&t, &field.caption, 215.0), Act::ArmadaOneStart(field.field)));
                        } else {
                            r.spawn(disabled_button(&t, &field.caption, 215.0));
                        }
                    }
                });
            }
        } else {
            p.spawn((button(&t, &resources, 360.0), Act::CycleResources));
        }
        if let Some(caption) = &tech {
            p.spawn((button(&t, caption, 360.0), Act::CycleTechLevel));
        }
        if show_officer {
            if let Some(caption) = &officer {
                p.spawn((button(&t, caption, 360.0), Act::CycleOfficerLimit));
            } else {
                p.spawn(disabled_button(&t, &tr("Officer limit unavailable"), 360.0));
            }
        }
        p.spawn((button(&t, &speed, 360.0), Act::CycleMatchSpeed));
        if let Some(control) = crate::frontend::build_time::control(
            &t, Vec2::new(360.0, t.button_h), profile, draft.options.build_time_percent, true, Act::SetBuildTime,
        ) {
            p.spawn(control);
        }
        for slider in sta_content::setup_sliders::Slider::ALL {
            if let Some(control) = crate::frontend::build_time::slider_control(
                &t, Vec2::new(360.0, t.button_h), profile, slider, draft.options.slider_percent(slider), true, Act::SetSlider,
            ) {
                p.spawn(control);
            }
        }
        if let Some(caption) = &directors {
            p.spawn((button(&t, caption, 360.0), Act::ToggleDirectorsCut));
        }
        if let Some(caption) = &warp {
            p.spawn((button(&t, caption, 360.0), Act::ToggleWarp));
        }
        if let Some(caption) = &map_depth {
            p.spawn((button(&t, caption, 360.0), Act::CycleMapDepth));
        }
        p.spawn(row(t.gap)).with_children(|r| {
            r.spawn((button(&t, &tr("OK"), 140.0), Act::CloseAdvanced(true)));
            r.spawn((button(&t, &tr("Cancel"), 140.0), Act::CloseAdvanced(false)));
            r.spawn((button(&t, &tr("Default"), 170.0), Act::DefaultOptions));
        });
    })
}

/// The label keys of the match option "warp allowed" and STA64's own wording for a mount whose label data lacks
/// them. The texts themselves are the install's, read at run time through the keys.
pub(crate) const WARP_ON_KEY: &str = "warp_enabled";
pub(crate) const WARP_OFF_KEY: &str = "warp_disabled";
pub(crate) const WARP_ON_FALLBACK: &str = "Warp: On";
pub(crate) const WARP_OFF_FALLBACK: &str = "Warp: Off";

/// The key and the fallback of the option's caption for the state `on`.
pub(crate) fn warp_label(on: bool) -> (&'static str, &'static str) {
    if on { (WARP_ON_KEY, WARP_ON_FALLBACK) } else { (WARP_OFF_KEY, WARP_OFF_FALLBACK) }
}

/// The original skirmish offers a default-on choice. The hook can hide it.
/// STA64 shares the slot with Director's Cut, which is exclusive to Armada I.
pub(crate) fn warp_caption(ctx: &Ctx) -> Option<String> {
    ctx.data.warp_offered().then(|| {
        let (key, fallback) = warp_label(ctx.draft.options.allow_warp);
        ctx.strings.and_then(|s| s.native_label(key)).filter(|s| !s.trim().is_empty()).map_or_else(|| tr(fallback), str::to_owned)
    })
}

/// The caption of the map depth choice. STA64's own wording (INTERIM): the original offers a slider whose
/// captions are not read from the install here.
pub(crate) fn map_depth_label(depth: sta_content::MapDepth) -> String {
    match depth {
        sta_content::MapDepth::Skinny => tr("Map depth: Skinny"),
        sta_content::MapDepth::Normal => tr("Map depth: Normal"),
        sta_content::MapDepth::Deep => tr("Map depth: Deep"),
    }
}

/// `None` where the setup does not offer the choice.
pub(crate) fn map_depth_caption(ctx: &Ctx) -> Option<String> {
    ctx.data.map_depth_offered().then(|| map_depth_label(ctx.draft.options.map_depth))
}

/// Armada I label.map reverses the state key names: directors_on reads Off.
pub(crate) fn directors_caption(ctx: &Ctx) -> Option<String> {
    (ctx.data.content.profile() == sta_content::Profile::Sta1Classic).then(|| {
        let (key, fallback) = if ctx.draft.options.directors_cut {
            ("directors_off", "Director's Cut: On")
        } else {
            ("directors_on", "Director's Cut: Off")
        };
        ctx.strings.and_then(|s| s.native_label(key))
            .filter(|s| !s.trim().is_empty())
            .map_or_else(|| tr(fallback), str::to_owned)
    })
}

pub(super) fn map_choices(ctx: &Ctx) -> (Vec<String>, Option<usize>) {
    let titles: Vec<String> = ctx.data.maps.iter()
        .filter(|map| !ctx.browse.lobby_maps || crate::game::random_map::seed(&map.def.name).is_none())
        .map(|m| {
            let title = format!("{}  ({} players)", m.title(), m.slots());
            // The hooks filter races by game type but do not run the stock victory rules.
            if !ctx.data.content.profile().has_fo_hook() && let Some(goal) = m.objective_label(ctx.strings) {
                format!("{title}  ·  {goal}")
            } else {
                title
            }
        }).collect();
    let picked = titles.len().checked_sub(1).map(|last| ctx.browse.map.min(last));
    (titles, picked)
}

fn map_select(ctx: &Ctx) -> impl Bundle {
    let t = ctx.theme.clone();
    let (titles, picked) = map_choices(ctx);
    let scroll = ctx.scroll.offset;
    content(ctx.theme, move |p| {
        let rows: Vec<_> = titles.iter().map(String::as_str).collect();
        p.spawn(scroll_list(&t, &rows, picked, scroll, MapList));
        p.spawn(row(t.gap)).with_children(|r| {
            if picked.is_some() {
                r.spawn((button(&t, &tr("Select map"), 220.0), ShellButton::SmallLeft, Act::TakeMap));
            } else {
                r.spawn((disabled_button(&t, &tr("Select map"), 220.0), ShellButton::SmallLeft));
            }
            r.spawn((button(&t, &tr("Cancel"), 220.0), ShellButton::SmallRight, Act::Goto(Screen::Setup)));
        });
    })
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NewMapField { Name, Width, Depth }

fn editor_map_select(ctx: &Ctx) -> impl Bundle {
    let t = ctx.theme.clone();
    let can_create = ctx.data.content.profile() != sta_content::Profile::Sta1Classic;
    let names: Vec<String> = ctx.editor_maps.iter().map(|path| {
        if let Some(name) = path.strip_prefix("saved:") {
            return format!("{name} (saved)");
        }
        let Some(stem) = crate::editor::map_stem(path) else { return path.clone() };
        let key = format!("{}_MAP_NAME", stem.to_ascii_uppercase());
        let localized = ctx.strings.map(|strings| strings.game_text(&key)).filter(|title| *title != key);
        let map_title = ctx.data.maps.iter().find(|map| map.def.name == stem).map(|map| map.title());
        localized.or(map_title).filter(|title| !title.is_empty() && *title != stem)
            .map_or_else(|| path.clone(), |title| format!("{title} ({path})"))
    }).collect();
    let selected = (!names.is_empty()).then_some(ctx.editor_map_selected.min(names.len().saturating_sub(1)));
    let scroll = ctx.scroll.offset;
    content(ctx.theme, move |p| {
        let rows: Vec<&str> = names.iter().map(String::as_str).collect();
        p.spawn(scroll_list(&t, &rows, selected, scroll, EditorMapList));
        if can_create {
            use crate::ui::theme::{TextFilter, text_field};
            let default_size = 10_000_u32.to_string();
            p.spawn(row(t.gap)).with_children(|r| {
                r.spawn((text_field(&t, "", &tr("Map name"), 180.0, 48, TextFilter::Name), NewMapField::Name));
                r.spawn(label(&t, &tr("Width")));
                r.spawn((text_field(&t, &default_size, "", 80.0, 5, TextFilter::Digits), NewMapField::Width));
                r.spawn(label(&t, &tr("Depth")));
                r.spawn((text_field(&t, &default_size, "", 80.0, 5, TextFilter::Digits), NewMapField::Depth));
                r.spawn((button(&t, &tr("New map"), 124.0), Act::CreateEditorMap));
            });
        }
        p.spawn(row(t.gap)).with_children(|r| {
            if selected.is_some() {
                r.spawn((button(&t, &tr("Open map"), 220.0), Act::OpenEditorMap));
            } else {
                r.spawn(disabled_button(&t, &tr("Open map"), 220.0));
            }
            r.spawn((button(&t, &tr("Previous menu"), 220.0), Act::Goto(Screen::Main)));
        });
    })
}

fn settings(ctx: &Ctx) -> impl Bundle {
    let t = ctx.theme.clone();
    let s = ctx.settings.clone();
    content(ctx.theme, move |p| {
        p.spawn(label(&t, &tr("Sound")));
        for (name, key) in [
            ("Master volume", SettingKey::MasterVolume),
            ("Music", SettingKey::MusicVolume),
            ("Effects", SettingKey::EffectsVolume),
            ("Voices", SettingKey::VoiceVolume),
        ] {
            p.spawn((row(t.gap), children![cell(&t, 240.0, &tr(name)), (slider(&t, 360.0, 0.0, 100.0, s.number(key).unwrap_or(0.0)), SettingSlider(key))]));
        }
        p.spawn(label(&t, &tr("Game")));
        p.spawn((row(t.gap), children![cell(&t, 240.0, &tr("Scroll speed")), (slider(&t, 360.0, 0.0, 100.0, s.scroll_speed), SettingSlider(SettingKey::ScrollSpeed))]));
        p.spawn(label(&t, &tr("Graphics")));
        #[cfg(not(target_os = "android"))]
        {
            let sizes = WindowSize::ALL.map(WindowSize::label);
            let picked = WindowSize::ALL.iter().position(|&size| size == s.window_size).unwrap_or(0);
            p.spawn((row(t.gap), children![cell(&t, 240.0, &tr("Windowed size")), (dropdown(&t, &sizes, picked, 320.0), WindowSizeSelect)]));
            p.spawn(label(&t, &tr("Fullscreen uses the monitor resolution.")));
        }
        p.spawn(row(t.gap)).with_children(|r| {
            #[cfg(not(target_os = "android"))]
            r.spawn((toggle(&t, &tr("Fullscreen"), s.fullscreen, 220.0), SettingToggle(SettingKey::Fullscreen)));
            r.spawn((toggle(&t, &tr("Vertical sync"), s.vsync, 220.0), SettingToggle(SettingKey::Vsync)));
            r.spawn((toggle(&t, &tr("Show FPS"), s.show_fps, 220.0), SettingToggle(SettingKey::ShowFps)));
        });
        p.spawn((row(t.gap), children![cell(&t, 240.0, &tr("LCARS interface")), (toggle(&t, &tr("On"), s.lcars_ui, 220.0), SettingToggle(SettingKey::LcarsUi))]));
        p.spawn(label(&t, &tr("Off uses the game/mod default.")));
        p.spawn((button(&t, &tr("Previous menu"), 220.0), Act::Goto(Screen::Main)));
    })
}
