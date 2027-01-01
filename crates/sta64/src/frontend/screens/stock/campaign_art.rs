//! The pictures of the stock Single Player screen's campaign cards, for the two games whose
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
            // Their Single Player pictures carry the cards, or the game has none: a mod of
            // theirs that chooses the Armada II look keeps its own screen.
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Native => None,
        }
    }

    /// The shell canvas the rectangles below are on, px. Executable, static.
    pub(crate) fn canvas(self) -> Vec2 {
        match self {
            CardGame::Armada1 => Vec2::new(640.0, 480.0),
            CardGame::Armada2 => Vec2::new(800.0, 600.0),
        }
    }

    pub(crate) fn cards(self) -> usize {
        match self {
            CardGame::Armada1 => 5,
            CardGame::Armada2 => 4,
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
            CardGame::Armada2 => {
                let r = super::layout::A2_CARDS[i.min(3)];
                (r.x, r.y, r.w, r.h)
            }
        };
        Rect::new(x, y, x + w, y + h)
    }

    /// The movie a card plays while nothing points at it.
    fn idle(self, i: usize) -> &'static str {
        match self {
            CardGame::Armada1 => [art::A1_SP_FED_IDLE, art::A1_SP_KLING_IDLE, art::A1_SP_ROM_IDLE, art::A1_SP_BORG_IDLE, art::A1_SP_OMEGA_IDLE][i.min(4)],
            CardGame::Armada2 => [art::A2_SP_CARD0_OPEN, art::A2_SP_CARD1_OPEN, art::A2_SP_CARD2_OPEN, art::A2_SP_CARD3_OPEN][i.min(3)],
        }
    }

    /// The movie a card plays under the pointer.
    pub(crate) fn hover(self, i: usize) -> &'static str {
        match self {
            CardGame::Armada1 => [art::A1_SP_FED_HOVER, art::A1_SP_KLING_HOVER, art::A1_SP_ROM_HOVER, art::A1_SP_BORG_HOVER, art::A1_SP_OMEGA_HOVER][i.min(4)],
            CardGame::Armada2 => [art::A2_SP_CARD0_HOVER_BIK, art::A2_SP_CARD1_HOVER_BIK, art::A2_SP_CARD2_HOVER_BIK, art::A2_SP_CARD3_HOVER_BIK][i.min(3)],
        }
    }

    /// What card `i` shows while nothing points at it, by whether its campaign is `open`.
    ///
    /// - Armada I plays the idle movie of its first four campaigns whether or not they are
    ///   open, and draws nothing for the fifth until it is. Executable, static.
    /// - Armada II plays the movie of an open campaign and draws the gray picture of a locked
    ///   third or fourth one; it has no locked state for the first two. Executable, static.
    pub(crate) fn picture(self, i: usize, open: bool) -> CardPicture {
        match self {
            CardGame::Armada1 if i < 4 || open => CardPicture::Movie(self.idle(i)),
            CardGame::Armada1 => CardPicture::None,
            CardGame::Armada2 => match (i, open) {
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
    fn only_the_two_stock_games_draw_cards_and_armada_two_only_under_the_stock_look() {
        use sta_content::Profile::*;
        assert_eq!(CardGame::of(Sta1Classic, true), Some(CardGame::Armada1));
        assert_eq!(CardGame::of(Sta1Classic, false), Some(CardGame::Armada1));
        assert_eq!(CardGame::of(Sta2Classic, true), Some(CardGame::Armada2));
        assert_eq!(CardGame::of(Sta2Classic, false), None);
        for profile in [Fo3, FleetOps4, Fo4, Native] {
            assert_eq!(CardGame::of(profile, true), None, "{profile:?}: also when its mod chooses the Armada II look");
        }
    }

    #[test]
    fn cards_scale_with_the_picture_and_stay_inside_it() {
        for g in [CardGame::Armada1, CardGame::Armada2] {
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
