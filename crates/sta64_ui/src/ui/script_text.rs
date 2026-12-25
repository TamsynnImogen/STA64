//! Text a mission's script puts on screen outside titles (#2028 batch H1): the overlay messages of the
//! Roots loader's `UI:addMessage` and its `print` lines ([`Presentation::Message`],
//! [`Presentation::RemoveMessage`]), and the HUD's one team text line ([`Presentation::TeamText`]:
//! Armada II `SetTeamText`, the loader's `UI.teamText`).
//!
//! Rules (the loader's source and the executable, static):
//!
//! - An overlay message is drawn at its point of the game view with its justification and colour,
//!   in the default font, as given (no string table). A message with `fade` set comes up from
//!   nothing over [`FADE_SECS`] and, when its time ends, goes down to nothing over as long; any
//!   other one shows and goes at once. Its time is game time (the loader counts it on the game
//!   clock), so it stands while the game is paused.
//! - The team text is one line low on the left ([`TEAM_TEXT_AT`]) in red on a black shadow, looked up
//!   in the string table first; an empty text hides it. It is cleared when a match starts or a save loads (the original saves no on-screen text and a load wipes it).
//!
//! - Points are in the GUI canvas (`RTS_CFG.h`'s `cfgSCREEN_WIDTH` x `cfgSCREEN_HEIGHT`, the titles'
//!   canvas; [`SCRIPT_CANVAS`]), stretched over the window per axis.
//!   The team text's fixed point is in the same canvas.
//! - Justification: the low two bits place horizontally (0 left, 1 right, 2 centre), the next two
//!   vertically (0 top, 1 bottom, 2 centre). The plain forms place the block of lines by its widest line
//!   and start every line at the block's left edge; the `ByLine` forms (bit 16) place each line by its
//!   own width, so the lines are aligned inside the block ([`line_align`]).
//!
//! STA64's own choices: the text is in the theme's text size (the engine scales its glyphs with the
//! canvas too); the canvas is the stock one, not read from the mod's `RTS_CFG.h`. The fade's length is
//! the title fade's, which the same overlay text runs.

use bevy::prelude::*;
use sta_sim::SimEvent;
use sta_sim::present::Presentation;

use crate::sim_link::{SimLink, SimMsg};
use crate::shared::i18n::Strings;
use crate::ui::presentation::TITLES_Z;
use crate::render::sprite_font::{Align, SpriteTextStyle, sprite_text_styled};
use crate::ui::theme::{Theme, font_role};

/// The canvas a script's text points are on, stretched over the window per axis: the GUI canvas the
/// titles use (`cfgSCREEN_WIDTH` by `cfgSCREEN_HEIGHT`; read from the executable, static).
pub const SCRIPT_CANVAS: Vec2 = crate::ui::presentation::A2_CANVAS;
/// One second up from nothing or down to nothing (the overlay text's fade, as the titles').
pub const FADE_SECS: f64 = 1.0;
/// Where the team text line starts (read from the executable, static), on [`SCRIPT_CANVAS`].
pub const TEAM_TEXT_AT: Vec2 = Vec2::new(50.0, 740.0);
/// The team text's colour and its shadow's.
const TEAM_TEXT_COLOUR: Color = Color::srgb(1.0, 0.0, 0.0);
const TEAM_TEXT_SHADOW: Color = Color::BLACK;
/// Below the titles.
const SCRIPT_TEXT_Z: i32 = TITLES_Z - 1;

/// One overlay message on screen.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayLine {
    pub id: u32,
    pub text: String,
    /// Its point on [`SCRIPT_CANVAS`].
    pub at: Vec2,
    pub justify: u8,
    pub rgb: [f32; 3],
    pub fade: bool,
    /// Game seconds it came up at, and its time (`None`: until removed).
    pub shown: f64,
    pub seconds: Option<f64>,
    /// Game seconds its fade out began at.
    pub out: Option<f64>,
}

impl OverlayLine {
    /// The colour scale at game time `now`: the fade in less the fade out.
    pub fn level(&self, now: f64) -> f32 {
        if !self.fade {
            return 1.0;
        }
        let up = ((now - self.shown) / FADE_SECS).clamp(0.0, 1.0);
        let down = self.out.map_or(0.0, |o| ((now - o) / FADE_SECS).clamp(0.0, 1.0));
        (up - down).max(0.0) as f32
    }
}

/// The script's overlay messages and team text.
#[derive(Resource, Debug, Default)]
pub struct ScriptText {
    pub lines: Vec<OverlayLine>,
    pub team_text: String,
    /// What the drawn nodes show: the lines (id and text) and the team text. A fade changes only the
    /// colour of the drawn text.
    drawn: Option<(Vec<(u32, String)>, String)>,
}

impl ScriptText {
    /// Apply one request at game time `now`; false for a request that is not this module's.
    pub fn apply(&mut self, p: &Presentation, now: f64) -> bool {
        match p {
            Presentation::Message { id, text, x, y, justify, rgb, fade, seconds } => {
                self.lines.retain(|l| l.id != *id);
                self.lines.push(OverlayLine {
                    id: *id,
                    text: text.clone(),
                    at: Vec2::new(*x as f32, *y as f32),
                    justify: *justify,
                    rgb: rgb.map(|c| c.to_f32()),
                    fade: *fade,
                    shown: now,
                    seconds: seconds.map(|s| f64::from(s.to_f32())),
                    out: None,
                });
            }
            Presentation::RemoveMessage { id } => self.lines.retain(|l| l.id != *id),
            Presentation::TeamText { text } => self.team_text.clone_from(text),
            _ => return false,
        }
        true
    }

    /// Game time is `now`: messages whose time has ended fade out or go, faded ones go.
    pub fn advance(&mut self, now: f64) {
        for l in &mut self.lines {
            if l.out.is_none() && l.fade && l.seconds.is_some_and(|s| now - l.shown >= s) {
                l.out = Some(l.shown + l.seconds.unwrap_or_default());
            }
        }
        self.lines.retain(|l| match (l.fade, l.seconds, l.out) {
            (false, Some(s), _) => now - l.shown < s,
            (true, _, Some(o)) => now - o < FADE_SECS,
            _ => true,
        });
    }

    pub fn clear(&mut self) {
        *self = ScriptText::default();
    }
}

/// The game clock in seconds (it stands while the game or a script pauses the world).
fn game_seconds(link: Option<&SimLink>) -> f64 {
    link.map_or(0.0, |l| l.curr().clock as f64 / f64::from(sta_sim::TICK_HZ))
}

pub(crate) fn consume(mut events: MessageReader<SimMsg>, link: Option<Res<SimLink>>, mut text: ResMut<ScriptText>) {
    let now = game_seconds(link.as_deref());
    for SimMsg(e) in events.read() {
        if let SimEvent::Present(p) = e {
            text.apply(p, now);
        }
    }
    text.advance(now);
}

/// Where a zero-size anchor puts its text for the engine's justification number: horizontal from the low
/// two bits (0 left, 1 right, 2 centre), vertical from the next two (0 top, 1 bottom, 2 centre). The
/// `ByLine` bit (16) places the block as the plain form does; its lines are aligned by [`line_align`].
pub fn anchor(justify: u8) -> (JustifyContent, AlignItems) {
    let h = match justify & 3 {
        1 => JustifyContent::FlexEnd,
        2 => JustifyContent::Center,
        _ => JustifyContent::FlexStart,
    };
    let v = match (justify >> 2) & 3 {
        1 => AlignItems::FlexEnd,
        2 => AlignItems::Center,
        _ => AlignItems::FlexStart,
    };
    (h, v)
}

/// How the lines of a message line up inside its block: the plain forms start every line at the block's
/// left edge; the `ByLine` forms (bit 16) place each line by its own width, which for a block about a
/// point is each line aligned by the horizontal mode (read from the executable, static).
pub fn line_align(justify: u8) -> Align {
    match (justify & 16 != 0, justify & 3) {
        (true, 1) => Align::Right,
        (true, 2) => Align::Center,
        _ => Align::Left,
    }
}

#[derive(Component)]
struct ScriptTextLayer;

fn spawn_layer(mut commands: Commands) {
    commands.spawn((
        ScriptTextLayer,
        Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
        GlobalZIndex(SCRIPT_TEXT_Z),
        Pickable::IGNORE,
    ));
}

/// A zero-size node at `at` on the canvas, its text placed about it by `justify`.
fn anchored(at: Vec2, justify: u8) -> Node {
    let (justify_content, align_items) = anchor(justify);
    Node {
        position_type: PositionType::Absolute,
        left: Val::Percent(at.x / SCRIPT_CANVAS.x * 100.0),
        top: Val::Percent(at.y / SCRIPT_CANVAS.y * 100.0),
        width: Val::Px(0.0),
        height: Val::Px(0.0),
        justify_content,
        align_items,
        overflow: Overflow::visible(),
        ..default()
    }
}

/// The text node of overlay line `id`.
#[derive(Component)]
struct LineText(u32);

/// A line's colour at its fade level.
fn line_colour(l: &OverlayLine, now: f64) -> Color {
    let level = l.level(now);
    let [r, g, b] = l.rgb.map(|c| (c * level).clamp(0.0, 1.0));
    Color::srgb(r, g, b)
}

fn draw(
    mut commands: Commands,
    theme: Res<Theme>,
    strings: Option<Res<Strings>>,
    link: Option<Res<SimLink>>,
    mut text: ResMut<ScriptText>,
    layer: Query<(Entity, Option<&Children>), With<ScriptTextLayer>>,
    mut drawn: Query<(&LineText, &mut crate::render::sprite_font::SpriteText)>,
) {
    let now = game_seconds(link.as_deref());
    let key = (text.lines.iter().map(|l| (l.id, l.text.clone())).collect::<Vec<_>>(), text.team_text.clone());
    if text.drawn.as_ref() == Some(&key) {
        // Only the fades move: recolour the drawn text where its level changed.
        for (LineText(id), mut t) in &mut drawn {
            if let Some(l) = text.lines.iter().find(|l| l.id == *id) {
                let c = line_colour(l, now);
                if t.color != c {
                    t.color = c;
                }
            }
        }
        return;
    }
    let Ok((root, kids)) = layer.single() else { return };
    for k in kids.into_iter().flatten() {
        commands.entity(*k).despawn();
    }
    let size = theme.text_size;
    let style = || SpriteTextStyle::role(font_role(&theme, size));
    for l in &text.lines {
        let lines = SpriteTextStyle { align: line_align(l.justify), ..style() };
        commands.entity(root).with_child((anchored(l.at, l.justify), children![(LineText(l.id), sprite_text_styled(l.text.clone(), size, line_colour(l, now), lines))]));
    }
    if !text.team_text.is_empty() {
        let shown = strings.as_deref().map_or(text.team_text.as_str(), |s| s.game_text(&text.team_text)).to_owned();
        // One screen pixel down and right.
        let shadow = TEAM_TEXT_AT + Vec2::ONE;
        commands.entity(root).with_child((anchored(shadow, 0), children![sprite_text_styled(shown.clone(), size, TEAM_TEXT_SHADOW, style())]));
        commands.entity(root).with_child((anchored(TEAM_TEXT_AT, 0), children![sprite_text_styled(shown, size, TEAM_TEXT_COLOUR, style())]));
    }
    text.drawn = Some(key);
}

fn reset(mut text: ResMut<ScriptText>) {
    text.clear();
}

pub(crate) fn build(app: &mut App) {
    use crate::app::{AppState, GameSet};
    app.init_resource::<ScriptText>()
        .add_systems(Startup, spawn_layer.run_if(resource_exists::<Theme>))
        // The team text is cleared when a match starts, and nothing of the last match's text stays.
        .add_systems(OnEnter(AppState::Loading), reset)
        .add_systems(OnEnter(AppState::FrontEnd), reset)
        .add_systems(Update, (consume, draw.run_if(resource_exists::<Theme>)).chain().in_set(GameSet::Ui));
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_core::Fixed;

    fn message(id: u32, fade: bool, seconds: Option<i32>) -> Presentation {
        Presentation::Message { id, text: format!("m{id}"), x: 10, y: 20, justify: 10, rgb: [Fixed::ONE, Fixed::from_f64(0.5), Fixed::from_int(3)], fade, seconds: seconds.map(Fixed::from_int) }
    }

    #[test]
    fn a_message_shows_for_its_game_time_and_a_removal_takes_it_down() {
        let mut t = ScriptText::default();
        assert!(t.apply(&message(1, false, Some(4)), 10.0));
        assert!(t.apply(&message(2, false, None), 10.0));
        assert_eq!((t.lines[0].at, t.lines[0].justify, t.lines[0].rgb), (Vec2::new(10.0, 20.0), 10, [1.0, 0.5, 3.0]));
        t.advance(13.9);
        assert_eq!(t.lines.len(), 2);
        t.advance(14.0);
        assert_eq!(t.lines.iter().map(|l| l.id).collect::<Vec<_>>(), [2], "its time is up; one with none stays");
        assert!(t.apply(&Presentation::RemoveMessage { id: 2 }, 15.0));
        assert!(t.apply(&Presentation::RemoveMessage { id: 9 }, 15.0), "an id not shown changes nothing");
        assert!(t.lines.is_empty());
        assert!(!t.apply(&Presentation::StopMusic, 15.0));
    }

    #[test]
    fn a_fading_message_comes_up_and_goes_down_over_a_second() {
        let mut t = ScriptText::default();
        t.apply(&message(1, true, Some(3)), 0.0);
        let level = |t: &ScriptText, now| t.lines[0].level(now);
        assert_eq!((level(&t, 0.0), level(&t, 0.5), level(&t, 2.0)), (0.0, 0.5, 1.0));
        t.advance(3.5);
        assert_eq!(t.lines[0].out, Some(3.0), "the fade out starts when its time ends");
        assert_eq!(level(&t, 3.5), 0.5);
        t.advance(4.0);
        assert!(t.lines.is_empty());
    }

    #[test]
    fn the_team_text_is_replaced_and_an_empty_one_hides_it() {
        let mut t = ScriptText::default();
        t.apply(&Presentation::TeamText { text: "A".into() }, 0.0);
        t.apply(&Presentation::TeamText { text: "B".into() }, 1.0);
        assert_eq!(t.team_text, "B");
        t.apply(&Presentation::TeamText { text: String::new() }, 2.0);
        assert!(t.team_text.is_empty());
    }

    #[test]
    fn justification_numbers_place_the_text_about_its_point() {
        assert_eq!(anchor(0), (JustifyContent::FlexStart, AlignItems::FlexStart), "top left");
        assert_eq!(anchor(1), (JustifyContent::FlexEnd, AlignItems::FlexStart), "top right");
        assert_eq!(anchor(6), (JustifyContent::Center, AlignItems::FlexEnd), "bottom centre");
        assert_eq!(anchor(10), (JustifyContent::Center, AlignItems::Center), "centre");
        assert_eq!(anchor(25), anchor(9), "by line as the plain form");
    }

    /// The plain forms start every line at the block's left edge; the by-line forms align each line by
    /// the horizontal mode.
    #[test]
    fn by_line_justifications_align_each_line_and_the_plain_ones_do_not() {
        for plain in [0, 1, 2, 6, 9, 10] {
            assert_eq!(line_align(plain), crate::render::sprite_font::Align::Left, "{plain}");
        }
        assert_eq!(line_align(16), crate::render::sprite_font::Align::Left, "top left by line");
        assert_eq!(line_align(17), crate::render::sprite_font::Align::Right, "top right by line");
        assert_eq!(line_align(26), crate::render::sprite_font::Align::Center, "centre by line");
        assert_eq!(line_align(22), crate::render::sprite_font::Align::Center, "bottom centre by line");
    }

    /// A point low on the canvas is on screen.
    #[test]
    fn a_point_low_on_the_canvas_is_on_screen() {
        let n = anchored(Vec2::new(1200.0, 1080.0), 10);
        assert_eq!((n.left, n.top), (Val::Percent(75.0), Val::Percent(90.0)));
    }

    #[test]
    fn a_load_leaves_no_script_text() {
        use crate::app::AppState;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin)).init_state::<AppState>().add_message::<SimMsg>();
        crate::app::configure_sets(&mut app);
        build(&mut app);
        // A load leaves the running match for the front end, then enters the loading state.
        for to in [AppState::FrontEnd, AppState::Loading] {
            let mut text = app.world_mut().resource_mut::<ScriptText>();
            text.apply(&message(5, false, None), 0.0);
            text.apply(&Presentation::TeamText { text: "T".into() }, 0.0);
            assert!(!app.world().resource::<ScriptText>().lines.is_empty());
            app.world_mut().resource_mut::<NextState<AppState>>().set(to);
            app.update();
            let t = app.world().resource::<ScriptText>();
            assert!(t.lines.is_empty() && t.team_text.is_empty(), "{to:?}: nothing of the old text stays");
        }
    }

    #[test]
    fn requests_reach_the_text_through_the_sim_events() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_message::<SimMsg>();
        crate::app::configure_sets(&mut app);
        build(&mut app);
        app.world_mut().write_message(SimMsg(SimEvent::Present(message(4, false, None))));
        app.world_mut().write_message(SimMsg(SimEvent::Present(Presentation::TeamText { text: "T".into() })));
        app.update();
        let t = app.world().resource::<ScriptText>();
        assert_eq!((t.lines.iter().map(|l| l.id).collect::<Vec<_>>(), t.team_text.as_str()), (vec![4], "T"));
    }

    /// The drawn nodes: (left %, top %, justify, align, text, colour) per anchored text, in spawn order.
    fn drawn(app: &mut App) -> Vec<(Val, Val, JustifyContent, AlignItems, String, Color)> {
        let mut q = app.world_mut().query::<(&Node, &Children)>();
        let mut t = app.world_mut().query::<&crate::render::sprite_font::SpriteText>();
        let mut out = Vec::new();
        for (n, kids) in q.iter(app.world()) {
            for k in kids {
                if let Ok(text) = t.get(app.world(), *k) {
                    out.push((n.left, n.top, n.justify_content, n.align_items, text.text.clone(), text.color));
                }
            }
        }
        out
    }

    #[test]
    fn lines_and_the_team_text_are_placed_on_the_script_canvas_and_fades_only_recolour() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_message::<SimMsg>().insert_resource(Theme::default());
        crate::app::configure_sets(&mut app);
        build(&mut app);
        let plain = Presentation::Message { id: 1, text: "a".into(), x: 800, y: 300, justify: 0, rgb: [Fixed::ONE, Fixed::ZERO, Fixed::ZERO], fade: false, seconds: None };
        let centred = Presentation::Message { id: 2, text: "b".into(), x: 400, y: 600, justify: 10, rgb: [Fixed::ZERO, Fixed::ONE, Fixed::ZERO], fade: true, seconds: None };
        for p in [plain, centred, Presentation::TeamText { text: "T".into() }] {
            app.world_mut().write_message(SimMsg(SimEvent::Present(p)));
        }
        app.update();
        app.update();
        let d = drawn(&mut app);
        let find = |text: &str, colour: Color| d.iter().find(|x| x.4 == text && x.5 == colour).cloned();
        let pct = Val::Percent;
        // (800, 300) on the canvas, top left.
        assert_eq!(find("a", Color::srgb(1.0, 0.0, 0.0)), Some((pct(50.0), pct(25.0), JustifyContent::FlexStart, AlignItems::FlexStart, "a".into(), Color::srgb(1.0, 0.0, 0.0))), "{d:?}");
        // Centred both ways about (400, 600); a fading line starts from nothing.
        assert_eq!(find("b", Color::srgb(0.0, 0.0, 0.0)), Some((pct(25.0), pct(50.0), JustifyContent::Center, AlignItems::Center, "b".into(), Color::srgb(0.0, 0.0, 0.0))), "{d:?}");
        // The team text and its shadow one pixel down and right.
        let team = find("T", TEAM_TEXT_COLOUR).expect("team text");
        assert_eq!((team.0, team.1), (pct(50.0 / 1600.0 * 100.0), pct(740.0 / 1200.0 * 100.0)));
        let shadow = find("T", TEAM_TEXT_SHADOW).expect("shadow");
        assert_eq!((shadow.0, shadow.1), (pct(51.0 / 1600.0 * 100.0), pct(741.0 / 1200.0 * 100.0)));
        assert_eq!(d.len(), 4, "{d:?}");

        // A fade step recolours the same text entity; nothing is respawned.
        let mut q = app.world_mut().query_filtered::<Entity, With<LineText>>();
        let before: Vec<Entity> = q.iter(app.world()).collect();
        app.world_mut().resource_mut::<ScriptText>().lines.iter_mut().for_each(|l| l.shown -= FADE_SECS / 2.0);
        app.update();
        let after: Vec<Entity> = q.iter(app.world()).collect();
        assert_eq!(before, after);
        let half = drawn(&mut app).into_iter().find(|x| x.4 == "b").map(|x| x.5);
        assert_eq!(half, Some(Color::srgb(0.0, 0.5, 0.0)));
    }
}
