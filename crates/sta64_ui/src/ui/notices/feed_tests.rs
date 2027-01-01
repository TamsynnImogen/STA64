use super::*;
use crate::app::{AppState, configure_sets};
use crate::render::sprite_font::SpriteText;
use crate::shared::notices::Severity;
use crate::shared::run::{CineractiveState, Flow};
use crate::sim_link::{EventShow, EventShown, SimLink, SimMsg};
use crate::ui::notices::NoticePlugin;
use crate::ui::presentation::PresentationPlugin;
use sta_content::Profile;
use sta_core::PlayerId;
use sta_sim::SimEvent;
use sta_sim::command::LocalRouter;
use sta_sim::fake::ScriptedSource;

fn db(profile: Profile) -> std::sync::Arc<sta_content::ContentDb> {
    std::sync::Arc::new(sta_content::ContentDb::builder().profile(profile).build().unwrap())
}

/// The front end and a match of `profile`, in which player 1 owns unit 1.
fn app(profile: Profile) -> App {
    let db = db(profile);
    let source = ScriptedSource::from_json5("{ units: [{ id: 1, owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }] }", &db).unwrap();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
        .init_state::<AppState>()
        .insert_resource(Flow)
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::ZERO))
        .init_resource::<ButtonInput<KeyCode>>();
    configure_sets(&mut app);
    app.add_plugins((PresentationPlugin, NoticePlugin))
        .insert_resource(ContentRes(db))
        .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(1)));
    enter(&mut app, AppState::InGame);
    app
}

fn enter(app: &mut App, state: AppState) {
    app.world_mut().resource_mut::<NextState<AppState>>().set(state);
    app.update();
}

/// The texts no root hides, each once: a line of the feed is drawn over its own shadow.
fn on_screen(app: &mut App) -> Vec<(String, Color)> {
    let texts: Vec<_> = app.world_mut().query::<(Entity, &SpriteText)>().iter(app.world()).map(|(e, t)| (e, t.text.clone(), t.color)).collect();
    let hidden = |mut e: Entity| loop {
        if app.world().get::<Visibility>(e) == Some(&Visibility::Hidden) || app.world().get::<Node>(e).is_some_and(|n| n.display == Display::None) {
            return true;
        }
        let Some(up) = app.world().get::<ChildOf>(e) else { return false };
        e = up.parent();
    };
    texts.into_iter().filter(|(e, text, colour)| !text.is_empty() && *colour != Color::BLACK && !hidden(*e)).map(|(_, text, colour)| (text, colour)).collect()
}

fn words(app: &mut App) -> Vec<String> {
    on_screen(app).into_iter().map(|(text, _)| text).collect()
}

fn chat(app: &mut App, seat: u8, from: &str, text: &str) {
    app.world_mut().write_message(ChatMsg { seat: PlayerId(seat), from: from.into(), text: text.into() });
}

#[test]
fn a_match_shows_chat_and_the_games_lines_and_nothing_else() {
    let mut app = app(Profile::Sta2Classic);
    // A line of another player, and the player's own as it was sent.
    chat(&mut app, 2, "Ada", "hello");
    chat(&mut app, 1, "Bob", "hello yourself");
    app.world_mut().write_message(Notice::new(Severity::Warn, "Ada lost the connection").in_match(LineOf::Player(PlayerId(2))));
    app.world_mut().write_message(EventShown { at: None, show: EventShow { text: Some("An event".into()), marker: None } });
    // STA64's own: a ship is finished, and any other notice.
    let id = sta_sim::EntityId(1);
    app.world_mut().write_message(SimMsg(SimEvent::Built { builder: id, id }));
    app.world_mut().write_message(Notice::new(Severity::Info, "Shroud lifted"));
    app.update();
    app.update();
    let mut shown = words(&mut app);
    shown.sort();
    assert_eq!(shown, ["Ada : hello", "Ada lost the connection", "An event", "Bob : hello yourself"]);
    let log: Vec<_> = app.world().resource::<super::super::ChatLog>().lines.iter().map(|l| l.text.clone()).collect();
    assert!(log.contains(&"Unit complete".to_owned()) && log.contains(&"Shroud lifted".to_owned()), "both were raised: {log:?}");

    app.world_mut().resource_mut::<CineractiveState>().on = true;
    app.update();
    assert!(words(&mut app).is_empty(), "nothing over a cineractive");
}

#[test]
fn the_next_match_starts_without_the_lines_of_the_last() {
    let mut app = app(Profile::Sta2Classic);
    chat(&mut app, 2, "Ada", "bye");
    app.update();
    assert_eq!(words(&mut app), ["Ada : bye"]);
    enter(&mut app, AppState::Loading);
    enter(&mut app, AppState::InGame);
    app.update();
    assert!(words(&mut app).is_empty());
}

/// A world that stands still.
struct Still(std::sync::Arc<sta_sim::WorldView>);

impl sta_sim::WorldSource for Still {
    sta_sim::stateless_source!();
    fn step(&mut self, _: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
        sta_sim::TickOutput { view: self.0.clone(), events: Vec::new() }
    }

    fn view(&self) -> std::sync::Arc<sta_sim::WorldView> {
        self.0.clone()
    }
}

/// In the Armada II family only a match about flags or planets to defend names the others who are out.
#[test]
fn another_player_who_is_out_gets_a_line_where_the_game_has_one() {
    let flags = |view: &mut sta_sim::WorldView| view.match_flags = vec![(PlayerId(1), sta_sim::EntityId(1))];
    let planets = |view: &mut sta_sim::WorldView| view.defended_planets = vec![(PlayerId(1), None)];
    let neither = |_: &mut sta_sim::WorldView| {};
    type Change<'a> = &'a dyn Fn(&mut sta_sim::WorldView);
    let matches: [(Change, bool); 3] = [(&flags, true), (&planets, true), (&neither, false)];
    for profile in Profile::ALL {
        for (setup, objective) in matches {
            let mut app = app(profile);
            let mut view = (**app.world().resource::<SimLink>().curr()).clone();
            setup(&mut view);
            app.insert_resource(SimLink::new(Box::new(Still(std::sync::Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(1)));
            for player in [1, 2] {
                app.world_mut().write_message(SimMsg(SimEvent::PlayerEliminated { player: PlayerId(player) }));
            }
            app.update();
            app.update();
            let shown = words(&mut app);
            let expected = match profile {
                Profile::Sta1Classic => false,
                Profile::Native => true,
                Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => objective,
            };
            assert_eq!(shown.len(), usize::from(expected), "{profile:?}, objective {objective}: {shown:?}");
            assert!(shown.iter().all(|line| line.contains('2')), "the player's own is no line: {shown:?}");
        }
    }
}

#[test]
fn a_line_has_the_colour_of_its_game_or_player() {
    let (green, white, seat) = (Color::srgb(0.0, 1.0, 0.0), Color::WHITE, Color::srgb(0.2, 0.4, 0.6));
    for (profile, own, of_player) in [
        (Profile::Sta1Classic, green, green),
        (Profile::Sta2Classic, green, seat),
        (Profile::Fo3, white, seat),
        (Profile::FleetOps4, white, seat),
        (Profile::Fo4, white, seat),
    ] {
        let mut app = app(profile);
        // Player 2 has the fourth entry: the first is nobody's.
        app.insert_resource(TeamColours(["nobody", "first", "second", "third"].map(|name| (name.into(), if name == "third" { seat } else { Color::srgb(0.9, 0.1, 0.1) })).to_vec()));
        app.world_mut().write_message(Notice::new(Severity::Bad, "line").in_match(LineOf::Game));
        chat(&mut app, 2, "Ada", "hello");
        app.update();
        app.update();
        let colours: Vec<_> = on_screen(&mut app).into_iter().map(|(text, colour)| (text.starts_with("Ada"), colour)).collect();
        assert!(colours.len() == 2 && colours.contains(&(false, own)) && colours.contains(&(true, of_player)), "{profile:?}: {colours:?}");
    }
}

fn filled(profile: Profile, key: impl Fn(&str, &str) -> Option<i64>, lines: usize) -> Feed {
    let mut feed = Feed::new(rules::feed(profile, key));
    for i in 0..lines {
        feed.push(None, i.to_string(), LineOf::Game);
    }
    feed
}

fn left(feed: &Feed) -> Vec<&str> {
    feed.lines.iter().map(|l| l.text.as_str()).collect()
}

#[test]
fn one_line_too_many_pushes_the_oldest_out() {
    for (profile, most) in [(Profile::Sta1Classic, 6), (Profile::Sta2Classic, 10), (Profile::Fo3, 10), (Profile::FleetOps4, 10), (Profile::Fo4, 10)] {
        let feed = filled(profile, |_, _| None, most + 1);
        assert_eq!((feed.lines.len(), feed.lines[0].text.as_str()), (most, "1"), "{profile:?}");
    }
}

#[test]
fn armada_two_lines_go_each_after_the_time_of_the_header() {
    let mut feed = filled(Profile::Sta2Classic, |file, name| (file == "ART_CFG.h" && name == "SCROLL_INTERVAL").then_some(3000), 2);
    feed.advance(2.0);
    feed.push(None, "late".into(), LineOf::Game);
    feed.advance(1.5);
    assert_eq!(left(&feed), ["late"], "both older ones at once");
    feed.advance(1.6);
    assert!(feed.lines.is_empty());
    // Without the key, or with one that makes no sense: the engine's own time.
    for wrong in [None, Some(0), Some(-5)] {
        let mut feed = filled(Profile::Sta2Classic, |_, _| wrong, 1);
        feed.advance(4.9);
        assert_eq!(feed.lines.len(), 1);
        feed.advance(0.2);
        assert!(feed.lines.is_empty());
    }
}

#[test]
fn armada_one_lines_go_one_by_one_from_the_top() {
    let mut feed = filled(Profile::Sta1Classic, |file, name| (file == "RTS_CFG.h" && name == "SCROLL_INTERVAL").then_some(60), 3);
    feed.advance(1.9);
    assert_eq!(left(&feed), ["0", "1", "2"]);
    feed.advance(0.2);
    assert_eq!(left(&feed), ["1", "2"]);
    feed.advance(2.1);
    assert_eq!(left(&feed), ["2"]);
    // A full list starts the time anew when a line is pushed out.
    let mut feed = filled(Profile::Sta1Classic, |_, _| Some(60), 6);
    feed.advance(1.5);
    feed.push(None, "6".into(), LineOf::Game);
    feed.advance(1.0);
    assert_eq!(feed.lines.len(), 6);
}

#[test]
fn the_lines_start_at_their_place_and_follow_at_the_headers_distance() {
    for (profile, file, left, top, row) in [(Profile::Sta1Classic, "RTS_CFG.h", 1.5625, 2.083_333, 24.0 / 4.8), (Profile::Sta2Classic, "ART_CFG.h", 0.625, 12.5, 24.0 / 12.0)] {
        let rule = rules::feed(profile, |f, name| (f == file && name == "DEFAULT_CHAT_TEXT_HEIGHT").then_some(24));
        let mut app = app(profile);
        app.world_mut().resource_mut::<Feed>().rule = rule;
        chat(&mut app, 2, "Ada", "hello");
        app.update();
        app.update();
        let (root, kids) = app.world_mut().query_filtered::<(&Node, &Children), With<FeedRoot>>().single(app.world()).unwrap();
        let near = |v: Val, want: f32| matches!(v, Val::Percent(x) | Val::Vh(x) if (x - want).abs() < 1e-3);
        assert!(near(root.left, left) && near(root.top, top), "{profile:?}: {:?} {:?}", root.left, root.top);
        assert!(near(app.world().get::<Node>(kids[0]).unwrap().min_height, row), "{profile:?}");
    }
}

/// The font replaces the node of a text, so a box places the shadow, and both wrap at the width of the row.
#[test]
fn the_shadow_is_placed_by_a_box_of_its_own() {
    let mut app = app(Profile::Sta2Classic);
    chat(&mut app, 2, "Ada", "hello");
    app.update();
    app.update();
    let texts: Vec<_> = app.world_mut().query::<(Entity, &SpriteText, &ChildOf)>().iter(app.world()).map(|(e, t, up)| (e, t.color == Color::BLACK, up.parent())).collect();
    let is_row = |e: Entity| app.world().get::<FeedRow>(e).is_some();
    let node = |e: Entity| app.world().get::<Node>(e).unwrap();
    let (mut lines, mut shadows) = (0, 0);
    for (text, black, up) in texts {
        if is_row(up) {
            assert!(!black, "the shadow is not placed in the row itself");
            lines += 1;
        } else if app.world().get::<ChildOf>(up).is_some_and(|p| is_row(p.parent())) {
            assert!(black);
            assert_eq!((node(up).position_type, node(up).left, node(up).top), (PositionType::Absolute, Val::Px(1.0), Val::Px(1.0)));
            shadows += 1;
        } else {
            continue;
        }
        assert_eq!(node(text).position_type, PositionType::Relative);
        assert_eq!(node(up).width, Val::Percent(100.0));
    }
    assert_eq!((lines, shadows), (1, 1));
}

#[test]
fn a_line_that_stays_keeps_its_row() {
    let mut app = app(Profile::Sta2Classic);
    let rows = |app: &mut App| {
        let mut rows: Vec<_> = app.world_mut().query::<(Entity, &FeedRow)>().iter(app.world()).map(|(e, row)| (row.0, e)).collect();
        rows.sort();
        rows
    };
    chat(&mut app, 2, "Ada", "one");
    app.update();
    app.update();
    let first = rows(&mut app);
    chat(&mut app, 2, "Ada", "two");
    app.update();
    app.update();
    let both = rows(&mut app);
    assert_eq!((first.len(), both.len()), (1, 2));
    assert_eq!(both[0], first[0]);
    app.world_mut().resource_mut::<Feed>().advance(1000.0);
    app.update();
    assert!(rows(&mut app).is_empty());
}
