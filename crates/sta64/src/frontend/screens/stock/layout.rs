//! Where the stock front end keeps its parts, as regions of the 800x600 design
//! screen, and how they land in a window.
//!
//! **Evidence.** The stock games draw their menus from the executable (fixed-pixel
//! dialogs over 800x600 bitmaps); no cfg or sprite file of the install carries their
//! positions. The Armada II artwork uses a shared 4:3 canvas for controls and
//! backdrops. The remaining stock layouts fit a wider box. The numbers marked
//! [`Grade::Measured`] are the design coordinates Refit (the user's own first-party
//! mod, `ui/MENUS.md` and its `menus/screens/`) measured on Armada II's running
//! screens: Game Setup's table, map window and bottom row, and the single player
//! cards. The main navigation follows the Fleet Ops main form. Everything marked [`Grade::Arranged`] is a
//! choice of ours made to fit the controls this front end has (our own look, our own
//! widgets). These frontend regions are shared across compatible mounts.
//!
//! **Fit.** The screen is a box of the design's shape, as large as the window allows,
//! with its aspect clamped to 4:3 .. 16:9 and centred, so a 21:9 window gets a 16:9
//! box with the scene showing at the sides instead of stretched tables. Regions are
//! fractions of the box. The main menu's typography scales with the box height;
//! the other screens keep the theme's own logical text and control sizes.

use bevy::math::{Rect, Vec2};
use sta_content::setup_sliders::Slider;

pub use crate::ui::shell_layout::{DESIGN, Grade, MAX_ASPECT, MIN_ASPECT, Region, contain_fit, fit_box};
pub(crate) use crate::ui::shell_layout::art_box;

pub(super) const ADVANCED_PANEL: Region = a(150.0, 75.0, 500.0, 450.0);
pub(crate) const A2_MAP_PANEL: Region = a(196.5, 156.0, 407.0, 288.0);
/// Fleet Operations Advanced Options modal (997x727 on 1200x900; 665x485 on 800x600; executable, static).
pub(super) const FO_ADVANCED_PANEL: Region = e(67.5, 57.5, 665.0, 485.0);
/// Stock Armada I Advanced Options modal (`dbmsbg.bmp`, 393x290 -> 491.25x362.5 centred on 800x600;
/// executable, static).
pub(super) const A1_ADVANCED_PANEL: Region = a(154.375, 118.75, 491.25, 362.5);
/// Fleet Operations Map Select modal (990x514 on 1200x900; 660x343 on 800x600; executable, static).
pub(crate) const FO_MAP_PANEL: Region = e(70.0, 128.5, 660.0, 343.0);

const fn m(x: f32, y: f32, w: f32, h: f32) -> Region {
    Region { x, y, w, h, grade: Grade::Measured }
}
/// Stock Armada II's four campaign cards on its 800x600 shell canvas: where each card's movies
/// are drawn and where it takes the pointer (executable, static).
pub(crate) const A2_CARDS: [Region; 4] = [e(28.0, 20.0, 320.0, 220.0), e(431.0, 20.0, 320.0, 220.0), e(28.0, 350.0, 320.0, 220.0), e(431.0, 350.0, 320.0, 220.0)];

const fn e(x: f32, y: f32, w: f32, h: f32) -> Region {
    Region { x, y, w, h, grade: Grade::Executable }
}

const fn a(x: f32, y: f32, w: f32, h: f32) -> Region {
    Region { x, y, w, h, grade: Grade::Arranged }
}

/// Each control of the stock screens, by what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    // Main menu.
    MainSinglePlayer,
    MainKicker,
    MainTitle,
    MainDivider,
    MainInstantAction,
    MainMultiplayer,
    MainMapEditor,
    MainOptions,
    MainCredits,
    MainExit,
    MainMods,
    // Single player.
    Card(usize),
    SpLoad,
    SpLog,
    SpBack,
    // Game setup (Instant Action).
    SetupTitle,
    HeadControl,
    HeadSide,
    HeadTeam,
    SeatColour(usize),
    SeatControl(usize),
    SeatSide(usize),
    SeatTeam(usize),
    RandomColour,
    Palette(usize),
    MapInfo,
    Preview,
    SelectMap,
    PreviewVisibility,
    StartMarkers,
    Resources,
    ArmadaOneStart(crate::frontend::a1_start::Field),
    ArmadaOneTech,
    AdvancedArmadaOneStart(crate::frontend::a1_start::Field),
    DefaultSettings,
    SaveSettings,
    LoadSettings,
    Fog,
    RandomPlacement,
    Advanced,
    SetupBack,
    SetupLoad,
    Launch,
    AdvancedTitle,
    AdvancedResources,
    AdvancedTechLevel,
    AdvancedOfficers,
    AdvancedSpeed,
    AdvancedBuildTime,
    AdvancedDirectorsCut,
    AdvancedMapDepth,
    AdvancedFerengi,
    AdvancedAutoSpecials,
    /// One of the game setup's cost and computer-player sliders (Armada II family).
    AdvancedSlider(sta_content::setup_sliders::Slider),
    AdvancedDefault,
    AdvancedCancel,
    AdvancedClose,
    // Options.
    OptionsTitle,
    OptionsPageTitle,
    OptionsBody,
    OptionsBack,
    OptionsEntry(usize),
    MapPickerList,
    MapPickerAccept,
    MapPickerCancel,
}

/// Seats the Game Setup table has room for.
pub const TABLE_ROWS: usize = 8;

/// Game Setup's player panel stays left of x 454. These are arranged regions
/// within it; the palette occupies the strip below the rows.
pub const TABLE_TOP: f32 = 119.0;
pub const TABLE_BOTTOM: f32 = 383.0;
pub const COL_X: [f32; 3] = [67.0, 217.0, 365.0];
pub const COL_RIGHT: f32 = 449.0;

/// Design height of one table row.
pub fn row_pitch() -> f32 {
    (TABLE_BOTTOM - TABLE_TOP) / TABLE_ROWS as f32
}

/// Palette controls follow the last real seat, leaving no empty roster rows.
pub fn setup_region(slot: Slot, seats: usize) -> Region {
    let mut r = region(slot);
    if matches!(slot, Slot::RandomColour | Slot::Palette(_)) {
        r.y += (seats.min(TABLE_ROWS) as f32 - TABLE_ROWS as f32) * row_pitch();
    }
    r
}

pub fn setup_rect(slot: Slot, b: Vec2, seats: usize) -> Rect {
    let r = setup_region(slot, seats);
    match slot {
        Slot::Preview | Slot::SeatColour(_) | Slot::Palette(_) => square_rect(r, b),
        _ => r.px(b),
    }
}

/// Use the vertical scale for both axes of the preview and colour chips.
fn square_rect(region: Region, b: Vec2) -> Rect {
    let rect = region.px(b);
    let size = rect.height();
    let left = rect.center().x - size / 2.0;
    Rect::new(left, rect.min.y, left + size, rect.max.y)
}

pub fn placed_rect(slot: Slot, b: Vec2) -> Rect {
    setup_rect(slot, b, TABLE_ROWS)
}

/// The region of `slot`.
pub fn region(slot: Slot) -> Region {
    let col_w = |i: usize| {
        let next = COL_X.get(i + 1).copied().unwrap_or(COL_RIGHT);
        next - COL_X[i] - 10.0
    };
    match slot {
        // Fleet Ops' main form places these in one column over its 1200x900
        // picture. Keep the centerline and pitch, with taller hit targets.
        Slot::MainKicker => a(64.0, 128.0, 250.0, 23.0),
        Slot::MainTitle => a(62.0, 20.0, 620.0, 73.0),
        Slot::MainDivider => a(311.0, 98.0, 122.0, 2.0),
        Slot::MainSinglePlayer => fleet_row(348.0),
        Slot::MainInstantAction => fleet_row(389.0),
        Slot::MainMultiplayer => fleet_row(432.0),
        Slot::MainOptions => fleet_row(474.0),
        Slot::MainMapEditor => fleet_row(516.0),
        Slot::MainCredits => fleet_row(558.0),
        Slot::MainExit => fleet_row(600.0),
        // STA64's mod picker sits apart from the reference navigation.
        Slot::MainMods => a(32.0, 548.0, 170.0, 29.0),
        // Single player: four cards in the quadrants the stock panels use (art rectangles
        // measured; clipped above the footer here), the footer below.
        Slot::Card(0) => m(24.0, 16.0, 330.0, 205.0),
        Slot::Card(1) => m(436.0, 22.0, 310.0, 216.0),
        Slot::Card(2) => a(24.0, 338.0, 330.0, 200.0),
        Slot::Card(_) => a(431.0, 340.0, 322.0, 198.0),
        Slot::SpBack => e(28.0, 562.0, 192.0, 32.0),
        Slot::SpLoad => e(600.0, 562.0, 172.0, 32.0),
        Slot::SpLog => a(300.0, 562.0, 200.0, 32.0),
        // Game setup.
        Slot::SetupTitle => a(26.0, 8.0, 750.0, 40.0),
        Slot::HeadControl => a(COL_X[0], 76.0, col_w(0), 34.0),
        Slot::HeadSide => a(COL_X[1], 76.0, col_w(1), 34.0),
        Slot::HeadTeam => a(COL_X[2], 76.0, col_w(2), 34.0),
        Slot::SeatColour(i) => a(42.0, TABLE_TOP + row_pitch() * i as f32 + 11.5, 10.0, 10.0),
        Slot::SeatControl(i) => row(0, i),
        Slot::SeatSide(i) => row(1, i),
        Slot::SeatTeam(i) => row(2, i),
        Slot::RandomColour => a(42.0, 398.0, 100.0, 37.0),
        Slot::Palette(i) => a(150.0 + i as f32 * 12.0, 411.5, 10.0, 10.0),
        // Armada II creates the minimap on the outside edge of the setup dialog
        // (executable, static). Give the native controls their own column beside it.
        Slot::MapInfo => a(483.0, 76.0, 280.0, 62.0),
        Slot::Preview => a(616.0, 143.0, 152.0, 152.0),
        // Map choices beside the preview; settings below it.
        Slot::SelectMap => a(479.0, 143.0, 130.0, 37.0),
        Slot::PreviewVisibility => a(479.0, 181.0, 130.0, 37.0),
        Slot::StartMarkers => a(479.0, 219.0, 130.0, 37.0),
        Slot::Fog => a(479.0, 257.0, 130.0, 37.0),
        Slot::RandomPlacement => a(479.0, 295.0, 130.0, 37.0),
        Slot::Resources => a(483.0, 334.0, 135.0, 37.0),
        // Original 640×480 setup, scaled to the shell canvas. Advanced
        // also exposes the four choices alongside its OK/Cancel controls.
        Slot::ArmadaOneStart(field) => a(657.5, 198.75 + 30.0 * field as u8 as f32, 134.0, 18.5),
        Slot::ArmadaOneTech => a(657.5, 318.75, 134.0, 18.5),
        Slot::AdvancedArmadaOneStart(field) => a(182.0, 174.0 + 50.0 * field as u8 as f32, 200.0, 34.0),
        Slot::DefaultSettings => a(628.0, 334.0, 135.0, 37.0),
        Slot::SaveSettings => a(483.0, 374.0, 135.0, 37.0),
        Slot::LoadSettings => a(628.0, 374.0, 135.0, 37.0),
        Slot::Advanced => a(483.0, 414.0, 280.0, 37.0),
        // The footer is anchored below both panels.
        Slot::SetupBack => e(11.0, 568.0, 192.0, 32.0),
        Slot::Launch | Slot::SetupLoad => e(616.0, 568.0, 172.0, 32.0),
        Slot::AdvancedTitle => a(173.0, 98.0, 454.0, 40.0),
        Slot::AdvancedResources => a(173.0, 196.0, 215.0, 34.0),
        Slot::AdvancedSpeed => a(412.0, 196.0, 215.0, 34.0),
        Slot::AdvancedOfficers => a(173.0, 234.0, 215.0, 34.0),
        Slot::AdvancedDirectorsCut => a(412.0, 234.0, 215.0, 34.0),
        Slot::AdvancedFerengi => a(173.0, 272.0, 215.0, 34.0),
        Slot::AdvancedAutoSpecials => a(412.0, 272.0, 215.0, 34.0),
        Slot::AdvancedTechLevel => a(173.0, 310.0, 454.0, 34.0),
        // The build-time modifier and the cost and computer-player sliders two to a row, then the
        // map depth.
        Slot::AdvancedBuildTime => a(173.0, 348.0, 215.0, 34.0),
        Slot::AdvancedSlider(Slider::UnitCost) => a(412.0, 348.0, 215.0, 34.0),
        Slot::AdvancedSlider(Slider::AiBuildTime) => a(173.0, 386.0, 215.0, 34.0),
        Slot::AdvancedSlider(Slider::AiResourceCost) => a(412.0, 386.0, 215.0, 34.0),
        Slot::AdvancedMapDepth => a(173.0, 424.0, 454.0, 34.0),
        Slot::AdvancedClose => a(173.0, 471.0, 130.0, 36.0),
        Slot::AdvancedCancel => a(335.0, 471.0, 130.0, 36.0),
        Slot::AdvancedDefault => a(497.0, 471.0, 130.0, 36.0),
        // The Options artwork frames the categories and their settings panel.
        Slot::OptionsTitle | Slot::OptionsPageTitle => a(100.0, 16.0, 600.0, 30.0),
        Slot::OptionsBody => a(100.0, 60.0, 600.0, 470.0),
        Slot::OptionsBack => e(5.0, 562.0, 192.0, 32.0),
        Slot::OptionsEntry(i) => a(203.0, 178.0 + i as f32 * 64.0, 399.0, 30.0),
        Slot::MapPickerList => a(216.5, 188.0, 367.0, 219.0),
        Slot::MapPickerAccept => a(213.5, 416.0, 127.0, 22.0),
        Slot::MapPickerCancel => a(468.5, 416.0, 127.0, 22.0),
    }
}

/// Use the executable's upper setup and footer anchors (static) and the
/// preview's measured frame. Native controls without stock equivalents fit
/// between those anchors, including the additional setup actions.
pub(super) fn armada_ii_region(slot: Slot) -> Region {
    let seat_y = |i: usize| 88.0 + 20.0 * i as f32;
    match slot {
        Slot::SetupTitle => a(300.0, 5.0, 205.0, 21.0),
        Slot::HeadControl => a(51.0, 52.0, 146.0, 24.0),
        Slot::HeadSide => a(203.0, 52.0, 115.0, 24.0),
        Slot::HeadTeam => a(365.0, 52.0, 70.0, 24.0),
        Slot::SeatColour(i) => a(30.0, seat_y(i) + 3.0, 10.0, 10.0),
        Slot::SeatControl(i) => a(51.0, seat_y(i), 146.0, 16.0),
        Slot::SeatSide(i) => a(203.0, seat_y(i), 115.0, 16.0),
        Slot::SeatTeam(i) => a(365.0, seat_y(i), 70.0, 16.0),
        Slot::RandomColour => a(49.0, 272.0, 172.0, 18.0),
        Slot::Palette(i) => a(273.0 + i as f32 * 20.0, 273.0, 16.0, 16.0),
        Slot::MapInfo => a(496.0, 52.0, 282.0, 46.0),
        Slot::Preview => m(627.0, 129.0, 155.0, 155.0),
        Slot::SelectMap => a(496.0, 114.0, 114.0, 22.0),
        Slot::PreviewVisibility => a(496.0, 145.0, 119.0, 22.0),
        Slot::StartMarkers => a(496.0, 176.0, 119.0, 22.0),
        Slot::Fog => a(496.0, 207.0, 119.0, 22.0),
        Slot::RandomPlacement => a(496.0, 238.0, 119.0, 22.0),
        Slot::Resources => m(400.0, 351.0, 166.0, 22.0),
        Slot::DefaultSettings => m(393.0, 412.0, 172.0, 22.0),
        Slot::SaveSettings => m(393.0, 438.0, 172.0, 22.0),
        Slot::LoadSettings => m(393.0, 464.0, 172.0, 22.0),
        Slot::Advanced => m(393.0, 526.0, 172.0, 22.0),
        Slot::SetupBack => a(11.0, 575.0, 150.0, 22.0),
        // Armada II keeps Launch in the centre and Load on the right (measured).
        Slot::Launch => m(314.0, 575.0, 172.0, 22.0),
        Slot::SetupLoad => m(616.0, 575.0, 172.0, 22.0),
        Slot::AdvancedTitle => a(190.0, 80.0, 420.0, 26.0),
        // The dialog's own places (executable, static): choices of 163x24 on the left and 137x24 on
        // the right, sliders of 183x14 under captions of 200x16. A slider's region holds both.
        Slot::AdvancedDirectorsCut => e(192.0, 158.0, 163.0, 24.0),
        Slot::AdvancedResources => e(192.0, 232.0, 163.0, 24.0),
        Slot::AdvancedOfficers => e(192.0, 258.0, 163.0, 24.0),
        Slot::AdvancedTechLevel => e(192.0, 284.0, 163.0, 24.0),
        Slot::AdvancedFerengi => e(461.0, 206.0, 137.0, 24.0),
        Slot::AdvancedAutoSpecials => e(461.0, 284.0, 137.0, 24.0),
        Slot::AdvancedSpeed => e(174.0, 362.0, 200.0, 30.0),
        Slot::AdvancedMapDepth => e(174.0, 394.0, 200.0, 32.0),
        Slot::AdvancedBuildTime => e(417.0, 111.0, 200.0, 31.0),
        Slot::AdvancedSlider(Slider::AiBuildTime) => e(417.0, 336.0, 200.0, 31.0),
        Slot::AdvancedSlider(Slider::AiResourceCost) => e(417.0, 369.0, 200.0, 31.0),
        Slot::AdvancedSlider(Slider::UnitCost) => e(417.0, 402.0, 200.0, 31.0),
        Slot::AdvancedClose => a(170.0, 495.0, 125.0, 22.0),
        Slot::AdvancedCancel => a(337.5, 495.0, 125.0, 22.0),
        Slot::AdvancedDefault => a(505.0, 495.0, 125.0, 22.0),
        Slot::OptionsTitle => a(143.0, 46.0, 514.0, 25.0),
        Slot::OptionsPageTitle => a(145.0, 46.0, 514.0, 25.0),
        Slot::OptionsBody => a(140.0, 112.0, 520.0, 406.0),
        Slot::OptionsBack => a(5.0, 568.0, 150.0, 22.0),
        // Single Player campaign cards and footer from SingleDlgProc (executable, static).
        Slot::Card(i) => A2_CARDS[if i < A2_CARDS.len() { i } else { A2_CARDS.len() - 1 }],
        Slot::SpBack => e(28.0, 570.0, 172.0, 22.0),
        Slot::SpLog => a(314.0, 570.0, 172.0, 22.0),
        Slot::SpLoad => e(600.0, 570.0, 172.0, 22.0),
        _ => region(slot),
    }
}

/// Fleet Operations 4:3 shell regions in 800x600 normalized coordinates (exact 2/3 of Roots'
/// 1200x900 canvas and 1:1 with FO 3.x / FO 4's 800x600 canvas; executable, static + measured).
pub(crate) fn fleet_ops_region(slot: Slot) -> Region {
    let seat_y = |i: usize| 75.0 + 20.0 * i as f32;
    match slot {
        Slot::SetupTitle => m(32.0, 28.0, 240.0, 24.0),
        Slot::HeadControl => m(48.0, 53.0, 108.0, 20.0),
        Slot::HeadSide => m(162.0, 53.0, 96.0, 20.0),
        Slot::HeadTeam => m(357.0, 53.0, 74.0, 20.0),
        Slot::SeatColour(i) => m(28.0, seat_y(i) + 2.0, 14.0, 14.0),
        Slot::SeatControl(i) => m(48.0, seat_y(i), 108.0, 17.0),
        Slot::SeatSide(i) => m(162.0, seat_y(i), 96.0, 17.0),
        Slot::SeatTeam(i) => m(357.0, seat_y(i), 74.0, 17.0),
        Slot::RandomColour => m(72.0, 282.0, 108.0, 18.0),
        Slot::Palette(i) => m(208.0 + i as f32 * 18.0, 283.0, 16.0, 16.0),
        Slot::MapInfo => a(494.0, 58.0, 280.0, 46.0),
        Slot::Preview => m(623.0, 134.0, 158.0, 158.0),
        Slot::SelectMap => m(495.0, 138.0, 118.0, 20.0),
        Slot::PreviewVisibility => m(495.0, 164.0, 118.0, 20.0),
        Slot::StartMarkers => m(495.0, 190.0, 118.0, 20.0),
        Slot::Fog => m(495.0, 216.0, 118.0, 20.0),
        Slot::RandomPlacement => m(495.0, 242.0, 118.0, 20.0),
        // Center-bottom setup controls sit between the fleet artwork (left) and chat panel (right).
        Slot::Resources => m(392.0, 356.0, 172.0, 22.0),
        Slot::DefaultSettings => m(392.0, 416.0, 172.0, 22.0),
        Slot::SaveSettings => m(392.0, 444.0, 172.0, 22.0),
        Slot::LoadSettings => m(392.0, 472.0, 172.0, 22.0),
        Slot::Advanced => m(392.0, 528.0, 172.0, 22.0),
        Slot::SetupBack => m(19.0, 578.0, 102.0, 18.0),
        // Launch stands centred in the footer on Fleet Operations.
        Slot::Launch => m(349.0, 578.0, 102.0, 18.0),
        // Keep each control below its own baked-in caption. The panel has a
        // narrow choice column on the left and a slider column on the right.
        Slot::AdvancedTitle => e(78.0, 62.0, 240.0, 24.0),
        Slot::AdvancedResources => a(137.0, 137.0, 225.0, 20.0),
        Slot::AdvancedTechLevel => a(137.0, 206.0, 225.0, 20.0),
        Slot::AdvancedOfficers => a(137.0, 241.0, 225.0, 20.0),
        Slot::AdvancedSpeed => a(423.0, 142.0, 235.0, 23.0),
        Slot::AdvancedBuildTime => a(423.0, 239.0, 235.0, 23.0),
        Slot::AdvancedDirectorsCut => a(137.0, 275.0, 225.0, 20.0),
        // The hook form's switches under its lists (measured on Roots).
        Slot::AdvancedFerengi => m(137.0, 300.0, 225.0, 20.0),
        Slot::AdvancedAutoSpecials => m(137.0, 323.0, 225.0, 20.0),
        // The hook form's slider column (read from the hooks' forms, static): the AI build-time,
        // AI resource-cost and unit cost sliders under the build-time modifier, then the map
        // depth, one slider pitch apart.
        Slot::AdvancedSlider(Slider::AiBuildTime) => a(423.0, 287.0, 235.0, 23.0),
        Slot::AdvancedSlider(Slider::AiResourceCost) => a(423.0, 335.0, 235.0, 23.0),
        Slot::AdvancedSlider(Slider::UnitCost) => a(423.0, 383.0, 235.0, 23.0),
        Slot::AdvancedMapDepth => a(423.0, 431.0, 235.0, 23.0),
        Slot::AdvancedClose => e(86.0, 504.0, 102.0, 20.0),
        Slot::AdvancedCancel => e(349.0, 504.0, 102.0, 20.0),
        Slot::AdvancedDefault => e(612.0, 504.0, 102.0, 20.0),
        // TMapSelectForm (660x343 centred on 800x600).
        Slot::MapPickerList => e(90.0, 192.0, 430.0, 226.0),
        Slot::MapPickerAccept => e(86.0, 432.0, 102.0, 20.0),
        Slot::MapPickerCancel => e(250.0, 432.0, 102.0, 20.0),
        // Single Player footer matches singleplay.png (Previous Menu left, Load Game right).
        Slot::SpBack => m(24.0, 574.0, 112.0, 18.0),
        Slot::SpLog => m(344.0, 574.0, 112.0, 18.0),
        Slot::SpLoad => m(664.0, 574.0, 112.0, 18.0),
        _ => region(slot),
    }
}

/// Stock Armada I 4:3 shell regions in 800x600 coordinates (`mpsbg.bmp` 640x480, `dbmsbg.bmp`
/// 393x290, and `loadbg.bmp` 640x480 scaled 1.25x; executable, static + arranged).
pub(super) fn armada_i_region(slot: Slot) -> Region {
    let seat_y = |i: usize| 70.0 + 23.75 * i as f32;
    match slot {
        Slot::SetupTitle => a(15.0, 7.5, 407.5, 25.0),
        Slot::HeadControl => a(9.0, 40.0, 177.5, 20.0),
        Slot::HeadSide => a(188.75, 40.0, 136.25, 20.0),
        Slot::HeadTeam => a(327.5, 40.0, 68.75, 20.0),
        Slot::SeatColour(i) => a(402.0, seat_y(i) + 4.0, 12.0, 12.0),
        Slot::SeatControl(i) => a(9.0, seat_y(i), 177.5, 20.0),
        Slot::SeatSide(i) => a(188.75, seat_y(i), 136.25, 20.0),
        Slot::SeatTeam(i) => a(327.5, seat_y(i), 68.75, 20.0),
        Slot::Palette(i) => a(57.5 + i as f32 * 36.0, 261.25, 31.0, 16.5),
        Slot::RandomColour => a(24.0, 316.0, 180.0, 22.0),
        Slot::MapInfo => a(481.25, 110.0, 160.0, 56.0),
        Slot::Preview => a(481.25, 172.5, 160.0, 160.0),
        Slot::SelectMap => a(481.25, 343.75, 160.0, 18.0),
        Slot::PreviewVisibility => a(481.25, 372.5, 160.0, 18.0),
        Slot::StartMarkers => a(481.25, 401.25, 160.0, 18.0),
        Slot::Fog => a(481.25, 431.25, 160.0, 18.0),
        Slot::RandomPlacement => a(481.25, 461.25, 160.0, 18.0),
        Slot::Resources => a(657.5, 198.75, 134.0, 18.5),
        Slot::DefaultSettings => a(657.5, 108.75, 134.0, 18.5),
        Slot::SaveSettings => a(657.5, 138.75, 134.0, 18.5),
        Slot::LoadSettings => a(657.5, 168.75, 134.0, 18.5),
        Slot::Advanced => a(657.5, 78.75, 134.0, 18.5),
        Slot::SetupBack => a(10.0, 558.75, 135.0, 35.0),
        Slot::Launch => a(157.5, 558.75, 487.5, 35.0),
        // dbmsbg.bmp (393x290 -> 491.25x362.5 centred on 800x600).
        Slot::AdvancedTitle => a(174.0, 126.0, 440.0, 24.0),
        Slot::AdvancedResources => a(182.0, 174.0, 200.0, 34.0),
        Slot::AdvancedTechLevel => a(182.0, 372.0, 420.0, 34.0),
        Slot::AdvancedOfficers => a(182.0, 224.0, 200.0, 34.0),
        Slot::AdvancedSpeed => a(402.0, 174.0, 200.0, 34.0),
        Slot::AdvancedDirectorsCut => a(402.0, 224.0, 200.0, 34.0),
        Slot::AdvancedClose => a(178.0, 428.0, 128.0, 32.0),
        Slot::AdvancedCancel => a(324.0, 428.0, 128.0, 32.0),
        Slot::AdvancedDefault => a(470.0, 428.0, 128.0, 32.0),
        // Map Select over loadbg.bmp (640x480 -> 800x600).
        Slot::MapPickerList => a(60.0, 74.0, 660.0, 430.0),
        Slot::MapPickerAccept => a(619.0, 555.0, 165.0, 37.5),
        Slot::MapPickerCancel => a(16.0, 555.0, 165.0, 37.5),
        _ => region(slot),
    }
}

fn fleet_row(y: f32) -> Region {
    let center = 557.0 * (2.0 / 3.0);
    e(center - 92.0, y * (2.0 / 3.0), 184.0, 24.0)
}

fn row(col: usize, i: usize) -> Region {
    let next = COL_X.get(col + 1).copied().unwrap_or(COL_RIGHT);
    Region { x: COL_X[col], y: TABLE_TOP + row_pitch() * i as f32, w: next - COL_X[col] - 10.0, h: row_pitch(), grade: Grade::Arranged }
}

/// Where the map preview puts a start position: `pos` (x, z) inside the map's
/// bounds `min`..`max` (x, z), as a fraction of the frame, z downwards.
pub fn preview_point(pos: (f32, f32), min: (f32, f32), max: (f32, f32)) -> (f32, f32) {
    let span = |v: f32, lo: f32, hi: f32| if hi > lo { ((v - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.5 };
    (span(pos.0, min.0, max.0), span(pos.1, min.1, max.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn armada_ii_setup_keeps_launch_between_back_and_load_game() {
        let at = |slot| armada_ii_region(slot).px(DESIGN);
        let launch = at(Slot::Launch);
        assert_eq!(launch.center().x, DESIGN.x / 2.0);
        assert!(at(Slot::SetupBack).max.x < launch.min.x);
        assert!(launch.max.x < at(Slot::SetupLoad).min.x);
        assert!(at(Slot::SetupLoad).max.x <= DESIGN.x);
    }

    #[test]
    fn the_box_keeps_the_design_shape_between_4_3_and_16_9() {
        // (window, expected aspect)
        for (avail, want) in [
            (Vec2::new(3440.0, 1440.0), 16.0 / 9.0),
            (Vec2::new(1920.0, 1080.0), 16.0 / 9.0),
            (Vec2::new(1920.0, 1200.0), 1.6),
            (Vec2::new(1600.0, 1200.0), 4.0 / 3.0),
            (Vec2::new(1000.0, 1000.0), 4.0 / 3.0),
        ] {
            let b = fit_box(avail);
            assert!(b.x <= avail.x && b.y <= avail.y, "{avail}: {b}");
            assert!((b.x / b.y - want).abs() < 0.01, "{avail}: {b}");
        }
        assert_eq!(fit_box(Vec2::ZERO), Vec2::ZERO);
    }

    #[test]
    fn a_picture_keeps_its_aspect_centred_in_the_box() {
        let near = |got: [f32; 4], want: [f32; 4]| got.iter().zip(want).for_each(|(g, w)| assert!((g - w).abs() < 1e-5, "{got:?} vs {want:?}"));
        // 4:3 picture in a 16:9 box: pillarbox, three quarters wide.
        near(contain_fit(Vec2::new(1600.0, 900.0), 4.0 / 3.0), [0.125, 0.0, 0.75, 1.0]);
        // The same shape: fills the box.
        near(contain_fit(Vec2::new(800.0, 600.0), 4.0 / 3.0), [0.0, 0.0, 1.0, 1.0]);
        // 16:9 picture in a 4:3 box: letterbox.
        near(contain_fit(Vec2::new(800.0, 600.0), 16.0 / 9.0), [0.0, 0.5 * (1.0 - 0.75), 1.0, 0.75]);
        // Never larger than the box, whatever the sizes.
        for (b, aspect) in [(Vec2::new(1920.0, 1080.0), 1.5), (Vec2::new(1000.0, 1000.0), 2.4), (Vec2::new(640.0, 480.0), 0.5)] {
            let [x, y, w, h] = contain_fit(b, aspect);
            assert!(x >= 0.0 && y >= 0.0 && w <= 1.0 && h <= 1.0 && (w * b.x / (h * b.y) - aspect).abs() < 1e-3);
        }
        assert_eq!(contain_fit(Vec2::ZERO, 1.0), [0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn measured_bounds_hold_between_regions() {
        // Player rows stay left of the map panel; map info, preview, options
        // and footer follow from top to bottom.
        let r = |s| region(s).rect();
        assert!(r(Slot::SeatTeam(7)).max.x <= 450.0 && r(Slot::SeatTeam(7)).max.x <= r(Slot::MapInfo).min.x);
        assert!(r(Slot::MapInfo).max.y <= r(Slot::Preview).min.y);
        assert!(r(Slot::Preview).max.y <= r(Slot::Resources).min.y);
        assert!(r(Slot::SeatControl(7)).max.y <= r(Slot::Launch).min.y);
        assert!(r(Slot::Launch).min.y >= 550.0);
        // The three table columns retain their arranged panel positions.
        assert_eq!([r(Slot::SeatControl(0)).min.x, r(Slot::SeatSide(0)).min.x, r(Slot::SeatTeam(0)).min.x], COL_X);
        let preview = r(Slot::Preview);
        assert!(r(Slot::SelectMap).max.x <= preview.min.x);
        assert_eq!(preview.width(), preview.height());
    }

    #[test]
    fn fleet_ops_setup_advanced_and_map_picker_stay_inside_their_frames() {
        let r = |s| fleet_ops_region(s).rect();
        // Launch is centred in the footer and below the seat rows.
        assert!((r(Slot::Launch).center().x - DESIGN.x * 0.5).abs() < 2.0);
        assert!(r(Slot::SeatControl(7)).max.y < r(Slot::RandomColour).min.y);
        assert!(r(Slot::SelectMap).max.x <= r(Slot::Preview).min.x);
        assert!(r(Slot::Resources).min.y > r(Slot::Preview).max.y);
        // Advanced controls fit inside FO_ADVANCED_PANEL.
        let adv = FO_ADVANCED_PANEL.rect();
        for slot in [
            Slot::AdvancedTitle,
            Slot::AdvancedResources,
            Slot::AdvancedTechLevel,
            Slot::AdvancedOfficers,
            Slot::AdvancedSpeed,
            Slot::AdvancedBuildTime,
            Slot::AdvancedDirectorsCut,
            Slot::AdvancedMapDepth,
            Slot::AdvancedFerengi,
            Slot::AdvancedAutoSpecials,
            Slot::AdvancedSlider(Slider::AiBuildTime),
            Slot::AdvancedSlider(Slider::AiResourceCost),
            Slot::AdvancedSlider(Slider::UnitCost),
            Slot::AdvancedClose,
            Slot::AdvancedCancel,
            Slot::AdvancedDefault,
        ] {
            let b = r(slot);
            assert!(b.min.x >= adv.min.x && b.max.x <= adv.max.x && b.min.y >= adv.min.y && b.max.y <= adv.max.y, "{slot:?}: {b:?} not in {adv:?}");
        }
        // Map picker controls fit inside FO_MAP_PANEL.
        let mp = FO_MAP_PANEL.rect();
        for slot in [Slot::MapPickerList, Slot::MapPickerAccept, Slot::MapPickerCancel] {
            let b = r(slot);
            assert!(b.min.x >= mp.min.x && b.max.x <= mp.max.x && b.min.y >= mp.min.y && b.max.y <= mp.max.y, "{slot:?}: {b:?} not in {mp:?}");
        }
    }

    #[test]
    fn armada_ii_controls_fit_the_artwork_at_each_window_aspect() {
        let slots: Vec<_> = (0..TABLE_ROWS).flat_map(|i| [
            Slot::SeatColour(i), Slot::SeatControl(i), Slot::SeatSide(i), Slot::SeatTeam(i), Slot::Palette(i),
        ]).chain([
            Slot::RandomColour, Slot::MapInfo, Slot::Preview, Slot::SelectMap,
            Slot::PreviewVisibility, Slot::StartMarkers, Slot::Fog, Slot::RandomPlacement,
            Slot::Resources, Slot::DefaultSettings, Slot::SaveSettings, Slot::LoadSettings,
            Slot::Advanced, Slot::SetupBack, Slot::Launch, Slot::SetupLoad,
        ]).collect();
        for avail in [Vec2::new(800.0, 600.0), Vec2::new(1920.0, 1080.0), Vec2::new(2560.0, 1080.0)] {
            let canvas = art_box(fit_box(avail));
            assert_eq!(canvas.x / DESIGN.x, canvas.y / DESIGN.y);
            assert!(canvas.cmple(avail).all());
            for (i, &slot) in slots.iter().enumerate() {
                let rect = armada_ii_region(slot).px(canvas);
                assert!(rect.min.cmpge(Vec2::ZERO).all() && rect.max.cmple(canvas).all(), "{slot:?}");
                for &other in &slots[..i] {
                    let other_rect = armada_ii_region(other).px(canvas);
                    assert!(rect.intersect(other_rect).is_empty(), "{slot:?} overlaps {other:?}");
                }
            }
        }
    }

    /// The dialog's controls lie in its panel and none covers another, in every layout that has them.
    #[test]
    fn the_options_of_the_armada_ii_family_stay_in_the_dialog_and_apart() {
        let slots = [
            Slot::AdvancedTitle, Slot::AdvancedResources, Slot::AdvancedOfficers, Slot::AdvancedTechLevel,
            Slot::AdvancedSpeed, Slot::AdvancedBuildTime, Slot::AdvancedDirectorsCut, Slot::AdvancedFerengi,
            Slot::AdvancedAutoSpecials, Slot::AdvancedMapDepth, Slot::AdvancedSlider(Slider::AiBuildTime),
            Slot::AdvancedSlider(Slider::AiResourceCost), Slot::AdvancedSlider(Slider::UnitCost),
            Slot::AdvancedClose, Slot::AdvancedCancel, Slot::AdvancedDefault,
        ];
        type Layout = (fn(Slot) -> Region, Region);
        let layouts: [Layout; 3] =
            [(armada_ii_region, ADVANCED_PANEL), (fleet_ops_region, FO_ADVANCED_PANEL), (region, ADVANCED_PANEL)];
        for (n, (place, panel)) in layouts.into_iter().enumerate() {
            let panel = panel.rect();
            for (i, &slot) in slots.iter().enumerate() {
                let r = place(slot).rect();
                assert!(panel.contains(r.min) && panel.contains(r.max), "{n} {slot:?}: {r:?} not in {panel:?}");
                for &other in &slots[..i] {
                    assert!(r.intersect(place(other).rect()).is_empty(), "{n} {slot:?} overlaps {other:?}");
                }
            }
        }
    }

    #[test]
    fn preview_points_stay_in_the_frame() {
        assert_eq!(preview_point((0.0, 0.0), (-10.0, -10.0), (10.0, 10.0)), (0.5, 0.5));
        assert_eq!(preview_point((99.0, -99.0), (-10.0, -10.0), (10.0, 10.0)), (1.0, 0.0));
        assert_eq!(preview_point((3.0, 3.0), (1.0, 1.0), (1.0, 1.0)), (0.5, 0.5));
    }

    #[test]
    fn armada_ii_single_player_cards_and_footer_fit_the_4x3_canvas() {
        let slots = [Slot::Card(0), Slot::Card(1), Slot::Card(2), Slot::Card(3), Slot::SpBack, Slot::SpLog, Slot::SpLoad];
        for avail in [Vec2::new(800.0, 600.0), Vec2::new(1920.0, 1080.0), Vec2::new(2560.0, 1080.0)] {
            let canvas = art_box(fit_box(avail));
            for (i, &slot) in slots.iter().enumerate() {
                let rect = armada_ii_region(slot).px(canvas);
                assert!(rect.min.cmpge(Vec2::ZERO).all() && rect.max.cmple(canvas).all(), "{avail:?} {slot:?}: {rect:?}");
                for &other in &slots[..i] {
                    let other_rect = armada_ii_region(other).px(canvas);
                    assert!(rect.intersect(other_rect).is_empty(), "{avail:?} {slot:?} overlaps {other:?}");
                }
            }
        }
    }
}
