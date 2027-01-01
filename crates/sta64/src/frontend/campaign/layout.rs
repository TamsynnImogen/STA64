//! Where the campaign screens keep their parts, as regions of the 800x600 design
//! screen (the box and the fit are [`stock::layout`](super::super::screens::stock::layout)'s).
//!
//! **Evidence.** The campaign *select* is Single Player's four cards; their regions are
//! `stock::layout::Slot::Card` (art rectangles measured on Armada II by Refit's bench,
//! [`Grade::Measured`]) and are reused here for the card controls. Everything below is
//! [`Grade::Arranged`], by evidence:
//!
//! - **Mission list.** Under a stock look it is the original's window ([`stock_list`]): a
//!   heading, one row button per mission that can be reached, confirmation at the left and Cancel
//!   at the right, and nothing else; the confirmation starts the mission. The rectangles of
//!   Armada I and Armada II are the executables' (static, [`Grade::Executable`]); Roots draws the same dialog with its own
//!   picture and proportions (measured on the running original), here on the centred picture ([`Grade::Arranged`]).
//!   Fleet Operations 3.x and 4 have no Single Player screen in the original (their hook hides it),
//!   so a mod of theirs that has missions gets the same window. STA64's own layout keeps the full
//!   screen list with the selected mission's details and goes through its briefing screen.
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
        CSlot::DebRetry => a(300.0, 560.0, 200.0, 34.0),
    }
}

const fn m(x: f32, y: f32, w: f32, h: f32) -> Region {
    Region { x, y, w, h, grade: Grade::Executable }
}

/// Fleet Operations / Roots Select Mission window on the 4:3 800x600 design screen: the Armada II
/// picture (230:445) drawn larger and centred.
pub const FO_MISSION_PANEL: Region = a(265.7, 40.0, 268.6, 520.0);

/// Stock Armada II's list window: the picture's own size at the fixed place the executable moves
/// the window to, left of the centre and not vertically centred (executable, static).
pub const A2_MISSION_PANEL: Region = m(270.0, 60.0, 230.0, 445.0);

/// Stock Armada I's list window: its picture's own size at the fixed place the executable moves
/// the window to on the 640x480 canvas, here on the 800x600 design screen (executable, static).
pub const A1_MISSION_PANEL: Region = m(224.0 * 1.25, 46.0 * 1.25, 192.0 * 1.25, 405.0 * 1.25);

/// The game whose mission list window is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StockList {
    Armada1,
    Armada2,
    /// The Armada II dialog with the family's own picture and proportions, centred.
    FleetOps,
}

/// The parts of a stock mission list window, in design pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListPlan {
    pub panel: Region,
    /// The heading: a text in the Armada II window, a picture in Armada I's.
    pub title: Region,
    /// The first row button; the rows follow downwards at `pitch`.
    pub row: Region,
    pub pitch: f32,
    /// How many rows the window has room for; a campaign with more scrolls.
    pub rows: usize,
    pub ok: Region,
    pub cancel: Region,
}

impl ListPlan {
    /// The area the rows are listed in.
    pub fn rows_area(&self) -> Region {
        Region { h: self.pitch * (self.rows as f32 - 1.0) + self.row.h, ..self.row }
    }
}

/// The window of `list`. Every rectangle of Armada I and II is the executable's (static); the
/// Fleet Operations family's parts are where the running original (Roots) draws them in its window (measured on a frame).
pub fn stock_list(list: StockList) -> ListPlan {
    // Rectangles inside the window, on the game's own canvas; `k` brings that canvas to the design screen.
    let plan = |panel: Region, k: f32, title: [f32; 4], row: [f32; 4], pitch: f32, rows: usize, ok: [f32; 4], cancel: [f32; 4]| {
        let at = |[x, y, w, h]: [f32; 4]| Region { x: panel.x + x * k, y: panel.y + y * k, w: w * k, h: h * k, grade: panel.grade };
        ListPlan { panel, title: at(title), row: at(row), pitch: pitch * k, rows, ok: at(ok), cancel: at(cancel) }
    };
    match list {
        StockList::Armada1 => plan(A1_MISSION_PANEL, 1.25, [19.0, 29.0, 152.0, 16.0], [10.0, 100.0, 172.0, 17.0], 27.0, 6, [4.0, 340.0, 83.0, 17.0], [104.0, 340.0, 83.0, 17.0]),
        StockList::Armada2 => plan(A2_MISSION_PANEL, 1.0, [30.0, 15.0, 152.0, 16.0], [29.0, 64.0, 173.0, 17.0], 32.0, 10, [8.0, 413.0, 104.0, 22.0], [118.0, 413.0, 104.0, 22.0]),
        // In pixels of the running original's window, whose picture is this wide.
        StockList::FleetOps => plan(FO_MISSION_PANEL, FO_MISSION_PANEL.w / 344.0, [45.0, 15.0, 254.0, 26.0], [42.0, 73.0, 260.0, 26.0], 40.0, 10, [19.0, 622.0, 116.0, 22.0], [211.0, 622.0, 116.0, 22.0]),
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
mod stock_list_tests {
    use super::*;

    const LISTS: [StockList; 3] = [StockList::Armada1, StockList::Armada2, StockList::FleetOps];

    #[test]
    fn every_part_lies_inside_its_window_and_the_window_on_the_screen() {
        for list in LISTS {
            let p = stock_list(list);
            assert!(p.panel.x >= 0.0 && p.panel.y >= 0.0 && p.panel.x + p.panel.w <= 800.0 && p.panel.y + p.panel.h <= 600.0, "{list:?}");
            for (name, r) in [("title", p.title), ("rows", p.rows_area()), ("ok", p.ok), ("cancel", p.cancel)] {
                assert!(r.x >= p.panel.x && r.y >= p.panel.y && r.x + r.w <= p.panel.x + p.panel.w + 0.01 && r.y + r.h <= p.panel.y + p.panel.h + 0.01, "{list:?} {name}");
            }
        }
    }

    #[test]
    fn heading_rows_and_buttons_follow_each_other_downwards() {
        for list in LISTS {
            let p = stock_list(list);
            let rows = p.rows_area();
            assert!(p.title.y + p.title.h <= rows.y, "{list:?}: heading above the rows");
            assert!(rows.y + rows.h <= p.ok.y, "{list:?}: rows above the buttons");
            assert!(p.ok.x + p.ok.w <= p.cancel.x, "{list:?}: confirmation left, Cancel right");
            assert_eq!(p.ok.y, p.cancel.y, "{list:?}");
            assert!(p.pitch > p.row.h, "{list:?}: rows do not touch");
        }
    }

    #[test]
    fn the_stock_windows_stand_where_the_executables_put_them() {
        let a2 = stock_list(StockList::Armada2);
        assert_eq!((a2.panel.x, a2.panel.y, a2.panel.w, a2.panel.h), (270.0, 60.0, 230.0, 445.0));
        assert_eq!((a2.row.x, a2.row.y, a2.row.w, a2.row.h, a2.pitch, a2.rows), (299.0, 124.0, 173.0, 17.0, 32.0, 10));
        assert_eq!((a2.ok.x, a2.ok.y, a2.cancel.x), (278.0, 473.0, 388.0));
        // Armada I's canvas is 640x480: every number is its own times 800/640.
        let a1 = stock_list(StockList::Armada1);
        assert_eq!((a1.panel.x, a1.panel.y), (280.0, 57.5));
        assert_eq!((a1.row.x, a1.row.y, a1.row.w, a1.pitch, a1.rows), (292.5, 182.5, 215.0, 33.75, 6));
        assert_eq!((a1.ok.x, a1.ok.y, a1.cancel.x), (285.0, 482.5, 410.0));
    }

    #[test]
    fn the_fleet_operations_window_is_centred_with_the_armada_two_rows_closer_together() {
        let (fo, a2) = (stock_list(StockList::FleetOps), stock_list(StockList::Armada2));
        assert_eq!(fo.rows, a2.rows);
        assert!(fo.pitch / fo.row.h < a2.pitch / a2.row.h);
        for (left, right) in [(fo.panel, fo.panel), (fo.row, fo.row), (fo.ok, fo.cancel)] {
            assert!(((left.x + right.x + right.w) / 2.0 - 400.0).abs() < 1.5, "{left:?} {right:?}");
        }
    }

    #[test]
    fn the_kit_list_keeps_its_regions() {
        assert_eq!(region(CSlot::ListRows).w, 360.0);
        assert!(slots_of(crate::frontend::screens::Screen::Missions).contains(&CSlot::ListDetails));
    }
}
