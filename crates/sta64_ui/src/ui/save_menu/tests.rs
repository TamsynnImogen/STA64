//! The Save and Load screens on their own in a bare `App`, with what the save packages would say set by
//! hand: the not-allowed reason, the install's captions, and the layout in three window shapes. The
//! screens over a match started from the front end are in `game::save_menu_tests`.

use std::path::PathBuf;

use bevy::state::app::StatesPlugin;
use bevy::window::{PrimaryWindow, WindowResolution};
use super::*;
use crate::app::configure_sets;
use crate::ui::ingame_menu::{InGameMenuPlugin, MenuAct, OpenInGameMenu};
use crate::shared::run::InGameMenu;
use crate::render::sprite_font::SpriteText;
use crate::shared::widgets::WidgetState;

fn settle(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

fn screen(app: &App) -> SaveScreen {
    app.world().resource::<SaveScreen>().clone()
}

fn texts(app: &mut App) -> Vec<String> {
    app.world_mut().query::<&SpriteText>().iter(app.world()).map(|t| t.text.clone()).collect()
}

fn open_menu(app: &mut App) {
    app.world_mut().write_message(OpenInGameMenu);
    settle(app, 3);
    assert!(app.world().resource::<InGameMenu>().open);
}

fn primary_state(app: &mut App) -> WidgetState {
    let mut q = app.world_mut().query::<(&SaveAct, &WidgetState)>();
    *q.iter(app.world()).find(|(a, _)| **a == SaveAct::Primary).expect("a primary button").1
}

/// The screen alone, on a window and the in-game state, with what UI-55 would say set by hand.
fn bare(width: u32, height: u32) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin));
    configure_sets(&mut app);
    // A folder that does not exist: an empty list, and the user's own saves are never read.
    app.insert_state(AppState::InGame).add_plugins((InGameMenuPlugin, SaveMenuPlugin));
    app.world_mut().spawn((Window { resolution: WindowResolution::new(width, height), ..default() }, PrimaryWindow));
    settle(&mut app, 3);
    app
}

#[test]
fn save_is_not_allowed_in_a_networked_match_and_in_a_replay_and_load_is_off_in_a_networked_match() {
    use crate::shared::saves::SaveBlock;
    use crate::ui::ingame_menu::NetworkedMatch;
    for (block, word) in [(SaveBlock::Networked, "networked"), (SaveBlock::NoJournal, "replay")] {
        let mut a = bare(1280, 720);
        a.world_mut().insert_resource(SaveAvailability(Some(block.clone())));
        a.world_mut().write_message(OpenSaveScreen(SaveMode::Save));
        settle(&mut a, 3);
        let reason = block.to_string();
        assert!(reason.contains(word), "{reason}");
        assert!(texts(&mut a).iter().any(|t| t.contains(&reason)), "the screen gives the reason for {block:?}");
        assert_eq!(primary_state(&mut a), WidgetState::Disabled);
    }

    // The in-game menu's Load entry is a live button in a single-player match and an off one in a networked match.
    for networked in [false, true] {
        let mut a = bare(1280, 720);
        if networked {
            a.world_mut().insert_resource(NetworkedMatch);
        }
        open_menu(&mut a);
        let live = a.world_mut().query::<&MenuAct>().iter(a.world()).any(|act| *act == MenuAct::Load);
        assert_eq!(live, !networked, "networked: {networked}");
        assert!(texts(&mut a).iter().any(|t| t.eq_ignore_ascii_case("load game")), "the entry is shown either way");
        if networked {
            let off = a.world_mut().query::<&WidgetState>().iter(a.world()).filter(|st| **st == WidgetState::Disabled).count();
            assert!(off >= 1, "an off button stands in its place");
        }
    }
}

#[test]
fn dates_and_times_read_as_a_person_reads_them() {
    assert_eq!(date_in(0, &chrono::Utc), "1970-01-01 00:00");
    assert_eq!(date_in(951_827_640, &chrono::Utc), "2000-02-29 12:34");
    assert_eq!(date_in(1_795_900_000, &chrono::Utc), "2026-11-28 21:06");
    // The player's zone: the same moment, also across midnight and in half hours.
    let east = |minutes: i32| chrono::FixedOffset::east_opt(minutes * 60).unwrap();
    assert_eq!(date_in(1_795_900_000, &east(3 * 60)), "2026-11-29 00:06");
    assert_eq!(date_in(1_795_900_000, &east(-3 * 60 - 30)), "2026-11-28 17:36");
    assert_eq!(date(1_795_900_000), date_in(1_795_900_000, &chrono::Local), "the list uses the system's zone");
    assert_eq!(clock(59), "0:59");
    assert_eq!(clock(3725), "1:02:05");
}

#[test]
fn a_reason_follows_its_caption_without_stray_punctuation() {
    let why = "it was made by another version; open it with that version";
    assert_eq!(led("Cannot be loaded", why), format!("Cannot be loaded: {why}"));
    assert_eq!(led("Not allowed:", "A reason"), "Not allowed: A reason");
    // An install's caption may be a sentence of its own.
    assert_eq!(led("This game cannot be loaded. ", why), "This game cannot be loaded. It was made by another version; open it with that version.");
    assert_eq!(led("This game cannot be loaded.", "The map is gone."), "This game cannot be loaded. The map is gone.");
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

const WINDOWS: [(&str, u32, u32); 3] = [("4:3", 1600, 1200), ("16:9", 1920, 1080), ("21:9", 3440, 1440)];

fn overlap(a: Rect, b: Rect) -> bool {
    a.min.x < b.max.x - 0.01 && b.min.x < a.max.x - 0.01 && a.min.y < b.max.y - 0.01 && b.min.y < a.max.y - 0.01
}

fn node_rect(app: &App, e: Entity) -> Rect {
    let n = app.world().get::<Node>(e).unwrap();
    let px = |v: Val| match v {
        Val::Px(p) => p,
        other => panic!("not px: {other:?}"),
    };
    Rect::new(px(n.left), px(n.top), px(n.left) + px(n.width), px(n.top) + px(n.height))
}

fn entry(name: &str, refusal: Option<&str>) -> Entry {
    Entry { file_name: name.into(), path: PathBuf::from(name), header: None, refusal: refusal.map(str::to_owned) }
}

#[test]
fn every_screen_fits_three_window_shapes() {
    use crate::ui::shell_layout::fit_box;
    let mut shapes: Vec<(&str, Vec2, f32)> = Vec::new();
    for (name, w, h) in WINDOWS {
        let mut app = bare(w, h);
        let b = fit_box(Vec2::new(w as f32, h as f32));
        assert_eq!(app.world().resource::<StockBox>().0, b, "{name}: the box");
        let theme = app.world().resource::<Theme>().clone();
        let many: Vec<Entry> = (0..40).map(|i| entry(&format!("s{i}.stasave"), (i % 3 == 0).then_some("other content"))).collect();
        for (mode, entries, ask) in [
            (SaveMode::Load, many.clone(), None),
            (SaveMode::Save, many.clone(), None),
            (SaveMode::Load, Vec::new(), None),
            (SaveMode::Save, many.clone(), Some(Ask::Overwrite { file: "s0.stasave".into(), description: "s0".into() })),
            (SaveMode::Load, many.clone(), Some(Ask::Leave { file: "s1.stasave".into() })),
        ] {
            let ctx = format!("{name} {mode:?} {} rows, ask {ask:?}", entries.len());
            *app.world_mut().resource_mut::<SaveScreen>() = SaveScreen { open: true, mode, origin: Some(AppState::InGame), entries, selected: Some(0), ask: ask.clone(), status: Some("a status".into()), ..default() };
            settle(&mut app, 3);
            let placed: Vec<(SaveSlot, Entity)> = app.world_mut().query::<(Entity, &SavePlaced)>().iter(app.world()).map(|(e, p)| (p.0, e)).collect();
            for slot in slots_of(mode, ask.is_some()) {
                assert!(placed.iter().any(|(s, _)| *s == slot), "{ctx}: no {slot:?}");
            }
            let is_ask = |s: SaveSlot| matches!(s, SaveSlot::AskPanel | SaveSlot::AskTitle | SaveSlot::AskLine1 | SaveSlot::AskLine2 | SaveSlot::Yes | SaveSlot::No);
            let mut main_rects = Vec::new();
            let mut ask_rects = Vec::new();
            let all_texts: Vec<(Entity, String)> = app.world_mut().query::<(Entity, &SpriteText)>().iter(app.world()).map(|(e, t)| (e, t.text.clone())).collect();
            let under = |root: Entity| -> Vec<String> {
                all_texts
                    .iter()
                    .filter(|(start, _)| {
                        let mut e = *start;
                        while e != root {
                            match app.world().get::<ChildOf>(e) {
                                Some(c) => e = c.parent(),
                                None => return false,
                            }
                        }
                        true
                    })
                    .map(|(_, t)| t.clone())
                    .collect()
            };
            for (slot, e) in &placed {
                let r = node_rect(&app, *e);
                // A one-line text fits its slot (its width estimated from the size of its letters).
                let size = match slot {
                    SaveSlot::Title | SaveSlot::AskTitle => Some(theme.title_size),
                    SaveSlot::Primary | SaveSlot::Delete | SaveSlot::Back | SaveSlot::Yes | SaveSlot::No => Some(theme.text_size),
                    _ => None,
                };
                if let Some(size) = size {
                    let words = under(*e);
                    assert!(!words.is_empty(), "{ctx}: {slot:?} has no text");
                    for text in words {
                        let width = text.chars().count() as f32 * size * 0.55;
                        assert!(width <= r.width() + 0.01, "{ctx}: {slot:?} text {text:?} (about {width}px) is wider than its {}px slot", r.width());
                    }
                }
                if *slot == SaveSlot::Primary && ctx.ends_with("ask None") && mode == SaveMode::Load && !screen(&app).entries.is_empty() {
                    shapes.push((name, b, r.width() / r.height()));
                }
                let want = region(*slot).px(b);
                for (got, exp) in [(r.min.x, want.min.x), (r.min.y, want.min.y), (r.max.x, want.max.x), (r.max.y, want.max.y)] {
                    assert!((got - exp).abs() < 0.01, "{ctx}: {slot:?} {r:?} is not its region {want:?}");
                }
                assert!(r.min.x >= 0.0 && r.min.y >= 0.0 && r.max.x <= b.x + 0.01 && r.max.y <= b.y + 0.01, "{ctx}: {slot:?} leaves the box");
                if matches!(slot, SaveSlot::Primary | SaveSlot::Delete | SaveSlot::Back | SaveSlot::Yes | SaveSlot::No) {
                    assert!(r.height() + 0.01 >= theme.button_h, "{ctx}: {slot:?} is {}px high for a {}px button", r.height(), theme.button_h);
                }
                if matches!(slot, SaveSlot::Panel | SaveSlot::AskPanel) {
                    continue;
                }
                if is_ask(*slot) { ask_rects.push((*slot, r)) } else { main_rects.push((*slot, r)) }
            }
            for group in [&main_rects, &ask_rects] {
                for (i, (sa, ra)) in group.iter().enumerate() {
                    for (sb, rb) in &group[i + 1..] {
                        assert!(!overlap(*ra, *rb), "{ctx}: {sa:?} overlaps {sb:?}");
                    }
                }
            }
            // The list shows whole rows and scrolls past them.
            if !screen(&app).entries.is_empty() {
                let list = app.world_mut().query_filtered::<&Node, With<SaveList>>().single(app.world()).unwrap().clone();
                let Val::Px(list_h) = list.height else { panic!("{ctx}: list height") };
                let slot_h = region(SaveSlot::List).px(b).height();
                let rows = list_h / theme.list_row_h;
                assert!(list_h <= slot_h + 0.01 && (rows - rows.round()).abs() < 1e-3, "{ctx}: the list is {list_h}px in a {slot_h}px slot");
            }
        }
    }
    // The three windows are three different shapes, and the screen follows each.
    assert_eq!(shapes.len(), 3);
    for (i, (na, ba, _)) in shapes.iter().enumerate() {
        for (nb, bb, _) in &shapes[i + 1..] {
            assert!(ba != bb, "{na} and {nb} gave the same box {ba:?}");
        }
    }
    // The box follows the window's shape up to the widest the layouts allow (16:9): 4:3 and 16:9 differ,
    // and 21:9 is held to the widest box rather than stretched.
    assert!((shapes[0].2 - shapes[1].2).abs() > 0.01, "4:3 and 16:9 gave the same shape");
    assert!((shapes[1].2 - shapes[2].2).abs() < 0.01, "21:9 is held to the 16:9 shape");
}

#[test]
fn the_installs_caption_keys_win_over_the_screens_own_text() {
    let dir = std::env::temp_dir().join(format!("sta64-save-menu-labels-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("label.map"),
        "+ save_game_disallowed {Authored: not now}\n+ save_game_failure {Authored: failed}\n+ game_type_unloadable {Authored: unloadable}\n+ load_game {Authored load}\n",
    )
    .unwrap();
    let mut vfs = sta_vfs::Vfs::default();
    vfs.push_dir("authored".into(), dir.clone()).unwrap();
    let strings = crate::shared::i18n::Strings::load(&vfs, "english");
    assert_eq!(caption(Some(&strings), "load_game", "Load game"), "Authored load");
    assert_eq!(caption(Some(&strings), "no_such_key", "Own text"), "Own text", "the screen's own text where the install has no key");
    let refused = entry("a.stasave", Some("another version"));
    assert!(detail_text(Some(&refused), Some(&strings)).starts_with("Authored: unloadable: another version"));
    assert!(detail_text(Some(&refused), None).starts_with("This save cannot be loaded"));

    // On the screen: the not-allowed line and the refused save's line lead with the install's text.
    let mut a = bare(1280, 720);
    a.world_mut().insert_resource(strings);
    a.world_mut().insert_resource(SaveAvailability(Some(crate::shared::saves::SaveBlock::Networked)));
    a.world_mut().write_message(OpenSaveScreen(SaveMode::Save));
    settle(&mut a, 3);
    assert!(texts(&mut a).iter().any(|t| t.starts_with("Authored: not now: ")), "{:?}", texts(&mut a));
    a.world_mut().write_message(SaveOutcome::Refused(sta_sim::save::SaveError::Invalid("x".into())));
    settle(&mut a, 3);
    assert!(texts(&mut a).iter().any(|t| t.starts_with("Authored: failed: ")), "{:?}", texts(&mut a));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every question takes the install's words from its section: the message under its heading and both buttons. A blank
/// heading and a missing section fall back to STA64's own words, which name the case.
#[test]
fn the_questions_take_the_installs_words() {
    let dir = std::env::temp_dir().join(format!("sta64-save-menu-questions-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("label.map"),
        "save_game {\n+ delete_game {Erase A}\n}\nload_game {\n+ delete_game {Erase B}\n}\nsave_over {\n+ warning { }\n+ message {Replace it?}\n+ ok_button {Do}\n+ cancel_button {Do not}\n}\nabort_mission_popup {\n+ message {Stop the mission?}\n+ ok_button {Leave}\n}\n",
    )
    .unwrap();
    let mut vfs = sta_vfs::Vfs::default();
    vfs.push_dir("authored".into(), dir.clone()).unwrap();
    let strings = crate::shared::i18n::Strings::load(&vfs, "english");
    let words = |head: &str, body: &str, yes: &str, no: &str| AskWords { head: head.into(), body: body.into(), yes: yes.into(), no: no.into() };
    let over = Ask::Overwrite { file: "a".into(), description: "a".into() };
    let (delete, leave) = (Ask::Delete { file: "a".into() }, Ask::Leave { file: "a".into() });
    assert_eq!(ask_words(Some(&strings), &over), words("Warning", "Replace it?", "Do", "Do not"));
    assert_eq!(ask_words(Some(&strings), &delete), words("Delete this game?", "The save is removed from the disk. This cannot be undone.", "Yes", "No"));
    // The original's sentence is about ending a mission: the question about loading keeps STA64's own, its buttons not.
    assert_eq!(ask_words(Some(&strings), &leave), words("Load game", "Leave this match? The match in progress is lost.", "Leave", "No"));
    assert_eq!(ask_words(None, &over), words("Save over this game?", "It is replaced.", "Yes", "No"));
    assert_eq!((delete_caption(Some(&strings), SaveMode::Save), delete_caption(Some(&strings), SaveMode::Load), delete_caption(None, SaveMode::Load)), ("Erase A".into(), "Erase B".into(), "Delete game".into()));

    let mut a = bare(1280, 720);
    a.world_mut().insert_resource(strings);
    *a.world_mut().resource_mut::<SaveScreen>() = SaveScreen { open: true, mode: SaveMode::Save, origin: Some(AppState::InGame), entries: vec![entry("a.stasave", None)], selected: Some(0), ask: Some(over), ..default() };
    settle(&mut a, 3);
    let shown = texts(&mut a);
    for text in ["Erase A", "Replace it?", "Do", "Do not"] {
        assert!(shown.iter().any(|t| t.eq_ignore_ascii_case(text)), "no {text:?} in {shown:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Enter in the name field does what the Save button does: it saves, is refused with the reason, and does nothing
/// behind a question or on the Load screen's list.
#[test]
fn enter_in_the_name_field_saves() {
    use crate::ui::theme::{KitFocus, KitKey, TextField, kit_key};
    let saves = |app: &App| app.world().resource::<Messages<SaveMatch>>().iter_current_update_messages().map(|s| s.description.clone()).collect::<Vec<_>>();
    let type_and_enter = |app: &mut App| {
        let field = app.world_mut().query_filtered::<Entity, With<SaveNameField>>().single(app.world()).unwrap();
        app.world_mut().get_mut::<TextField>(field).unwrap().text = "typed".into();
        app.world_mut().resource_mut::<KitFocus>().0 = Some(field);
        kit_key(app.world_mut(), KitKey::code(KeyCode::Enter));
        app.update();
    };
    for blocked in [false, true] {
        let mut a = bare(1280, 720);
        let why = crate::shared::saves::SaveBlock::Networked;
        if blocked {
            a.world_mut().insert_resource(SaveAvailability(Some(why.clone())));
        }
        a.world_mut().write_message(OpenSaveScreen(SaveMode::Save));
        settle(&mut a, 3);
        type_and_enter(&mut a);
        assert_eq!(saves(&a), if blocked { vec![] } else { vec!["typed".to_owned()] });
        if blocked {
            assert_eq!(screen(&a).status, Some(why.to_string()));
        }
    }
    let mut a = bare(1280, 720);
    a.world_mut().write_message(OpenSaveScreen(SaveMode::Save));
    settle(&mut a, 3);
    a.world_mut().resource_mut::<SaveScreen>().ask = Some(Ask::Delete { file: "a.stasave".into() });
    settle(&mut a, 3);
    type_and_enter(&mut a);
    assert!(saves(&a).is_empty(), "a question is modal");
}

#[test]
fn fleet_ops_save_load_and_warning_confirm_stay_inside_4x3_frame() {
    let frame = fit_4x3(Vec2::new(1920.0, 1080.0));
    for save in [true, false] {
        let panel = fo_region(SaveSlot::Panel, save).px(frame);
        let mut slots = vec![SaveSlot::Title, SaveSlot::List, SaveSlot::Detail, SaveSlot::Status, SaveSlot::Back, SaveSlot::Primary, SaveSlot::Delete];
        if save {
            slots.extend([SaveSlot::NameLabel, SaveSlot::NameField]);
        }
        let rects: Vec<(SaveSlot, Rect)> = slots.into_iter().map(|s| (s, fo_region(s, save).px(frame))).collect();
        for (slot, r) in &rects {
            assert!(r.min.x >= panel.min.x && r.min.y >= panel.min.y && r.max.x <= panel.max.x + 0.01 && r.max.y <= panel.max.y + 0.01, "save={save} {slot:?} leaves panel");
        }
        for (i, (sa, ra)) in rects.iter().enumerate() {
            for (sb, rb) in &rects[i + 1..] {
                assert!(ra.intersect(*rb).is_empty(), "save={save} {sa:?} overlaps {sb:?}");
            }
        }
    }
    let ask_panel = fo_region(SaveSlot::AskPanel, true).px(frame);
    for slot in [SaveSlot::AskTitle, SaveSlot::AskLine1, SaveSlot::AskLine2, SaveSlot::Yes, SaveSlot::No] {
        let r = fo_region(slot, true).px(frame);
        assert!(r.min.x >= ask_panel.min.x && r.min.y >= ask_panel.min.y && r.max.x <= ask_panel.max.x && r.max.y <= ask_panel.max.y, "{slot:?} leaves ask modal");
    }
}
