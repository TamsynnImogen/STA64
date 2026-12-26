//! The Save and Load screens in a bare `App`, on the front end's flow and UI-55's headless match (a
//! stand-in for the map view that builds the sim and arms the journal): the in-game menu's entries, the
//! list with its greyed rows and reasons, the questions, Load off while a load is pending and the
//! not-allowed reason. The screens on their own, and their layout, are in `ui::save_menu::tests`.

use std::path::PathBuf;
use std::sync::Arc;
use bevy::prelude::*;
use sta_sim::setup::Control;
use crate::app::AppState;
use crate::clock::MatchSpeed;
use crate::frontend::screens::stock::ScreenLayout;
use crate::frontend::screens::{Act, Screen, ScreensConfig};
use crate::save::{container, PendingLoad};
use crate::shared::saves::{LoadOutcome, SaveAvailability, SaveOutcome};
use crate::save::tests::{app, armed, drain, run, setup, settle, start, state, temp_dir};
use crate::sim_link::SimLink;
use crate::ui::ingame_menu::{InGameMenuPlugin, MenuAct, OpenInGameMenu};
use crate::shared::run::InGameMenu;
use crate::ui::save_menu::{Ask, Entry, OpenSaveButton, OpenSaveScreen, RowLoadable, SaveAct, SaveMenuPlugin, SaveMode, SaveNameField, SaveRow, SaveScreen};
use crate::render::sprite_font::SpriteText;
use crate::ui::theme::{ButtonClicked, TextField, click};
use crate::shared::widgets::WidgetState;

fn menu_app(dir: &std::path::Path, map_file: bool) -> App {
    let mut a = app(dir, map_file);
    a.add_plugins((InGameMenuPlugin, SaveMenuPlugin));
    a
}

/// Clicks the one entity that carries `want`.
fn click_where<C: Component + PartialEq + std::fmt::Debug>(app: &mut App, want: C) {
    let e = app.world_mut().query::<(Entity, &C)>().iter(app.world()).find(|(_, c)| **c == want).unwrap_or_else(|| panic!("nothing carries {want:?}")).0;
    click(app.world_mut(), e);
    settle(app, 3);
}

fn screen(app: &App) -> SaveScreen {
    app.world().resource::<SaveScreen>().clone()
}

fn texts(app: &mut App) -> Vec<String> {
    app.world_mut().query::<&SpriteText>().iter(app.world()).map(|t| t.text.clone()).collect()
}

fn until(app: &mut App, max: usize, done: impl Fn(&App) -> bool) {
    for _ in 0..max {
        if done(app) {
            return;
        }
        app.update();
    }
    panic!("not reached in {max} frames (state {:?})", state(app));
}

fn open_menu(app: &mut App) {
    app.world_mut().write_message(OpenInGameMenu);
    settle(app, 3);
    assert!(app.world().resource::<InGameMenu>().open);
}

fn select_row(app: &mut App, n: usize) {
    click_where(app, SaveRow(n));
    assert_eq!(screen(app).selected, Some(n));
}

fn set_name(app: &mut App, text: &str) {
    let mut q = app.world_mut().query_filtered::<&mut TextField, With<SaveNameField>>();
    q.single_mut(app.world_mut()).unwrap().text = text.to_owned();
}

fn primary_state(app: &mut App) -> WidgetState {
    let mut q = app.world_mut().query::<(&SaveAct, &WidgetState)>();
    *q.iter(app.world()).find(|(a, _)| **a == SaveAct::Primary).expect("a primary button").1
}

fn tick(app: &App) -> u64 {
    app.world().resource::<SimLink>().real_curr().tick
}

fn digest(app: &App) -> u64 {
    app.world().resource::<SimLink>().real_curr().digest
}

/// The Save screen from the in-game menu, a description typed, saved.
fn save_from_the_menu(app: &mut App, name: &str) {
    open_menu(app);
    click_where(app, MenuAct::Save);
    assert!(screen(app).open && screen(app).mode == SaveMode::Save);
    set_name(app, name);
    click_where(app, SaveAct::Primary);
}

#[test]
fn armada_ii_setup_opens_load_and_returns_to_the_same_screen() {
    use crate::frontend::screens::{ScreenData, SetupDraft};
    let dir = temp_dir("setup-load");
    for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
        let mut a = menu_app(&dir, true);
        a.world_mut().resource_mut::<ScreenData>().content = Arc::new(
            sta_content::ContentDb::builder().profile(sta_content::Profile::Sta2Classic).build().unwrap(),
        );
        a.world_mut().resource_mut::<ScreensConfig>().layout = layout;
        settle(&mut a, 4);
        click_where(&mut a, Act::Goto(Screen::Setup));
        click_where(&mut a, Act::CycleResources);
        let before = a.world().resource::<SetupDraft>().options.clone();
        let button = a.world_mut().query_filtered::<Entity, With<OpenSaveButton>>().single(a.world()).unwrap();
        click(a.world_mut(), button);
        settle(&mut a, 3);
        assert!(screen(&a).open && screen(&a).mode == SaveMode::Load);
        click_where(&mut a, SaveAct::Back);
        assert!(!screen(&a).open);
        assert_eq!(*a.world().resource::<State<Screen>>().get(), Screen::Setup);
        assert_eq!(a.world().resource::<SetupDraft>().options, before);
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_save_made_from_the_in_game_menu_is_listed_with_its_description_and_loads_from_the_menu_and_from_the_front_end() {
    let dir = temp_dir("menu");
    let data = armed();
    let mut a = menu_app(&dir, true);
    start(&mut a, setup(&data, [Control::Human, Control::Idle]), MatchSpeed::Normal);
    run(&mut a, 10);
    let saved_digest = digest(&a);
    save_from_the_menu(&mut a, "first save");
    assert!(!screen(&a).open, "a save closes the screen");
    assert!(a.world().resource::<InGameMenu>().open, "and leaves the menu as it was");

    // It is on disk, with its description, and in the Load list.
    let on_disk = container::store::list(&dir, None).unwrap();
    assert_eq!(on_disk.len(), 1);
    assert_eq!(on_disk[0].outcome.as_ref().unwrap().description, "first save");
    click_where(&mut a, MenuAct::Load);
    let s = screen(&a);
    assert!(s.open && s.mode == SaveMode::Load);
    assert_eq!(s.entries.len(), 1);
    assert_eq!(s.entries[0].title(), "first save");
    assert!(s.entries[0].loadable());
    assert!(texts(&mut a).iter().any(|t| t.contains("first save")), "the row says it");

    // The match goes on; loading from the in-game menu asks first, then takes the match back to the save.
    run(&mut a, 5);
    assert_eq!(tick(&a), 15);
    select_row(&mut a, 0);
    click_where(&mut a, SaveAct::Primary);
    assert!(matches!(screen(&a).ask, Some(Ask::Leave { .. })), "leaving a running match is asked about");
    click_where(&mut a, SaveAct::Yes);
    until(&mut a, 400, |a| state(a) == AppState::InGame && !screen(a).open && a.world().get_resource::<PendingLoad>().is_none());
    settle(&mut a, 3);
    assert_eq!((tick(&a), digest(&a)), (10, saved_digest), "the match continues from the save");

    // From the front end, in each look: a fresh app, the single-player screen's Load game button.
    for layout in [ScreenLayout::Stock, ScreenLayout::Plain] {
        let mut f = menu_app(&dir, true);
        f.insert_resource(ScreensConfig { own_camera: false, fit_scale: false, layout, ..default() });
        settle(&mut f, 4);
        let go = f.world_mut().query::<(Entity, &Act)>().iter(f.world()).find(|(_, act)| **act == Act::Goto(Screen::SinglePlayer)).unwrap_or_else(|| panic!("{layout:?}: no way to single player")).0;
        click(f.world_mut(), go);
        settle(&mut f, 3);
        let opens: Vec<Entity> = f.world_mut().query::<(Entity, &OpenSaveButton)>().iter(f.world()).map(|(e, _)| e).collect();
        assert_eq!(opens.len(), 1, "{layout:?}: one Load game button");
        click(f.world_mut(), opens[0]);
        settle(&mut f, 3);
        assert!(screen(&f).open && screen(&f).origin == Some(AppState::FrontEnd), "{layout:?}");
        assert_eq!(screen(&f).entries.len(), 1);
        select_row(&mut f, 0);
        click_where(&mut f, SaveAct::Primary);
        assert!(screen(&f).ask.is_none(), "nothing to leave: it loads at once");
        until(&mut f, 400, |a| state(a) == AppState::InGame && !screen(a).open);
        settle(&mut f, 3);
        assert_eq!((tick(&f), digest(&f)), (10, saved_digest), "{layout:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_of_another_version_and_one_of_other_content_are_listed_greyed_with_their_reasons_and_cannot_be_loaded() {
    let dir = temp_dir("grey");
    let other_dir = temp_dir("grey-other");
    let data = armed();
    let mut a = menu_app(&dir, true);
    start(&mut a, setup(&data, [Control::Human, Control::Idle]), MatchSpeed::Normal);
    run(&mut a, 4);
    save_from_the_menu(&mut a, "good");
    let good = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();

    // Another container version: the number at its fixed place.
    let mut bytes = std::fs::read(&good).unwrap();
    bytes[4..6].copy_from_slice(&OTHER_VERSION.to_le_bytes());
    std::fs::write(dir.join("version.stasave"), &bytes).unwrap();
    // Other content: a save made in a game that ran on other content.
    let mut data2 = armed();
    data2.content = Arc::new(sta_content::fake::db_with_formations());
    let mut b = menu_app(&other_dir, true);
    start(&mut b, setup(&data2, [Control::Human, Control::Idle]), MatchSpeed::Normal);
    run(&mut b, 4);
    save_from_the_menu(&mut b, "elsewhere");
    let theirs = std::fs::read_dir(&other_dir).unwrap().next().unwrap().unwrap().path();
    std::fs::copy(&theirs, dir.join("content.stasave")).unwrap();

    click_where(&mut a, MenuAct::Load);
    let s = screen(&a);
    assert_eq!(s.entries.len(), 3, "refused files are listed, not hidden");
    let by = |name: &str| s.entries.iter().position(|e| e.file_name == name).unwrap();
    let (v, c) = (by("version.stasave"), by("content.stasave"));
    assert!(s.entries[v].refusal.as_deref().is_some_and(|r| r.contains("another version of STA64") && !r.contains(&format!("version {OTHER_VERSION}"))), "{:?}", s.entries[v].refusal);
    assert!(s.entries[c].refusal.as_deref().is_some_and(|r| r.contains("other content")), "{:?}", s.entries[c].refusal);
    assert_eq!(s.entries.iter().filter(|e| e.loadable()).count(), 1);
    let greyed = a.world_mut().query::<(&SaveRow, &RowLoadable)>().iter(a.world()).filter(|(_, l)| !l.0).map(|(r, _)| r.0).collect::<Vec<_>>();
    assert_eq!(greyed.len(), 2);
    assert!(greyed.contains(&v) && greyed.contains(&c));
    assert!(texts(&mut a).iter().any(|t| t.contains("other content")), "the reason is on the screen");

    // A greyed row can be chosen (to delete it) but not loaded.
    for n in [v, c] {
        select_row(&mut a, n);
        assert_eq!(primary_state(&mut a), WidgetState::Disabled);
        let e = a.world_mut().query::<(Entity, &SaveAct)>().iter(a.world()).find(|(_, act)| **act == SaveAct::Primary).unwrap().0;
        click(a.world_mut(), e);
        settle(&mut a, 2);
        assert!(!screen(&a).loading && screen(&a).ask.is_none(), "nothing was asked or loaded");
    }
    assert_eq!(state(&a), AppState::InGame);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&other_dir);
}

#[test]
fn save_says_it_is_not_allowed_with_the_reason_and_cannot_be_pressed() {
    let dir = temp_dir("blocked");
    let data = armed();
    // A match whose map has no file.
    let mut a = menu_app(&dir, false);
    start(&mut a, setup(&data, [Control::Human, Control::Idle]), MatchSpeed::Normal);
    open_menu(&mut a);
    assert!(texts(&mut a).iter().any(|t| t.to_lowercase().contains("not allowed")), "the menu entry says so");
    click_where(&mut a, MenuAct::Save);
    let reason = a.world().resource::<SaveAvailability>().0.clone().expect("not allowed").to_string();
    assert!(reason.contains("map file"));
    assert!(texts(&mut a).iter().any(|t| t.contains(&reason)), "the screen gives UI-55's reason");
    assert_eq!(primary_state(&mut a), WidgetState::Disabled);
    assert!(container::store::list(&dir, None).unwrap().is_empty());

    // A cutscene is another reason.
    let mut b = menu_app(&dir, true);
    start(&mut b, setup(&data, [Control::Human, Control::Idle]), MatchSpeed::Normal);
    b.world_mut().insert_resource(crate::shared::run::CineractiveState { on: true, skippable: false });
    open_menu(&mut b);
    click_where(&mut b, MenuAct::Save);
    assert!(texts(&mut b).iter().any(|t| t.contains("cutscene")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn load_is_off_while_a_load_is_pending() {
    let dir = temp_dir("pending");
    let data = armed();
    let mut a = menu_app(&dir, true);
    start(&mut a, setup(&data, [Control::Human, Control::Idle]), MatchSpeed::Normal);
    run(&mut a, 3);
    save_from_the_menu(&mut a, "one");
    click_where(&mut a, MenuAct::Load);
    select_row(&mut a, 0);
    assert_eq!(primary_state(&mut a), WidgetState::Normal);
    // Leaving the match is answered Yes: from this frame the load is pending and the screen is still up.
    click_where(&mut a, SaveAct::Primary);
    assert!(matches!(screen(&a).ask, Some(Ask::Leave { .. })));
    let yes = a.world_mut().query::<(Entity, &SaveAct)>().iter(a.world()).find(|(_, act)| **act == SaveAct::Yes).unwrap().0;
    click(a.world_mut(), yes);
    a.update();
    assert!(screen(&a).open && screen(&a).loading, "the answer makes the load pending");
    assert_eq!(primary_state(&mut a), WidgetState::Disabled, "Load is off until the load is over");
    // A press that reaches the screen anyway (the button is off, but the guard is the rule) starts nothing.
    let primary = a.world_mut().query::<(Entity, &SaveAct)>().iter(a.world()).find(|(_, act)| **act == SaveAct::Primary).unwrap().0;
    a.world_mut().write_message(ButtonClicked(primary));
    a.update();
    assert!(screen(&a).ask.is_none(), "no second question, no second load");
    assert!(screen(&a).loading);
    // UI-55 refusing the load frees Load again.
    a.world_mut().write_message(LoadOutcome::Refused { path: PathBuf::from("x"), reason: "no".into() });
    a.update();
    assert!(!screen(&a).loading);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn saving_over_a_save_and_deleting_one_ask_first() {
    let dir = temp_dir("asks");
    let data = armed();
    let mut a = menu_app(&dir, true);
    start(&mut a, setup(&data, [Control::Human, Control::Idle]), MatchSpeed::Normal);
    run(&mut a, 3);
    save_from_the_menu(&mut a, "slot");
    assert_eq!(container::store::list(&dir, None).unwrap().len(), 1);
    run(&mut a, 7);

    // The same description over the chosen row: a question; No changes nothing.
    click_where(&mut a, MenuAct::Save);
    select_row(&mut a, 0);
    assert_eq!(screen(&a).name, "slot", "choosing a row puts its description in the name field");
    set_name(&mut a, "slot");
    click_where(&mut a, SaveAct::Primary);
    assert!(matches!(&screen(&a).ask, Some(Ask::Overwrite { description, .. }) if description == "slot"));
    click_where(&mut a, SaveAct::No);
    assert!(screen(&a).ask.is_none());
    assert_eq!(container::store::list(&dir, None).unwrap()[0].outcome.as_ref().unwrap().tick, 3, "still the first save");
    // Yes replaces it.
    click_where(&mut a, SaveAct::Primary);
    click_where(&mut a, SaveAct::Yes);
    let listed = container::store::list(&dir, None).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].outcome.as_ref().unwrap().tick, 10, "the file was replaced, not added");

    // Delete asks, and removes the file once it is said yes.
    click_where(&mut a, MenuAct::Load);
    select_row(&mut a, 0);
    click_where(&mut a, SaveAct::Delete);
    assert!(matches!(screen(&a).ask, Some(Ask::Delete { .. })));
    click_where(&mut a, SaveAct::No);
    assert_eq!(container::store::list(&dir, None).unwrap().len(), 1);
    click_where(&mut a, SaveAct::Delete);
    click_where(&mut a, SaveAct::Yes);
    assert!(container::store::list(&dir, None).unwrap().is_empty());
    assert!(screen(&a).entries.is_empty());
    assert!(drain::<SaveOutcome>(&mut a).iter().all(|o| matches!(o, SaveOutcome::Saved { .. })));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two saves of different descriptions; the screen's rows are looked up by title.
fn two_saves(name: &str) -> (App, PathBuf) {
    let dir = temp_dir(name);
    let data = armed();
    let mut a = menu_app(&dir, true);
    start(&mut a, setup(&data, [Control::Human, Control::Idle]), MatchSpeed::Normal);
    run(&mut a, 3);
    save_from_the_menu(&mut a, "alpha");
    run(&mut a, 3);
    click_where(&mut a, MenuAct::Save);
    set_name(&mut a, "beta");
    click_where(&mut a, SaveAct::Primary);
    assert_eq!(container::store::list(&dir, None).unwrap().len(), 2);
    (a, dir)
}

/// The rows on the screen after one frame, by their save's title.
fn drawn_after_one_frame(app: &mut App) -> Vec<String> {
    app.update();
    let entries = screen(app).entries;
    let mut rows: Vec<usize> = app.world_mut().query::<&SaveRow>().iter(app.world()).map(|r| r.0).collect();
    rows.sort_unstable();
    rows.into_iter().map(|n| entries[n].title()).collect()
}

/// `save` reads the folder between the menu's question and its drawing (`SavesRead`), so no frame shows a list that
/// is still empty or out of date.
#[test]
fn the_list_is_drawn_in_the_frame_it_is_asked_for() {
    let (mut a, dir) = two_saves("same-frame");
    assert!(!screen(&a).open);
    for mode in [SaveMode::Load, SaveMode::Save] {
        a.world_mut().write_message(OpenSaveScreen(mode));
        assert_eq!(drawn_after_one_frame(&mut a).len(), 2, "{mode:?}: the first frame of the screen");
        click_where(&mut a, SaveAct::Back);
    }
    // From the in-game menu's button.
    let load = a.world_mut().query::<(Entity, &MenuAct)>().iter(a.world()).find(|(_, act)| **act == MenuAct::Load).unwrap().0;
    click(a.world_mut(), load);
    assert_eq!(drawn_after_one_frame(&mut a).len(), 2);
    // A deleted save is gone in the frame that deletes it.
    let alpha = row_of(&a, "alpha");
    select_row(&mut a, alpha);
    click_where(&mut a, SaveAct::Delete);
    let yes = a.world_mut().query::<(Entity, &SaveAct)>().iter(a.world()).find(|(_, act)| **act == SaveAct::Yes).unwrap().0;
    click(a.world_mut(), yes);
    assert_eq!(drawn_after_one_frame(&mut a), ["beta"]);
    let _ = std::fs::remove_dir_all(&dir);
}

fn row_of(app: &App, title: &str) -> usize {
    screen(app).entries.iter().position(|e| e.title() == title).unwrap_or_else(|| panic!("no row {title}"))
}

fn file_of(app: &App, title: &str) -> String {
    screen(app).entries[row_of(app, title)].file_name.clone()
}

fn descriptions(dir: &std::path::Path) -> Vec<(String, String, u64)> {
    let mut v: Vec<_> = container::store::list(dir, None).unwrap().into_iter().map(|l| {
        let h = l.outcome.unwrap();
        (l.file_name, h.description, h.tick)
    }).collect();
    v.sort();
    v
}

#[test]
fn a_question_is_modal_and_acts_on_the_save_it_named() {
    let (mut a, dir) = two_saves("modal-delete");
    click_where(&mut a, MenuAct::Load);
    let (ia, ib) = (row_of(&a, "alpha"), row_of(&a, "beta"));
    let (fa, fb) = (file_of(&a, "alpha"), file_of(&a, "beta"));
    select_row(&mut a, ia);
    click_where(&mut a, SaveAct::Delete);
    assert_eq!(screen(&a).ask, Some(Ask::Delete { file: fa.clone() }));
    // The question says which save it means.
    assert!(texts(&mut a).iter().any(|t| t.contains("alpha (20")), "the question names the save and its date");
    // Nothing behind it takes a click: another row, the buttons.
    click_where(&mut a, SaveRow(ib));
    assert_eq!(screen(&a).selected, Some(ia), "the choice did not move");
    assert_eq!(screen(&a).ask, Some(Ask::Delete { file: fa.clone() }));
    let behind = a.world_mut().query::<(Entity, &SaveAct, &WidgetState)>().iter(a.world()).filter(|(_, act, _)| matches!(act, SaveAct::Primary | SaveAct::Delete)).map(|(_, _, st)| *st).collect::<Vec<_>>();
    assert_eq!(behind, vec![WidgetState::Disabled; 2], "the buttons behind the question are off");
    // A press that reaches the screen anyway does not change the question.
    let primary = a.world_mut().query::<(Entity, &SaveAct)>().iter(a.world()).find(|(_, act)| **act == SaveAct::Primary).unwrap().0;
    a.world_mut().write_message(ButtonClicked(primary));
    a.update();
    assert_eq!(screen(&a).ask, Some(Ask::Delete { file: fa.clone() }));
    // Yes removes the save that was asked about, and only it.
    click_where(&mut a, SaveAct::Yes);
    let left: Vec<String> = descriptions(&dir).into_iter().map(|d| d.0).collect();
    assert_eq!(left, vec![fb.clone()]);

    // The file the question named is gone from the list by the time it is answered: nothing is done.
    let mut s = screen(&a);
    s.ask = Some(Ask::Delete { file: fa });
    *a.world_mut().resource_mut::<SaveScreen>() = s;
    settle(&mut a, 2);
    click_where(&mut a, SaveAct::Yes);
    assert_eq!(descriptions(&dir).len(), 1, "the other save is untouched");
    assert!(screen(&a).status.as_deref().is_some_and(|t| t.contains("no longer")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_overwrite_question_replaces_the_save_it_named_with_the_description_it_was_asked_with() {
    let (mut a, dir) = two_saves("modal-overwrite");
    let (fa, fb) = (file_of_disk(&dir, "alpha"), file_of_disk(&dir, "beta"));
    run(&mut a, 4);
    click_where(&mut a, MenuAct::Save);
    let (ia, ib) = (row_of(&a, "alpha"), row_of(&a, "beta"));
    select_row(&mut a, ia);
    set_name(&mut a, "alpha");
    click_where(&mut a, SaveAct::Primary);
    assert!(matches!(&screen(&a).ask, Some(Ask::Overwrite { file, description }) if *file == fa && description == "alpha"));
    // Choosing the other row now does nothing: neither the choice nor the name field follows it.
    click_where(&mut a, SaveRow(ib));
    assert_eq!(screen(&a).selected, Some(ia));
    assert_eq!(screen(&a).name, "alpha");
    click_where(&mut a, SaveAct::Yes);
    let now = descriptions(&dir);
    let alpha = now.iter().find(|d| d.0 == fa).unwrap();
    let beta = now.iter().find(|d| d.0 == fb).unwrap();
    assert_eq!((alpha.1.as_str(), beta.1.as_str()), ("alpha", "beta"), "each file keeps its own description");
    assert!(alpha.2 > beta.2, "and the asked file is the one that was written again");
    let _ = std::fs::remove_dir_all(&dir);
}

fn file_of_disk(dir: &std::path::Path, description: &str) -> String {
    descriptions(dir).into_iter().find(|d| d.1 == description).unwrap().0
}


#[test]
fn an_unreadable_folder_says_so_and_an_unreadable_entry_cannot_be_deleted() {
    let dir = temp_dir("unreadable");
    // A file where the folder should be: reading it as a folder is an error, not an empty folder.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::write(&dir, b"not a folder").unwrap();
    let mut a = menu_app(&dir, true);
    settle(&mut a, 4);
    a.world_mut().write_message(OpenSaveScreen(SaveMode::Load));
    settle(&mut a, 3);
    let s = screen(&a);
    assert!(s.entries.is_empty());
    assert!(s.status.as_deref().is_some_and(|t| t.contains("cannot be read")), "{:?}", s.status);
    assert!(texts(&mut a).iter().any(|t| t.contains("cannot be read")));
    let _ = std::fs::remove_file(&dir);

    // The listing's row for an entry it could not read has the folder's path and the name "?".
    let folder = PathBuf::from("/saves");
    let unreadable = Entry { file_name: "?".into(), path: folder, header: None, refusal: Some("cannot read".into()) };
    assert!(!unreadable.deletable());
    let listed = Entry { file_name: "a.stasave".into(), path: PathBuf::from("a.stasave"), header: None, refusal: None };
    assert!(listed.deletable());
}

/// A container version this build does not read: one past its own, so the test keeps holding
/// when the version moves.
const OTHER_VERSION: u16 = sta_sim::save::CONTAINER_VERSION + 1;
