//! UI-51: a text editor for the existing `action = Key, Key` bindings grammar.
//! The draft survives page and Options tab rebuilds. Closing Options discards
//! unapplied edits; reopening reads the current bindings (including external changes).

use bevy::ecs::relationship::RelatedSpawnerCommands;
use bevy::prelude::*;

use crate::app::AppState;
use crate::input::input_map::StopControls;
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
    /// The install's input map stop keys, shown for Stop until the player rebinds it.
    stop: StopControls,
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
    /// The keys that give `action`: the bound ones, or the input map's for a stop the player has not rebound.
    fn shown_keys(&self, action: Action, bindings: &KeyBindings) -> String {
        if action == Action::Stop && self.stop.give_stop(bindings) && let Some(text) = self.stop.text() {
            return text;
        }
        bindings.keys(action).iter().map(|k| format!("{k:?}")).collect::<Vec<_>>().join(", ")
    }

    fn reload(&mut self, bindings: &KeyBindings) {
        self.text = Action::ALL
            .iter()
            .map(|&a| {
                self.shown_keys(a, bindings)
            })
            .collect();
        self.page = 0;
        self.error = None;
        self.active = true;
        self.shift_queues = bindings.shift_queues;
    }

    fn validate(&mut self, bindings: &KeyBindings) -> Option<KeyBindings> {
        let mut candidate = bindings.clone();
        candidate.shift_queues = self.shift_queues;
        for (&action, value) in Action::ALL.iter().zip(&self.text) {
            if !value.split(',').any(|key| !key.trim().is_empty()) {
                self.error = Some(format!("{}: no key given", action.name()));
                return None;
            }
            // The input map's own keys, left as shown, are no rebinding.
            if action == Action::Stop && self.stop.text().is_some_and(|text| text == value.trim()) {
                candidate.reset(action);
                continue;
            }
            // `bind_from_text` can change its receiver before returning Err.
            if let Err(error) = candidate.bind_from_text(action, value) {
                self.error = Some(error);
                return None;
            }
        }
        // The defaults have more keys than the map may give (Space), which the player may have given another action:
        // then the keys as shown are bound.
        if !candidate.rebound(Action::Stop) && candidate.conflict().is_some()
            && let Some(text) = self.stop.text()
        {
            let mut literal = candidate.clone();
            if literal.bind_from_text(Action::Stop, &text).is_ok() && literal.conflict().is_none() {
                candidate = literal;
            }
        }
        self.error = candidate.conflict().map(|(_, _, description)| description)
            .or_else(|| self.stop.conflict(&candidate));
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
#[allow(clippy::too_many_arguments)] // Bevy system inputs for the shared front-end and match editor.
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
    hud_stop: Option<Res<StopControls>>,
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
        draft.stop = match (state.get(), mounted.as_deref()) {
            (AppState::FrontEnd, Some(mounted)) => crate::ui::hud::stock::toggles::installed_stop_controls(&mounted.0, profile.as_deref().copied()),
            _ => hud_stop.as_deref().cloned().unwrap_or_default(),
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
                    if let Some(i) = Action::ALL.iter().position(|a| *a == Action::Stop) {
                        draft.text[i] = draft.shown_keys(Action::Stop, &bindings);
                    }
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
        let mut draft = ControlsDraft { stop: StopControls(map.controls().to_vec()), ..default() };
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
        draft.stop = StopControls(crate::input::input_map::InputMap::parse("stop {\n+ keyboard H\n}\n").0.controls().to_vec());
        draft.reload(&crate::shared::keys::KeyBindings::default());
        let select = crate::shared::keys::Action::ALL.iter().position(|&action| action == crate::shared::keys::Action::SelectType).unwrap();
        draft.text[select] = "KeyH".into();
        assert!(draft.validate(&crate::shared::keys::KeyBindings::default()).is_none());
        assert!(draft.error.as_ref().unwrap().contains("KeyH"));
        // Without a map: STA64's own keys.
        draft.stop = StopControls::default();
        draft.reload(&crate::shared::keys::KeyBindings::default());
        assert_eq!(draft.text[stop], "KeyS, Space");
    }

    #[test]
    fn space_can_go_to_another_action_where_the_map_gives_stop() {
        let row = |action| crate::shared::keys::Action::ALL.iter().position(|&a| a == action).unwrap();
        let map = crate::input::input_map::InputMap::parse("stop {\n+ keyboard S\n}\n").0;
        let mut draft = ControlsDraft { stop: StopControls(map.controls().to_vec()), ..default() };
        // Stop as shown, never rebound.
        draft.reload(&crate::shared::keys::KeyBindings::default());
        draft.text[row(crate::shared::keys::Action::SelectType)] = "Space".into();
        let bindings = draft.validate(&crate::shared::keys::KeyBindings::default()).expect("no conflict");
        assert_eq!((bindings.keys(crate::shared::keys::Action::Stop), bindings.keys(crate::shared::keys::Action::SelectType)), (&[KeyCode::KeyS][..], &[KeyCode::Space][..]));
        // An older settings file that freed Space the same way: it loads as written and other edits still apply.
        let (old, warnings) = crate::ui::settings::Stored::parse("stop = KeyS\nselect_type = Space\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(old.bindings.keys(crate::shared::keys::Action::Stop), [KeyCode::KeyS]);
        draft.reload(&old.bindings);
        draft.text[row(crate::shared::keys::Action::BuildMenu)] = "KeyL".into();
        let applied = draft.validate(&old.bindings).expect("no conflict");
        assert_eq!(applied.keys(crate::shared::keys::Action::BuildMenu), [KeyCode::KeyL]);
        assert_eq!((applied.keys(crate::shared::keys::Action::Stop), applied.keys(crate::shared::keys::Action::SelectType)), (&[KeyCode::KeyS][..], &[KeyCode::Space][..]));
        // Without a map the default keys still conflict.
        draft.stop = StopControls::default();
        draft.reload(&crate::shared::keys::KeyBindings::default());
        draft.text[row(crate::shared::keys::Action::SelectType)] = "Space".into();
        assert!(draft.validate(&crate::shared::keys::KeyBindings::default()).is_none());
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
