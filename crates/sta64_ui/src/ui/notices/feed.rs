//! The lines on screen during a match: chat, and what the game itself writes there ([`Notice::in_match`]). Nothing
//! else shows in a match: the notices and the log of `ui::notices` stay hidden there. No layout file places the lines
//! in any of the games; [`rules::feed`] has each game's count, time, place and colours.
//!
//! STA64's own: a line too long for [`WIDTH_PCT`] wraps, and the lines are hidden during a cineractive.

use std::collections::VecDeque;

use bevy::prelude::*;
use bevy::time::Real;

use super::rules::{self, FeedRule, Leaves};
use super::{ChatMsg, Notice};
use crate::render::sprite_font::{SpriteTextStyle, StockRoleMark, sprite_text};
use crate::render::stock_font::StockRole;
use crate::shared::mounted::Mounted;
use crate::shared::notices::LineOf;
use crate::shared::team_colours::{MapTeamColours, TeamColours, owner_mark_colour};
use crate::sim_link::ContentRes;
use crate::ui::presentation::TITLES_Z;
use crate::ui::theme::{Theme, font_role};

/// Widest a line gets, as a share of the window.
const WIDTH_PCT: f32 = 45.0;
/// Over the HUD, below the titles and every menu.
const FEED_Z: i32 = TITLES_Z - 2;

#[derive(Debug, Clone, PartialEq)]
pub struct FeedLine {
    /// Who says it, for chat.
    pub from: Option<String>,
    pub text: String,
    pub of: LineOf,
    age: f32,
}

/// The lines on screen, oldest first.
#[derive(Resource, Debug)]
pub struct Feed {
    pub lines: VecDeque<FeedLine>,
    rule: FeedRule,
    /// Seconds until the oldest line goes ([`Leaves::Oldest`]).
    left: f32,
    dirty: bool,
}

impl Default for Feed {
    fn default() -> Feed {
        Feed::new(rules::before_a_game())
    }
}

impl Feed {
    fn new(rule: FeedRule) -> Feed {
        Feed { lines: VecDeque::new(), rule, left: 0.0, dirty: false }
    }

    fn push(&mut self, from: Option<String>, text: String, of: LineOf) {
        let full = self.lines.len() >= self.rule.lines;
        if full {
            self.lines.pop_front();
        }
        if (full || self.lines.is_empty()) && let Leaves::Oldest(secs) = self.rule.leaves {
            self.left = secs;
        }
        self.lines.push_back(FeedLine { from, text, of, age: 0.0 });
        self.dirty = true;
    }

    fn advance(&mut self, dt: f32) {
        let before = self.lines.len();
        match self.rule.leaves {
            Leaves::Each(secs) => {
                for line in &mut self.lines {
                    line.age += dt;
                }
                self.lines.retain(|line| line.age < secs);
            }
            Leaves::Oldest(secs) if before > 0 => {
                self.left -= dt;
                if self.left <= 0.0 {
                    self.lines.pop_front();
                    self.left = secs;
                }
            }
            Leaves::Oldest(_) => {}
        }
        self.dirty |= self.lines.len() != before;
    }
}

#[derive(Component)]
pub(crate) struct FeedRoot;

/// The rule of the mounted game.
pub(super) fn load(content: Option<Res<ContentRes>>, mounted: Option<Res<Mounted>>, mut feed: ResMut<Feed>) {
    let Some(content) = content else { return };
    if !content.is_changed() && !mounted.as_ref().is_some_and(|m| m.is_changed()) {
        return;
    }
    let header = |file| mounted.as_deref().and_then(|m| sta_content::layered::cfg_h(&m.0, file));
    let (rts, art) = (header("RTS_CFG.h"), header("ART_CFG.h"));
    let rule = rules::feed(content.0.profile(), |file, name| {
        (if file == "RTS_CFG.h" { &rts } else { &art }).as_ref().and_then(|cfg| cfg.eval_i64(name))
    });
    if feed.rule != rule {
        *feed = Feed::new(rule);
        feed.dirty = true;
    }
}

pub(super) fn collect(mut notices: MessageReader<Notice>, mut chats: MessageReader<ChatMsg>, mut feed: ResMut<Feed>) {
    for n in notices.read() {
        if let Some(of) = n.in_match {
            feed.push(None, n.text.clone(), of);
        }
    }
    for c in chats.read() {
        feed.push(Some(c.from.clone()), c.text.clone(), LineOf::Player(c.seat));
    }
}

pub(super) fn advance(time: Res<Time<Real>>, mut feed: ResMut<Feed>) {
    feed.advance(time.delta_secs());
}

/// A match starts without the lines of the last one.
pub(super) fn clear(mut feed: ResMut<Feed>) {
    feed.lines.clear();
    feed.dirty = true;
}

pub(super) fn spawn_root(mut commands: Commands) {
    commands.spawn((
        FeedRoot,
        Pickable::IGNORE,
        GlobalZIndex(FEED_Z),
        Visibility::Hidden,
        Node { position_type: PositionType::Absolute, width: Val::Percent(WIDTH_PCT), flex_direction: FlexDirection::Column, ..default() },
    ));
}

pub(super) fn draw(
    mut commands: Commands,
    theme: Res<Theme>,
    palette: Option<Res<TeamColours>>,
    map: Option<Res<MapTeamColours>>,
    mut feed: ResMut<Feed>,
    root: Single<(Entity, &mut Node, Option<&Children>), With<FeedRoot>>,
) {
    if !feed.dirty && !theme.is_changed() {
        return;
    }
    feed.dirty = false;
    let rule = feed.rule;
    let (root, mut node, kids) = root.into_inner();
    (node.left, node.top) = (Val::Percent(rule.at.x / rule.canvas.x * 100.0), Val::Percent(rule.at.y / rule.canvas.y * 100.0));
    for k in kids.into_iter().flatten() {
        commands.entity(*k).despawn();
    }
    let size = theme.text_size;
    let line = |text: String, colour: Color, node: Node| {
        // The default font of the game (read from the executable, static).
        (sprite_text(text, size, colour), SpriteTextStyle::role(font_role(&theme, size)).wrap_to_parent(), StockRoleMark::new(StockRole::Default), node)
    };
    for l in &feed.lines {
        let text = match &l.from {
            Some(from) => format!("{from}{}{}", rule.after_name, l.text),
            None => l.text.clone(),
        };
        let colour = match l.of {
            LineOf::Player(seat) if rule.player_colours => owner_mark_colour(palette.as_deref(), map.as_deref(), seat).unwrap_or(rule.colour),
            _ => rule.colour,
        };
        // One pixel down and right, as the script's team text.
        let shadow = Node { position_type: PositionType::Absolute, left: Val::Px(1.0), top: Val::Px(1.0), ..default() };
        commands.entity(root).with_child((
            Node { width: Val::Percent(100.0), min_height: Val::Vh(rule.pitch / rule.canvas.y * 100.0), ..default() },
            children![line(text.clone(), Color::BLACK, shadow), line(text, colour, Node::default())],
        ));
    }
}

#[cfg(test)]
#[path = "feed_tests.rs"]
mod tests;
