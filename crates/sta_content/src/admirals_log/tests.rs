//! Invented layouts: every number and path below is made up for the test.

use sta_vfs::Vfs;

use super::*;

const LAYOUT: &str = r#"
adlogbg = "art\\frame\\Window.bmp"; trailing words
TABRECT1 = 40 10 50 30
betweenTabSpace = 4
tabBmp_0 = "art\tab0.bmp"
tabBmpH_7 = "art/tab7_on.bmp"
playerButtonRect1 = 5 100 90 40
interPlayerHeight = 3
playerButton = "art\button.bmp"
playerButtonH = "art\button_on.bmp"
buttonTextColor = 0.5 0.25 1.0
generalTextColor = 2.0 -1 0.5
dialogWinRect = 100 50 400 300
betweenPlayerSpace = 6
saveButtonRect = 300 370 60 12
doneButtonRect = 380 370 60 12
gamePtsHeaderRect = 10 20 30 15
militaryHeaderRect = 50 25 40 10
economyHeaderRect = 0 0 0 0
scienceHeaderRect = 120 20 30 15
totalScoreHeaderRect = 160 20 30 15
player1ScoreData = 999 999 999 22
player2ScoreData = 1 1 1 77
vertOverlayRect_0 = 1 2 3 4
vertOverlayRect_1 = 5 6 7 8
vertOverlayRect_2 = 9 9 9 9
horzOverlayRect_1 = 10 11 12 13
verticalOverlay = "art\v.bmp"
OrionsRaceIcon = "art\orion.bmp"
orionsraceiconh = "art\orion_on.bmp"
"#;

fn layout() -> LogLayout {
    LogLayout::parse(&sta_odf::resolve("log.odf", &mut |_| Some(LAYOUT.to_owned())).unwrap())
}

#[test]
fn tabs_step_right_by_width_and_gap() {
    let l = layout();
    assert_eq!(l.tab(0), Rect { x: 40, y: 10, w: 50, h: 30 });
    assert_eq!(l.tab(3), Rect { x: 40 + 3 * 54, y: 10, w: 50, h: 30 });
    assert_eq!(l.tab_art[0].as_deref(), Some("art/tab0.bmp"));
    assert_eq!(l.tab_art_current[7].as_deref(), Some("art/tab7_on.bmp"));
    assert_eq!(l.tab_art[1], None, "an absent tab bitmap draws nothing");
}

#[test]
fn player_buttons_step_down_by_height_and_gap() {
    let l = layout();
    assert_eq!(l.player_button(0), Rect { x: 5, y: 100, w: 90, h: 40 });
    assert_eq!(l.player_button(2), Rect { x: 5, y: 100 + 2 * 43, w: 90, h: 40 });
}

#[test]
fn table_columns_follow_the_headers_and_rows_use_only_the_height() {
    let l = layout();
    let score = &l.tables[0];
    assert_eq!(score.row_height, 22, "only index 1's height");
    // Every header label sits on the first header's line, with its own x, width and height.
    assert_eq!(score.header(1), Rect { x: 50, y: 20, w: 40, h: 10 });
    // First row: below the first header by the gap; next rows step by height plus gap.
    assert_eq!(score.cell(0, 0, l.between_player_space), Rect { x: 10, y: 20 + 15 + 6, w: 30, h: 22 });
    assert_eq!(score.cell(2, 3, l.between_player_space), Rect { x: 120, y: 41 + 2 * 28, w: 30, h: 22 });
}

#[test]
fn a_null_header_is_a_zero_width_column() {
    let l = layout();
    assert_eq!(l.tables[0].cell(0, 2, l.between_player_space).w, 0);
    assert_eq!(l.tables[0].header(2).w, 0);
}

#[test]
fn fixed_column_counts_per_table_screen() {
    let l = layout();
    assert_eq!(l.tables.iter().map(|t| t.headers.len()).collect::<Vec<_>>(), [5, 4, 6]);
}

#[test]
fn absent_keys_take_the_engine_defaults() {
    let l = LogLayout::parse(&sta_odf::resolve("log.odf", &mut |_| Some(String::new())).unwrap());
    assert_eq!(l.background, DEFAULT_BACKGROUND);
    assert_eq!((l.tab_rect, l.dialog_rect, l.player_button_rect), (Rect::default(), Rect::default(), Rect::default()));
    assert_eq!((l.between_tab_space, l.inter_player_height, l.between_player_space), (0, 0, 0));
    assert_eq!((l.button_text_colour, l.general_text_colour), ([0.0; 3], [0.0; 3]));
    assert!(l.screen_backgrounds.iter().all(Option::is_none));
    assert_eq!(l.tables[1].row_height, 0);
}

#[test]
fn values_parse_as_the_engine_reads_them() {
    let l = layout();
    assert_eq!(l.background, "art/frame/Window.bmp", "doubled separators collapse, words after the quote are ignored");
    assert_eq!(l.button_text_colour, [0.5, 0.25, 1.0]);
    assert_eq!(l.general_text_colour, [2.0, -1.0, 0.5], "the label colour is kept as written");
    assert_eq!(l.save_rect, Rect { x: 300, y: 370, w: 60, h: 12 });
}

#[test]
fn only_the_first_two_overlay_rectangles_are_read() {
    let l = layout();
    assert_eq!(l.vertical_overlay_rects, [Rect { x: 1, y: 2, w: 3, h: 4 }, Rect { x: 5, y: 6, w: 7, h: 8 }]);
    assert_eq!(l.horizontal_overlay_rects, [Rect::default(), Rect { x: 10, y: 11, w: 12, h: 13 }]);
    assert_eq!(l.vertical_overlay.as_deref(), Some("art/v.bmp"));
    assert_eq!(l.horizontal_overlay, None);
}

#[test]
fn race_icons_are_looked_up_by_race_name_without_case() {
    let l = layout();
    assert_eq!(l.race_icon("Orions", false), Some("art/orion.bmp"));
    assert_eq!(l.race_icon("orions", true), Some("art/orion_on.bmp"));
    assert_eq!(l.race_icon("tholians", false), None);
}

fn install(files: &[(&str, &str)]) -> (std::path::PathBuf, Vfs) {
    let d = std::env::temp_dir().join(format!("sta_adlog_{}_{}", std::process::id(), files.len()));
    let _ = std::fs::remove_dir_all(&d);
    for (p, text) in files {
        let p = d.join(p);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    let vfs = Vfs::mount_install(&d, None).unwrap();
    (d, vfs)
}

#[test]
fn the_layout_is_found_in_any_odf_folder_for_the_profiles_with_a_log() {
    let (dir, vfs) = install(&[("Data/odf/anywhere/deeper/ADMIRALSLOG.ODF", "dialogWinRect = 1 2 3 4\n")]);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let l = LogLayout::load(&vfs, profile).unwrap_or_else(|| panic!("{profile:?} reads the layout"));
        assert_eq!(l.dialog_rect, Rect { x: 1, y: 2, w: 3, h: 4 });
    }
    for profile in [Profile::Sta1Classic, Profile::Native] {
        assert_eq!(LogLayout::load(&vfs, profile), None, "{profile:?} has no log");
    }
    let _ = std::fs::remove_dir_all(dir);
}

// The individual screens (LOG-B). Every number and name is invented.

const SCREENS_LAYOUT: &str = r#"
shipFilterButtonRect = 20 8 60 14
filterButtonSpace = 3
filterButton = "art\f.bmp"
filterButtonH = "art\f_on.bmp"
ship1Data = 110 40 200 99
ship1Image = 12 777 70 777
barHeight = 7
topBarY = 33
bottomY = 300
individualBarThin = "art\bar.bmp"
battleTitleHeaderRect = 10 5 80 10
battleFleetsHeaderRect = 100 6 50 10
battleAlliedHeaderRect = 160 7 50 10
battleEnemyHeaderRect = 220 8 50 10
battle1Data = 1 55 2 3
battleTopY = 44
classHeaderRect = 10 20 90 12
stardateHeaderRect = 110 21 40 12
builtHeaderRect = 160 22 40 12
lostHeaderRect = 210 23 40 12
classHeaderX = 4
stardateHeaderX = 104
builtHeaderX = 154
lostHeaderX = 204
sortButtonRect = 999 999 30 11
sortButton = "art\s.bmp"
ship1ClassData = 1 60 2 18
buildTopY = 50
tallyClassHeaderRect = 10 5 60 10
tallyBuiltHeaderRect = 80 5 30 10
tallyLostHeaderRect = 120 5 30 10
tallyKillsHeaderRet = 160 5 30 10
tallyDestroyedHeaderRect = 200 5 30 10
tally1Data = 3 70 4 21
tallyEffectivenessRect = 10 200 300 60
shipsArrowUpRect = 330 40 16 16
shipsArrowDownRect = 330 280 16 16
shipsScrollAreaRect = 330 56 16 224
SCROLL_UP_BUTTON_NORMAL = "art\up.bmp"
SCROLL_UP_BUTTON_OVER = "art\up_o.bmp"
SCROLL_UP_BUTTON_DOWN = "art\up_d.bmp"
SCROLL_TAB_NORMAL = "art\tab.bmp"
SCROLL_TAB_DOWN = "art\tab_d.bmp"
SCROLL_TAB_WIDTH = 12
SCROLL_TAB_HEIGHT = 20
"#;

fn screens() -> individual::IndividualLayout {
    LogLayout::parse(&sta_odf::resolve("log.odf", &mut |_| Some(SCREENS_LAYOUT.to_owned())).unwrap()).individual
}

#[test]
fn filter_buttons_step_right_by_width_and_gap_with_a_default_gap() {
    let s = screens();
    assert_eq!(individual::filter_button(s.ships.filter_first, s.ships.filter_space, 0), Rect { x: 20, y: 8, w: 60, h: 14 });
    assert_eq!(individual::filter_button(s.ships.filter_first, s.ships.filter_space, 5).x, 20 + 5 * 63);
    let empty = LogLayout::parse(&sta_odf::resolve("log.odf", &mut |_| Some(String::new())).unwrap()).individual;
    assert_eq!(empty.ships.filter_space, individual::DEFAULT_FILTER_SPACE);
}

#[test]
fn the_ship_class_word_rules() {
    use individual::ShipClass::*;
    // Absent word: the smallest craft; a starbase is the station word whatever the ODF says; an
    // unknown word keeps the default.
    assert_eq!(individual::ShipClass::of_craft(None, false), Scout);
    assert_eq!(individual::ShipClass::of_craft(Some("cruiser"), true), Station);
    assert_eq!(individual::ShipClass::of_craft(Some("Made_Up"), false), Scout);
    assert_eq!(individual::ShipClass::of_craft(Some("FRIGATE"), false), Frigate);
}

#[test]
fn each_filter_button_covers_one_or_two_words_and_the_last_takes_the_rest() {
    use individual::{ShipClass::*, filter_shows};
    let all = [Assault, Battleship, Cruiser, Destroyer, Frigate, Scout, Cargo, Colony, Construction, Mining, Repair, Special, Station];
    for class in all {
        assert!(filter_shows(0, class), "button 0 shows everything");
        let covering: Vec<usize> = (1..individual::FILTER_BUTTONS).filter(|&b| filter_shows(b, class)).collect();
        assert_eq!(covering.len(), 1, "{class:?} is in exactly one group button");
    }
    assert!(filter_shows(1, Assault) && filter_shows(1, Cruiser));
    assert!(filter_shows(2, Battleship));
    assert!(filter_shows(3, Destroyer) && filter_shows(3, Frigate));
    assert!(filter_shows(4, Special));
    assert!([Scout, Cargo, Colony, Construction, Mining, Repair, Station].into_iter().all(|c| filter_shows(5, c)));
}

#[test]
fn entries_stack_by_the_larger_of_picture_and_text_then_divider_and_gap() {
    let s = screens();
    assert_eq!(s.bar_height, 7);
    // Entry 0: 2 lines (32) over a 50 tall picture -> 50; entry 1: 4 lines (64) over a 10 tall picture -> 64.
    let (placed, end) = individual::stack(s.ships.first_y, &[(2, 50), (4, 10)], 2, s.bar_height);
    assert_eq!(placed[0], individual::Placed { y: 40, height: 50, divider_y: 90 });
    assert_eq!(placed[1], individual::Placed { y: 90 + 2 + 7, height: 64, divider_y: 99 + 64 });
    assert_eq!(end, 99 + 64 + 2 + 7);
    // Only x and width of the picture rectangle and of the text rectangle are read.
    assert_eq!((s.ships.text_x, s.ships.text_w, s.ships.image_x, s.ships.image_w), (110, 200, 12, 70));
}

#[test]
fn the_clip_bounds_and_their_defaults() {
    let s = screens();
    assert_eq!((s.ships_top(), s.bottom_y, s.battles.top_y, s.build.top_y), (33, 300, 44, 50));
    let empty = LogLayout::parse(&sta_odf::resolve("log.odf", &mut |_| Some("ship1Data = 0 80 10 10\n".to_owned())).unwrap()).individual;
    assert_eq!(empty.ships_top(), 75, "just above the first data row");
    assert_eq!((empty.bottom_y, empty.battles.top_y, empty.build.top_y, empty.bar_height), (500, 10, 10, 4));
}

#[test]
fn scroll_range_and_slider_follow_the_area() {
    let s = screens();
    assert_eq!(individual::scroll_max(500, 33, 300), 200);
    assert_eq!(individual::scroll_max(200, 33, 300), 0);
    let area = s.ships.scroll.area;
    assert_eq!(individual::scroll_tab(area, 12, 20, 0, 200), Rect { x: 330 + 2, y: 56, w: 12, h: 20 });
    assert_eq!(individual::scroll_tab(area, 12, 20, 200, 200).y, 56 + 204);
    assert_eq!(individual::scroll_tab(area, 12, 20, 100, 200).y, 56 + 102);
    assert_eq!(individual::scroll_tab(area, 12, 20, 5, 0).y, 56, "no range: the slider rests at the top");
    assert_eq!((s.scroll_art.tab_w, s.scroll_art.tab_h), (12, 20));
    assert_eq!(s.scroll_art.up[1].as_deref(), Some("art/up_o.bmp"));
    assert_eq!(s.scroll_art.down, [None, None, None]);
}

#[test]
fn the_slider_pressed_art_key_is_read_by_nothing() {
    // The parsed art holds the normal slider only; the pressed key has no field.
    let s = screens();
    assert_eq!(s.scroll_art.tab.as_deref(), Some("art/tab.bmp"));
}

#[test]
fn sort_buttons_use_the_header_x_keys_and_only_the_size_of_their_rectangle() {
    let s = screens();
    assert_eq!(s.sort_button(0), Rect { x: 4, y: 20, w: 30, h: 11 });
    assert_eq!(s.sort_button(3), Rect { x: 204, y: 20, w: 30, h: 11 });
    assert_eq!((s.build.first_y, s.build.row_height), (60, 18), "only y and height of the class data rectangle");
}

#[test]
fn battle_and_tally_columns_use_the_header_rectangles() {
    let s = screens();
    assert_eq!(s.battles.columns[2], Rect { x: 160, y: 7, w: 50, h: 10 });
    assert_eq!(s.battles.first_y, 55);
    assert_eq!(s.tally.columns[3], Rect { x: 160, y: 5, w: 30, h: 10 }, "the misspelled kills key");
    assert_eq!((s.tally.first_y, s.tally.row_height), (70, 21));
    assert_eq!(s.tally.effectiveness, Rect { x: 10, y: 200, w: 300, h: 60 });
}

#[test]
fn build_rows_sort_by_each_key_in_both_directions() {
    use individual::{BuildRow, BuildSort, SortKey, sort_rows};
    let row = |class: &str, stardate, built, lost| BuildRow { class: class.into(), stardate, built, lost };
    let mut rows = vec![row("beta", 30, 2, 9), row("Alpha", 50, 5, 1), row("gamma", 10, 5, 4)];
    let order = |rows: &[BuildRow]| rows.iter().map(|r| r.class.clone()).collect::<Vec<_>>();
    let mut by = |key, ascending| { sort_rows(&mut rows, BuildSort { key, ascending }); order(&rows) };
    assert_eq!(by(SortKey::Class, true), ["Alpha", "beta", "gamma"]);
    assert_eq!(by(SortKey::Class, false), ["gamma", "beta", "Alpha"]);
    assert_eq!(by(SortKey::Stardate, true), ["gamma", "beta", "Alpha"]);
    assert_eq!(by(SortKey::Stardate, false), ["Alpha", "beta", "gamma"]);
    assert_eq!(by(SortKey::Built, true), ["beta", "Alpha", "gamma"], "fewest first, equal rows by class");
    assert_eq!(by(SortKey::Built, false), ["Alpha", "gamma", "beta"], "most first, equal rows by class");
    assert_eq!(by(SortKey::Lost, true), ["Alpha", "gamma", "beta"]);
    assert_eq!(by(SortKey::Lost, false), ["beta", "gamma", "Alpha"]);
}

#[test]
fn the_build_screen_opens_by_date_ascending_and_a_second_press_turns_it_round() {
    use individual::{BuildSort, SortKey};
    let open = BuildSort::default();
    assert_eq!(open, BuildSort { key: SortKey::Stardate, ascending: true });
    let turned = open.pressed(SortKey::Stardate);
    assert_eq!(turned, BuildSort { key: SortKey::Stardate, ascending: false });
    assert_eq!(turned.pressed(SortKey::Lost), BuildSort { key: SortKey::Lost, ascending: false }, "another column keeps the direction");
    assert_eq!(turned.pressed(SortKey::Lost).pressed(SortKey::Lost), BuildSort { key: SortKey::Lost, ascending: true });
}

#[test]
fn a_dragged_slider_moves_the_list_by_whole_lines() {
    // 204 pixels of travel over 13 lines (200 pixels of list, the last line cut).
    let dragged = |start, by| individual::scroll_dragged(start, by, 224, 20, 200);
    assert_eq!(dragged(0, 15), 0, "less than a line's travel");
    assert_eq!(dragged(0, 16), individual::LINE_HEIGHT);
    assert_eq!(dragged(0, 102), 6 * individual::LINE_HEIGHT);
    assert_eq!(dragged(96, -32), 96 - 2 * individual::LINE_HEIGHT);
    assert_eq!(dragged(96, 204), 200, "no further than the end");
    assert_eq!(dragged(96, -204), 0);
    assert_eq!(individual::scroll_dragged(40, 50, 20, 20, 200), 40, "a slider as tall as its area does not move");
    assert_eq!(individual::scroll_dragged(0, 50, 224, 20, 0), 0, "nothing to scroll");
}

#[test]
fn the_ship_picture_is_looked_up_by_the_base_odf_name() {
    assert_eq!(individual::ship_image_path("Made_Up_Hull"), format!("{}/made_up_hull.bmp", individual::SHIP_IMAGE_DIR));
}

const TIMELINE_LAYOUT: &str = r#"
timeLineArea = 10 20 300 100
timeLineTextArea = 10 5 200 14
timeLineBattlesArea = 60 130 100 14
timeLinePlanetArea = 200 130 100 14
timeLineBattlesIconArea = 20 125 26 26
timeLinePlanetIconArea = 160 125 26 26
timelineBattlesIcon = "art\made_up_battle.bmp"
timelinePlanetIcon = "art\made_up_planet.bmp"
"#;

fn timeline_layout(text: &str) -> timeline::TimelineLayout {
    LogLayout::parse(&sta_odf::resolve("log.odf", &mut |_| Some(text.to_owned())).unwrap()).timeline
}

#[test]
fn the_timeline_keys_name_the_graph_the_legend_and_the_icons() {
    let t = timeline_layout(TIMELINE_LAYOUT);
    assert_eq!(t.area, Rect { x: 10, y: 20, w: 300, h: 100 });
    assert_eq!(t.text_area, Rect { x: 10, y: 5, w: 200, h: 14 });
    assert_eq!(t.battles_icon_area, Rect { x: 20, y: 125, w: 26, h: 26 });
    assert_eq!(t.planet_icon_area, Rect { x: 160, y: 125, w: 26, h: 26 });
    assert_eq!(t.battles_icon.as_deref(), Some("art/made_up_battle.bmp"));
    assert!(t.has_planets());
}

#[test]
fn absent_planet_keys_mean_no_planet_icons_or_legend() {
    let t = timeline_layout(&TIMELINE_LAYOUT.replace("timelinePlanetIcon", "unrelated"));
    assert!(!t.has_planets());
    assert!(t.battles_icon.is_some());
    assert_eq!(timeline_layout("").area, Rect::default(), "an empty layout is all null rectangles");
}

#[test]
fn bands_round_on_their_own_and_the_last_seat_closes_the_column() {
    // 1/3 of 100 rounds to 33 for each of the first two; the last seat takes the rest.
    assert_eq!(timeline::stack_column(100, &[1, 1, 1]), Some(vec![(0, 33), (33, 66), (66, 100)]));
    assert_eq!(timeline::stack_column(10, &[3, 1]), Some(vec![(0, 8), (8, 10)]), "7.5 rounds up");
    // The last seat in order closes the column even with no strength.
    assert_eq!(timeline::stack_column(10, &[1, 0]), Some(vec![(0, 10), (10, 10)]));
    assert_eq!(timeline::stack_column(10, &[0, 1]), Some(vec![(0, 0), (0, 10)]));
    assert_eq!(timeline::stack_column(10, &[1, 0, 0]), Some(vec![(0, 10), (10, 10), (10, 10)]), "the last seat closes at the bottom");
}

#[test]
fn bands_fill_the_column_and_no_strength_draws_nothing() {
    for height in [1, 7, 100, 101] {
        for strengths in [vec![1, 1, 1], vec![5, 0, 3, 9], vec![1, 2], vec![0, 0, 7], vec![1_000_000, 1, 1]] {
            let bands = timeline::stack_column(height, &strengths).unwrap();
            assert_eq!((bands[0].0, bands.last().unwrap().1), (0, height), "{strengths:?} over {height}");
            assert!(bands.windows(2).all(|w| w[0].1 == w[1].0 && w[0].0 <= w[0].1));
        }
    }
    assert_eq!(timeline::stack_column(50, &[0, 0]), None);
    assert_eq!(timeline::stack_column(50, &[]), None);
}

#[test]
fn a_column_shows_the_snapshot_at_its_share_of_the_width_rounded_down() {
    use timeline::snapshot_of;
    // Three snapshots over 9 columns: three columns each.
    assert_eq!((0..9).map(|c| snapshot_of(c, 9, 3)).collect::<Vec<_>>(), [0, 0, 0, 1, 1, 1, 2, 2, 2]);
    // More snapshots than columns: some are never shown, and the last column does not show the last.
    assert_eq!((0..3).map(|c| snapshot_of(c, 3, 10)).collect::<Vec<_>>(), [0, 3, 6]);
    assert_eq!(snapshot_of(5, 10, 1), 0);
    assert_eq!(snapshot_of(5, 10, 0), 0);
}

fn area() -> Rect {
    Rect { x: 40, y: 20, w: 100, h: 60 }
}

#[test]
fn an_icon_sits_left_of_its_column_on_the_middle_of_the_seats_band() {
    // Two seats, one snapshot at time 10, even strength: bands 0..30 and 30..60.
    let icons = timeline::icons(area(), &[10], &[vec![1, 1]], &[vec![], vec![5]], &[vec![], vec![]]);
    // The seat's first event is due in column 0: left = 40 + 0 - 26 = 14.
    assert_eq!(icons, [timeline::Icon { battle: false, rect: Rect { x: 14 - 40, y: 45 - 13, w: 26, h: 26 } }]);
}

#[test]
fn a_left_edge_under_the_minimum_is_raised_in_dialog_coordinates() {
    let icons = timeline::icons(area(), &[10], &[vec![1]], &[vec![1]], &[vec![]]);
    // 40 - 26 = 14 is fine; with the graph at x = 20 the left edge is -6 and becomes 13.
    assert_eq!(icons[0].rect.x, 14 - 40);
    let near = Rect { x: 20, ..area() };
    assert_eq!(timeline::icons(near, &[10], &[vec![1]], &[vec![1]], &[vec![]])[0].rect.x, 13 - 20);
}

#[test]
fn a_column_takes_one_event_per_seat_and_only_when_the_snapshot_is_late_enough() {
    // Snapshots at 10 and 20 over 100 columns; events at 15 and 16 are due from the second snapshot (column 50).
    let icons = timeline::icons(area(), &[10, 20], &[vec![1], vec![1]], &[vec![15, 16]], &[vec![]]);
    let columns: Vec<i32> = icons.iter().map(|i| i.rect.x + 40 + 26 - 40).collect();
    assert_eq!(columns, [50, 51], "one per column");
    // An event after every snapshot never shows.
    assert!(timeline::icons(area(), &[10, 20], &[vec![1], vec![1]], &[vec![25]], &[vec![]]).is_empty());
}

#[test]
fn a_column_without_strength_takes_its_events_and_loses_their_icons() {
    // Fifty columns without strength, fifty with; 51 colonisations and one battle are due from the first.
    let icons = timeline::icons(area(), &[10, 20], &[vec![0], vec![1]], &[vec![1; 51]], &[vec![1]]);
    assert_eq!(icons.iter().map(|i| (i.battle, i.rect.x + 40 + 26 - 40)).collect::<Vec<_>>(), [(false, 50)]);
}

#[test]
fn battle_icons_of_a_seat_are_kept_only_when_more_than_ten_pixels_apart() {
    // One snapshot; battles are all due at once, one per column from column 0.
    let battles: Vec<u64> = vec![1; 30];
    let icons = timeline::icons(area(), &[10], &[vec![1]], &[vec![]], &[battles]);
    let lefts: Vec<i32> = icons.iter().map(|i| i.rect.x + 40).collect();
    // The raw lefts are 14, 15, ...: 14, 25, 36 (strictly more than ten).
    assert_eq!(lefts, [14, 25, 36]);
    // Planet icons are not spaced.
    let planets = timeline::icons(area(), &[10], &[vec![1]], &[vec![1; 30]], &[vec![]]);
    assert_eq!(planets.len(), 30);
}

#[test]
fn spacing_is_per_seat_and_battle_icons_are_drawn_on_top() {
    let icons = timeline::icons(area(), &[10], &[vec![1, 1]], &[vec![1], vec![]], &[vec![1], vec![1]]);
    // Two seats' battle icons at the same column both stay; the planet icon comes first.
    assert_eq!(icons.iter().map(|i| i.battle).collect::<Vec<_>>(), [false, true, true]);
}
