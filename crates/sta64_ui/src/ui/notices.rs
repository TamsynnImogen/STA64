//! Notices, the chat log and tooltips (UI-10), as Bevy UI nodes on the LCARS kit.
//!
//! - **Notices** are short lines at the top centre ("Cruiser destroyed"). Any
//!   system sends a [`Notice`]; [`SimMsg`] events become notices through
//!   [`notice_for`]. A notice stays [`NOTICE_SECS`], fading over the last
//!   [`NOTICE_FADE`]; at most [`NOTICE_MAX`] show, the oldest dropping first. The
//!   same text again restarts the line and counts it ("x2").
//! - **The chat log** keeps notices and chat lines ([`ChatMsg`]). The lines down the
//!   left show for [`CHAT_SECS`] each; the log keeps [`LOG_MAX`] for a screen that
//!   wants the history.
//! - During a match neither shows: the player sees chat and the game's own lines alone ([`feed`]).
//! - **Tooltips**: put a [`Tooltip`] on any node. The short text shows after
//!   [`TIP_SHORT_SECS`] of rest, the verbose one (if any) after [`TIP_VERBOSE_SECS`]
//!   (Refit's `s_tooltipDelay` and `s_verboseTooltipDelay`, `ui/HUD.md`, "The tooltips
//!   at the pointer"), below and right of the pointer. The Armada II stock look draws its own
//!   box with the delays of the component definition ([`stock_tooltip`](super::stock_tooltip)).
//!
//! Time is real time, so notices run on while the game is paused. Text is Bevy's, as
//! in the rest of the kit until the SDF font lands; no shader.

// Tooltips and chat are for the HUD and net packages; the binary only sends notices for now.
#![expect(dead_code, reason = "module-wide for now: this module has items no non-test code uses yet; they are to be removed or given their own expect, item by item")]

pub(crate) mod feed;
mod rules;

use std::collections::VecDeque;

use bevy::picking::events::{PointerEnter, PointerLeave};
use bevy::prelude::*;
use bevy::time::Real;
use bevy::window::PrimaryWindow;
use sta_sim::{PlayerId, SimEvent, UnitView};

use crate::render::sprite_font::{SpriteText, SpriteTextStyle, StockRoleMark, sprite_text_styled};
use crate::render::stock_font::StockRole;
pub use super::stock_tooltip::TipDelays;
use super::stock_tooltip::{TipStock, load_tip_delays, stock_tip_box};
use super::tooltip_frame::{TipFrameText, TooltipMode};
use super::theme::Theme;
use crate::app::GameSet;
use crate::sim_link::{ContentRes, EventShown, SimLink, SimMsg};
use crate::shared::i18n::{tr, trf};
use crate::ui::profile::ProfileSync;

use crate::shared::notices::{LineOf, Notice, Severity};

/// Seconds a notice shows, fade included.
pub const NOTICE_SECS: f32 = 5.0;
/// The last seconds of a notice, fading out.
pub const NOTICE_FADE: f32 = 1.0;
/// Notices on screen at once.
pub const NOTICE_MAX: usize = 4;
/// Widest a notice line gets, as a share of the screen width. Centred, so notices
/// stay between (100 - this) / 2 % and (100 + this) / 2 %, clear of the info text
/// (`map::HUD_TEXT_WIDTH_PCT`) at the top left. HUD.md puts event text in the middle
/// of the screen and chat down the left, so nothing of ours takes the left column.
pub const NOTICE_WIDTH_PCT: f32 = 30.0;
/// Where notices stand outside a match: over the screens, their full-screen pictures and the Admiral's Log,
/// which comes up as a match ends. In a match they stay under its menus, fades and bridge scenes.
const FRONT_END_NOTICE_Z: i32 = super::admirals_log::LOG_Z + 15;
/// Seconds a chat line shows on the left.
pub const CHAT_SECS: f32 = 12.0;
/// Chat lines on screen at once.
pub const CHAT_SHOWN: usize = 6;
/// Lines the log keeps.
pub const LOG_MAX: usize = 100;
/// Rest before the short tooltip.
pub const TIP_SHORT_SECS: f32 = 0.35;
/// Rest before the verbose tooltip.
pub const TIP_VERBOSE_SECS: f32 = 1.5;

/// The horizontal span `(left, right)` of the notice column on a screen `screen_w` wide.
pub fn notice_span(screen_w: f32) -> (f32, f32) {
    let w = screen_w * NOTICE_WIDTH_PCT / 100.0;
    ((screen_w - w) / 2.0, (screen_w + w) / 2.0)
}

/// A chat line from a player (the net lane sends these).
#[derive(Message, Debug, Clone, PartialEq)]
pub struct ChatMsg {
    /// Whose line it is.
    pub seat: PlayerId,
    pub from: String,
    pub text: String,
}

/// One notice on screen.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveNotice {
    pub text: String,
    pub severity: Severity,
    pub age: f32,
    pub count: u32,
}

impl ActiveNotice {
    /// 1 until the fade starts, then down to 0.
    pub fn alpha(&self) -> f32 {
        ((NOTICE_SECS - self.age) / NOTICE_FADE).clamp(0.0, 1.0)
    }

    pub fn shown(&self) -> String {
        if self.count > 1 { format!("{} x{}", self.text, self.count) } else { self.text.clone() }
    }
}

/// The notices on screen, newest last.
#[derive(Resource, Debug, Default)]
pub struct Notices {
    pub active: Vec<ActiveNotice>,
    dirty: bool,
}

impl Notices {
    pub fn push(&mut self, n: &Notice) {
        self.dirty = true;
        if let Some(a) = self.active.iter_mut().find(|a| a.text == n.text && a.severity == n.severity) {
            a.age = 0.0;
            a.count += 1;
            return;
        }
        self.active.push(ActiveNotice { text: n.text.clone(), severity: n.severity, age: 0.0, count: 1 });
        if self.active.len() > NOTICE_MAX {
            self.active.remove(0);
        }
    }

    pub fn age(&mut self, dt: f32) {
        for a in &mut self.active {
            a.age += dt;
        }
        let before = self.active.len();
        self.active.retain(|a| a.age < NOTICE_SECS);
        self.dirty |= self.active.len() != before;
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LogLine {
    /// `None` for a notice (the game speaking).
    pub from: Option<String>,
    pub text: String,
    pub severity: Severity,
    pub age: f32,
}

/// Notices and chat, oldest first.
#[derive(Resource, Debug, Default)]
pub struct ChatLog {
    pub lines: VecDeque<LogLine>,
    dirty: bool,
}

impl ChatLog {
    pub fn push(&mut self, from: Option<String>, text: String, severity: Severity) {
        self.lines.push_back(LogLine { from, text, severity, age: 0.0 });
        while self.lines.len() > LOG_MAX {
            self.lines.pop_front();
        }
        self.dirty = true;
    }

    /// The lines still on screen, oldest first, at most [`CHAT_SHOWN`].
    pub fn recent(&self) -> impl Iterator<Item = &LogLine> {
        let live = self.lines.iter().filter(|l| l.age < CHAT_SECS).count();
        self.lines.iter().filter(|l| l.age < CHAT_SECS).skip(live.saturating_sub(CHAT_SHOWN))
    }
}

/// Words for a thing under the pointer.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Tooltip {
    pub short: String,
    pub verbose: Option<String>,
    /// Build text and costs are also used by the plain box when the item has a price.
    pub stock: Option<super::hud::stock::tooltip_text::StockTip>,
    /// The action whose bound key the stock look puts into the text's hotkey slot (interim: only the
    /// actions STA64 has a binding for).
    pub bound: Option<crate::shared::keys::Action>,
}

impl Tooltip {
    pub fn new(short: impl Into<String>) -> Tooltip {
        Tooltip { short: short.into(), verbose: None, stock: None, bound: None }
    }

    /// A build item's class text and cost composition.
    pub fn stock_build(mut self, parts: super::hud::stock::tooltip_text::BuildTipParts) -> Tooltip {
        self.stock = Some(super::hud::stock::tooltip_text::StockTip::Build(parts));
        self
    }

    /// The stock resource text has two integer slots, resolved after localization.
    pub fn stock_two_numbers(mut self, first: i64, second: i64) -> Tooltip {
        self.stock = Some(super::hud::stock::tooltip_text::StockTip::TwoNumbers(first, second));
        self
    }

    pub fn stock_class_details(mut self) -> Tooltip {
        self.stock = Some(super::hud::stock::tooltip_text::StockTip::ClassDetails);
        self
    }

    /// [`stock_class_details`](Self::stock_class_details) shown only from the verbose delay.
    pub fn stock_verbose_class_details(mut self) -> Tooltip {
        self.stock = Some(super::hud::stock::tooltip_text::StockTip::VerboseClassDetails);
        self
    }

    /// The key bound for `action` fills the text's hotkey slot under the stock look.
    pub fn bound_to(mut self, action: crate::shared::keys::Action) -> Tooltip {
        self.bound = Some(action);
        self
    }

    /// The text after `rest` seconds of the hover, composed from the string table
    /// (`look`) where the tooltip carries a [`StockTip`](super::hud::stock::tooltip_text::StockTip),
    /// else as [`text_at_with`](Self::text_at_with) resolved: nothing before the short delay, the
    /// short text from it, the verbose text from the verbose delay.
    pub fn stock_text_at(&self, rest: f32, delays: &TipDelays, look: super::hud::stock::tooltip_text::Lookup) -> Option<String> {
        use super::hud::stock::tooltip_text::{StockTip, build_short, build_verbose, class_details, special, two_numbers};
        let verbose = rest >= delays.verbose;
        let shown = rest >= delays.short;
        match &self.stock {
            Some(StockTip::Build(p)) if shown => Some(if verbose { build_verbose(p, look) } else { build_short(p, look) }),
            Some(StockTip::Special { hotkey, requirements, cost }) if shown => {
                let more = verbose.then_some((self.verbose.as_deref(), requirements.as_slice(), cost.as_slice()));
                Some(special(&self.short, hotkey.as_deref(), more, look))
            }
            Some(StockTip::TwoNumbers(first, second)) if shown => {
                let key = if verbose { self.verbose.as_deref().unwrap_or(&self.short) } else { &self.short };
                Some(two_numbers(key, *first, *second, look))
            }
            Some(StockTip::ClassDetails) if shown => Some(if verbose {
                class_details(&self.short, self.verbose.as_deref(), look)
            } else {
                look(&self.short)
            }),
            Some(StockTip::Readout(readout)) if shown => Some(readout.text(verbose, look)),
            Some(StockTip::VerboseClassDetails) => verbose.then(|| class_details(&self.short, self.verbose.as_deref(), look)),
            // No structured composition: today's text.
            _ => self.text_at_with(rest, delays).map(look),
        }
    }

    pub fn verbose(mut self, text: impl Into<String>) -> Tooltip {
        self.verbose = Some(text.into());
        self
    }

    /// What shows after `rest` seconds under the pointer, with STA64's own delays.
    pub fn text_at(&self, rest: f32) -> Option<&str> {
        self.text_at_with(rest, &TipDelays::default())
    }

    /// What shows after `rest` seconds of the hover, counted from its start: nothing before the
    /// short delay, the short text from it, the verbose text (replacing it) from the verbose delay;
    /// a tooltip without verbose text keeps its short text.
    pub fn text_at_with(&self, rest: f32, delays: &TipDelays) -> Option<&str> {
        if rest >= delays.verbose
            && let Some(v) = &self.verbose
        {
            return Some(v);
        }
        (rest >= delays.short).then_some(self.short.as_str())
    }
}

/// What the pointer rests on.
#[derive(Resource, Debug, Default)]
pub struct TipHover {
    pub target: Option<Entity>,
    pub rest: f32,
}

/// The notice for a sim event, from the point of view of `me`. `unit` gives a
/// unit's owner and name as the views show it.
pub fn notice_for(ev: &SimEvent, me: PlayerId, unit: impl Fn(sta_sim::EntityId) -> Option<(PlayerId, String)>) -> Option<Notice> {
    Some(match ev {
        SimEvent::Destroyed { id, .. } => {
            let (owner, name) = unit(*id).unwrap_or((me, tr("Unit")));
            if owner == me {
                Notice::new(Severity::Bad, trf("{0} destroyed", &[&name]))
            } else {
                Notice::new(Severity::Info, trf("Enemy {0} destroyed", &[&name]))
            }
        }
        SimEvent::ShieldsDown { id, .. } => {
            let (owner, name) = unit(*id)?;
            (owner == me).then(|| Notice::new(Severity::Warn, trf("{0}: shields down", &[&name])))?
        }
        SimEvent::Built { id, .. } => {
            let (owner, name) = unit(*id)?;
            (owner == me).then(|| Notice::new(Severity::Good, trf("{0} complete", &[&name])))?
        }
        SimEvent::PlayerEliminated { player } => eliminated_notice(*player, me),
        _ => return None,
    })
}

/// Where the notices take a unit's name from.
#[derive(bevy::ecs::system::SystemParam)]
struct Names<'w> {
    db: Option<Res<'w, ContentRes>>,
    given: Option<Res<'w, crate::shared::instance_names::InstanceNames>>,
    strings: Option<Res<'w, crate::shared::i18n::Strings>>,
}

impl Names<'_> {
    /// The name of `u`, a unit of `view`.
    fn of(&self, view: &sta_sim::WorldView, u: &UnitView) -> String {
        let texts = self.strings.as_deref().map(|s| s.game_table()).unwrap_or_default();
        name_of(self.db.as_deref(), view, self.given.as_deref(), &texts, u)
    }
}

/// The name a script or the map gave the unit, else its class's `unitName` in the installed language (what the HUD's
/// mouseover strip shows), else the ODF name.
fn name_of(db: Option<&ContentRes>, view: &sta_sim::WorldView, given: Option<&crate::shared::instance_names::InstanceNames>, texts: &sta_content::strings::StringTable, u: &UnitView) -> String {
    use crate::shared::craft_names;
    if let Some(name) = craft_names::given(view, u.id).or_else(|| given.and_then(|names| names.get(u.id))) {
        return name.to_owned();
    }
    db.and_then(|d| {
        let caption = d.0.unit(u.def).filter(|def| craft_names::unit_name(def).is_some()).map(|def| craft_names::localized(def, texts, ""));
        caption.or_else(|| d.0.name(u.def)).map(str::to_owned)
    })
    .unwrap_or_else(|| tr("Unit"))
}

fn events_to_notices(
    mut events: MessageReader<SimMsg>,
    link: Option<Res<SimLink>>,
    names: Names,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    mission: Option<Res<crate::shared::mission_run::MissionRun>>,
    told: Res<StrandedSeats>,
    mut out: MessageWriter<Notice>,
) {
    // A cineractive shows no log: what the script does during it (replacing the
    // fleet, the staged fight of an intro) is not reported, and the lines would
    // otherwise appear the moment the player gets control back.
    let Some(link) = link.filter(|_| !crate::shared::run::cutscene_running(cine)) else {
        events.clear();
        return;
    };
    let lookup = |id| {
        // A unit that just died is only in the view before; one just built, only in this.
        let (view, u) = [link.prev(), link.curr()].into_iter().find_map(|view| Some((view, view.unit(id)?)))?;
        Some((u.owner, names.of(view, u)))
    };
    let me = link.player();
    let mut blocked = Vec::new();
    for m in events.read() {
        match m.0 {
            // A mission's sides fall silently: its script says what the player is to know (the original has no such
            // line there). Nor is a player told twice that a seat is out.
            SimEvent::PlayerEliminated { player } if mission.is_some() || told.0.contains(&player) => continue,
            SimEvent::OrderFellShort { id } => {
                blocked.push(id);
                continue;
            }
            _ => {}
        }
        let objective_notice = match m.0 {
            SimEvent::DefendedPlanetLost { owner } if owner == me =>
                Some((Severity::Bad, "EVENTS_FAILED_DEFEND_PLANET", "You have failed to defend your planet.")),
            SimEvent::FlagCaptured { owner, .. } if owner == me =>
                Some((Severity::Bad, "EVENTS_FLAG_CAPTURED", "Your flag was captured!")),
            SimEvent::FlagCaptured { by, .. } if by == me =>
                Some((Severity::Good, "EVENTS_FLAG_CAPTURED_ENEMY", "You captured an enemy flag!")),
            SimEvent::FlagCaptured { .. } =>
                Some((Severity::Info, "EVENTS_FLAG_CAPTURED_GENERIC", "A flag was captured!")),
            SimEvent::FlagRecovered { owner } if owner == me =>
                Some((Severity::Good, "EVENTS_FLAG_RETURNED", "Your flag was returned.")),
            SimEvent::FlagRecovered { .. } =>
                Some((Severity::Info, "EVENTS_FLAG_RETURNED_GENERIC", "A flag was returned.")),
            SimEvent::FlagTowChanged { owner, towing: true, .. } if owner == me =>
                Some((Severity::Warn, "GT_Flag_Being_Towed", "Your flag is being towed!")),
            SimEvent::FlagTowChanged { tug, towing: true, .. } if tug == me =>
                Some((Severity::Good, "EVENTS_FLAG_RETURN_TO_BASE", "Return the enemy flag to your starbase.")),
            SimEvent::FlagTowChanged { tug, towing: false, .. } if tug == me =>
                Some((Severity::Warn, "EVENTS_FLAG_DROPPED_ENEMY", "You dropped an enemy flag.")),
            _ => None,
        };
        if let Some((severity, key, fallback)) = objective_notice {
            let text = names.strings.as_deref().map(|table| table.game_text(key))
                .filter(|text| *text != key).unwrap_or(fallback);
            out.write(Notice::new(severity, text).in_match(LineOf::Game));
        } else if let SimEvent::PlayerEliminated { player } = m.0 {
            let notice = eliminated_notice(player, me);
            // The player's own is a title in the original, not a line.
            let line = player != me && names.db.as_deref().is_some_and(|db| rules::tells_who_is_out(db.0.profile(), has_objectives(&link)));
            out.write(if line { notice.in_match(LineOf::Game) } else { notice });
        } else if let Some(n) = notice_for(&m.0, me, lookup) {
            out.write(n);
        }
    }
    let own: Vec<String> = blocked.into_iter().filter_map(lookup).filter(|(owner, _)| *owner == me).map(|(_, name)| name).collect();
    if let Some(n) = no_way_notice(&own) {
        out.write(n);
    }
}

/// The notice for the player's own ships of these names whose orders cannot be served any further
/// ([`SimEvent::OrderFellShort`]), one for all of a frame. STA64's own, in every look: whether the originals say
/// anything is not measured.
fn no_way_notice(ships: &[String]) -> Option<Notice> {
    Some(match ships {
        [] => return None,
        [one] => Notice::new(Severity::Warn, trf("{0} cannot reach its goal", &[one])),
        many => Notice::new(Severity::Warn, trf("{0} ships cannot reach their goal", &[&many.len()])),
    })
}

/// The seats the player was told are out because nothing but derelicts is left to them ([`stranded_seats`]).
#[derive(Resource, Default, Debug)]
struct StrandedSeats(std::collections::BTreeSet<PlayerId>);

/// Whether a seat left with derelicts alone is called eliminated while others still fight, and no longer once one of
/// its ships is crewed again.
fn announces_stranded_seats(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        // Read from the executable, static.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Armada I ends a match by its own test; in Native a derelict keeps its seat in the match.
        Profile::Sta1Classic | Profile::Native => false,
    }
}

/// The seats still in the match as (those that own derelicts alone, those with a ship or station that counts), by
/// the units' real owners.
fn stranded_seats(db: &sta_content::ContentDb, view: &sta_sim::WorldView) -> (Vec<PlayerId>, Vec<PlayerId>) {
    use sta_sim::world::EntityKind;
    let (mut stranded, mut in_play) = (Vec::new(), Vec::new());
    for seat in view.players.iter().filter(|p| !p.eliminated) {
        let mut own = view.units.iter()
            .filter(|u| view.real_owner(u.id) == Some(seat.id))
            .filter(|u| db.unit(u.def).is_some_and(|d| {
                matches!(EntityKind::of_def(d), EntityKind::Craft | EntityKind::Station) && !d.fleet_policy.excluded_from_victory
            }))
            .peekable();
        if own.peek().is_none() {
            continue;
        }
        if own.all(|u| view.target_tests.is_derelict(u.id)) {
            stranded.push(seat.id);
        } else {
            in_play.push(seat.id);
        }
    }
    (stranded, in_play)
}

/// Tell the player which seats are out for having derelicts alone, and take it back when one is in play again.
/// Skirmish matches only, and none about flags or planets to defend, which have a rule of their own. No line in a match
/// ([`Notice::in_match`]): in the original a player who is out sees a title, which goes again without a word, and the
/// others are told nothing (read from the executable, static).
fn stranded_notices(
    link: Option<Res<SimLink>>,
    db: Option<Res<ContentRes>>,
    mission: Option<Res<crate::shared::mission_run::MissionRun>>,
    scene: Option<Res<crate::shared::run::CineractiveState>>,
    mut looked: Local<Option<(u64, sta_sim::Tick)>>,
    mut told: ResMut<StrandedSeats>,
    mut out: MessageWriter<Notice>,
) {
    let (Some(link), Some(db), None) = (link, db, mission) else {
        told.0.clear();
        *looked = None;
        return;
    };
    let view = link.curr();
    if crate::shared::run::cutscene_running(scene) || !announces_stranded_seats(db.0.profile()) || *looked == Some((link.game(), view.tick)) {
        return;
    }
    if looked.is_some_and(|(game, _)| game != link.game()) {
        told.0.clear();
    }
    *looked = Some((link.game(), view.tick));
    // The usual case, without the count below.
    if view.target_tests.derelicts.is_empty() && told.0.is_empty() || has_objectives(&link) {
        return;
    }
    let me = link.player();
    let (stranded, in_play) = stranded_seats(&db.0, view);
    for player in &in_play {
        if told.0.remove(player) {
            out.write(if *player == me {
                Notice::new(Severity::Good, tr("You are back in the match"))
            } else {
                Notice::new(Severity::Info, trf("Player {0} is back in the match", &[&player.0]))
            });
        }
    }
    // With no seat in play the match has no last seat; what the original shows then is not known.
    for &player in stranded.iter().filter(|_| !in_play.is_empty()) {
        if told.0.insert(player) {
            out.write(eliminated_notice(player, me));
        }
    }
}

/// Whether the match is about flags or planets to defend. A flag goes in the tick that its owner does.
fn has_objectives(link: &SimLink) -> bool {
    [link.prev(), link.curr()].iter().any(|view| !view.match_flags.is_empty() || !view.defended_planets.is_empty())
}

fn eliminated_notice(player: PlayerId, me: PlayerId) -> Notice {
    if player == me {
        Notice::new(Severity::Bad, tr("You have been eliminated"))
    } else {
        Notice::new(Severity::Info, trf("Player {0} eliminated", &[&player.0]))
    }
}

/// The text of an event that names one, looked up in the game's string table.
fn event_texts(mut shown: MessageReader<EventShown>, strings: Option<Res<crate::shared::i18n::Strings>>, mut out: MessageWriter<Notice>) {
    for EventShown { show, .. } in shown.read() {
        if let Some(label) = &show.text {
            out.write(Notice::new(Severity::Info, strings.as_deref().map_or(label.as_str(), |table| table.game_text(label))).in_match(LineOf::Game));
        }
    }
}

/// The notice for a move order that names craft whose engines are offline, if it does (#1031, point 2): one
/// notice per order, naming the craft when it is one and counting them otherwise.
///
/// STA64's own hint, not the original's: the Armada II family shows the refusal cursor and has the computer speak
/// (`sta_sim::context::move_refused`). It is shown in STA64's own HUD only ([`engines_offline_hint`]).
pub fn engines_offline_notice(view: &sta_sim::WorldView, units: &[sta_sim::EntityId], name: impl Fn(&UnitView) -> String) -> Option<Notice> {
    let off: Vec<&UnitView> = units
        .iter()
        .filter_map(|id| view.unit(*id))
        .filter(|u| u.flags.contains(sta_sim::view::UnitFlags::ENGINES_OFF))
        .collect();
    Some(match off.as_slice() {
        [] => return None,
        [one] => Notice::new(Severity::Warn, trf("{0}: engines offline", &[&name(one)])),
        many => Notice::new(Severity::Warn, trf("{0} ships: engines offline", &[&many.len()])),
    })
}

/// A move order given to a craft whose engines are offline, or refused for that, raises the hint once, in STA64's own HUD only. The
/// stock HUD mode (every [`UiProfile`](super::profile::UiProfile) but the own one) adds nothing: the
/// stock look never carries STA64's additions (ADR 0008). The hint reads the unit's state from the view and does not depend on the sim's
/// `engines_off_drift` switch: with it off the craft stops where it is, and its engines are as offline.
fn engines_offline_hint(
    mut issued: MessageReader<crate::sim_link::OrderIssued>,
    link: Option<Res<SimLink>>,
    names: Names,
    profile: Option<Res<crate::shared::ui_profile::UiProfile>>,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    mut out: MessageWriter<Notice>,
) {
    let own_hud = !profile.is_some_and(|p| p.is_stock());
    let Some(link) = link.filter(|_| own_hud && !crate::shared::run::cutscene_running(cine)) else {
        issued.clear();
        return;
    };
    for order in issued.read() {
        if !matches!(order.kind, crate::sim_link::OrderKind::Move | crate::sim_link::OrderKind::Refused) {
            continue;
        }
        if let Some(n) = engines_offline_notice(link.curr(), &order.units, |u| names.of(link.curr(), u)) {
            out.write(n);
        }
    }
}

/// Units whose owner changed since the last call, and which side of `me` they crossed:
/// `(id, from, to)` for a unit `me` lost or gained. A unit seen for the first time is only
/// remembered; units gone from the view are forgotten.
pub fn owner_changes(known: &mut std::collections::BTreeMap<sta_sim::EntityId, PlayerId>, units: &[UnitView], me: PlayerId) -> Vec<(sta_sim::EntityId, PlayerId, PlayerId)> {
    let mut out = Vec::new();
    let mut next = std::collections::BTreeMap::new();
    for u in units {
        if let Some(&was) = known.get(&u.id)
            && was != u.owner
            && (was == me || u.owner == me)
        {
            out.push((u.id, was, u.owner));
        }
        next.insert(u.id, u.owner);
    }
    *known = next;
    out
}

/// SIM-46: a unit that changes hands (a capture by boarding, a script's team swap) is
/// reported when it was the player's or becomes the player's. The sim sends no event for it;
/// the owners are compared between frames of one game. During a cutscene the owners are followed silently, and a
/// unit that goes to nobody (a planet whose people died out) is no other player's gain.
fn ownership_notices(
    link: Option<Res<SimLink>>,
    names: Names,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    mut known: Local<std::collections::BTreeMap<sta_sim::EntityId, PlayerId>>,
    mut game: Local<Option<u64>>,
    mut out: MessageWriter<Notice>,
) {
    let Some(link) = link else {
        known.clear();
        return;
    };
    // A loaded save or a restart counts its units anew.
    if *game != Some(link.game()) {
        *game = Some(link.game());
        known.clear();
    }
    let me = link.player();
    let changes = owner_changes(&mut known, &link.curr().units, me);
    if crate::shared::run::cutscene_running(cine) {
        return;
    }
    for (id, from, to) in changes {
        if from == me && !to.is_player() {
            continue;
        }
        let Some(u) = link.curr().unit(id) else { continue };
        let name = names.of(link.curr(), u);
        out.write(if from == me {
            Notice::new(Severity::Bad, trf("{0} lost to another player", &[&name]))
        } else {
            Notice::new(Severity::Good, trf("{0} captured", &[&name]))
        });
    }
}

fn collect(mut notices: MessageReader<Notice>, mut chats: MessageReader<ChatMsg>, mut active: ResMut<Notices>, mut log: ResMut<ChatLog>) {
    for n in notices.read() {
        active.push(n);
        log.push(None, n.text.clone(), n.severity);
    }
    for c in chats.read() {
        log.push(Some(c.from.clone()), c.text.clone(), Severity::Info);
    }
}

fn age(time: Res<Time<Real>>, mut active: ResMut<Notices>, mut log: ResMut<ChatLog>, mut hover: ResMut<TipHover>) {
    let dt = time.delta_secs();
    active.age(dt);
    let mut left = false;
    for l in &mut log.lines {
        l.age += dt;
        left |= l.age >= CHAT_SECS && l.age - dt < CHAT_SECS;
    }
    // Lines that left the screen change what is drawn once.
    log.dirty |= left;
    if hover.target.is_some() {
        hover.rest += dt;
    }
}

#[derive(Component)]
pub struct NoticeRoot;
#[derive(Component)]
struct NoticeLine(usize);
#[derive(Component)]
pub(crate) struct ChatRoot;
#[derive(Component)]
pub(crate) struct TipBox;
#[derive(Component)]
pub(crate) struct TipText;

fn colour(theme: &Theme, s: Severity) -> Color {
    match s {
        Severity::Info => theme.text,
        Severity::Good => theme.good,
        Severity::Warn => theme.warn,
        Severity::Bad => theme.bad,
    }
}

/// Notice, chat and tooltip text (UI-16): the mod's sprite font where it has one.
fn text(theme: &Theme, s: String, size: f32, color: Color) -> impl Bundle {
    super::theme::kit_text(theme, s, size, color)
}

/// The tooltip wraps at the box's width.
pub(crate) fn tip_style(theme: &Theme) -> SpriteTextStyle {
    SpriteTextStyle::role(super::theme::font_role(theme, theme.small_size)).wrapped(theme.text_size * 20.0 - 2.0 * theme.pad - 4.0)
}

fn spawn_roots(mut commands: Commands, theme: Res<Theme>) {
    commands.spawn((
        NoticeRoot,
        Pickable::IGNORE,
        GlobalZIndex(0),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(theme.pad * 4.0),
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(theme.gap * 0.5),
            ..default()
        },
    ));
    commands.spawn((
        ChatRoot,
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(theme.pad * 4.0),
            left: Val::Px(theme.pad),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(2.0),
            ..default()
        },
    ));
    commands.spawn((
        TipBox,
        Pickable::IGNORE,
        GlobalZIndex(1000),
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            max_width: Val::Px(theme.text_size * 20.0),
            padding: UiRect::axes(Val::Px(theme.pad), Val::Px(theme.gap * 0.5)),
            border: UiRect::left(Val::Px(4.0)),
            ..default()
        },
        BackgroundColor(theme.panel),
        BorderColor::all(theme.accent2),
        children![(TipText, sprite_text_styled(String::new(), theme.small_size, theme.text, tip_style(&theme)))],
    ));
}

/// The roots and tooltip persist across a theme switch. Rebuild only their
/// displayed children; the active notice and chat history resources survive.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn retheme(
    theme: Res<Theme>,
    mut notices: ResMut<Notices>,
    mut log: ResMut<ChatLog>,
    mut notice_roots: Query<&mut Node, (With<NoticeRoot>, Without<ChatRoot>, Without<TipBox>)>,
    mut chat_roots: Query<&mut Node, (With<ChatRoot>, Without<NoticeRoot>, Without<TipBox>)>,
    mut tips: Query<(&mut Node, &mut BackgroundColor, &mut BorderColor), (With<TipBox>, Without<NoticeRoot>, Without<ChatRoot>)>,
    mut tip_texts: Query<(&mut SpriteText, &mut SpriteTextStyle), With<TipText>>,
) {
    if !theme.is_changed() {
        return;
    }
    for mut root in &mut notice_roots {
        root.top = Val::Px(theme.pad * 4.0);
        root.row_gap = Val::Px(theme.gap * 0.5);
    }
    for mut root in &mut chat_roots {
        root.top = Val::Px(theme.pad * 4.0);
        root.left = Val::Px(theme.pad);
    }
    for (mut node, mut background, mut border) in &mut tips {
        node.max_width = Val::Px(theme.text_size * 20.0);
        node.padding = UiRect::axes(Val::Px(theme.pad), Val::Px(theme.gap * 0.5));
        background.0 = theme.panel;
        *border = BorderColor::all(theme.accent2);
    }
    for (mut words, mut style) in &mut tip_texts {
        words.size = theme.small_size;
        words.color = theme.text;
        *style = tip_style(&theme);
    }
    notices.dirty = true;
    log.dirty = true;
}

/// The tooltip's background and text colours: the race cfg's `tooltipBackgroundColor` and
/// `tooltipTextColor` under the stock HUD (UI-48; how the stock games colour their tooltip,
/// read from data), else the theme's.
pub(crate) fn tip_colours(cfg: Option<&sta_content::GuiLayout>, stock: bool, theme: &Theme) -> (Color, Color) {
    let colour = |key: &str| cfg.filter(|_| stock).and_then(|c| c.colours.get(key)).map(|c| Color::srgba(c.r, c.g, c.b, c.a));
    (colour("tooltipBackgroundColor").unwrap_or(theme.panel), colour("tooltipTextColor").unwrap_or(theme.text))
}

fn tip_cfg_colours(
    theme: Res<Theme>,
    hud: Option<Res<super::hud::HudConfig>>,
    profile: Option<Res<crate::shared::ui_profile::UiProfile>>,
    fonts: Option<Res<crate::render::sprite_font::SpriteFonts>>,
    canvas: Option<Res<crate::render::stock_font::StockTextCanvas>>,
    mut tips: Query<&mut BackgroundColor, With<TipBox>>,
    mut texts: Query<&mut SpriteText, With<TipText>>,
) {
    let stock = profile.as_ref().is_some_and(|p| p.is_stock());
    let (background, text) = tip_colours(hud.as_deref().and_then(|h| h.gui.as_ref()), stock, &theme);
    // Only the stock box is see-through; STA64's plain one keeps the layout's colour.
    let stock_box = crate::render::sprite_font::stock_tip(profile.as_deref(), fonts.as_deref(), canvas.as_deref());
    let rule = fonts.as_deref().and_then(|f| f.rule).filter(|_| stock_box);
    let background = rule.and_then(super::stock_tooltip::fill_alpha).map_or(background, |alpha| background.with_alpha(alpha));
    for mut b in &mut tips {
        if b.0 != background {
            b.0 = background;
        }
    }
    for mut t in &mut texts {
        if t.color != text {
            t.color = text;
        }
    }
}

/// Notices stand over everything of the front end, and at their usual place in a match.
fn raise_outside_a_match(state: Option<Res<State<crate::app::AppState>>>, mut root: Single<&mut GlobalZIndex, With<NoticeRoot>>) {
    let in_game = state.is_none_or(|s| *s.get() == crate::app::AppState::InGame);
    root.set_if_neq(GlobalZIndex(if in_game { 0 } else { FRONT_END_NOTICE_Z }));
}

fn draw_notices(
    mut commands: Commands,
    theme: Res<Theme>,
    mut notices: ResMut<Notices>,
    root: Single<(Entity, Option<&Children>), With<NoticeRoot>>,
    mut colours: Query<(&NoticeLine, &mut SpriteText)>,
) {
    let (root, kids) = *root;
    if notices.dirty {
        notices.dirty = false;
        for k in kids.into_iter().flatten() {
            commands.entity(*k).despawn();
        }
        for (i, a) in notices.active.iter().enumerate() {
            commands.entity(root).with_child((
                // What lies under a notice still takes the clicks (children do not inherit the root's mark).
                Pickable::IGNORE,
                Node { padding: UiRect::axes(Val::Px(theme.pad), Val::Px(2.0)), max_width: Val::Percent(NOTICE_WIDTH_PCT), ..default() },
                BackgroundColor(theme.panel.with_alpha(0.6)),
                // Notices are the title role of the stock font rule (read from the executable, static); their
                // placement is not established, so only the font is taken.
                children![(NoticeLine(i), StockRoleMark::new(StockRole::Title), sprite_text_styled(a.shown(), theme.text_size, colour(&theme, a.severity), SpriteTextStyle::role(super::theme::font_role(&theme, theme.text_size)).wrap_to_parent()))],
            ));
        }
        return;
    }
    for (line, mut c) in &mut colours {
        if let Some(a) = notices.active.get(line.0) {
            c.color = colour(&theme, a.severity).with_alpha(a.alpha());
        }
    }
}

fn draw_chat(
    mut commands: Commands,
    theme: Res<Theme>,
    mut log: ResMut<ChatLog>,
    root: Single<(Entity, Option<&Children>), With<ChatRoot>>,
) {
    if !log.dirty {
        return;
    }
    log.dirty = false;
    let (root, kids) = *root;
    for k in kids.into_iter().flatten() {
        commands.entity(*k).despawn();
    }
    for l in log.recent() {
        let s = match &l.from {
            Some(from) => format!("{from}: {}", l.text),
            None => l.text.clone(),
        };
        let c = if l.from.is_some() { theme.accent2 } else { colour(&theme, l.severity) };
        commands.entity(root).with_child((StockRoleMark::new(StockRole::Default), text(&theme, s, theme.small_size, c)));
    }
}

fn on_over(ev: On<PointerEnter>, tips: Query<(), With<Tooltip>>, mut hover: ResMut<TipHover>) {
    if tips.contains(ev.entity) && hover.target != Some(ev.entity) {
        *hover = TipHover { target: Some(ev.entity), rest: 0.0 };
    }
}

fn on_out(ev: On<PointerLeave>, mut hover: ResMut<TipHover>) {
    if hover.target == Some(ev.entity) {
        *hover = TipHover::default();
    }
}

/// What of the map the pointer rests on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipTarget {
    Unit(sta_sim::EntityId),
    /// A nebula, by the entity that draws it.
    Nebula(Entity),
}

impl From<sta_sim::EntityId> for TipTarget {
    fn from(id: sta_sim::EntityId) -> Self {
        Self::Unit(id)
    }
}

/// The unit or nebula under the pointer, for the tooltip box when no interface element has one: what its tooltip
/// is made of and how long the pointer has rested on it. Under the Armada II stock look it composes
/// the original's short and verbose texts ([`tooltip_text`](super::hud::stock::tooltip_text)) and
/// follows the stock delays; every other look shows the name the selection card uses, at once (the Fleet
/// Operations hooks build this text themselves; it is not read).
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct UnitTip {
    pub target: Option<TipTarget>,
    /// The plain look's one line (STA64's own choice of name).
    pub plain: String,
    /// What the stock look composes from.
    pub parts: super::hud::stock::tooltip_text::WorldTipParts,
    /// Seconds the pointer has rested on `target`; reset when the target changes, not when the
    /// pointer moves within it. Real time: interim, the original counts world objects on its
    /// display tick, which agrees at normal game speed.
    pub rest: f32,
}

impl UnitTip {
    /// One step of the hover clock: a new target (or none) restarts it, the same target adds `dt`.
    pub fn step(&mut self, next: Option<(TipTarget, String, super::hud::stock::tooltip_text::WorldTipParts)>, dt: f32) {
        match next {
            Some((id, plain, parts)) if self.target == Some(id) => {
                self.rest += dt.max(0.0);
                if self.plain != plain {
                    self.plain = plain;
                }
                if self.parts != parts {
                    self.parts = parts;
                }
            }
            Some((id, plain, parts)) => *self = UnitTip { target: Some(id), plain, parts, rest: 0.0 },
            None => {
                if self.target.is_some() {
                    *self = UnitTip::default();
                }
            }
        }
    }

    /// What shows now: under the stock look nothing before the short delay, the short text from it, the
    /// verbose text from the verbose delay; else the plain name, at once.
    pub fn text(&self, stock: bool, delays: &TipDelays, look: super::hud::stock::tooltip_text::Lookup) -> Option<String> {
        use super::hud::stock::tooltip_text::{world_short, world_verbose};
        let target = self.target?;
        if !stock {
            // A nebula has no name of its own: its text is the short one.
            let plain = match target {
                TipTarget::Unit(_) => self.plain.clone(),
                TipTarget::Nebula(_) => world_short(&self.parts, look),
            };
            return Some(plain).filter(|t| !t.is_empty());
        }
        let text = if self.rest >= delays.verbose {
            world_verbose(&self.parts, look)
        } else if self.rest >= delays.short {
            world_short(&self.parts, look)
        } else {
            return None;
        };
        Some(text).filter(|t| !t.is_empty())
    }
}

/// What the hovered unit's tooltip is made of: the class's `unitName` (the class label without one),
/// `tooltip` and `verboseTooltip` keys and the unit's craft name (a name a script or the map gave it, else
/// the definition's craft-name pool). Every unit the pointer can rest on is a craft.
fn world_parts(feed: &crate::ui::hud::model::HudFeed, u: &UnitView) -> super::hud::stock::tooltip_text::WorldTipParts {
    use crate::shared::craft_names;
    let def = feed.content.as_deref().and_then(|c| c.unit(u.def));
    let key = |k: &str| def.and_then(|d| d.raw.quoted(k)).map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned);
    super::hud::stock::tooltip_text::WorldTipParts {
        craft: true,
        short_tooltip: feed.content.as_deref().is_some_and(|c| super::hud::stock::tooltip_text::craft_short_takes_tooltip(c.profile())),
        name: feed.given_name(u).map(str::to_owned).or_else(|| def.and_then(|d| craft_names::pool_name(d, feed.view.craft_name(u.id)))),
        class_name: def.map_or_else(String::new, |d| craft_names::unit_name(d).unwrap_or(&d.class.0).to_owned()),
        tooltip: key("tooltip"),
        verbose: key("verboseTooltip"),
    }
}

#[allow(clippy::too_many_arguments)]
fn unit_tip(
    hover: Option<Res<crate::shared::selection::HoveredUnit>>,
    nebula: Option<Res<crate::shared::selection::HoveredNebula>>,
    nebulae: Query<&crate::render::stock::nebula::NebulaPick>,
    feed: Option<Res<crate::ui::hud::model::HudFeed>>,
    time: Option<Res<Time<Real>>>,
    mut tip: ResMut<UnitTip>,
    menu: Option<Res<crate::shared::run::InGameMenu>>,
    window: Option<Res<crate::shared::run::MissionWindow>>,
    saves: Option<Res<super::save_menu::SaveScreen>>,
) {
    // The map pick can stay on the last craft while a menu owns the pointer.
    // Forget that hover (including its verbose delay), not the menu's own tips.
    if !crate::shared::run::menu_closed(menu, window) || saves.is_some_and(|screen| screen.open) {
        if tip.target.is_some() {
            tip.step(None, 0.0);
        }
        return;
    }
    // Apps without the match's hover or feed (the front end) leave it alone.
    let (Some(hover), Some(feed)) = (hover, feed) else { return };
    let next = hover.0.and_then(|id| {
        let u = feed.view.unit(id)?;
        let shown = u.flags.contains(sta_sim::view::UnitFlags::SELECTABLE)
            && !u.flags.contains(sta_sim::view::UnitFlags::DYING)
            && feed.view.visible_to(feed.player).iter().any(|v| v.id == id);
        shown.then(|| (TipTarget::Unit(id), feed.name(u), world_parts(&feed, u)))
    }).or_else(|| {
        let entity = nebula?.0?;
        let n = nebulae.get(entity).ok()?;
        let parts = super::hud::stock::tooltip_text::WorldTipParts {
            craft: false,
            short_tooltip: false,
            name: None,
            class_name: n.class_name.clone(),
            tooltip: n.tooltip.clone(),
            verbose: n.verbose.clone(),
        };
        Some((TipTarget::Nebula(entity), String::new(), parts))
    });
    let dt = time.map_or(0.0, |t| t.delta_secs());
    if next.is_some() || tip.target.is_some() {
        tip.step(next, dt);
    }
}

/// The character a key types, for a letter or digit key.
fn key_char(key: KeyCode) -> Option<char> {
    let name = format!("{key:?}");
    let one = |rest: &str| (rest.chars().count() == 1).then(|| rest.chars().next()).flatten();
    name.strip_prefix("Key").and_then(one).or_else(|| name.strip_prefix("Digit").and_then(one))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw_tip(
    hover: Res<TipHover>,
    tips: Query<&Tooltip>,
    unit: Option<Res<UnitTip>>,
    strings: Option<Res<crate::shared::i18n::Strings>>,
    delays: Option<Res<TipDelays>>,
    profile: Option<Res<crate::shared::ui_profile::UiProfile>>,
    (fonts, hud, mode): (Option<Res<crate::render::sprite_font::SpriteFonts>>, Option<Res<super::hud::HudConfig>>, Option<Res<TooltipMode>>),
    canvas: Option<Res<crate::render::stock_font::StockTextCanvas>>,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    (bindings, map_stop, window, ui_scale): (Option<Res<crate::shared::keys::KeyBindings>>, Option<Res<crate::input::input_map::StopControls>>, Option<Single<&Window, With<PrimaryWindow>>>, Option<Res<UiScale>>),
    (mut marks, mut frame): (ResMut<super::stock_tooltip::TipMarks>, ResMut<TipFrameText>),
    mut boxed: Single<&mut Node, With<TipBox>>,
    mut words: Single<&mut SpriteText, With<TipText>>,
) {
    let hide = |boxed: &mut Node, frame: &mut ResMut<TipFrameText>| {
        boxed.display = Display::None;
        if frame.text.is_some() {
            **frame = TipFrameText::default();
        }
    };
    // No tooltip of any kind over a cutscene (stated by a player): neither an interface element's
    // nor the unit under the pointer. Hover tracking goes on; it shows again when the cutscene ends.
    if crate::shared::run::cutscene_running(cine) {
        hide(&mut boxed, &mut frame);
        return;
    }
    // The help button's off mode: no tooltip at all (the hover clocks run on).
    let mode = super::tooltip_frame::mode_for(profile.as_deref(), mode.map_or_else(TooltipMode::default, |m| *m));
    if mode == TooltipMode::Off {
        hide(&mut boxed, &mut frame);
        return;
    }
    let delays = delays.map_or_else(TipDelays::default, |d| *d);
    let stock = crate::render::sprite_font::stock_tip(profile.as_deref(), fonts.as_deref(), canvas.as_deref());
    // The framed mode, where the frame can be drawn: the short text stays at the pointer and the verbose
    // one goes to the frame. Elsewhere it shows at the pointer, as the pointer mode does (interim).
    let framed = mode == TooltipMode::Framed && stock && hud.as_deref().and_then(|h| h.gui.as_ref()).and_then(super::tooltip_frame::FrameKeys::from_layout).is_some();
    let look = |key: &str| strings.as_ref().map_or_else(|| key.to_owned(), |s| s.tooltip_text(key).to_owned());
    // An interface element under the pointer owns the tooltip; the unit behind it has none.
    let target = hover.target.filter(|target| tips.contains(*target));
    let text_with = |delays: &TipDelays| -> (Option<String>, Vec<usize>) {
        let mut underline = Vec::new();
        let shown = match target {
            Some(e) => tips
                .get(e)
                .ok()
                .and_then(|t| {
                    if !stock {
                        if let Some(super::hud::stock::tooltip_text::StockTip::Build(parts)) = &t.stock {
                            // A free item has no cost line. The plain HUD's generated verbose
                            // fallback can also carry a lock reason when the class has no key.
                            let costs = parts.cost.iter().any(|cost| cost.amount > 0.0);
                            let lock_details = hover.rest >= delays.verbose
                                && parts.verbose.is_none() && t.verbose.is_some();
                            if parts.requirements.is_empty() && (!costs || lock_details) {
                                return t.text_at_with(hover.rest, delays).map(look);
                            }
                        }
                        return t.stock_text_at(hover.rest, delays, &look);
                    }
                    // The stock look: the string table's composition, the hotkey slot filled with the
                    // key the player bound where STA64 knows it, the markers consumed.
                    let bound = t.bound.and_then(|a| {
                        let bindings = bindings.as_deref()?;
                        match map_stop.as_deref().filter(|stop| a == crate::shared::keys::Action::Stop && stop.give_stop(bindings)) {
                            Some(stop) => stop.plain_key(),
                            None if a == crate::shared::keys::Action::Stop => bindings.own_stop_keys().first().copied(),
                            None => bindings.keys(a).first().copied(),
                        }
                    }).and_then(key_char);
                    let (text, marked) = super::hud::stock::tooltip_text::hotkey_text(&t.stock_text_at(hover.rest, delays, &look)?, bound);
                    underline = marked;
                    Some(text)
                })
                .filter(|text| !text.is_empty()),
            None => unit.as_deref().and_then(|u| u.text(stock, delays, &look)),
        };
        (shown, underline)
    };
    let rest = if target.is_some() { hover.rest } else { unit.as_deref().map_or(0.0, |u| u.rest) };
    let verbose = if framed && rest >= delays.verbose { Some(text_with(&delays)) } else { None };
    // A verbose text the stock font cannot draw (a character it lacks) gets no frame: it shows at the
    // pointer, as in the pointer mode (the stock box's own glyph-coverage fallback).
    let px = (window.as_ref().map_or(1.0, |w| w.scale_factor()) * ui_scale.map_or(1.0, |u| u.0)).max(0.1);
    let drawable = |text: &Option<String>| match (text, fonts.as_deref(), canvas.as_deref()) {
        (None, ..) => true,
        (Some(t), Some(f), Some(c)) => super::stock_tooltip::measure_wrapped(f, c, px, t, super::tooltip_frame::FRAME_WRAP_UNITS).is_some(),
        _ => false,
    };
    let framed = framed && verbose.as_ref().is_none_or(|(t, _)| drawable(t));
    let (shown, underline) = if framed {
        let (verbose, verbose_marks) = verbose.unwrap_or_default();
        let want = TipFrameText { text: verbose, marks: verbose_marks };
        if *frame != want {
            *frame = want;
        }
        text_with(&TipDelays { verbose: f32::INFINITY, ..delays })
    } else {
        if frame.text.is_some() {
            *frame = TipFrameText::default();
        }
        text_with(&delays)
    };
    if marks.0 != underline {
        marks.0 = underline;
    }
    let Some(shown) = shown else {
        boxed.display = Display::None;
        return;
    };
    if words.text != shown {
        words.text = shown;
    }
    boxed.display = Display::Flex;
}

/// Use this frame's measured extent, after sprite/TTF text and UI layout have run.
/// Updating only Node here would affect the next layout. Translate the computed box and
/// its complete subtree now, before clipping and render extraction, and retain the desired
/// Node position for the next layout. Glyph geometry and relative transforms stay intact.
fn position_tip(
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    ui_scale: Option<Res<UiScale>>,
    stock: Option<Res<TipStock>>,
    profile: Option<Res<crate::shared::ui_profile::UiProfile>>,
    mut boxed: Query<(Entity, &ComputedNode, &mut Node, &mut UiGlobalTransform), With<TipBox>>,
    children: Query<&Children>,
    mut descendants: Query<&mut UiGlobalTransform, Without<TipBox>>,
) {
    // The stock rule lays its own box out (`stock_tooltip`).
    if stock.is_some_and(|s| s.0) {
        return;
    }
    let Some(w) = window else { return };
    let Some(pointer) = w.cursor_position() else { return };
    let Ok((entity, measured, mut node, mut transform)) = boxed.single_mut() else { return };
    if node.display == Display::None { return; }

    let k = ui_scale.map_or(1.0, |s| s.0).max(1e-3);
    let logical_per_physical = measured.inverse_scale_factor() * k;
    if !logical_per_physical.is_finite() || logical_per_physical <= 0.0 { return; }
    let (size, window) = (tip_size(measured, k), Vec2::new(w.width(), w.height()));
    let at = if profile.as_deref() == Some(&crate::shared::ui_profile::UiProfile::Armada1) { place_armada1_tip(pointer, size, window) } else { place_tip(pointer, size, window, k) };
    let (left, top) = (Val::Px(at.x / k), Val::Px(at.y / k));
    if node.left != left || node.top != top || node.right != Val::Auto {
        node.left = left;
        node.top = top;
        node.right = Val::Auto;
    }
    // The tooltip root has no authored rotation or scale. UI layout stores physical
    // size and a centre translation; keep its top-left on physical pixels as layout does.
    let current = transform.translation - measured.size() * 0.5;
    let delta = (at / logical_per_physical).round() - current;
    if delta == Vec2::ZERO { return; }
    let shift = |global: &mut UiGlobalTransform| {
        let mut affine = global.affine();
        affine.translation += delta;
        *global = affine.into();
    };
    shift(&mut transform);
    for child in children.iter_descendants(entity) {
        if let Ok(mut global) = descendants.get_mut(child) {
            shift(&mut global);
        }
    }
}

/// The box's size in logical window pixels. `ComputedNode::size` is physical; its `inverse_scale_factor` is
/// 1 / (window scale factor x `UiScale`) (bevy_ui 0.20 `update_ui_context_system` and `ui_layout_system`), so
/// physical x inverse is in UI units, and `UiScale` (`k`) takes it to window pixels.
pub(crate) fn tip_size(node: &ComputedNode, k: f32) -> Vec2 {
    node.size() * node.inverse_scale_factor() * k
}

/// The same for Armada I, by its rule (read from the executable, static), in units of its base screen of 480 lines: the
/// box starts at the pointer's column, 26 units below the pointer, so that the cursor never covers it; above the pointer
/// where there is no such room; shifted left at the right edge. The box itself is STA64's.
pub(crate) fn place_armada1_tip(cursor: Vec2, size: Vec2, window: Vec2) -> Vec2 {
    let unit = window.y / 480.0;
    let y = if cursor.y + size.y + 28.0 * unit < window.y { cursor.y + 26.0 * unit } else { cursor.y - size.y - 2.0 * unit };
    Vec2::new(cursor.x.min(window.x - size.x - unit).max(0.0), y.max(0.0))
}

/// Where the tooltip's top-left corner goes, in logical window pixels. STA64's rule (quality of life;
/// no sheet of any install states a tooltip placement): below and right of the pointer, `k` being the
/// UI scale that the offsets (UI units) are multiplied by; shifted inside the window when it would cross an
/// edge; flipped above or left of the pointer when it would run off the bottom or right edge, and when
/// the shift alone would leave it over the pointer. Only the position changes, never the box.
pub(crate) fn place_tip(cursor: Vec2, size: Vec2, window: Vec2, k: f32) -> Vec2 {
    let (dx, dy, gap) = (16.0 * k, 20.0 * k, 8.0 * k);
    let mut at = cursor + Vec2::new(dx, dy);
    if at.x + size.x > window.x {
        at.x = cursor.x - gap - size.x;
    }
    if at.y + size.y > window.y {
        at.y = cursor.y - gap - size.y;
    }
    let inside = |at: Vec2| Vec2::new(at.x.clamp(0.0, (window.x - size.x).max(0.0)), at.y.clamp(0.0, (window.y - size.y).max(0.0)));
    let covers = |at: Vec2| cursor.x >= at.x && cursor.x <= at.x + size.x && cursor.y >= at.y && cursor.y <= at.y + size.y;
    let shifted = inside(at);
    if !covers(shifted) {
        return shifted;
    }
    // The window leaves no room on the flipped side: try the other sides of the pointer.
    [
        Vec2::new(cursor.x + dx, cursor.y - gap - size.y),
        Vec2::new(cursor.x - gap - size.x, cursor.y + dy),
        Vec2::new(cursor.x - gap - size.x, cursor.y - gap - size.y),
        Vec2::new(cursor.x + dx, cursor.y + dy),
    ]
    .into_iter()
    .map(inside)
    .find(|c| !covers(*c))
    .unwrap_or(shifted)
}

pub struct NoticePlugin;

impl Plugin for NoticePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Theme>()
            .add_message::<SimMsg>()
            .add_message::<crate::sim_link::OrderIssued>()
            .add_message::<Notice>()
            .add_message::<EventShown>()
            .add_message::<ChatMsg>()
            .init_resource::<Notices>()
            .init_resource::<StrandedSeats>()
            .init_resource::<ChatLog>()
            .init_resource::<feed::Feed>()
            .init_resource::<TipHover>()
            .init_resource::<UnitTip>()
            .init_resource::<TipDelays>()
            .init_resource::<TipStock>()
            .init_resource::<super::stock_tooltip::TipMarks>()
            .init_resource::<super::stock_tooltip::TipDelayCache>()
            .init_resource::<TooltipMode>()
            .init_resource::<TipFrameText>()
            .add_observer(on_over)
            .add_observer(on_out)
            .add_systems(Startup, (spawn_roots, feed::spawn_root, super::tooltip_frame::spawn_root))
            .add_systems(OnEnter(crate::app::AppState::Loading), feed::clear)
            .add_systems(Update, (feed::load, feed::advance, feed::collect, feed::draw).chain().in_set(GameSet::Ui).after(collect))
            .add_systems(Update, ((stranded_notices.after(crate::ui::presentation::consume), events_to_notices, ownership_notices, engines_offline_hint, event_texts, collect).chain().in_set(crate::app::UiStep::Notices), age, retheme, tip_cfg_colours, load_tip_delays, unit_tip, (raise_outside_a_match, draw_notices, draw_chat, draw_tip), stock_tip_box, super::tooltip_frame::draw_frame).chain().in_set(GameSet::Ui).after(ProfileSync))
            .add_systems(PostUpdate, position_tip.after(bevy::ui::UiSystems::Layout).before(bevy::ui::UiSystems::PostLayout));
    }
}

#[cfg(test)]
mod tooltip_layout_tests;
#[cfg(test)]
mod stock_tooltip_tests;
#[cfg(test)]
mod engines_hint_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::configure_sets;
    use crate::sim_link::SimLinkPlugin;
    use bevy::time::TimeUpdateStrategy;
    use sta_sim::command::LocalRouter;
    use sta_sim::fake::ScriptedSource;
    use std::time::Duration;

    const TIMELINE: &str = "{ units: [
        { id: 1, owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
        { id: 2, owner: 1, hull: 100, until: 3, rails: [{ at: 0, pos: { x: 9, y: 0, z: 0 } }] },
        { id: 3, owner: 2, hull: 100, until: 6, rails: [{ at: 0, pos: { x: 90, y: 0, z: 0 } }] },
    ] }";

    fn rig() -> App {
        let db = sta_content::ContentDb::builder().build().unwrap();
        let source = ScriptedSource::from_json5(TIMELINE, &db).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 30.0)))
            .add_plugins(SimLinkPlugin)
            .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(1)));
        configure_sets(&mut app);
        app.add_plugins(NoticePlugin);
        app
    }

    /// A hovered unit whose plain tooltip line is `name`.
    fn unit_tip_named(name: &str) -> UnitTip {
        UnitTip { target: Some(sta_sim::EntityId(1).into()), plain: name.to_owned(), ..default() }
    }

    fn texts(app: &mut App) -> Vec<String> {
        app.world_mut().query::<&SpriteText>().iter(app.world()).map(|t| t.text.clone()).collect()
    }

    #[test]
    fn no_notice_is_raised_during_a_cineractive() {
        let mut app = rig();
        app.init_resource::<crate::shared::run::CineractiveState>();
        app.world_mut().resource_mut::<crate::shared::run::CineractiveState>().on = true;
        for _ in 0..10 {
            app.update();
        }
        let shown: Vec<_> = texts(&mut app).into_iter().filter(|t| !t.is_empty()).collect();
        assert!(shown.is_empty(), "{shown:?}");
        assert!(app.world().resource::<ChatLog>().lines.is_empty());
    }

    #[test]
    fn a_unit_that_changes_hands_shows_as_lost_or_captured() {
        /// Units 1 (the player's) and 3 change hands at tick 3, and unit 5 (the player's) goes to nobody.
        struct Swapped(ScriptedSource);
        impl sta_sim::WorldSource for Swapped {
            sta_sim::stateless_source!();
            fn step(&mut self, commands: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
                let mut out = self.0.step(commands);
                out.view = self.view();
                out
            }
            fn view(&self) -> std::sync::Arc<sta_sim::WorldView> {
                let mut view = self.0.view();
                if view.tick >= 3 {
                    for u in &mut std::sync::Arc::make_mut(&mut view).units {
                        u.owner = if u.id.0 == 5 { PlayerId::SCRIPT } else { PlayerId(3 - u.owner.0) };
                    }
                }
                view
            }
        }
        let timeline = "{ units: [
            { id: 1, owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
            { id: 3, owner: 2, hull: 100, rails: [{ at: 0, pos: { x: 90, y: 0, z: 0 } }] },
            { id: 5, owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 180, y: 0, z: 0 } }] },
        ] }";
        let link = || {
            let source = ScriptedSource::from_json5(timeline, &sta_content::ContentDb::builder().build().unwrap()).unwrap();
            SimLink::new(Box::new(Swapped(source)), Box::new(LocalRouter::new()), PlayerId(1))
        };
        let mut app = rig();
        app.insert_resource(link());
        for _ in 0..10 {
            app.update();
        }
        let lines: Vec<_> = app.world().resource::<ChatLog>().lines.iter().map(|line| line.text.clone()).collect();
        assert_eq!(lines, ["Unit lost to another player", "Unit captured"], "once each");
        // The next game starts with the owners of old.
        app.insert_resource(link());
        app.update();
        assert_eq!(app.world().resource::<ChatLog>().lines.len(), 2, "the units of another game");
    }

    #[test]
    fn an_events_text_shows_as_a_notice() {
        use crate::sim_link::EventShow;
        let mut app = rig();
        for text in [Some("A made up warning"), None] {
            let show = EventShow { text: text.map(str::to_owned), marker: None };
            app.world_mut().write_message(EventShown { at: None, show });
        }
        app.update();
        let lines: Vec<_> = app.world().resource::<ChatLog>().lines.iter().map(|line| line.text.clone()).collect();
        assert_eq!(lines, ["A made up warning"]);
    }

    #[test]
    fn destroyed_shows_a_notice() {
        let mut app = rig();
        // 30 Hz frames make a tick each; the units go at ticks 3 and 6.
        for _ in 0..10 {
            app.update();
        }
        let shown = texts(&mut app);
        assert!(shown.contains(&"Unit destroyed".to_string()), "{shown:?}");
        assert!(shown.contains(&"Enemy Unit destroyed".to_string()), "{shown:?}");
        let log = app.world().resource::<ChatLog>();
        assert_eq!(log.lines.len(), 2);
        assert!(log.lines.iter().all(|l| l.from.is_none()));
        assert_eq!(app.world().resource::<Notices>().active[0].severity, Severity::Bad);
    }

    #[test]
    fn name_of_prefers_the_unit_name_caption_over_the_odf_name() {
        let unit = |odf: &str, text: &str| {
            let mut def = sta_content::UnitDef::new(odf, "cruiser");
            def.raw = std::sync::Arc::new(sta_odf::resolve("unit", &mut |_| Some(text.to_owned())).unwrap());
            def
        };
        let db = sta_content::ContentDb::builder()
            .unit(unit("fx_captioned", "[GameObjectClass]\nunitName = \"Test Cruiser\"\n"))
            .unit(unit("fx_plain", "[GameObjectClass]\nclassLabel = \"cruiser\"\n"))
            .build()
            .unwrap();
        let view = |odf: &str| UnitView {
            id: sta_sim::EntityId(1),
            def: db.key(odf).unwrap(),
            owner: PlayerId(0),
            pos: sta_sim::Vec3::ZERO,
            heading: (sta_sim::Fixed::ZERO, sta_sim::Fixed::ONE),
            speed: sta_sim::Fixed::ZERO,
            hull: [sta_sim::Fixed::ONE; 2],
            shields: [[sta_sim::Fixed::ZERO; 2]; 4],
            crew: None,
            energy: None,
            autonomy: None,
            flags: sta_sim::view::UnitFlags::default(),
            progress: None,
        };
        let res = ContentRes(std::sync::Arc::new(db.clone()));
        let mut world = sta_sim::WorldView::default();
        let texts = sta_content::strings::StringTable::parse("\"Test Cruiser\", \"Testkreuzer\"");
        let none = Default::default();
        assert_eq!(name_of(Some(&res), &world, None, &none, &view("fx_captioned")), "Test Cruiser");
        assert_eq!(name_of(Some(&res), &world, None, &texts, &view("fx_captioned")), "Testkreuzer");
        assert_eq!(name_of(Some(&res), &world, None, &none, &view("fx_plain")), "fx_plain");
        // The map's name for this very ship, and before that the one a script gave it.
        let mut given = crate::shared::instance_names::InstanceNames::default();
        given.set_overrides(sta_sim::EntityId(1), Some("Endeavour"), None, None);
        assert_eq!(name_of(Some(&res), &world, Some(&given), &texts, &view("fx_captioned")), "Endeavour");
        world.attrs.names = vec![(sta_sim::EntityId(1), "Intrepid".into())];
        assert_eq!(name_of(Some(&res), &world, Some(&given), &texts, &view("fx_captioned")), "Intrepid");
    }

    /// The lines the log holds after `event` was seen in a match, or in a mission.
    fn told(event: SimEvent, mission: bool) -> Vec<String> {
        let mut app = rig();
        if mission {
            app.insert_resource(crate::shared::mission_run::MissionRun {
                campaign: "c".into(), mission: 0, began: true, outcome: None, close_at: None, leaving: false, errors_seen: 0, blocked: None,
            });
        }
        app.world_mut().write_message(SimMsg(event));
        app.update();
        app.world().resource::<ChatLog>().lines.iter().map(|line| line.text.clone()).collect()
    }

    #[test]
    fn a_missions_side_falls_without_a_notice() {
        let out = SimEvent::PlayerEliminated { player: PlayerId(2) };
        assert_eq!(told(out.clone(), false), ["Player 2 eliminated"]);
        assert!(told(out, true).is_empty());
    }

    /// The player hears of an own ship that cannot get to its goal, not of another's; several are one notice.
    #[test]
    fn a_ship_that_cannot_reach_its_goal_is_reported_to_its_owner() {
        let blocked = |id| SimEvent::OrderFellShort { id: sta_sim::EntityId(id) };
        assert_eq!(told(blocked(1), false), ["Unit cannot reach its goal"]);
        assert!(told(blocked(3), false).is_empty());
        let mut app = rig();
        for id in [1, 2, 3] {
            app.world_mut().write_message(SimMsg(blocked(id)));
        }
        app.update();
        let lines: Vec<_> = app.world().resource::<ChatLog>().lines.iter().map(|line| line.text.clone()).collect();
        assert_eq!(lines, ["2 ships cannot reach their goal"]);
        assert!(no_way_notice(&[]).is_none());
    }

    /// A world of three seats with a ship each, as units 1 to 3.
    fn three_seats(db: &sta_content::ContentDb) -> sta_sim::WorldView {
        let mut world = sta_sim::WorldView::default();
        for seat in 1..=3u8 {
            let mut u = sta_sim::world::Entity::new(
                sta_sim::world::EntityKind::Craft,
                db.key("ship").unwrap(),
                PlayerId(seat),
                sta_sim::Vec3::ZERO,
                (sta_sim::Fixed::ZERO, sta_sim::Fixed::ONE),
                sta_content::MoveStats::default(),
            )
            .view();
            u.id = sta_sim::EntityId(seat.into());
            world.units.push(u);
            world.players.push(sta_sim::view::PlayerView {
                id: PlayerId(seat), team: sta_sim::TeamId(seat), resources: Vec::new(), officers: [sta_sim::Fixed::ZERO; 2],
                eliminated: false, relations: Vec::new(), crew: None,
            });
        }
        world
    }

    #[test]
    fn a_seat_with_derelicts_alone_is_out_until_a_ship_is_crewed_again() {
        let db = sta_content::ContentDb::builder().unit(sta_content::UnitDef::new("ship", "craft")).build().unwrap();
        let seats = |list: &[u8]| list.iter().map(|&p| PlayerId(p)).collect::<Vec<_>>();
        let mut world = three_seats(&db);
        assert_eq!(stranded_seats(&db, &world), (seats(&[]), seats(&[1, 2, 3])));
        world.target_tests.derelicts = vec![sta_sim::EntityId(2)];
        assert_eq!(stranded_seats(&db, &world), (seats(&[2]), seats(&[1, 3])));
        // The ship another player only holds for a while counts for the one it was taken from.
        world.units[0].owner = PlayerId(2);
        world.real_owners = vec![(sta_sim::EntityId(1), PlayerId(1))];
        assert_eq!(stranded_seats(&db, &world), (seats(&[2]), seats(&[1, 3])));
        world.players[1].eliminated = true;
        assert_eq!(stranded_seats(&db, &world), (seats(&[]), seats(&[1, 3])));
    }

    /// Serves a world the test changes between ticks.
    struct Shared(std::sync::Arc<std::sync::Mutex<sta_sim::WorldView>>);

    impl sta_sim::WorldSource for Shared {
        sta_sim::stateless_source!();
        fn step(&mut self, _: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
            let mut world = self.0.lock().unwrap();
            world.tick += 1;
            sta_sim::TickOutput { view: std::sync::Arc::new(world.clone()), events: Vec::new() }
        }

        fn view(&self) -> std::sync::Arc<sta_sim::WorldView> {
            std::sync::Arc::new(self.0.lock().unwrap().clone())
        }
    }

    #[test]
    fn the_armada_two_family_tells_who_is_stranded_and_takes_it_back() {
        for profile in sta_content::Profile::ALL {
            let db = sta_content::ContentDb::builder().profile(profile).unit(sta_content::UnitDef::new("ship", "craft")).build().unwrap();
            let world = std::sync::Arc::new(std::sync::Mutex::new(three_seats(&db)));
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 30.0)))
                .add_plugins(SimLinkPlugin)
                .insert_resource(ContentRes(std::sync::Arc::new(db)))
                .insert_resource(SimLink::new(Box::new(Shared(world.clone())), Box::new(LocalRouter::new()), PlayerId(1)));
            configure_sets(&mut app);
            app.add_plugins(NoticePlugin);
            let mut lines = |derelicts: &[u32]| -> Vec<String> {
                world.lock().unwrap().target_tests.derelicts = derelicts.iter().map(|&id| sta_sim::EntityId(id)).collect();
                for _ in 0..5 {
                    app.update();
                }
                app.world_mut().resource_mut::<ChatLog>().lines.drain(..).map(|line| line.text).collect()
            };
            let family = profile.is_armada2();
            let when = |line: &str| if family { vec![line.to_owned()] } else { Vec::new() };
            assert!(lines(&[]).is_empty(), "{profile:?}");
            assert_eq!(lines(&[2]), when("Player 2 eliminated"), "{profile:?}");
            assert_eq!(lines(&[]), when("Player 2 is back in the match"), "{profile:?}");
            // A match about flags has its own rule for who is out.
            world.lock().unwrap().match_flags = vec![(PlayerId(1), sta_sim::EntityId(1))];
            assert!(lines(&[2]).is_empty(), "{profile:?}");
            assert!(lines(&[]).is_empty(), "{profile:?}");
            world.lock().unwrap().match_flags.clear();
            assert!(lines(&[]).is_empty(), "{profile:?}");
            assert_eq!(lines(&[1]), when("You have been eliminated"), "{profile:?}");
            // Nobody is in play any more: nothing is said or taken back.
            assert!(lines(&[1, 2, 3]).is_empty(), "{profile:?}");
        }
    }

    #[test]
    fn notice_for_covers_events() {
        let me = PlayerId(1);
        let mine = |_| Some((me, "Cruiser".to_string()));
        let theirs = |_| Some((PlayerId(2), "Cruiser".to_string()));
        let id = sta_sim::EntityId(5);
        let n = notice_for(&SimEvent::Destroyed { id, by: None, cause: sta_sim::Removal::Exploded }, me, mine).unwrap();
        assert_eq!((n.severity, n.text.as_str()), (Severity::Bad, "Cruiser destroyed"));
        let n = notice_for(&SimEvent::Destroyed { id, by: None, cause: sta_sim::Removal::Exploded }, me, theirs).unwrap();
        assert_eq!(n.text, "Enemy Cruiser destroyed");
        assert!(notice_for(&SimEvent::ShieldsDown { id, facing: 0 }, me, theirs).is_none());
        assert_eq!(notice_for(&SimEvent::ShieldsDown { id, facing: 0 }, me, mine).unwrap().severity, Severity::Warn);
        assert!(notice_for(&SimEvent::Spawned { id }, me, mine).is_none());
    }

    #[test]
    fn no_part_of_a_notice_takes_a_click_from_what_lies_under_it() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<Theme>().init_resource::<Notices>()
            .add_systems(Startup, spawn_roots).add_systems(Update, draw_notices);
        app.world_mut().resource_mut::<Notices>().push(&Notice::new(Severity::Bad, "Progress could not be saved"));
        app.update();
        let root = app.world_mut().query_filtered::<Entity, With<NoticeRoot>>().single(app.world()).unwrap();
        let (mut open, mut seen) = (vec![root], 0);
        while let Some(e) = open.pop() {
            seen += 1;
            assert_eq!(app.world().get::<Pickable>(e), Some(&Pickable::IGNORE), "part {seen}");
            open.extend(app.world().get::<Children>(e).into_iter().flatten().copied());
        }
        assert!(seen >= 3, "the root, the line's box and its text");
    }

    #[test]
    fn notices_stand_over_the_front_end_and_the_log_and_keep_their_place_in_a_match() {
        use crate::app::AppState;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin)).insert_state(AppState::FrontEnd)
            .add_systems(Startup, spawn_roots).init_resource::<Theme>().add_systems(Update, raise_outside_a_match);
        for (state, over) in [(AppState::FrontEnd, true), (AppState::InGame, false), (AppState::FrontEnd, true)] {
            app.world_mut().resource_mut::<NextState<AppState>>().set(state);
            app.update();
            let z = app.world_mut().query_filtered::<&GlobalZIndex, With<NoticeRoot>>().single(app.world()).unwrap().0;
            assert_eq!(z > crate::ui::admirals_log::LOG_Z, over, "{state:?}: {z}");
        }
    }

    #[test]
    fn notices_expire_repeat_and_cap() {
        let mut n = Notices::default();
        let a = Notice::new(Severity::Info, "a");
        n.push(&a);
        n.push(&a);
        assert_eq!(n.active.len(), 1);
        assert_eq!(n.active[0].shown(), "a x2");
        n.age(NOTICE_SECS - NOTICE_FADE / 2.0);
        assert!((n.active[0].alpha() - 0.5).abs() < 1e-4);
        n.push(&a);
        assert_eq!(n.active[0].age, 0.0);
        for i in 0..6 {
            n.push(&Notice::new(Severity::Info, format!("n{i}")));
        }
        assert_eq!(n.active.len(), NOTICE_MAX);
        assert_eq!(n.active[0].text, "n2");
        n.age(NOTICE_SECS);
        assert!(n.active.is_empty());
    }

    #[test]
    fn chat_lines_leave_the_screen_but_stay_in_the_log() {
        let mut app = rig();
        app.world_mut().write_message(ChatMsg { seat: PlayerId(2), from: "Ada".into(), text: "hello".into() });
        app.update();
        assert_eq!(app.world().resource::<ChatLog>().recent().count(), 1);
        // Chat is the default role of the stock font rule (read from the executable, static).
        // The box's own lines: the match's feed holds the same words, and only one of the two is ever visible.
        let lines: Vec<Entity> = app.world_mut().query_filtered::<&Children, With<ChatRoot>>().single(app.world()).unwrap().iter().collect();
        let shown: Vec<_> = lines.iter().map(|e| (app.world().get::<SpriteText>(*e).unwrap().text.clone(), app.world().get::<StockRoleMark>(*e).unwrap().role)).collect();
        assert_eq!(shown, [("Ada: hello".to_owned(), Some(StockRole::Default))]);
        for l in &mut app.world_mut().resource_mut::<ChatLog>().lines {
            l.age = CHAT_SECS;
        }
        assert_eq!(app.world().resource::<ChatLog>().recent().count(), 0);
        assert_eq!(app.world().resource::<ChatLog>().lines.len(), 1);
    }

    #[test]
    fn tooltip_waits_then_gets_verbose() {
        let t = Tooltip::new("Hull").verbose("Hull integrity at 100%");
        assert_eq!(t.text_at(0.1), None);
        assert_eq!(t.text_at(TIP_SHORT_SECS), Some("Hull"));
        assert_eq!(t.text_at(TIP_VERBOSE_SECS), Some("Hull integrity at 100%"));
        assert_eq!(Tooltip::new("Hull").text_at(5.0), Some("Hull"));
    }

    fn rect(at: Vec2, size: Vec2) -> Rect {
        Rect::from_corners(at, at + size)
    }

    /// Authored sizes only: a box of 20 text units wide and a few lines tall, at the three window
    /// aspects, with the pointer at every edge and corner, centre and a spot far from the edges.
    /// The placement does not depend on the HUD fit (centred or stretched): it sees window pixels only.
    #[test]
    fn tooltip_stays_inside_the_window_and_off_the_pointer() {
        for (w, h) in [(1440.0_f32, 1080.0_f32), (1920.0, 1080.0), (2520.0, 1080.0), (3440.0, 1440.0)] {
            let k = h / 1080.0;
            let window = Vec2::new(w, h);
            for size in [Vec2::new(300.0, 40.0), Vec2::new(300.0, 160.0)].map(|s| s * k) {
                let xs = [0.0, 1.0, w * 0.5, w - 1.0, w];
                let ys = [0.0, 1.0, h * 0.5, h - 1.0, h];
                for x in xs {
                    for y in ys {
                        let cursor = Vec2::new(x, y);
                        let at = place_tip(cursor, size, window, k);
                        let r = rect(at, size);
                        let why = format!("{w}x{h} cursor {cursor:?} size {size:?} at {at:?}");
                        assert!(r.min.x >= 0.0 && r.min.y >= 0.0 && r.max.x <= w && r.max.y <= h, "outside: {why}");
                        assert!(!(r.min.x < cursor.x && cursor.x < r.max.x && r.min.y < cursor.y && cursor.y < r.max.y), "covers the pointer: {why}");
                    }
                }
            }
        }
    }

    /// The measuring path: a node laid out by bevy_ui carries its physical size and
    /// `inverse_scale_factor = 1 / (window scale x UiScale)`; its extent in window pixels must come out as
    /// UI units x UiScale, and the placed box must lie inside the window.
    #[test]
    fn measured_box_lies_inside_the_window_at_any_scale() {
        for ws in [1.0_f32, 2.0] {
            for k in [1.0_f32, 1.333, 2.0] {
                let ui_units = Vec2::new(300.0, 120.0);
                let node = ComputedNode { size: ui_units * ws * k, inverse_scale_factor: 1.0 / (ws * k), ..default() };
                let size = tip_size(&node, k);
                assert!((size - ui_units * k).abs().max_element() < 1e-3, "ws {ws} k {k}: {size:?}");
                let window = Vec2::new(2520.0, 1080.0) * k;
                for cursor in [window - Vec2::splat(2.0), Vec2::new(window.x - 2.0, window.y * 0.5), Vec2::new(window.x * 0.5, window.y - 2.0), Vec2::new(10.0, window.y - 2.0)] {
                    let at = place_tip(cursor, size, window, k);
                    assert!(at.x >= 0.0 && at.y >= 0.0 && at.x + size.x <= window.x + 1e-3 && at.y + size.y <= window.y + 1e-3, "ws {ws} k {k} cursor {cursor:?}: {at:?}");
                    assert!(!(at.x < cursor.x && cursor.x < at.x + size.x && at.y < cursor.y && cursor.y < at.y + size.y), "covers pointer");
                }
            }
        }
    }

    #[test]
    fn tooltip_far_from_the_edges_sits_below_right_of_the_pointer() {
        // The unchanged case, the stock Armada II one: window 1440x1080 (4:3, UI scale 1).
        let at = place_tip(Vec2::new(400.0, 300.0), Vec2::new(300.0, 60.0), Vec2::new(1440.0, 1080.0), 1.0);
        assert_eq!(at, Vec2::new(416.0, 320.0));
    }

    #[test]
    fn armada_ones_tooltip_starts_under_the_cursor() {
        let (size, window) = (Vec2::new(300.0, 60.0), Vec2::new(1280.0, 960.0));
        for (cursor, want) in [((400.0, 300.0), (400.0, 352.0)), ((400.0, 900.0), (400.0, 836.0)), ((1200.0, 300.0), (978.0, 352.0))] {
            assert_eq!(place_armada1_tip(cursor.into(), size, window), want.into(), "{cursor:?}");
        }
    }

    #[test]
    fn tooltip_opens_upward_near_the_bottom_and_leftward_near_the_right_edge() {
        let window = Vec2::new(2520.0, 1080.0);
        let size = Vec2::new(300.0, 100.0);
        let up = place_tip(Vec2::new(500.0, 1060.0), size, window, 1.0);
        assert!(up.y + size.y <= 1060.0 && up.x == 516.0, "{up:?}");
        let left = place_tip(Vec2::new(2500.0, 500.0), size, window, 1.0);
        assert!(left.x + size.x <= 2500.0 && left.y == 520.0, "{left:?}");
    }

    #[test]
    fn tooltip_box_lands_beside_the_pointer_at_any_ui_scale() {
        use bevy::window::PrimaryWindow;
        for scale in [1.0_f32, 1.5] {
            let mut app = rig();
            app.insert_resource(UiScale(scale));
            let mut window = Window::default();
            window.resolution.set(2520.0, 1080.0);
            window.set_cursor_position(Some(Vec2::new(800.0, 400.0)));
            app.world_mut().spawn((window, PrimaryWindow));
            app.update();
            let e = app.world_mut().spawn(Tooltip::new("Metal")).id();
            *app.world_mut().resource_mut::<TipHover>() = TipHover { target: Some(e), rest: 5.0 };
            app.update();
            let node = app.world_mut().query_filtered::<&Node, With<TipBox>>().single(app.world()).unwrap().clone();
            let (Val::Px(left), Val::Px(top)) = (node.left, node.top) else { panic!("{node:?}") };
            // The node is laid out at left * scale window pixels: that is the pointer plus the offset.
            assert!((left * scale - (800.0 + 16.0 * scale)).abs() < 0.01, "scale {scale}: left {left}");
            assert!((top * scale - (400.0 + 20.0 * scale)).abs() < 0.01, "scale {scale}: top {top}");
        }
    }

    #[test]
    fn menus_clear_the_world_tip_but_can_show_their_own_tooltips() {
        use crate::ui::save_menu::SaveScreen;
        use crate::shared::run::InGameMenu;

        let mut app = rig();
        let display = |app: &mut App| {
            app.world_mut().query_filtered::<&Node, With<TipBox>>().single(app.world()).unwrap().display
        };
        for open_menu in [true, false] {
            app.insert_resource(InGameMenu { open: open_menu, ..default() });
            app.insert_resource(SaveScreen { open: !open_menu, ..default() });
            app.insert_resource(UnitTip { rest: 8.0, ..unit_tip_named("Test craft") });
            app.update();
            assert_eq!(display(&mut app), Display::None);
            assert_eq!(*app.world().resource::<UnitTip>(), UnitTip::default());
        }

        let button = app.world_mut().spawn(Tooltip::new("Test button")).id();
        app.insert_resource(TipHover { target: Some(button), rest: 5.0 });
        app.update();
        assert_eq!(display(&mut app), Display::Flex);
        app.insert_resource(TipHover::default());
        app.world_mut().resource_mut::<SaveScreen>().open = false;
        app.insert_resource(unit_tip_named("Returned to map"));
        app.update();
        assert_eq!(display(&mut app), Display::Flex);
    }

    #[test]
    fn the_unit_under_the_pointer_gets_the_tooltip_box_when_no_button_has_one() {
        let mut app = rig();
        app.update();
        let shown = |app: &mut App| {
            let d = app.world_mut().query_filtered::<&Node, With<TipBox>>().single(app.world()).unwrap().display;
            let t = app.world_mut().query_filtered::<&SpriteText, With<TipText>>().single(app.world()).unwrap().text.clone();
            (d, t)
        };
        app.world_mut().insert_resource(unit_tip_named("USS Test"));
        app.update();
        assert_eq!(shown(&mut app), (Display::Flex, "USS Test".to_owned()));
        // A button's tooltip wins over the unit's.
        let e = app.world_mut().spawn(Tooltip::new("Metal")).id();
        *app.world_mut().resource_mut::<TipHover>() = TipHover { target: Some(e), rest: 5.0 };
        app.update();
        assert_eq!(shown(&mut app).1, "Metal");
        *app.world_mut().resource_mut::<TipHover>() = TipHover::default();
        *app.world_mut().resource_mut::<UnitTip>() = UnitTip::default();
        app.update();
        assert_eq!(shown(&mut app).0, Display::None);
    }

    /// No tooltip while a cutscene runs, neither a HUD element's nor a hovered unit's; both return after it.
    #[test]
    fn no_tooltip_is_shown_during_a_cutscene() {
        let mut app = rig();
        app.init_resource::<crate::shared::run::CineractiveState>();
        app.update();
        let display = |app: &mut App| app.world_mut().query_filtered::<&Node, With<TipBox>>().single(app.world()).unwrap().display;
        let e = app.world_mut().spawn(Tooltip::new("Metal")).id();
        *app.world_mut().resource_mut::<TipHover>() = TipHover { target: Some(e), rest: 5.0 };
        app.world_mut().insert_resource(unit_tip_named("USS Test"));
        app.update();
        assert_eq!(display(&mut app), Display::Flex, "shown without a cutscene");
        app.world_mut().resource_mut::<crate::shared::run::CineractiveState>().on = true;
        for _ in 0..3 {
            app.update();
            assert_eq!(display(&mut app), Display::None, "the HUD element's tooltip");
        }
        *app.world_mut().resource_mut::<TipHover>() = TipHover::default();
        app.update();
        assert_eq!(display(&mut app), Display::None, "the hovered unit's tooltip");
        app.world_mut().resource_mut::<crate::shared::run::CineractiveState>().on = false;
        app.update();
        assert_eq!(display(&mut app), Display::Flex, "the unit's tooltip returns");
        *app.world_mut().resource_mut::<TipHover>() = TipHover { target: Some(e), rest: 5.0 };
        app.world_mut().resource_mut::<crate::shared::run::CineractiveState>().on = true;
        app.update();
        assert_eq!(display(&mut app), Display::None);
        app.world_mut().resource_mut::<crate::shared::run::CineractiveState>().on = false;
        app.update();
        let words = app.world_mut().query_filtered::<&SpriteText, With<TipText>>().single(app.world()).unwrap().text.clone();
        assert_eq!(words, "Metal", "the element's tooltip returns");
    }

    #[test]
    fn tooltip_box_follows_hover() {
        let mut app = rig();
        app.update();
        let e = app.world_mut().spawn(Tooltip::new("Metal")).id();
        *app.world_mut().resource_mut::<TipHover>() = TipHover { target: Some(e), rest: 0.0 };
        let display = |app: &mut App| app.world_mut().query_filtered::<&Node, With<TipBox>>().single(app.world()).unwrap().display;
        app.update();
        assert_eq!(display(&mut app), Display::None);
        for _ in 0..12 {
            app.update();
        }
        assert_eq!(display(&mut app), Display::Flex);
        let words = app.world_mut().query_filtered::<&SpriteText, With<TipText>>().single(app.world()).unwrap().text.clone();
        assert_eq!(words, "Metal");
    }

    #[test]
    fn tooltip_draw_resolves_short_verbose_and_reload_without_rebuilding_node() {
        use crate::shared::i18n::Strings;
        let mut app = rig();
        app.update();
        let e = app.world_mut().spawn(Tooltip::new(crate::shared::i18n::tooltip_key("Source tip")).verbose("GUI_DETAILS")).id();
        app.insert_resource(Strings::from_pairs("english", &[("Source tip", "Short tip"), ("GUI_DETAILS", "Detailed tip")]));
        let words = |app: &mut App| app.world_mut().query_filtered::<&SpriteText, With<TipText>>().single(app.world()).unwrap().text.clone();
        *app.world_mut().resource_mut::<TipHover>() = TipHover { target: Some(e), rest: TIP_SHORT_SECS };
        app.update();
        assert_eq!(words(&mut app), "Short tip");
        app.insert_resource(Strings::from_pairs("german", &[("Source tip", "Kurzer Hinweis"), ("GUI_DETAILS", "Detailed tip")]));
        app.update();
        assert_eq!(words(&mut app), "Kurzer Hinweis");
        app.world_mut().resource_mut::<TipHover>().rest = TIP_VERBOSE_SECS;
        app.update();
        assert_eq!(words(&mut app), "Detailed tip");
        app.insert_resource(Strings::from_pairs("german", &[("GUI_DETAILS", "Neue Details")]));
        app.update();
        assert_eq!(words(&mut app), "Neue Details");
        app.insert_resource(Strings::default());
        app.update();
        assert_eq!(words(&mut app), "GUI_DETAILS");
        app.insert_resource(Strings::from_pairs("english", &[("GUI_DETAILS", "")]));
        app.update();
        assert_eq!(app.world_mut().query_filtered::<&Node, With<TipBox>>().single(app.world()).unwrap().display, Display::None);
    }

    #[test]
    fn empty_short_hides_unit_tip_until_verbose_and_native_empty_stays_hidden() {
        use crate::shared::i18n::Strings;
        let mut app = rig();
        app.update();
        let e = app.world_mut().spawn(Tooltip::new("").verbose("GUI_DETAILS")).id();
        *app.world_mut().resource_mut::<UnitTip>() = UnitTip {
            target: Some(sta_sim::EntityId(1).into()),
            plain: "USS Test".into(),
            ..default()
        };
        app.insert_resource(Strings::from_game("english", "\"GUI_DETAILS\", \"Native details\""));
        let display = |app: &mut App| app.world_mut().query_filtered::<&Node, With<TipBox>>().single(app.world()).unwrap().display;
        *app.world_mut().resource_mut::<TipHover>() = TipHover { target: Some(e), rest: TIP_SHORT_SECS };
        app.update();
        assert_eq!(display(&mut app), Display::None);
        app.world_mut().resource_mut::<TipHover>().rest = TIP_VERBOSE_SECS;
        app.update();
        assert_eq!(display(&mut app), Display::Flex);
        assert_eq!(app.world_mut().query_filtered::<&SpriteText, With<TipText>>().single(app.world()).unwrap().text, "Native details");
        app.insert_resource(Strings::from_game("english", "\"GUI_DETAILS\", \"\""));
        app.update();
        assert_eq!(display(&mut app), Display::None);
    }

    /// Installed assets are local-only. Exercise the exact stop-command key
    /// reported in a screenshot through mounted I18nPlugin and tooltip drawing.
    #[test]
    fn installed_command_tooltips_resolve_from_the_mounted_header() {
        let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
        let install = found.root_string();
        let active_mod = found.active_mod.clone();
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&install), active_mod.as_deref()).unwrap();
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        if index.load(&vfs, "stop.odf", 0).is_none() {
            assert_eq!(sta_content::Profile::detect(&vfs), sta_content::Profile::Sta1Classic, "the installed stop command");
            sta_testkit::skip("no command files in this install (Armada I)");
            return;
        }
        let odf = sta_assets::a2fmt::odf::Odf::load_layered("stop.odf", |name, version| {
            index.load(&vfs, name, version).map(String::into_bytes)
        }).expect("installed stop command");
        let short = odf.get_str("tooltip").expect("stop tooltip").to_owned();
        let verbose = odf.get_str("verbose").expect("stop verbose tooltip").to_owned();
        assert_eq!(verbose, "GUI_CP_STOP_VTOOLTIP", "fixture must cover the reported key");
        let table = sta_content::strings::StringTable::load(&vfs);
        let expected = [short.as_str(), verbose.as_str()].map(|key| {
            let text = table.get(key).expect("installed header entry");
            assert!(!text.is_empty() && text != key, "fixture needs localized text for {key}");
            text.to_owned()
        });
        let mut app = rig();
        app.insert_resource(crate::shared::mounted::Mounted(vfs))
            .add_plugins(crate::ui::i18n::I18nPlugin);
        app.update();
        let e = app.world_mut().spawn(Tooltip::new(short).verbose(verbose)).id();
        for (rest, expected) in [TIP_SHORT_SECS, TIP_VERBOSE_SECS].into_iter().zip(expected) {
            *app.world_mut().resource_mut::<TipHover>() = TipHover { target: Some(e), rest };
            app.update();
            let text = app.world_mut().query_filtered::<&SpriteText, With<TipText>>().single(app.world()).unwrap();
            assert_eq!(text.text, expected);
            eprintln!("mounted stop tooltip ({rest}s): {}", text.text);
            assert_eq!(app.world_mut().query_filtered::<&Node, With<TipBox>>().single(app.world()).unwrap().display, Display::Flex);
        }
    }

    #[test]
    fn theme_switch_restyles_roots_without_losing_messages() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        configure_sets(&mut app);
        app.add_plugins(NoticePlugin);
        app.update();
        app.world_mut().write_message(Notice::new(Severity::Warn, "Shields low"));
        app.world_mut().write_message(ChatMsg { seat: PlayerId(2), from: "Ada".into(), text: "Ready".into() });
        app.update();
        assert_eq!(app.world().resource::<Notices>().active.len(), 1);
        assert_eq!(app.world().resource::<ChatLog>().lines.len(), 2);

        let new_theme = crate::ui::theme::Theme::from(crate::shared::ui_profile::UiProfile::FleetOps);
        app.world_mut().insert_resource(new_theme.clone());
        app.update();
        assert_eq!(app.world().resource::<Notices>().active[0].text, "Shields low");
        assert_eq!(app.world().resource::<ChatLog>().lines.len(), 2);
        let tip = app.world_mut().query_filtered::<(&Node, &BackgroundColor, &BorderColor), With<TipBox>>().single(app.world()).unwrap();
        assert_eq!(tip.0.padding.left, Val::Px(new_theme.pad));
        assert_eq!(tip.1.0, new_theme.panel);
        assert_eq!(tip.2.top, new_theme.accent2);
        let notice_root = app.world_mut().query_filtered::<&Node, With<NoticeRoot>>().single(app.world()).unwrap();
        assert_eq!(notice_root.row_gap, Val::Px(new_theme.gap * 0.5));
        let lines = app.world_mut().query_filtered::<&SpriteText, With<NoticeLine>>().iter(app.world()).map(|t| (t.text.clone(), t.color)).collect::<Vec<_>>();
        assert_eq!(lines, vec![("Shields low".to_owned(), new_theme.warn)]);
        // Notices are the title role of the stock font rule (the text takes it only under the stock gate).
        let roles = app.world_mut().query_filtered::<&StockRoleMark, With<NoticeLine>>().iter(app.world()).map(|m| m.role).collect::<Vec<_>>();
        assert_eq!(roles, vec![Some(crate::render::stock_font::StockRole::Title)]);
    }

    #[test]
    fn the_tooltip_takes_the_cfg_colours_only_under_the_stock_hud() {
        let theme = Theme::default();
        let (cfg, warnings) = sta_content::GuiCfg::parse("t.cfg", "screenWidth = 800\nscreenHeight = 600\ntooltipBackgroundColor = 0.5 0 0\ntooltipTextColor = 0 1 0\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        let layout = cfg.layout_auto();
        assert_eq!(tip_colours(Some(&layout), true, &theme), (Color::srgba(0.5, 0.0, 0.0, 1.0), Color::srgba(0.0, 1.0, 0.0, 1.0)));
        assert_eq!(tip_colours(Some(&layout), false, &theme), (theme.panel, theme.text), "the LCARS HUD keeps its theme");
        assert_eq!(tip_colours(None, true, &theme), (theme.panel, theme.text));
    }
}
