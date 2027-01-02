//! The pictures of the stock Single Player screen's campaign cards, for the games whose
//! executable draws them from separate files over the backdrop.
//!
//! Both originals keep this screen on the display while the mission list is open: the list is a
//! window over it, and the screen under it stops where it was, the chosen campaign's card in its
//! hover picture. So the same layer is drawn by Single Player (alive: the idle movies loop) and
//! under the mission list (still: each movie's first frame).
//!
//! Rectangles are on each game's own shell canvas and are read from the executable (static); the
//! files are the install's, so a mod that replaces them is drawn the same way.

use bevy::ecs::relationship::RelatedSpawnerCommands;
use bevy::math::{Rect, Vec2};
use bevy::prelude::*;

use crate::frontend::shell_art::{self as art, A2SingleOverlay, NativeArtSize, ShellIdleBik};

type Box_<'a> = RelatedSpawnerCommands<'a, ChildOf>;

/// The game whose Single Player screen is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardGame {
    /// Five campaigns on a 640x480 canvas; an idle and a hover movie each.
    Armada1,
    /// Four campaigns on an 800x600 canvas; a normal and a glow movie each, and a gray picture
    /// for each of the two that can be locked.
    Armada2,
    /// Roots: Armada II's four cards, files and rules, on a canvas one and a half times the
    /// size (the sizes of its own files; read from data). Its stock backdrop paints all four
    /// cards and its stock movies are blank placeholders, so the layer shows what a mod brings.
    Roots,
}

/// What a card shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardPicture {
    /// Nothing over the backdrop.
    None,
    /// A picture file, drawn as it is.
    Still(&'static str),
    /// A movie: its first frame, and the whole movie looping while the screen is alive.
    Movie(&'static str),
}

impl CardGame {
    /// The game whose campaign cards the Single Player screen and the mission list over it
    /// draw, by the game the content is of; `stock_look`: the stock look is on.
    pub(crate) fn of(profile: sta_content::Profile, stock_look: bool) -> Option<Self> {
        use sta_content::Profile;
        match profile {
            // Armada I's shell is drawn under every look.
            Profile::Sta1Classic => Some(CardGame::Armada1),
            Profile::Sta2Classic => stock_look.then_some(CardGame::Armada2),
            Profile::Fo4 => stock_look.then_some(CardGame::Roots),
            // Fleet Operations 3 and 4: not looked at. Native has no stock screen. A mod of
            // theirs that chooses the Armada II look keeps its own screen.
            Profile::Fo3 | Profile::FleetOps4 | Profile::Native => None,
        }
    }

    /// The shell canvas the rectangles below are on, px. Executable, static.
    pub(crate) fn canvas(self) -> Vec2 {
        match self {
            CardGame::Armada1 => Vec2::new(640.0, 480.0),
            CardGame::Armada2 => Vec2::new(800.0, 600.0),
            CardGame::Roots => Vec2::new(1200.0, 900.0),
        }
    }

    pub(crate) fn cards(self) -> usize {
        match self {
            CardGame::Armada1 => 5,
            CardGame::Armada2 | CardGame::Roots => 4,
        }
    }

    /// Card `i`'s rectangle on the canvas: where its movies are drawn and where it takes the
    /// pointer. Executable, static.
    pub(crate) fn card(self, i: usize) -> Rect {
        let (x, y, w, h) = match self {
            CardGame::Armada1 => match i {
                0 => (0.0, 30.0, 280.0, 190.0),
                1 => (360.0, 30.0, 280.0, 190.0),
                2 => (0.0, 250.0, 280.0, 190.0),
                3 => (360.0, 250.0, 280.0, 190.0),
                _ => (280.0, 130.0, 80.0, 220.0),
            },
            CardGame::Armada2 | CardGame::Roots => {
                let r = super::layout::A2_CARDS[i.min(3)];
                (r.x, r.y, r.w, r.h)
            }
        };
        let s = if self == CardGame::Roots { 1.5 } else { 1.0 };
        Rect::new(x * s, y * s, (x + w) * s, (y + h) * s)
    }

    /// Where campaign `i` of `n` takes the pointer: its card. Roots has no card for a campaign
    /// past the fourth; those share the centre panel between the cards, so that a catalogue
    /// with more campaigns can still reach them (STA64's choice; an extension
    /// library some mods bring lists them in a window STA64 does not have).
    pub(crate) fn spot(self, i: usize, n: usize) -> Rect {
        if self != CardGame::Roots || i < 4 {
            return self.card(i);
        }
        // The panel, less the sliver that would reach into the lower cards.
        let h = 163.5 / n.saturating_sub(4).max(1) as f32;
        let y = 361.5 + h * (i - 4) as f32;
        Rect::new(484.5, y, 709.5, y + h)
    }

    /// The movie a card plays while nothing points at it.
    fn idle(self, i: usize) -> &'static str {
        match self {
            CardGame::Armada1 => [art::A1_SP_FED_IDLE, art::A1_SP_KLING_IDLE, art::A1_SP_ROM_IDLE, art::A1_SP_BORG_IDLE, art::A1_SP_OMEGA_IDLE][i.min(4)],
            CardGame::Armada2 | CardGame::Roots => [art::A2_SP_CARD0_OPEN, art::A2_SP_CARD1_OPEN, art::A2_SP_CARD2_OPEN, art::A2_SP_CARD3_OPEN][i.min(3)],
        }
    }

    /// The movie a card plays under the pointer.
    pub(crate) fn hover(self, i: usize) -> &'static str {
        match self {
            CardGame::Armada1 => [art::A1_SP_FED_HOVER, art::A1_SP_KLING_HOVER, art::A1_SP_ROM_HOVER, art::A1_SP_BORG_HOVER, art::A1_SP_OMEGA_HOVER][i.min(4)],
            CardGame::Armada2 | CardGame::Roots => [art::A2_SP_CARD0_HOVER_BIK, art::A2_SP_CARD1_HOVER_BIK, art::A2_SP_CARD2_HOVER_BIK, art::A2_SP_CARD3_HOVER_BIK][i.min(3)],
        }
    }

    /// What card `i` shows while nothing points at it, by whether its campaign is `open`.
    ///
    /// - Armada I plays the idle movie of its first four campaigns whether or not they are
    ///   open, and draws nothing for the fifth until it is. Executable, static.
    /// - Armada II plays the movie of an open campaign and draws the gray picture of a locked
    ///   third or fourth one; it has no locked state for the first two. Executable, static.
    /// - Roots keeps that screen of Armada II's (the same files at its own sizes). The screen
    ///   and its backdrop are seen on the bench; the card layer itself is read from data. An
    ///   extension library some mods bring puts a campaign list window over it.
    pub(crate) fn picture(self, i: usize, open: bool) -> CardPicture {
        match self {
            CardGame::Armada1 if i < 4 || open => CardPicture::Movie(self.idle(i)),
            CardGame::Armada1 => CardPicture::None,
            CardGame::Armada2 | CardGame::Roots => match (i, open) {
                (2, false) => CardPicture::Still(art::A2_SP_CARD2_LOCKED),
                (3, false) => CardPicture::Still(art::A2_SP_CARD3_LOCKED),
                _ => CardPicture::Movie(self.idle(i)),
            },
        }
    }

    /// The canvas rectangle `r` inside the drawn picture `pic`.
    pub(crate) fn place(self, pic: Rect, r: Rect) -> Rect {
        let s = pic.size() / self.canvas();
        Rect::from_corners(pic.min + r.min * s, pic.min + r.max * s)
    }
}

/// Marks a card's picture node, for tests and for telling the layer's nodes from the buttons.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CampaignCardArt(pub usize);

/// Draw the cards' pictures into the picture rectangle `pic`. `open(i)` says whether campaign
/// `i` can be entered. `chosen` is the campaign whose mission list is up: its card shows the
/// first frame of its hover movie. `alive` loops the idle movies; without it they stay on
/// their first frame.
pub(crate) fn spawn(p: &mut Box_<'_>, game: CardGame, pic: Rect, open: impl Fn(usize) -> bool, chosen: Option<usize>, alive: bool) {
    let scale = pic.size() / game.canvas();
    if game == CardGame::Armada1 {
        // The screen's title picture. Executable, static.
        let r = game.place(pic, Rect::new(256.0, 12.0, 384.0, 28.0));
        p.spawn((A2SingleOverlay(art::A1_SP_TITLE), Pickable::IGNORE, node(r)));
    }
    for i in 0..game.cards() {
        let r = game.place(pic, game.card(i));
        let picture = match game.picture(i, open(i)) {
            CardPicture::Movie(_) if chosen == Some(i) => CardPicture::Still(game.hover(i)),
            other => other,
        };
        // A picture is drawn at its own size from the card's corner, as the originals copy it; one
        // that is larger than the card (a mod's) is fitted into the card.
        match picture {
            CardPicture::None => {}
            CardPicture::Still(stem) => {
                p.spawn((CampaignCardArt(i), A2SingleOverlay(stem), NativeArtSize { scale, within: r.size() }, Pickable::IGNORE, node(r)));
            }
            CardPicture::Movie(path) => {
                let mut still = p.spawn((CampaignCardArt(i), A2SingleOverlay(path), NativeArtSize { scale, within: r.size() }, Pickable::IGNORE, node(r)));
                if alive {
                    still.with_child((
                        ShellIdleBik(path),
                        Pickable::IGNORE,
                        Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
                    ));
                }
            }
        }
    }
}

fn node(r: Rect) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(r.min.x),
        top: Val::Px(r.min.y),
        width: Val::Px(r.width()),
        height: Val::Px(r.height()),
        ..default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn armada_two_plays_open_cards_and_grays_only_the_two_lockable_ones() {
        let g = CardGame::Armada2;
        for i in 0..4 {
            assert!(matches!(g.picture(i, true), CardPicture::Movie(_)), "card {i} open");
        }
        assert!(matches!(g.picture(0, false), CardPicture::Movie(_)), "the first two have no locked picture");
        assert!(matches!(g.picture(1, false), CardPicture::Movie(_)));
        assert_eq!(g.picture(2, false), CardPicture::Still(art::A2_SP_CARD2_LOCKED));
        assert_eq!(g.picture(3, false), CardPicture::Still(art::A2_SP_CARD3_LOCKED));
    }

    #[test]
    fn armada_one_plays_four_cards_always_and_hides_the_fifth_until_open() {
        let g = CardGame::Armada1;
        for i in 0..4 {
            assert!(matches!(g.picture(i, false), CardPicture::Movie(_)), "card {i} locked still plays");
        }
        assert_eq!(g.picture(4, false), CardPicture::None);
        assert!(matches!(g.picture(4, true), CardPicture::Movie(_)));
    }

    #[test]
    fn cards_are_drawn_for_both_stock_games_and_roots_and_the_latter_two_only_under_the_stock_look() {
        use sta_content::Profile::*;
        assert_eq!(CardGame::of(Sta1Classic, true), Some(CardGame::Armada1));
        assert_eq!(CardGame::of(Sta1Classic, false), Some(CardGame::Armada1));
        assert_eq!(CardGame::of(Sta2Classic, true), Some(CardGame::Armada2));
        assert_eq!(CardGame::of(Sta2Classic, false), None);
        assert_eq!(CardGame::of(Fo4, true), Some(CardGame::Roots));
        assert_eq!(CardGame::of(Fo4, false), None);
        for profile in [Fo3, FleetOps4, Native] {
            assert_eq!(CardGame::of(profile, true), None, "{profile:?}: also when its mod chooses the Armada II look");
        }
    }

    #[test]
    fn roots_cards_are_armada_twos_at_one_and_a_half_times_the_size_and_extra_campaigns_overlap_none() {
        let (a2, roots) = (CardGame::Armada2, CardGame::Roots);
        for i in 0..4 {
            assert_eq!(roots.card(i).size(), a2.card(i).size() * 1.5);
            assert_eq!(roots.card(i).min / roots.canvas(), a2.card(i).min / a2.canvas());
        }
        for n in [5, 7] {
            let spots: Vec<Rect> = (0..n).map(|i| roots.spot(i, n)).collect();
            for (i, a) in spots.iter().enumerate() {
                for b in &spots[..i] {
                    let both = a.intersect(*b);
                    assert!(both.width() <= 0.0 || both.height() <= 0.0, "{n} campaigns: {a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn cards_scale_with_the_picture_and_stay_inside_it() {
        for g in [CardGame::Armada1, CardGame::Armada2, CardGame::Roots] {
            let pic = Rect::new(240.0, 0.0, 1680.0, 1080.0);
            for i in 0..g.cards() {
                let r = g.place(pic, g.card(i));
                assert!(pic.contains(r.min) && pic.contains(r.max), "{g:?} card {i}: {r:?}");
            }
            let first = g.place(pic, g.card(0));
            assert_eq!(first.min, pic.min + g.card(0).min * (1440.0 / g.canvas().x));
        }
    }
}
