//! UI-51: a text editor for the existing `action = Key, Key` bindings grammar.
//! The draft survives page and Options tab rebuilds. Closing Options discards
//! unapplied edits; reopening reads the current bindings (including external changes).

use bevy::ecs::relationship::RelatedSpawnerCommands;
use bevy::prelude::*;

use crate::app::AppState;
use crate::input::input_map::{MapControls, OrderControls, SpecialControls, StopControls};
use crate::shared::keys::{Action, KeyBindings};
use crate::shared::i18n::{tr, trf};
use crate::ui::theme::{
    ButtonClicked, TextField, TextFilter, Theme, kit_button, label, text_field,
};

const PAGE_SIZE: usize = 6;

#[derive(Resource, Debug, Clone, Default)]
pub struct ControlsDraft {
    pub text: Vec<String>,
    pub(crate) page: usize,
    pub error: Option<String>,
    active: bool,
    /// "Shift queues orders (legacy)" ([`KeyBindings::shift_queues`]), applied with the keys.
    pub(crate) shift_queues: bool,
    /// What the install's input map presses: its keys are shown for an order until the player rebinds it.
    map: MapControls,
}

/// Changed only when the Controls page needs a new widget tree. Typing into a
/// field updates the draft without destroying the focused field each frame.
#[derive(Resource, Default)]
pub struct ControlsRender(pub u64);

/// The front end shows its Controls page. The front end inserts it when that screen opens and removes it when
/// it closes.
#[derive(Resource)]
pub struct ControlsPageOpen;

impl ControlsDraft {
    /// The keys that give `action`: the input map's for an order the player has not rebound, else the bound ones.
    fn shown_keys(&self, action: Action, bindings: &KeyBindings) -> String {
        if !bindings.rebound(action) && let Some(text) = self.map.text(action) {
            return text;
        }
        // Without an input map Stop may have left a default key to another action.
        let keys = if action == Action::Stop { bindings.own_stop_keys() } else { bindings.keys(action) };
        keys.iter().map(|k| format!("{k:?}")).collect::<Vec<_>>().join(", ")
    }

    fn show(&mut self, bindings: &KeyBindings) {
        self.text = Action::ALL.iter().map(|&a| self.shown_keys(a, bindings)).collect();
    }

    fn reload(&mut self, bindings: &KeyBindings) {
        self.show(bindings);
        self.page = 0;
        self.error = None;
        self.active = true;
        self.shift_queues = bindings.shift_queues;
    }

    fn validate(&mut self, bindings: &KeyBindings) -> Option<KeyBindings> {
        let mut candidate = bindings.clone();
        candidate.shift_queues = self.shift_queues;
        for (&action, value) in Action::ALL.iter().zip(&self.text) {
            // Left as shown: the binding stays as it is.
            if value.trim() == self.shown_keys(action, bindings) {
                continue;
            }
            if !value.split(',').any(|key| !key.trim().is_empty()) {
                // An action without a default key may be left without one.
                if KeyBindings::default().keys(action).is_empty() {
                    candidate.reset(action);
                    continue;
                }
                self.error = Some(format!("{}: no key given", action.name()));
                return None;
            }
            // The input map's own keys, typed back, are no rebinding.
            if self.map.text(action).is_some_and(|text| text == value.trim()) {
                candidate.reset(action);
                continue;
            }
            // `bind_from_text` can change its receiver before returning Err.
            if let Err(error) = candidate.bind_from_text(action, value) {
                self.error = Some(error);
                return None;
            }
        }
        // The player may have given both default stop keys other actions where the map stops with a third: then the keys
        // as shown are bound.
        if !candidate.rebound(Action::Stop) && candidate.conflict().is_some()
            && let Some(text) = self.map.text(Action::Stop)
        {
            let mut literal = candidate.clone();
            if literal.bind_from_text(Action::Stop, &text).is_ok() && literal.conflict().is_none() {
                candidate = literal;
            }
        }
        self.error = candidate.conflict().map(|(_, _, description)| description)
            .or_else(|| self.map.conflict(&candidate));
        self.error.is_none().then_some(candidate)
    }
}

fn action_label(action: Action) -> String {
    match action {
        Action::AddModifier => tr("Add to selection"),
        Action::GroupModifier => tr("Assign group modifier"),
        Action::CentreModifier => tr("Centre group modifier"),
        Action::SelectType => tr("Select same type"),
        Action::Group(n) => trf("Group {0}", &[&crate::shared::selection::group_digit(n)]),
        Action::Stop => tr("Stop"),
        Action::Move => tr("Move"),
        Action::StandDown => tr("Stand down (Shift on Armada I)"),
        Action::OrdersMenu => tr("Orders menu (Armada I)"),
        Action::Repair => tr("Repair"),
        Action::PriorityRepair => tr("Priority repair (Shift on Armada II)"),
        Action::Attack => tr("Attack"),
        Action::Guard => tr("Guard"),
        Action::Patrol => tr("Patrol"),
        Action::Scout => tr("Scout (Shift on Armada I)"),
        Action::Search => tr("Search and destroy"),
        Action::Transport => tr("Transport"),
        Action::HeroTransport => tr("Special transport (Shift on Armada I)"),
        Action::Colonize => tr("Colonize"),
        Action::Decommission => tr("Decommission"),
        Action::PointDefence => tr("Toggle point defence (Shift on Armada I)"),
        Action::Formation(sta_sim::movement::FORM_LINE) => tr("Line formation"),
        Action::Formation(sta_sim::movement::FORM_COLUMN) => tr("Column formation"),
        Action::Formation(_) => tr("Wedge formation"),
        Action::Capture => tr("Playtest capture"),
        Action::GameMenu => tr("Game menu"),
        Action::RevealModifier => tr("Reveal modifier"),
        Action::RevealFog => tr("Toggle fog"),
        Action::RevealShroud => tr("Toggle shroud"),
        Action::PauseGame => tr("Pause game"),
        Action::SelectNextShip => tr("Select damaged ships (Roots) / next ship"),
        Action::GridToggle => tr("Cycle map grid (with reveal modifier)"),
        Action::ToggleTactical => tr("Toggle cinematic view"),
        Action::MoveModeModifier => tr("Move-mode modifier"),
        Action::BuildMenu => tr("Build menu"),
        Action::Recrew => tr("Recrew (Q on Roots)"),
        Action::EnterWaypoint => tr("Lay waypoints (hold)"),
        Action::HeightModifier => tr("Order height (when Shift queues orders)"),
        Action::SelectAll => tr("Select all on screen"),
        Action::NextCombatShip => tr("Next idle combat ship"),
        Action::NextNonCombatShip => tr("Next idle support ship"),
        Action::NextConstructionShip => tr("Next idle construction ship"),
        Action::NextTradeStation => tr("Next trading station"),
        Action::FocusNext => tr("Show next selected unit"),
        Action::LeaveGroups => tr("Leave control groups"),
        Action::HideHud => tr("Hide interface"),
        Action::ResetView => tr("Reset view"),
        Action::CentreStart => tr("Show start position"),
        Action::Screenshot => tr("Screenshot"),
        Action::CleanScreenshot => tr("Screenshot without interface"),
        Action::QuickSave => tr("Quick save"),
    }
}

#[derive(Component, Debug, Clone, Copy)]
pub struct BindingField(pub Action);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlsAct {
    Previous,
    Next,
    Apply,
    Revert,
    Reset,
    /// Turn "Shift queues orders (legacy)" on or off in the draft.
    ShiftQueues,
}

/// Read the actual field component before a page switch or Apply. The widget's
/// TextChanged message may be delivered after this click in the same frame.
#[allow(clippy::too_many_arguments, clippy::type_complexity)] // Bevy system inputs for the shared front-end and match editor.
pub fn update(
    mut clicks: MessageReader<ButtonClicked>,
    acts: Query<&ControlsAct>,
    fields: Query<(&BindingField, &TextField)>,
    page: Option<Res<ControlsPageOpen>>,
    menu: Option<Res<crate::shared::run::InGameMenu>>,
    state: Res<State<AppState>>,
    mut draft: ResMut<ControlsDraft>,
    mut render: ResMut<ControlsRender>,
    mut bindings: ResMut<KeyBindings>,
    (hud_stop, hud_orders, hud_specials, hud_file): (Option<Res<StopControls>>, Option<Res<OrderControls>>, Option<Res<SpecialControls>>, Option<Res<crate::input::map_keys::FileControls>>),
    mounted: Option<Res<crate::shared::mounted::Mounted>>,
    profile: Option<Res<crate::shared::ui_profile::UiProfile>>,
) {
    let open = match state.get() {
        AppState::FrontEnd => page.is_some(),
        AppState::InGame => menu
            .as_deref()
            .is_some_and(|m| m.open && m.page == crate::shared::run::MenuPage::Options),
        _ => false,
    };
    if !open {
        draft.active = false;
        clicks.read().for_each(drop);
        return;
    }
    let was_active = draft.active;
    if !was_active {
        draft.map = match (state.get(), mounted.as_deref()) {
            (AppState::FrontEnd, Some(mounted)) => crate::ui::hud::stock::toggles::installed_map_controls(&mounted.0, profile.as_deref().copied()),
            _ => MapControls {
                stop: hud_stop.as_deref().cloned().unwrap_or_default(),
                orders: hud_orders.as_deref().cloned().unwrap_or_default(),
                specials: hud_specials.as_deref().cloned().unwrap_or_default(),
                file: hud_file.as_deref().cloned().unwrap_or_default(),
            },
        };
        draft.reload(&bindings);
        render.0 += 1;
    }
    if was_active {
        for (field, text) in &fields {
            if let Some(i) = Action::ALL.iter().position(|a| *a == field.0)
                && draft.text[i] != text.text
            {
                draft.text[i].clone_from(&text.text);
            }
        }
    }
    for ButtonClicked(entity) in clicks.read() {
        let Ok(act) = acts.get(*entity) else { continue };
        match act {
            ControlsAct::Previous => draft.page = draft.page.saturating_sub(1),
            ControlsAct::Next => {
                draft.page = (draft.page + 1).min((Action::ALL.len() - 1) / PAGE_SIZE)
            }
            ControlsAct::Apply => {
                if let Some(candidate) = draft.validate(&bindings) {
                    *bindings = candidate;
                    // Default keys given back mean the input map's.
                    draft.show(&bindings);
                    // Applied all the same; the player is told.
                    draft.error = draft.map.special_on_a_rebound_key(&bindings);
                }
            }
            ControlsAct::Revert => draft.reload(&bindings),
            ControlsAct::Reset => {
                // The keys only: the Shift choice is not a key.
                let shift_queues = draft.shift_queues;
                draft.reload(&KeyBindings::default());
                draft.shift_queues = shift_queues;
            }
            ControlsAct::ShiftQueues => draft.shift_queues = !draft.shift_queues,
        }
        render.0 += 1;
    }
}

pub fn body(
    p: &mut RelatedSpawnerCommands<ChildOf>,
    theme: &Theme,
    draft: &ControlsDraft,
    width: f32,
) {
    let page = draft.page.min((Action::ALL.len() - 1) / PAGE_SIZE);
    let first = page * PAGE_SIZE;
    let field_width = (width * 0.55).max(170.0);
    p.spawn(label(
        theme,
        &tr("Use KeyCode names separated by commas (for example: KeyS, Space)."),
    ));
    for (i, &action) in Action::ALL.iter().enumerate().skip(first).take(PAGE_SIZE) {
        let caption = action_label(action);
        p.spawn(Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(theme.gap),
            ..default()
        })
        .with_children(|r| {
            r.spawn((
                Node {
                    width: Val::Px(width * 0.32),
                    ..default()
                },
                children![label(theme, &caption)],
            ));
            r.spawn((
                text_field(
                    theme,
                    draft.text.get(i).map_or("", String::as_str),
                    "",
                    field_width,
                    128,
                    TextFilter::Any,
                ),
                BindingField(action),
            ));
        });
    }
    p.spawn(label(
        theme,
        &trf(
            "Page {0} of {1}",
            &[&(page + 1), &Action::ALL.len().div_ceil(PAGE_SIZE)],
        ),
    ));
    let shift = if draft.shift_queues { tr("Shift queues orders (legacy): on") } else { tr("Shift queues orders (legacy): off") };
    p.spawn((kit_button(theme, &shift, width * 0.6), ControlsAct::ShiftQueues));
    if let Some(error) = &draft.error {
        p.spawn(label(theme, &trf("Invalid binding: {0}", &[error])));
    }
    p.spawn(Node {
        column_gap: Val::Px(theme.gap),
        ..default()
    })
    .with_children(|r| {
        for (caption, act) in [
            ("Previous", ControlsAct::Previous),
            ("Next", ControlsAct::Next),
            ("Apply", ControlsAct::Apply),
            ("Revert", ControlsAct::Revert),
            ("Reset keys", ControlsAct::Reset),
        ] {
            r.spawn((
                kit_button(theme, &tr(caption), (width - theme.gap * 4.0) / 5.0),
                act,
            ));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_content::Profile;

    use crate::input::input_map::{Control, InputMap};

    fn stop_map(controls: Vec<Control>) -> MapControls {
        MapControls { stop: StopControls(controls), ..default() }
    }

    fn row(action: Action) -> usize {
        Action::ALL.iter().position(|&a| a == action).unwrap()
    }

    /// Every order the map gives shows the map's key; only what the player changes is bound.
    #[test]
    fn an_order_shows_the_input_maps_key_until_the_player_changes_it() {
        let controls = |text: &str| InputMap::parse(text).0.controls().to_vec();
        let map = MapControls {
            orders: OrderControls(vec![
                (Action::Attack, controls("attack {\n+ keyboard J\n}\n")),
                (Action::PriorityRepair, controls("priorityRepair {\n+ keyboard X\n+ keyboard Shift\n}\n")),
            ]),
            ..default()
        };
        let mut draft = ControlsDraft { map, ..default() };
        let bindings = KeyBindings::default();
        draft.reload(&bindings);
        assert_eq!((draft.text[row(Action::Attack)].as_str(), draft.text[row(Action::PriorityRepair)].as_str()), ("KeyJ", "Shift+KeyX"));
        assert_eq!(draft.text[row(Action::Guard)], "KeyG", "no pair for it: STA64's own key");
        assert_eq!(draft.validate(&bindings), Some(bindings.clone()), "left as shown: nothing is bound");
        // Another action on the map's key.
        draft.text[row(Action::SelectType)] = "KeyJ".into();
        assert!(draft.validate(&bindings).is_none());
        assert!(draft.error.as_ref().unwrap().contains("KeyJ"));
        // The order moved away first.
        draft.text[row(Action::Attack)] = "KeyL".into();
        let moved = draft.validate(&bindings).expect("no conflict");
        assert_eq!((moved.keys(Action::Attack), moved.keys(Action::SelectType)), (&[KeyCode::KeyL][..], &[KeyCode::KeyJ][..]));
        draft.reload(&moved);
        assert_eq!(draft.text[row(Action::Attack)], "KeyL");
        draft.text[row(Action::Attack)] = "KeyJ".into();
        draft.text[row(Action::SelectType)] = "KeyY".into();
        assert!(!draft.validate(&moved).unwrap().rebound(Action::Attack), "the map's key typed back follows the map");
    }

    #[test]
    fn apply_is_atomic_and_retains_invalid_text() {
        let mut bindings = crate::shared::keys::KeyBindings::default();
        let before = bindings.clone();
        let mut draft = ControlsDraft::default();
        draft.reload(&bindings);
        draft.text[0] = "KeyL".into();
        draft.text[1] = "KeyJ, NotAKey".into();
        assert!(draft.validate(&bindings).is_none());
        assert_eq!(bindings, before);
        assert_eq!(draft.text[1], "KeyJ, NotAKey");
        assert!(draft.error.as_ref().unwrap().contains("NotAKey"));
        draft.text[1] = "KeyJ".into();
        bindings = draft.validate(&bindings).unwrap();
        assert_eq!(bindings.keys(crate::shared::keys::Action::AddModifier), [KeyCode::KeyL]);
        assert_eq!(bindings.keys(crate::shared::keys::Action::GroupModifier), [KeyCode::KeyJ]);
        draft.text[1] = ", ,".into();
        assert!(draft.validate(&bindings).is_none());
        assert_eq!(bindings.keys(crate::shared::keys::Action::GroupModifier), [KeyCode::KeyJ]);
    }

    #[test]
    fn stop_shows_the_input_maps_key_and_stays_unbound_until_the_player_changes_it() {
        let stop = crate::shared::keys::Action::ALL.iter().position(|&action| action == crate::shared::keys::Action::Stop).unwrap();
        let map = crate::input::input_map::InputMap::parse("stop {\n+ keyboard H\n+ keyboard Shift\n}\n").0;
        let mut draft = ControlsDraft { map: stop_map(map.controls().to_vec()), ..default() };
        let mut bindings = crate::shared::keys::KeyBindings::default();
        draft.reload(&bindings);
        assert_eq!(draft.text[stop], "Shift+KeyH");
        bindings = draft.validate(&bindings).unwrap();
        assert!(!bindings.rebound(crate::shared::keys::Action::Stop), "left as shown: no rebinding is saved");
        draft.text[stop] = "KeyJ".into();
        bindings = draft.validate(&bindings).unwrap();
        assert_eq!(bindings.keys(crate::shared::keys::Action::Stop), [KeyCode::KeyJ]);
        draft.reload(&bindings);
        assert_eq!(draft.text[stop], "KeyJ");
        // The map's keys typed back, or a reset, follow the map again.
        draft.text[stop] = "Shift+KeyH".into();
        assert!(!draft.validate(&bindings).unwrap().rebound(crate::shared::keys::Action::Stop));
        // A key given to another action that the map gives stop.
        draft.map = stop_map(crate::input::input_map::InputMap::parse("stop {\n+ keyboard H\n}\n").0.controls().to_vec());
        draft.reload(&crate::shared::keys::KeyBindings::default());
        let select = crate::shared::keys::Action::ALL.iter().position(|&action| action == crate::shared::keys::Action::SelectType).unwrap();
        draft.text[select] = "KeyH".into();
        assert!(draft.validate(&crate::shared::keys::KeyBindings::default()).is_none());
        assert!(draft.error.as_ref().unwrap().contains("KeyH"));
        // Without a map: STA64's own keys.
        draft.map = MapControls::default();
        draft.reload(&crate::shared::keys::KeyBindings::default());
        assert_eq!(draft.text[stop], "KeyS, Space");
    }

    #[test]
    fn a_default_stop_key_can_go_to_another_action() {
        for (map, stop) in [(stop_map(map_h()), "KeyH"), (MapControls::default(), "KeyS")] {
            let mut draft = ControlsDraft { map, ..default() };
            draft.reload(&KeyBindings::default());
            draft.text[row(Action::SelectType)] = "Space".into();
            let bindings = draft.validate(&KeyBindings::default()).expect("no conflict");
            assert!(!bindings.rebound(Action::Stop), "Stop still follows each game");
            assert_eq!(bindings.game_keys(Action::Stop, Profile::Sta1Classic), [KeyCode::KeyS]);
            // Reopened, it shows what stops, and other edits leave it alone.
            draft.reload(&bindings);
            assert_eq!(draft.text[row(Action::Stop)], stop);
            draft.text[row(Action::BuildMenu)] = "KeyL".into();
            let applied = draft.validate(&bindings).expect("no conflict");
            assert!(!applied.rebound(Action::Stop));
            assert_eq!((applied.keys(Action::BuildMenu), applied.keys(Action::SelectType)), (&[KeyCode::KeyL][..], &[KeyCode::Space][..]));
        }
        // Both keys given away: the map's key is bound as shown; without a map that is a conflict.
        let both = |map: MapControls| {
            let mut draft = ControlsDraft { map, ..default() };
            draft.reload(&KeyBindings::default());
            draft.text[row(Action::SelectType)] = "Space".into();
            draft.text[row(Action::BuildMenu)] = "KeyS".into();
            draft.validate(&KeyBindings::default())
        };
        assert_eq!(both(stop_map(map_h())).expect("no conflict").keys(Action::Stop), [KeyCode::KeyH]);
        assert_eq!(both(MapControls::default()), None);
        // A settings file that freed Space by binding Stop loads as written.
        let (old, warnings) = crate::ui::settings::Stored::parse("stop = KeyS\nselect_type = Space\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(old.bindings.keys(Action::Stop), [KeyCode::KeyS]);
    }

    fn map_h() -> Vec<Control> {
        InputMap::parse("stop {\n+ keyboard H\n}\n").0.controls().to_vec()
    }

    #[test]
    fn all_pages_round_trip_and_reset_keys_only() {
        let mut bindings = crate::shared::keys::KeyBindings::default();
        let mut draft = ControlsDraft::default();
        draft.reload(&bindings);
        assert_eq!(draft.text.len(), crate::shared::keys::Action::ALL.len());
        draft.text[0] = "KeyL".into();
        draft.page = 3;
        let row = crate::shared::keys::Action::ALL.iter().position(|&action| action == crate::shared::keys::Action::RevealShroud).unwrap();
        draft.text[row] = "KeyI".into();
        bindings = draft.validate(&bindings).unwrap();
        let saved = bindings.to_text();
        assert_eq!(crate::shared::keys::KeyBindings::from_text(&saved), bindings);
        assert_eq!(bindings.keys(crate::shared::keys::Action::RevealShroud), [KeyCode::KeyI]);
        bindings = crate::shared::keys::KeyBindings::default();
        draft.reload(&bindings);
        assert_eq!(draft.page, 0);
        assert_eq!(bindings.keys(crate::shared::keys::Action::RevealShroud), [KeyCode::KeyV]);
    }

    #[test]
    fn the_shift_choice_is_applied_with_the_keys_and_kept_by_reset() {
        let mut bindings = crate::shared::keys::KeyBindings::default();
        let mut draft = ControlsDraft::default();
        draft.reload(&bindings);
        assert!(!draft.shift_queues);
        draft.shift_queues = true;
        bindings = draft.validate(&bindings).unwrap();
        assert!(bindings.shift_queues);
        assert!(crate::shared::keys::KeyBindings::from_text(&bindings.to_text()).shift_queues);
        draft.reload(&bindings);
        assert!(draft.shift_queues);
    }
}
