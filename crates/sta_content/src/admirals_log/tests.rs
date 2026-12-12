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
    assert_eq!(l.general_text_colour, [1.0, 0.0, 0.5], "colour parts are held to 0..1");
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
