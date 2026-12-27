//! A shared display picker for stock, native and in-game graphics pages.
use super::desktop::{Choice, Desktop};
use crate::shared::{
    i18n::{tr, trf},
    settings::Settings,
};
use crate::ui::theme::{
    ButtonClicked, DropdownChanged, FocusScope, Theme, button, dropdown, label,
};
use bevy::prelude::*;
use sta64_shared::engine::display::{
    DisplayPreference, Mode, MonitorId, Output, locate, preferred,
};

#[derive(Component)]
struct Open;
#[derive(Component)]
struct Dialog;
#[derive(Component)]
enum Action {
    Apply,
    Cancel,
}
#[derive(Component)]
enum Items {
    Outputs(Vec<MonitorId>),
    Modes(Vec<(bool, Option<Mode>)>),
}

pub fn monitor_button(theme: &Theme, title: &str, width: f32) -> impl Bundle {
    (button(theme, title, width), Open)
}

#[derive(Clone, PartialEq, Eq)]
struct Draft {
    owner: Entity,
    choice: Choice,
}
#[derive(Resource, Default)]
struct Panel {
    draft: Option<Draft>,
    painted: Option<(Draft, Vec<Output>, Option<&'static str>, bool)>,
}

pub(crate) fn register(app: &mut App) {
    app.init_resource::<Panel>()
        .add_message::<ButtonClicked>()
        .add_message::<DropdownChanged>()
        .add_systems(
            Update,
            (input, paint)
                .chain()
                .run_if(resource_exists::<Desktop>)
                .run_if(resource_exists::<Settings>)
                .run_if(resource_exists::<Theme>),
        );
}

#[allow(clippy::too_many_arguments)]
fn input(
    mut clicks: MessageReader<ButtonClicked>,
    mut choices: MessageReader<DropdownChanged>,
    open: Query<(), With<Open>>,
    actions: Query<&Action>,
    items: Query<&Items>,
    mut panel: ResMut<Panel>,
    mut desktop: ResMut<Desktop>,
    settings: Res<Settings>,
) {
    if panel
        .draft
        .as_ref()
        .is_some_and(|d| !open.contains(d.owner))
    {
        panel.draft = None;
    }
    for &ButtonClicked(e) in clicks.read() {
        if open.contains(e) {
            desktop.refresh = true;
            if let Some(i) = preferred(
                &desktop.outputs,
                settings.display.as_ref().map(|p| &p.monitor),
            ) {
                panel.draft = Some(Draft {
                    owner: e,
                    choice: Choice {
                        fullscreen: settings.fullscreen,
                        preference: DisplayPreference {
                            monitor: desktop.outputs[i].id.clone(),
                            exclusive: settings.display.as_ref().and_then(|p| p.exclusive),
                        },
                    },
                });
                desktop.notice = None;
            }
        } else if let Ok(action) = actions.get(e) {
            match action {
                Action::Cancel => panel.draft = None,
                Action::Apply => {
                    if let Some(d) = &panel.draft {
                        desktop.request = Some(d.choice.clone());
                    }
                }
            }
        }
    }
    for event in choices.read() {
        let Some(d) = panel.draft.as_mut() else {
            continue;
        };
        match items.get(event.entity) {
            Ok(Items::Outputs(ids)) => {
                if let Some(id) = ids.get(event.index) {
                    d.choice.preference.monitor = id.clone();
                    if d.choice.preference.exclusive.is_some_and(|m| {
                        !desktop
                            .outputs
                            .iter()
                            .any(|o| o.id == *id && o.modes.contains(&m))
                    }) {
                        d.choice.preference.exclusive = None;
                    }
                }
            }
            Ok(Items::Modes(modes)) => {
                if let Some(&(full, mode)) = modes.get(event.index) {
                    d.choice.fullscreen = full;
                    d.choice.preference.exclusive = mode;
                }
            }
            _ => {}
        }
    }
}

fn paint(
    mut commands: Commands,
    theme: Res<Theme>,
    mut panel: ResMut<Panel>,
    desktop: Res<Desktop>,
    roots: Query<Entity, With<Dialog>>,
) {
    let next = panel.draft.as_ref().map(|d| {
        (
            d.clone(),
            desktop.outputs.clone(),
            desktop.notice,
            desktop.wayland,
        )
    });
    if next == panel.painted {
        return;
    }
    panel.painted = next;
    for root in &roots {
        commands.entity(root).despawn();
    }
    let Some((draft, outputs, notice, wayland)) = &panel.painted else {
        return;
    };
    if outputs.is_empty() {
        return;
    }
    let selected = locate(outputs, &draft.choice.preference.monitor);
    let names: Vec<_> = outputs
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let id = &o.id;
            let size = o.native_size.unwrap_or(id.size);
            let name = if id.name.is_empty() {
                tr("Unknown display")
            } else {
                id.name.clone()
            };
            let mut s = trf(
                "Monitor {0} — {1} ({2}×{3})",
                &[
                    &(i + 1).to_string(),
                    &name,
                    &size[0].to_string(),
                    &size[1].to_string(),
                ],
            );
            if o.primary {
                s.push_str(" — ");
                s.push_str(&tr("Primary"));
            }
            s
        })
        .collect();
    let mut modes = vec![(false, None), (true, None)];
    let mut labels = vec![tr("Windowed"), tr("Borderless fullscreen")];
    if let Some(i) = selected
        && !wayland
    {
        for &m in &outputs[i].modes {
            modes.push((true, Some(m)));
            labels.push(trf(
                "Exclusive fullscreen — {0}×{1} at {2} Hz",
                &[
                    &m.width.to_string(),
                    &m.height.to_string(),
                    &format!("{:.3}", f64::from(m.millihertz) / 1000.),
                ],
            ));
        }
    }
    let picked = modes
        .iter()
        .position(|&(f, m)| {
            f == draft.choice.fullscreen && (!f || m == draft.choice.preference.exclusive)
        })
        .unwrap_or(0);
    let width = 360.;
    let overlay = Node {
        position_type: PositionType::Absolute,
        left: Val::Px(0.),
        top: Val::Px(0.),
        width: Val::Percent(100.),
        height: Val::Percent(100.),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    };
    let dialog = Node {
        width: Val::Px(400.),
        max_width: Val::Percent(100.),
        flex_direction: FlexDirection::Column,
        padding: UiRect::all(Val::Px(14.)),
        row_gap: Val::Px(8.),
        ..default()
    };
    let warning = tr(notice.unwrap_or(
        "Some display and graphics settings may not update correctly until the game is restarted.",
    ));
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let labels: Vec<_> = labels.iter().map(String::as_str).collect();
    commands
        .spawn((
            Dialog,
            FocusScope,
            GlobalZIndex(900),
            bevy::ui::FocusPolicy::Block,
            BackgroundColor(Color::srgba(0., 0., 0., 0.85)),
            overlay,
        ))
        .with_children(|root| {
            root.spawn((BackgroundColor(theme.panel), dialog))
                .with_children(|p| {
                    p.spawn(label(&theme, &tr("Display Monitor")));
                    p.spawn((
                        dropdown(&theme, &names, selected.unwrap_or(0), width),
                        Items::Outputs(outputs.iter().map(|o| o.id.clone()).collect()),
                    ));
                    p.spawn(label(&theme, &tr("Display mode")));
                    p.spawn((
                        dropdown(&theme, &labels, picked, width),
                        Items::Modes(modes),
                    ));
                    use crate::render::sprite_font::{
                        FontRole, SpriteTextStyle, sprite_text_styled,
                    };
                    p.spawn(sprite_text_styled(
                        warning,
                        theme.text_size,
                        theme.text,
                        SpriteTextStyle::role(FontRole::Medium)
                            .with_scalable(theme.scalable_text)
                            .wrapped(width),
                    ));
                    p.spawn(Node {
                        column_gap: Val::Px(8.),
                        ..default()
                    })
                    .with_children(|row| {
                        if selected.is_some() {
                            row.spawn((button(&theme, &tr("Apply"), 140.), Action::Apply));
                        }
                        row.spawn((button(&theme, &tr("Close"), 140.), Action::Cancel));
                    });
                });
        });
}
