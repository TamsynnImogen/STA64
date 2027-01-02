//! Armada I's order keys from the install's input map. The game gives one key to several orders; STA64 presses the
//! one whose button is on the page shown, and where no such button is shown every order of the key is tried, as with
//! STA64's own keys. INTERIM: that the shown page decides is STA64's reading, the original's rule was not traced.
//!
//! Most words stand for an action of STA64's (`input::map_keys`); the rest are here.

use bevy::prelude::{ButtonInput, KeyCode, MouseButton};

use crate::input::input_map::{DoubleClicks, InputMap, plain_keys};
use crate::shared::keys::{Action, KeyBindings};
use crate::ui::hud::HudFeed;
use crate::ui::hud::model::{Act, Look, Page, TargetMode};
use crate::ui::hud::stock::StockState;
use sta_sim::command::AlertState;

/// The map's words for commands without an action of STA64's (lookup names; read from the executable, static).
fn words() -> [(&'static str, Act); 7] {
    [
        ("recrew", Act::Recrew),
        ("harvest", Act::Target(TargetMode::Mine)),
        ("rally", Act::Target(TargetMode::Rally)),
        ("green", Act::Alert(AlertState::Green)),
        ("yellow", Act::Alert(AlertState::Yellow)),
        ("red", Act::Alert(AlertState::Red)),
        ("back", Act::Back),
    ]
}

/// The key state a word is tested against.
pub(in crate::ui::hud) struct Input<'a> {
    pub keys: &'a ButtonInput<KeyCode>,
    pub mouse: &'a ButtonInput<MouseButton>,
    pub doubles: &'a DoubleClicks,
    pub bindings: &'a KeyBindings,
    pub profile: sta_content::Profile,
}

/// Whether `map`'s control `word` was pressed, on no key the player gave an action. `None` without such a control.
pub(in crate::ui::hud) fn pressed(map: &InputMap, word: &str, input: &Input) -> Option<bool> {
    let control = map.control(word).filter(|control| control.usable())?;
    Some(control.pressed_chords(input.keys, input.mouse, input.doubles)
        .any(|chord| !plain_keys(chord).any(|key| input.bindings.player_gave(key, input.profile, input.keys))))
}

/// The acts of [`words`] pressed this frame.
pub(in crate::ui::hud) fn presses(map: &InputMap, input: &Input) -> Vec<Act> {
    words().into_iter().filter(|(word, _)| pressed(map, word, input) == Some(true)).map(|(_, act)| act).collect()
}

/// Whether the key of an order of the Orders page was pressed, which the stop key's own order then leaves to it.
/// Only with an input map: STA64's own keys are not shared.
pub(crate) fn orders_page_key(bindings: &KeyBindings, profile: sta_content::Profile, keys: &ButtonInput<KeyCode>) -> bool {
    crate::input::rules::page_words(profile) && bindings.file_keys().is_some()
        && [Action::Scout, Action::Search, Action::Patrol, Action::Guard].into_iter().any(|action| bindings.game_just_pressed(action, profile, keys))
}

/// The acts that can be pressed on the buttons of `page`.
pub(in crate::ui::hud) fn shown(stock: &StockState, feed: &HudFeed, page: Page) -> Vec<Act> {
    let Some(slots) = stock.slots.as_ref() else { return Vec::new() };
    super::control::buttons(feed, page, slots, None).into_iter().filter(|b| b.look == Look::Ready).map(|b| b.act).collect()
}

/// Which of the acts one frame's keys name are given: those on a shown button, when there is one (`stop`: the stop
/// key is down, which the orders system answers); else all but the way back, which needs its button.
pub(in crate::ui::hud) fn given<'a>(acts: impl Iterator<Item = &'a Act> + Clone, stop: bool, shown: &[Act]) -> Vec<Act> {
    if stop && shown.contains(&Act::Stop) || acts.clone().any(|act| shown.contains(act)) {
        acts.filter(|act| shown.contains(act)).cloned().collect()
    } else {
        acts.filter(|act| **act != Act::Back).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::hud::model::UnitOrder;

    #[test]
    fn the_shown_button_gets_a_shared_key() {
        let (scout, patrol, rally) = (Act::Order(UnitOrder::Scout), Act::Target(TargetMode::Patrol), Act::Target(TargetMode::Rally));
        let top = [Act::Stop, Act::OpenOrders, rally.clone()];
        let orders = [scout.clone(), patrol.clone(), Act::Back];
        assert!(given([&scout].into_iter(), true, &top).is_empty(), "the stop button has the key");
        assert_eq!(given([&scout].into_iter(), true, &orders), std::slice::from_ref(&scout));
        assert_eq!(given([&patrol, &rally].into_iter(), false, &top), std::slice::from_ref(&rally));
        assert_eq!(given([&patrol, &rally].into_iter(), false, &orders), std::slice::from_ref(&patrol));
        assert_eq!(given([&patrol].into_iter(), false, &top), std::slice::from_ref(&patrol), "an order of the other page on its own");
        assert!(given([&Act::Back].into_iter(), false, &top).is_empty());
        assert_eq!(given([&Act::Back].into_iter(), false, &orders), [Act::Back]);
    }

    #[test]
    fn a_word_is_silent_on_the_players_key() {
        let (map, _) = InputMap::parse("harvest {\n+ keyboard J\n}\nback {\n+ keyboard J\n}\n");
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::KeyJ);
        let (mouse, doubles, mut bindings) = (ButtonInput::default(), DoubleClicks::default(), KeyBindings::default());
        let acts = |bindings: &KeyBindings| presses(&map, &Input { keys: &keys, mouse: &mouse, doubles: &doubles, bindings, profile: sta_content::Profile::Sta1Classic });
        assert_eq!(acts(&bindings), [Act::Target(TargetMode::Mine), Act::Back]);
        bindings.rebind(Action::SelectType, KeyCode::KeyJ);
        assert!(acts(&bindings).is_empty());
    }
}
