//! What a networked match tells the player, in plain words (INT-M5): who the game is
//! waiting for and for how long, who dropped and that the computer plays on for them, a
//! desync and where its report is, that the
//! match is over. A small panel over the map, outside `ui/hud/` (the HUD is not touched); it
//! reads the [`NetGame`] the duties keep.
//!
//! **The waiting box** (#2590). While the next turn waits for a seat, every peer reads who it
//! is and for how long. Once the wait has lasted `NetOptions::drop_after`, the host's panel
//! has one button per such seat that stops the wait ([`NetGame::drop_waited_for`]); to keep
//! waiting is to leave the buttons alone. The other peers see the words without a button
//! (no vote, decided 2026-12-24). The originals' boxes are laid out by their GUI cfg and
//! Armada II's has a second button for the computer; this panel is STA64's own and the cfg
//! keys are not read yet.

use std::time::Instant;

use bevy::prelude::*;
use sta_core::PlayerId;

use super::net_match::{DesyncStage, NetGame, NetShared, Waiting};
use crate::app::GameSet;
use crate::ui::theme::{ButtonClicked, Theme, kit_button};

/// The lines the panel shows, newest state first. Kept as a resource so tests (and a future
/// HUD widget) read the words, not the layout.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct NetStatus(pub Vec<String>);

/// Marks the panel's text.
#[derive(Component)]
pub struct NetOverlayText;

/// Marks the panel's root.
#[derive(Component)]
pub struct NetOverlayRoot;

/// The host's button that stops waiting for a seat.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DropSeatButton(pub PlayerId);

/// The words for the state of `s` at `now`: a desync, an ending, a stall, and the seats that
/// dropped. Empty while the match runs and nobody has dropped.
pub fn lines(s: &NetShared, now: Instant) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(end) = &s.ending {
        out.push(end.text());
        if let Some(p) = &s.replay_path {
            out.push(format!("The game was saved as {}.", p.display()));
        }
    }
    if let Some(d) = &s.desync {
        out.push(format!("The game went out of step at tick {}.", d.tick));
        match &d.stage {
            DesyncStage::Repairing => out.push("The match is stopped while the host's state is loaded.".into()),
            DesyncStage::Repaired => out.push("It was repaired from the host's state and plays on.".into()),
            DesyncStage::Stopped(why) => out.push(format!("The match is stopped for good: {why}. Press F10 to leave.")),
        }
        match (&d.report, &d.error) {
            (Some(p), _) => out.push(format!("Report: {} (compare two players' with `sta-bench desync <a.star> <b.star>`).", p.display())),
            (_, Some(e)) => out.push(format!("The report could not be written: {e}.")),
            _ => {}
        }
    }
    if let Some(w) = s.waiting(now) {
        let secs = w.waited.as_secs();
        let who: Vec<String> = w.seats.iter().map(|x| seat_state(s, x.seat, now)).collect();
        out.push(format!("Waiting for {} ({secs} s).", who.join(", ")));
        out.extend(wait_hint(s, &w));
    }
    // The computer plays on for a dropped player, unless that player had lost already.
    let names = |computer: bool| s.dropped.iter().filter(|(_, d)| d.computer == computer).map(|(p, _)| s.display_name(*p)).collect::<Vec<_>>();
    let (played, closed) = (names(true), names(false));
    if !played.is_empty() {
        out.push(format!("Dropped out: {}. The computer plays on for them.", played.join(", ")));
    }
    if !closed.is_empty() {
        out.push(format!("Dropped out: {}.", closed.join(", ")));
    }
    out
}

/// What the player can do about the wait `w`, if anything is to be said: the host reads when it
/// may stop waiting (its buttons say the rest once it may), another peer reads who decides
/// once the wait is long enough for the host to act, and that only leaving is left when the
/// seat waited for is the host's.
fn wait_hint(s: &NetShared, w: &Waiting) -> Option<String> {
    let after = s.opts_drop_after();
    if s.is_host() {
        let left = after.saturating_sub(w.waited);
        let others = w.seats.iter().any(|x| x.seat != s.me && !s.rejoining.contains(&x.seat));
        return (others && !left.is_zero()).then(|| format!("You can stop waiting in {} seconds.", left.as_secs() + 1));
    }
    if w.waited < after {
        return None;
    }
    Some(if w.seats.iter().any(|x| x.seat == s.host) {
        "The host's game does not answer, and the game cannot go on without the host. Press F10 to leave.".into()
    } else {
        "The host can stop waiting and drop them.".into()
    })
}

/// The seats the host's panel offers to drop at `now`, with their names.
pub fn droppable(s: &NetShared, now: Instant) -> Vec<(PlayerId, String)> {
    s.waiting(now).map(|w| w.seats.iter().filter(|x| x.may_drop).map(|x| (x.seat, s.display_name(x.seat))).collect()).unwrap_or_default()
}

/// A waiting seat, with what is known of it: a lost connection and the time left for a rejoin.
fn seat_state(s: &NetShared, p: sta_core::PlayerId, now: Instant) -> String {
    let name = s.display_name(p);
    if s.rejoining.contains(&p) {
        return format!("{name} (rejoining)");
    }
    match s.departed.get(&p) {
        Some(since) => {
            let left = s.opts_drop_grace().saturating_sub(now.saturating_duration_since(*since)).as_secs();
            format!("{name} (connection lost, held for a rejoin for {left} more seconds)")
        }
        None => name,
    }
}

/// The host pressed a seat's button: the wait for it ends.
fn on_drop(mut clicks: MessageReader<ButtonClicked>, buttons: Query<&DropSeatButton>, game: Option<Res<NetGame>>) {
    for ButtonClicked(e) in clicks.read() {
        if let (Ok(button), Some(game)) = (buttons.get(*e), game.as_ref()) {
            game.drop_waited_for(button.0);
        }
    }
}

fn update(
    mut commands: Commands,
    game: Option<Res<NetGame>>,
    theme: Option<Res<Theme>>,
    mut status: ResMut<NetStatus>,
    root: Query<Entity, With<NetOverlayRoot>>,
    mut texts: Query<&mut crate::render::sprite_font::SpriteText, With<NetOverlayText>>,
    mut offered: Local<Vec<(PlayerId, String)>>,
) {
    let at = Instant::now();
    let (now, drops) = game.as_ref().map(|g| g.read(|s| (lines(s, at), droppable(s, at)))).unwrap_or_default();
    // Without a theme there is nothing to draw a button with.
    let drops = if theme.is_some() { drops } else { Vec::new() };
    if status.0 != now {
        status.0.clone_from(&now);
    }
    if now.is_empty() {
        for e in &root {
            commands.entity(e).despawn();
        }
        offered.clear();
        return;
    }
    let text = now.join("\n");
    // The words change every second; the panel is built again only when its buttons change.
    if *offered == drops
        && let Ok(mut t) = texts.single_mut()
    {
        if t.text != text {
            t.text = text;
        }
        return;
    }
    for e in &root {
        commands.entity(e).despawn();
    }
    offered.clone_from(&drops);
    commands
        .spawn((
            NetOverlayRoot,
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), top: Val::Percent(12.0), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, ..default() },
            GlobalZIndex(60),
        ))
        .with_children(|p| {
            p.spawn((
                NetOverlayText,
                // UI-16: the mod's sprite font (the baked TTF where it has none), centred, wrapped
                // to the box.
                crate::render::sprite_font::sprite_text(text, 20.0, Color::srgb(0.98, 0.9, 0.55)),
                crate::render::sprite_font::SpriteTextStyle::default().centered().wrap_to_parent(),
                Node { max_width: Val::Percent(70.0), ..default() },
            ));
            let Some(theme) = theme.as_deref() else { return };
            if drops.is_empty() {
                return;
            }
            p.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(12.0), margin: UiRect::top(Val::Px(8.0)), ..default() }).with_children(|row| {
                for (seat, name) in &drops {
                    row.spawn((DropSeatButton(*seat), kit_button(theme, &format!("Drop {name}"), 280.0)));
                }
            });
        });
}

pub struct NetOverlayPlugin;

impl Plugin for NetOverlayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NetStatus>()
            .add_message::<ButtonClicked>()
            .add_systems(Update, (on_drop, update).chain().in_set(GameSet::Ui).after(super::net_match::net_duties));
    }
}
