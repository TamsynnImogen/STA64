//! Where the campaign screens keep their parts, as regions of the 800x600 design
//! screen (the box and the fit are [`stock::layout`](super::super::screens::stock::layout)'s).
//!
//! **Evidence.** The campaign *select* is Single Player's four cards; their regions are
//! `stock::layout::Slot::Card` (art rectangles measured on Armada II by Refit's bench,
//! [`Grade::Measured`]) and are reused here for the card controls. Everything below is
//! [`Grade::Arranged`], by evidence:
//!
//! - **Mission list.** The stock `do_missionSelect` is a dialog of one row per mission
//!   with confirmation at the left and Cancel at the right (read from the executable).
//!   STA64 adds the selected mission details and moves the controls to its full-screen footer;
//!   under a stock look the list is the narrow modal ([`slot_region`]) and OK starts the mission
//!   directly, with no briefing screen (the user's statement for Fleet Operations Roots; the
//!   other games were not measured).
//! - **Briefing and debrief.** Armada II has none: a won mission shows no screen of its
//!   own (`do_success_mission` only advances the counter; the Admiral's Log comes up after
//!   a win and its Done returns to Single Player), measured by Refit's bench. Both screens
//!   follow the plan's flow (UI-25), not a stock screen. Armada I and Fleet Operations
//!   were **not measured**; the same regions are used for every game.

use crate::frontend::screens::stock::layout::{Grade, Region};

/// Each control of the campaign screens, by what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CSlot {
    // Mission list.
    ListTitle,
    ListRows,
    ListDetails,
    ListBack,
    ListPlay,
    /// The conversion's progress or result line under the rows (LUA-15k); only while it has text.
    ListStatus,
    /// The conversion's button (Prepare missions, Convert again, Cancel); only where it applies.
    ListConvert,
    /// The button that replaces the scripts the player edited; only while there are some.
    ListReplace,
    // Briefing.
    BriefTitle,
    BriefText,
    BriefGoals,
    BriefBack,
    BriefStart,
    // Debrief.
    DebTitle,
    DebResult,
    DebText,
    DebLog,
    DebList,
    DebRetry,
    DebNext,
}

const fn a(x: f32, y: f32, w: f32, h: f32) -> Region {
    Region { x, y, w, h, grade: Grade::Arranged }
}

/// The region of `slot` in design pixels.
pub fn region(slot: CSlot) -> Region {
    match slot {
        CSlot::ListTitle | CSlot::BriefTitle | CSlot::DebTitle => a(0.0, 0.0, 800.0, 30.0),
        CSlot::ListRows => a(40.0, 50.0, 360.0, 440.0),
        CSlot::ListDetails => a(430.0, 50.0, 330.0, 440.0),
        CSlot::ListPlay | CSlot::BriefBack | CSlot::DebList => a(24.0, 560.0, 200.0, 34.0),
        CSlot::ListBack | CSlot::BriefStart | CSlot::DebNext => a(576.0, 560.0, 200.0, 34.0),
        CSlot::BriefText => a(40.0, 50.0, 720.0, 310.0),
        CSlot::BriefGoals => a(40.0, 370.0, 720.0, 170.0),
        CSlot::DebResult => a(40.0, 50.0, 720.0, 60.0),
        CSlot::DebText => a(40.0, 120.0, 720.0, 370.0),
        CSlot::DebLog => a(300.0, 515.0, 200.0, 34.0),
        CSlot::DebRetry | CSlot::ListConvert => a(300.0, 560.0, 200.0, 34.0),
        CSlot::ListStatus => a(40.0, 494.0, 720.0, 24.0),
        CSlot::ListReplace => a(576.0, 520.0, 200.0, 34.0),
    }
}

/// The mission list's regions under a stock look: a narrow modal, centred in the box, one
/// button per mission with OK left and Cancel right. The conversion's line and buttons and
/// the picked mission's state text sit between the rows and the buttons, so they stay reachable.
/// [`Grade::Arranged`]; the picture behind it is centred to match (`shell_art::sync_backdrop`).
fn modal_region(slot: CSlot) -> Option<Region> {
    Some(match slot {
        CSlot::ListTitle => a(240.0, 40.0, 320.0, 30.0),
        CSlot::ListRows => a(240.0, 76.0, 320.0, 270.0),
        CSlot::ListDetails => a(240.0, 352.0, 320.0, 90.0),
        CSlot::ListStatus => a(240.0, 446.0, 320.0, 22.0),
        CSlot::ListConvert => a(240.0, 472.0, 320.0, 28.0),
        CSlot::ListReplace => a(240.0, 504.0, 320.0, 28.0),
        CSlot::ListPlay => a(240.0, 540.0, 150.0, 30.0),
        CSlot::ListBack => a(410.0, 540.0, 150.0, 30.0),
        _ => return None,
    })
}

/// The region of `slot`, in the stock modal's arrangement when `modal` (mission list only).
pub fn slot_region(modal: bool, slot: CSlot) -> Region {
    modal.then(|| modal_region(slot)).flatten().unwrap_or_else(|| region(slot))
}

/// Fleet Operations / Armada II Select Mission modal regions on the 4:3 800x600 design screen, matching the
/// native 230:445 (= 345:668) aspect ratio of the Select Mission modal artwork (`268.6x520` centred).
pub const FO_MISSION_PANEL: Region = a(265.7, 40.0, 268.6, 520.0);

/// Stock Armada II's list window: the picture's own size at the fixed place the executable moves
/// the window to, left of the centre and not vertically centred (executable, static).
pub const A2_MISSION_PANEL: Region = a(270.0, 60.0, 230.0, 445.0);

/// Stock Armada I's list window: its picture's own size at the fixed place the executable moves
/// the window to on the 640x480 canvas, here on the 800x600 design screen (executable, static).
pub const A1_MISSION_PANEL: Region = a(224.0 * 1.25, 46.0 * 1.25, 192.0 * 1.25, 405.0 * 1.25);

/// How far Armada I's window stands below the centred place its regions were arranged for.
const A1_PANEL_DROP: f32 = 46.0 * 1.25 - 46.875;

/// The mission list's parts inside Armada II's window: the Fleet Operations arrangement, which
/// was made for the same picture drawn larger, brought to the window's own size and place.
/// [`Grade::Arranged`]: STA64's list has parts the original's has not.
pub fn a2_modal_region(slot: CSlot) -> Option<Region> {
    let (from, to) = (FO_MISSION_PANEL, A2_MISSION_PANEL);
    let (kx, ky) = (to.w / from.w, to.h / from.h);
    fo_modal_region(slot).map(|r| a(to.x + (r.x - from.x) * kx, to.y + (r.y - from.y) * ky, r.w * kx, r.h * ky))
}

pub fn a1_modal_region(slot: CSlot) -> Option<Region> {
    let r = match slot {
        CSlot::ListTitle => a(292.0, 54.0, 216.0, 26.0),
        CSlot::ListRows => a(292.0, 92.0, 216.0, 198.0),
        CSlot::ListDetails => a(292.0, 296.0, 216.0, 110.0),
        CSlot::ListStatus => a(292.0, 410.0, 216.0, 22.0),
        CSlot::ListConvert => a(292.0, 436.0, 216.0, 24.0),
        CSlot::ListReplace => a(292.0, 464.0, 216.0, 24.0),
        CSlot::ListPlay => a(288.0, 502.0, 104.0, 22.0),
        CSlot::ListBack => a(408.0, 502.0, 104.0, 22.0),
        _ => return None,
    };
    Some(Region { y: r.y + A1_PANEL_DROP, ..r })
}

pub fn fo_modal_region(slot: CSlot) -> Option<Region> {
    Some(match slot {
        CSlot::ListTitle => a(278.0, 52.0, 244.0, 28.0),
        CSlot::ListRows => a(278.0, 96.0, 244.0, 198.0),
        CSlot::ListDetails => a(278.0, 298.0, 244.0, 116.0),
        CSlot::ListStatus => a(278.0, 418.0, 244.0, 22.0),
        CSlot::ListConvert => a(278.0, 444.0, 244.0, 26.0),
        CSlot::ListReplace => a(278.0, 474.0, 244.0, 26.0),
        CSlot::ListPlay => a(278.0, 524.0, 114.0, 24.0),
        CSlot::ListBack => a(408.0, 524.0, 114.0, 24.0),
        _ => return None,
    })
}

/// What the mission list's confirm button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    /// Open STA64's briefing screen (kit layout).
    Briefing,
    /// Start the mission at once (stock look: OK goes straight to loading).
    Start,
    /// The button is shown disabled.
    Off,
}

/// The confirm button's action for a mission that is `startable` (ready) or `open` (not locked).
pub fn confirm(modal: bool, startable: bool, open: bool) -> Confirm {
    match (modal, startable, open) {
        (true, true, _) => Confirm::Start,
        (true, false, _) => Confirm::Off,
        (false, _, true) => Confirm::Briefing,
        (false, _, false) => Confirm::Off,
    }
}

/// The card regions of Single Player for `n` campaigns: Armada II's four are the
/// measured/arranged `Card` regions; a shell with more (Armada I's five) stacks
/// them in rows, arranged.
pub fn card_region(i: usize, n: usize) -> Region {
    if n <= 4 {
        crate::frontend::screens::stock::layout::region(crate::frontend::screens::stock::layout::Slot::Card(i))
    } else {
        let pitch = 520.0 / n as f32;
        a(150.0, 20.0 + pitch * i as f32, 500.0, pitch - 10.0)
    }
}

/// Which slots a screen has, for the layout tests.
#[cfg(test)]
pub fn slots_of(screen: crate::frontend::screens::Screen) -> &'static [CSlot] {
    use crate::frontend::screens::Screen;
    match screen {
        Screen::Missions => &[CSlot::ListTitle, CSlot::ListRows, CSlot::ListDetails, CSlot::ListBack, CSlot::ListPlay],
        Screen::Briefing => &[CSlot::BriefTitle, CSlot::BriefText, CSlot::BriefGoals, CSlot::BriefBack, CSlot::BriefStart],
        Screen::Debrief => &[CSlot::DebTitle, CSlot::DebResult, CSlot::DebText, CSlot::DebList, CSlot::DebRetry, CSlot::DebNext],
        _ => &[],
    }
}

#[cfg(test)]
mod modal_tests {
    use super::*;

    const LIST: [CSlot; 8] = [CSlot::ListTitle, CSlot::ListRows, CSlot::ListDetails, CSlot::ListStatus, CSlot::ListConvert, CSlot::ListReplace, CSlot::ListPlay, CSlot::ListBack];

    #[test]
    fn modal_is_narrow_centred_and_inside_the_design_screen() {
        for slot in LIST {
            let r = slot_region(true, slot);
            assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 800.0 && r.y + r.h <= 600.0, "{slot:?}");
            assert!(r.w <= 320.0, "{slot:?} is narrow");
        }
        let (ok, cancel) = (slot_region(true, CSlot::ListPlay), slot_region(true, CSlot::ListBack));
        assert!(ok.x < cancel.x, "OK left, Cancel right");
        assert_eq!((ok.x + cancel.x + cancel.w) / 2.0, 400.0, "buttons centred");
        let rows = slot_region(true, CSlot::ListRows);
        assert_eq!(rows.x + rows.w / 2.0, 400.0);
    }

    #[test]
    fn modal_regions_do_not_overlap() {
        for (i, &x) in LIST.iter().enumerate() {
            for &y in &LIST[i + 1..] {
                let (a, b) = (slot_region(true, x), slot_region(true, y));
                let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(apart, "{x:?} overlaps {y:?}");
            }
        }
    }

    #[test]
    fn kit_layout_keeps_its_regions() {
        assert_eq!(slot_region(false, CSlot::ListRows), region(CSlot::ListRows));
    }

    #[test]
    fn stock_ok_starts_directly_and_the_kit_goes_through_the_briefing() {
        assert_eq!(confirm(true, true, true), Confirm::Start);
        assert_eq!(confirm(true, false, true), Confirm::Off, "a blocked mission cannot start");
        assert_eq!(confirm(false, true, true), Confirm::Briefing);
        assert_eq!(confirm(false, false, true), Confirm::Briefing, "the kit shows a blocked briefing as before");
        assert_eq!(confirm(false, false, false), Confirm::Off);
    }
}
