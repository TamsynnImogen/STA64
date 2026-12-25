//! The match flow (INT-M3, docs/WORKPLAN.md S10): a skirmish between the local
//! player and one opponent seat, built on the map view.
//!
//! `--skirmish <map>` runs the map view ([`crate::map`]) with a [`SkirmishCfg`]:
//!
//! - [`seats`] picks two seats from the map's start positions (the local one,
//!   `--seat`, and the lowest other), their races (`--race`,
//!   `--opponent-race`, else the playable races of the install in setup order)
//!   and who runs the opponent (`Control::Ai("skirmish")` or `Control::Idle`);
//! - the sim is built with `Sim::from_setup_with_starts`, so each seat starts
//!   with its race's start units and stock (`sta_content::race`);
//! - [`controllers`] builds the AI seats' controllers from `sta_ai`'s registry;
//!   the sim link thinks them after every tick;
//! - [`apply_race`] points the HUD at the local race's GUI cfg and the music at
//!   its playlist once the map has loaded;
//! - [`outcome`] says when a side has been eliminated: a notice, a log line and
//!   a banner;
//! - [`flow`] is the front end around it (INT-M4): launch, loading, the match, back.

pub mod flow;
pub mod convert_frontend;
pub mod mission_convert;
pub mod mission_host;
pub mod net_match;
pub mod net_overlay;
pub mod scene_launch;
pub(crate) mod random_map;

use std::sync::Arc;

use bevy::prelude::*;
use sta_content::{ContentDb, MapDef, Races};
use sta_core::{PlayerId, TeamId};
use sta_sim::setup::{Control, Controller, GameSetup, PlayerSetup};

use crate::app::{LaunchConfig, Opponent};
use crate::sim_link::SimLink;
use crate::ui::notices::{Notice, Severity};

/// What the command line asked of the match.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct SkirmishCfg {
    /// The local player's start slot.
    pub seat: u8,
    pub opponent: Opponent,
    pub race: Option<String>,
    pub opponent_race: Option<String>,
}

impl SkirmishCfg {
    pub fn from_launch(cfg: &LaunchConfig) -> SkirmishCfg {
        SkirmishCfg { seat: cfg.seat.unwrap_or(0), opponent: if cfg.noai { Opponent::Idle } else { cfg.opponent }, race: cfg.race.clone(), opponent_race: cfg.opponent_race.clone() }
    }
}

/// The local player's race, once the match is built: what the HUD and the
/// music are set from.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct LocalRace {
    pub name: String,
    pub interface: Option<String>,
    pub interface_sprites: Option<String>,
    /// The race ODF's `interfaceSpritesOverrideGlobal` (STA64 extension): its sprite table wins
    /// over the global GUI sprite file.
    pub sprites_override_global: bool,
    /// The gameplay playlist (calm music), empty when the install names none.
    pub music: Vec<String>,
    /// The race ODF's in-game button sounds (`clickSound`, `rolloverSound` or their defaults);
    /// `None` in Armada I, whose engine has no such keys, and for a race the install does not list.
    pub button_sounds: Option<sta_content::RaceButtonSounds>,
}

/// The seats of a skirmish, and what was decided on the way.
pub struct Seats {
    pub players: Vec<PlayerSetup>,
    pub local: LocalRace,
    /// One line for the map's info panel and the log.
    pub summary: String,
}

/// Two seats from the map's start slots.
pub fn seats(map: &MapDef, cfg: &SkirmishCfg, races: &Races, db: &ContentDb) -> Result<Seats, String> {
    let mut slots: Vec<u8> = map.starts.iter().map(|s| s.slot).collect();
    slots.sort_unstable();
    slots.dedup();
    if slots.len() < 2 {
        return Err(format!("{} has {} start position(s); a skirmish needs two (try a multiplayer map)", map.name, slots.len()));
    }
    if !slots.contains(&cfg.seat) {
        return Err(format!("seat {} has no start position on {}; its start slots are {slots:?}", cfg.seat, map.name));
    }
    let team = |slot| map.assault_start(slot).and_then(|start| start.team).unwrap_or(slot);
    let opponent_slot = *slots.iter().find(|&&slot| slot != cfg.seat && team(slot) != team(cfg.seat))
        .ok_or_else(|| format!("{} has no opposing start for seat {}", map.name, cfg.seat))?;

    let mut available = sta_content::race::skirmish_races(races, db);
    available.retain(|name| races.can_play_objective(name, &map.objective));
    if available.is_empty() {
        return Err("this install has no playable races declared for Instant Action".into());
    }
    let playable = races.playable();
    let pick = |wanted: &Option<String>, taken: Option<&str>, skip: usize| -> String {
        if let Some(w) = wanted {
            if let Some(name) = available.iter().find(|name| name.eq_ignore_ascii_case(w.trim())) {
                return name.clone();
            }
            match races.get(w) {
                Some(r) if playable.iter().any(|p| p.stem == r.stem)
                    && races.can_play_objective(&r.name, &map.objective) => return r.name.clone(),
                _ => warn!("race {w:?} is not playable in this install ({})", available.join(", ")),
            }
        }
        let others: Vec<&String> = available.iter().filter(|r| Some(r.as_str()) != taken).collect();
        others.get(skip % others.len().max(1)).map(|r| (*r).clone()).or_else(|| available.first().cloned()).unwrap_or_default()
    };
    let lock = |slot| map.assault_start(slot).and_then(|start| start.race.clone());
    let mine = pick(&lock(cfg.seat).or_else(|| cfg.race.clone()), None, 0);
    let theirs = pick(&lock(opponent_slot).or_else(|| cfg.opponent_race.clone()), Some(&mine), 0);

    let player = |slot: u8, race: &str, control: Control| PlayerSetup { id: PlayerId(slot), team: TeamId(team(slot)), race: race.to_owned(), control };
    let ai = match cfg.opponent {
        Opponent::Skirmish => Control::Ai(sta_ai::SKIRMISH.into()),
        Opponent::Idle => Control::Idle,
    };
    let mut players = vec![player(cfg.seat, &mine, Control::Human), player(opponent_slot, &theirs, ai)];
    players.sort_by_key(|p| p.id);

    let local = local_race(races, &mine);
    let summary = format!(
        "skirmish: you are seat {} ({mine}, {}), opponent seat {opponent_slot} ({theirs}, {})",
        cfg.seat,
        races.loadout(db, &mine).source,
        match cfg.opponent {
            Opponent::Skirmish => "skirmish AI",
            Opponent::Idle => "idle",
        }
    );
    Ok(Seats { players, local, summary })
}

/// What the HUD and the music take from the race the local seat plays.
pub fn local_race(races: &Races, name: &str) -> LocalRace {
    let def = races.get_playable(name).or_else(|| races.get(name));
    LocalRace {
        name: name.to_owned(),
        interface: def.and_then(|r| r.interface.clone()),
        interface_sprites: def.and_then(|r| r.interface_sprites.clone()),
        music: def.map(|r| races.playlist(r, true)).unwrap_or_default(),
        sprites_override_global: def.is_some_and(|r| r.interface_sprites_override_global),
        button_sounds: def.and_then(|r| races.button_sounds(&r.name)).cloned(),
    }
}

/// The controllers of the setup's AI seats, by the registry's names.
pub fn controllers(setup: &GameSetup) -> Vec<Box<dyn Controller>> {
    let registry = sta_ai::Registry::builtin();
    let mut out = Vec::new();
    for p in &setup.players {
        if let Control::Ai(name) = &p.control {
            match registry.create_for_seat(name, setup, p.id) {
                Ok(c) => out.push(c),
                Err(e) => warn!("seat {}: {e}; it stays idle", p.id.0),
            }
        }
    }
    out
}

/// The sim of a skirmish: starting forces placed, the AI seats' controllers
/// ready for the link.
pub fn start(setup: &GameSetup, races: &Races) -> (sta_sim::Sim, Vec<sta_content::Warning>, Vec<Box<dyn Controller>>) {
    let (sim, warnings) = sta_sim::Sim::from_setup_with_starts(setup, races);
    {
        use sta_sim::WorldSource;
        let view = sim.view();
        for p in &setup.players {
            let units: Vec<&str> = view.units.iter().filter(|u| u.owner == p.id).filter_map(|u| setup.content.name(u.def)).collect();
            let stock = view.players.iter().find(|v| v.id == p.id).map(|v| v.resources.iter().map(|r| r.to_f32() as i64).collect::<Vec<_>>());
            info!("start: seat {} ({}, {:?}): {units:?}, stock {stock:?}", p.id.0, p.race, p.control);
        }
    }
    (sim, warnings, controllers(setup))
}

/// Read a GUI cfg of the mount (`misc/<name>`, includes by name) as the HUD's layout.
pub fn gui_layout(vfs: &sta_vfs::Vfs, name: &str) -> Option<sta_content::GuiLayout> {
    let mut load = |n: &str| {
        let p = format!("misc/{}", n.rsplit(['/', '\\']).next()?);
        vfs.read(&p)?.ok().map(|b| String::from_utf8_lossy(&b).into_owned())
    };
    let (cfg, warnings) = sta_content::GuiCfg::load(name, &mut load);
    if cfg.files().is_empty() {
        warn!("hud: {name} not found; stock sizes");
        return None;
    }
    for w in warnings.iter().take(5) {
        debug!("hud cfg: {w}");
    }
    let mut layout = cfg.layout_auto();
    fill_from_base_layer(vfs, name, &mut layout);
    Some(layout)
}

/// The keys a mod's sheet may leave unstated while the base game's sheet of the same name states them (each key on its own).
const BASE_LAYER_KEYS: [&str; 12] = [
    "systemIconHealthyColor", "systemIconLowColor", "systemIconCriticalColor", "systemIconDisabledColor", "systemIconDestroyedColor",
    "weaponIconColor", "weaponIconLowColor", "weaponIconCriticalColor", "weaponIconDisabledColor", "weaponIconDestroyedColor",
    "specialEnergyIconColor", "officerIconColor",
];

/// Where the mod's sheet (as resolved above, includes and all) leaves a key of `BASE_LAYER_KEYS` unstated,
/// take it from the same file one layer down: each name is read from the next layer that has it
/// below the winning one (read from data; a mod's own value always wins).
fn fill_from_base_layer(vfs: &sta_vfs::Vfs, name: &str, layout: &mut sta_content::GuiLayout) {
    let missing: Vec<&str> = BASE_LAYER_KEYS.into_iter().filter(|k| !layout.colours.keys().any(|have| have.eq_ignore_ascii_case(k))).collect();
    if missing.is_empty() {
        return;
    }
    let mut load = |n: &str| {
        let p = format!("misc/{}", n.rsplit(['/', '\\']).next()?);
        let below = vfs.resolve_all(&p);
        let (layer, source) = *below.get(1).or_else(|| below.first())?;
        let bytes = vfs.read_from(vfs.layer_index(layer)?, source).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    };
    let (base, _) = sta_content::GuiCfg::load(name, &mut load);
    if base.files().is_empty() {
        return;
    }
    let base = base.layout_auto();
    for key in missing {
        if let Some((k, c)) = base.colours.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
            layout.colours.insert(k.clone(), *c);
        }
    }
}

#[derive(Default)]
pub struct GuiCandidates {
    source: Option<String>,
    mounted: bool,
    layouts: Vec<(String, sta_content::GuiLayout)>,
}

fn gui_names(name: &str) -> Vec<String> {
    let Some(stem) = name.get(..name.len().saturating_sub(4)).filter(|_| name.to_ascii_lowercase().ends_with(".cfg")) else {
        return vec![name.to_owned()];
    };
    const ASPECTS: [&str; 4] = ["4x3", "5x4", "16x10", "16x9"];
    if ASPECTS.iter().any(|suffix| stem.to_ascii_lowercase().ends_with(suffix)) {
        return vec![name.to_owned()];
    }
    let mut names = vec![name.to_owned()];
    names.extend(ASPECTS.map(|suffix| format!("{stem}{suffix}.cfg")));
    names
}

fn closest_gui(layouts: &[(String, sta_content::GuiLayout)], aspect: f32) -> Option<(&str, &sta_content::GuiLayout)> {
    let aspect = if aspect.is_finite() && aspect > 0.0 { aspect } else { 16.0 / 9.0 };
    layouts.iter()
        .filter_map(|(name, layout)| {
            let (w, h) = layout.canvas;
            (w > 0 && h > 0).then_some((name.as_str(), layout, (w as f32 / h as f32 - aspect).abs()))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(name, layout, _)| (name, layout))
}

/// Point the HUD and the music at the local race, when the match is (re)built.
pub fn apply_race(
    race: Option<Res<LocalRace>>,
    vfs: Option<Res<crate::viewer::Mounted>>,
    hud: Option<ResMut<crate::ui::hud::HudConfig>>,
    music: Option<ResMut<crate::audio::MusicConfig>>,
    skin: Option<ResMut<crate::ui::gui_sprites::GuiSkin>>,
    mut candidates: Local<GuiCandidates>,
) {
    let Some(race) = race else {
        candidates.source = None;
        candidates.mounted = false;
        candidates.layouts.clear();
        if let Some(mut skin) = skin {
            if skin.table.is_some() {
                skin.table = None;
            }
            // No race, no opt-in: a previous race's `interfaceSpritesOverrideGlobal` must not
            // keep its table order after the race is gone.
            if skin.override_global {
                skin.override_global = false;
            }
        }
        if let Some(mut hud) = hud && hud.gui.is_some() {
            hud.gui = None;
        }
        return;
    };
    if let Some(mut skin) = skin {
        if skin.table != race.interface_sprites {
            skin.table.clone_from(&race.interface_sprites);
        }
        if skin.override_global != race.sprites_override_global {
            skin.override_global = race.sprites_override_global;
        }
    }
    let source = race.interface.as_ref();
    if race.is_changed()
        || vfs.as_ref().is_some_and(|v| v.is_changed())
        || candidates.source.as_ref() != source
        || candidates.mounted != vfs.is_some()
    {
        candidates.source = source.cloned();
        candidates.mounted = vfs.is_some();
        candidates.layouts.clear();
        if let (Some(vfs), Some(cfg)) = (&vfs, source) {
            for name in gui_names(cfg) {
                let basename = name.rsplit(['/', '\\']).next().unwrap_or(&name);
                if vfs.0.read(&format!("misc/{basename}")).is_some()
                    && let Some(layout) = gui_layout(&vfs.0, &name)
                {
                    candidates.layouts.push((name, layout));
                }
            }
        }
    }
    if let Some(mut hud) = hud {
        let chosen = closest_gui(&candidates.layouts, hud.aspect);
        if hud.gui.as_ref() != chosen.map(|(_, layout)| layout) {
            hud.gui = chosen.map(|(_, layout)| layout.clone());
            if let Some((name, _)) = chosen {
                info!("hud: {} for {}", name, race.name);
            }
        }
    }
    if race.is_changed() && let Some(mut music) = music {
        music.calm.clone_from(&race.music);
        info!("music: {:?} for {}", music.calm, race.name);
    }
}

/// The match's result, once it is decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Victory,
    Defeat,
}

/// Who has won, from a view: the game is over when one team or none has a seat
/// left and at least one seat has been eliminated (SIM-13's rule). `me`'s team
/// wins when it is the one left.
pub fn verdict(view: &sta_sim::WorldView, me: PlayerId) -> Option<Verdict> {
    let mine = view.players.iter().find(|p| p.id == me)?;
    let objective_winners = view.collect_latinum.as_ref().and_then(|mode| mode.winners.as_ref())
        .or_else(|| view.planet_majority.as_ref().and_then(|mode| mode.winners.as_ref()))
        .or_else(|| view.assault.as_ref().and_then(|mode| mode.winners.as_ref()));
    if let Some(winners) = objective_winners {
        return Some(if winners.contains(&me) { Verdict::Victory } else { Verdict::Defeat });
    }
    if let Some(mode) = view.armada_one_victory {
        return mode.won(me).map(|won| if won { Verdict::Victory } else { Verdict::Defeat });
    }
    if !view.players.iter().any(|p| p.eliminated) {
        return None;
    }
    let mut alive: Vec<TeamId> = view.players.iter().filter(|p| !p.eliminated).map(|p| p.team).collect();
    alive.sort();
    alive.dedup();
    if alive.len() > 1 {
        return None;
    }
    Some(if mine.eliminated { Verdict::Defeat } else { Verdict::Victory })
}

#[derive(Component)]
pub struct EndBanner;

/// Whether the running match is decided for the local player. The one check behind the result banner, the
/// keys that leave a decided match and the in-game menu's key: were they to disagree, a decided match could
/// have neither a menu nor a way out by Esc.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct MatchOutcome<'w> {
    link: Option<Res<'w, SimLink>>,
    mission: Option<Res<'w, mission_host::MissionRun>>,
    editing: Option<Res<'w, crate::shared::run::EditorOpen>>,
    authoring: Option<Res<'w, crate::editor::AuthoringRun>>,
}

impl MatchOutcome<'_> {
    /// None as well where elimination ends nothing: a mission ends by its script, and a session started from
    /// the map editor, its test play included, goes on.
    pub(crate) fn verdict(&self) -> Option<Verdict> {
        if self.mission.is_some() || self.editing.is_some() || self.authoring.is_some() {
            return None;
        }
        self.link.as_ref().and_then(|link| verdict(link.curr(), link.player()))
    }
}

/// Shows the result once: a notice, a log line and a banner. A new match
/// (a new view that is undecided again) clears it.
pub(crate) fn outcome(
    mut commands: Commands,
    outcome: MatchOutcome,
    mut shown: Local<Option<Verdict>>,
    mut notices: MessageWriter<Notice>,
    banner: Query<Entity, With<EndBanner>>,
) {
    let now = outcome.verdict();
    if now == *shown {
        return;
    }
    for e in &banner {
        commands.entity(e).despawn();
    }
    *shown = now;
    let (Some(v), Some(link)) = (now, &outcome.link) else { return };
    let collected = link.curr().collect_latinum.as_ref().is_some_and(|mode| mode.winners.is_some());
    let colonized = link.curr().planet_majority.as_ref().is_some_and(|mode| mode.winners.is_some());
    let defended = link.curr().assault.as_ref().is_some_and(|mode| mode.winners.is_some());
    let allied = link.curr().armada_one_victory.is_some_and(|mode| {
        mode.mode == sta_sim::setup::ArmadaOneDiplomacy::Alliances
            && mode.winners.is_some_and(|mask| mask.count_ones() > 1)
    });
    let line = match (v, collected, colonized, defended) {
        (Verdict::Victory, _, _, true) => "Your team held until time ran out.",
        (Verdict::Defeat, _, _, true) => "The defenders held until time ran out.",
        (Verdict::Victory, true, _, _) => "Your team reached the Latinum goal.",
        (Verdict::Defeat, true, _, _) => "The opposing team reached the Latinum goal.",
        (Verdict::Victory, _, true, _) => "Your team colonized most of the planets.",
        (Verdict::Defeat, _, true, _) => "The opposing team colonized most of the planets.",
        (Verdict::Victory, _, _, _) if allied => "Your alliance won the match.",
        (Verdict::Defeat, _, _, _) if allied => "The surviving alliance won the match.",
        (Verdict::Victory, _, _, _) => "All enemy forces are destroyed.",
        (Verdict::Defeat, _, _, _) => "Your forces are destroyed.",
    };
    let (title, severity) = match v {
        Verdict::Victory => ("VICTORY", Severity::Good),
        Verdict::Defeat => ("DEFEAT", Severity::Bad),
    };
    info!("skirmish over at tick {}: {title} ({line})", link.curr().tick);
    notices.write(Notice::new(severity, format!("{title}: {line}")));
    let colour = match v {
        Verdict::Victory => Color::srgb(0.95, 0.8, 0.3),
        Verdict::Defeat => Color::srgb(0.9, 0.3, 0.3),
    };
    commands
        .spawn((
            EndBanner,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                top: Val::Percent(30.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            },
            GlobalZIndex(50),
        ))
        .with_children(|p| {
            // UI-16: the mod's sprite font, the baked TTF where it has none.
            use crate::ui::sprite_font::{SpriteTextStyle, sprite_text_styled};
            p.spawn(sprite_text_styled(title, 72.0, colour, SpriteTextStyle::default().centered()));
            p.spawn(sprite_text_styled(line, 24.0, Color::WHITE, SpriteTextStyle::default().centered()));
        });
}

#[derive(Component)]
struct AssaultClock;

#[derive(Component)]
struct TradePanel;

#[derive(Component)]
struct TradeAmounts;

fn trade_panel(
    mut commands: Commands,
    link: Option<Res<SimLink>>,
    strings: Option<Res<crate::ui::i18n::Strings>>,
    teams: Option<Res<crate::viewer::TeamColours>>,
    map_teams: Option<Res<crate::viewer::MapTeamColours>>,
    mut panels: Query<(Entity, &mut Text, &mut TextColor), With<TradePanel>>,
    mut amounts: Query<&mut TextSpan, With<TradeAmounts>>,
) {
    let panel = link.as_ref().and_then(|link| {
        let trade = link.curr().trade_display.as_ref()?;
        let totals = trade.sent.get(usize::from(link.player().0))?;
        let label = |key, fallback, value: i64| {
            strings.as_ref().and_then(|s| s.native_text(key)).unwrap_or(fallback)
                .replacen("%d", &value.to_string(), 1)
        };
        let round = |amount: sta_core::Fixed| ((i128::from(amount.to_bits()) + (1 << 31)) >> 32) as i64;
        let heading = label("TRADE_SENT_TO_TEAM", "Sent to Team %d", i64::from(trade.to.0) + 1);
        let rows = [
            label("TRADE_DILITHIUM_AMOUNT", "Dilithium: %d", round(totals[0])),
            label("TRADE_LATINUM_AMOUNT", "Latinum: %d", round(totals[1])),
            label("TRADE_METAL_AMOUNT", "Metal: %d", round(totals[2])),
        ];
        let colour = crate::viewer::owner_mark_colour(teams.as_deref(), map_teams.as_deref(), trade.to)
            .unwrap_or(Color::WHITE);
        Some((heading, format!("\n{}", rows.join("\n")), colour))
    });
    match (panel, panels.single_mut().ok()) {
        (Some((heading, totals, colour)), Some((_, mut text, mut tint))) => {
            if text.0 != heading { text.0 = heading; }
            if tint.0 != colour { tint.0 = colour; }
            if let Ok(mut span) = amounts.single_mut()
                && span.0 != totals
            {
                span.0 = totals;
            }
        }
        (Some((heading, totals, colour)), None) => {
            commands.spawn((
                TradePanel, crate::map::MatchEntity, Text::new(heading), TextFont::from_font_size(15.0), TextColor(colour),
                Node { position_type: PositionType::Absolute, top: Val::Percent(8.0), right: Val::Percent(3.0), ..default() },
                GlobalZIndex(49), bevy::picking::Pickable::IGNORE,
            )).with_child((TradeAmounts, TextSpan::new(totals), TextColor(Color::WHITE)));
        }
        (None, Some((id, _, _))) => { commands.entity(id).despawn(); }
        (None, None) => {}
    }
}

fn assault_clock(
    mut commands: Commands,
    link: Option<Res<SimLink>>,
    strings: Option<Res<crate::ui::i18n::Strings>>,
    mut labels: Query<(Entity, &mut Text), With<AssaultClock>>,
) {
    let clock = link.as_ref().and_then(|link| {
        let view = link.curr();
        let mode = view.assault.as_ref()?;
        if mode.duration <= sta_core::Fixed::ZERO || verdict(view, link.player()).is_some() || mode.winners.is_some() {
            return None;
        }
        let remaining = (f64::from(mode.duration.to_f32()) - view.clock as f64 / f64::from(sta_core::TICK_HZ)).ceil();
        let (key, fallback) = match view.player(link.player()).map(|p| p.team) {
            Some(TeamId(0)) => ("GT_Defender_Time_Remaining_Left", "You must hold out for "),
            Some(_) => ("GT_Attacker_Time_To_Kill_Left", "Time to eliminate the defenders "),
            None => ("GT_Observer_Time_Remaining_Left", "Time remaining "),
        };
        let prefix = strings.as_ref().map(|s| s.game_text(key)).filter(|value| *value != key).unwrap_or(fallback);
        Some(format!("{prefix}{}", crate::ui::save_menu::clock(remaining.max(0.0) as u64)))
    });
    match (clock, labels.single_mut().ok()) {
        (Some(clock), Some((_, mut label))) => {
            if label.0 != clock { label.0 = clock; }
        }
        (Some(clock), None) => {
            commands.spawn((
                AssaultClock, Text::new(clock), TextFont::from_font_size(17.0), TextColor(Color::WHITE),
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(22.0),
                    left: Val::Px(0.0),
                    right: Val::Px(0.0),
                    justify_self: JustifySelf::Center,
                    ..default()
                },
                GlobalZIndex(49),
                bevy::picking::Pickable::IGNORE,
            ));
        }
        (None, Some((id, _))) => { commands.entity(id).despawn(); }
        (None, None) => {}
    }
}

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        // Headless frame runs have no notice plugin; the match still posts its notices.
        app.add_message::<Notice>()
            .add_plugins((mission_convert::MissionConvertPlugin, convert_frontend::ConvertFrontendPlugin))
            .add_systems(Update, (apply_race.before(crate::ui::radar::RadarUi).before(crate::ui::gui_sprites::paint), outcome, assault_clock, trade_panel).in_set(crate::app::GameSet::Ui));
    }
}

/// Keeps `Arc<Races>` handy for the map view.
pub type SharedRaces = Arc<Races>;

#[cfg(test)]
mod gui_selection_tests {
    use super::*;

    #[test]
    fn suffixes_are_only_probed_for_unsuffixed_names() {
        assert_eq!(gui_names("gui_fed.cfg").iter().map(String::as_str).collect::<Vec<_>>(), vec![
            "gui_fed.cfg", "gui_fed4x3.cfg", "gui_fed5x4.cfg",
            "gui_fed16x10.cfg", "gui_fed16x9.cfg",
        ]);
        assert_eq!(gui_names("gui_fed16x9.cfg"), vec!["gui_fed16x9.cfg".to_string()]);
    }

    #[test]
    fn race_cfg_tracks_canvas_aspect_mount_and_absence() {
        use crate::ui::gui_sprites::GuiSkin;
        use crate::ui::hud::HudConfig;
        use crate::viewer::Mounted;
        use std::fs;

        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("sta64-race-gui-{}-{nonce}", std::process::id()));
        let misc = root.join("Data/misc");
        fs::create_dir_all(&misc).unwrap();
        fs::write(misc.join("gui_test.cfg"), b"screenWidth=1600\nscreenHeight=1200\n").unwrap();
        fs::write(misc.join("gui_test16x9.cfg"), b"screenWidth=2134\nscreenHeight=1200\n").unwrap();
        let mut app = App::new();
        app.insert_resource(HudConfig { aspect: 4.0 / 3.0, ..default() })
            .init_resource::<GuiSkin>()
            .insert_resource(Mounted(sta_vfs::Vfs::mount_install(&root, None).unwrap()))
            .add_systems(Update, apply_race);
        app.insert_resource(LocalRace {
            name: "test".into(), interface: Some("gui_test.cfg".into()),
            interface_sprites: Some("gui_test.spr".into()), music: Vec::new(), sprites_override_global: false, button_sounds: None,
        });
        app.update();
        assert_eq!(app.world().resource::<HudConfig>().gui.as_ref().unwrap().canvas, (1600, 1200));
        app.world_mut().resource_mut::<HudConfig>().aspect = 16.0 / 9.0;
        app.update();
        assert_eq!(app.world().resource::<HudConfig>().gui.as_ref().unwrap().canvas, (2134, 1200));
        app.world_mut().resource_mut::<LocalRace>().interface = Some("gui_test16x9.cfg".into());
        app.world_mut().resource_mut::<HudConfig>().aspect = 4.0 / 3.0;
        app.update();
        assert_eq!(app.world().resource::<HudConfig>().gui.as_ref().unwrap().canvas, (2134, 1200));
        app.world_mut().remove_resource::<Mounted>();
        app.update();
        assert!(app.world().resource::<HudConfig>().gui.is_none());
        app.world_mut().resource_mut::<LocalRace>().interface = None;
        app.update();
        assert!(app.world().resource::<HudConfig>().gui.is_none());
        app.world_mut().remove_resource::<LocalRace>();
        app.update();
        assert!(app.world().resource::<HudConfig>().gui.is_none());
        assert!(app.world().resource::<GuiSkin>().table.is_none());
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod base_layer_tests {
    use super::*;
    use std::fs;

    /// A mod layer over a base layer, authored sheets: (mod text, base text) -> the healthy colour.
    fn healthy(tag: &str, mod_sheet: Option<&str>, base_sheet: Option<&str>) -> Option<(f32, f32, f32)> {
        key_of(tag, "systemIconHealthyColor", mod_sheet, base_sheet)
    }

    fn key_of(tag: &str, key: &str, mod_sheet: Option<&str>, base_sheet: Option<&str>) -> Option<(f32, f32, f32)> {
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("sta64-base-layer-{tag}-{}-{nonce}", std::process::id()));
        let (m, b) = (root.join("mod"), root.join("base"));
        for (dir, text) in [(&m, mod_sheet), (&b, base_sheet)] {
            fs::create_dir_all(dir.join("misc")).unwrap();
            if let Some(text) = text {
                fs::write(dir.join("misc/gui_test.cfg"), text).unwrap();
            }
        }
        let mut vfs = sta_vfs::Vfs::default();
        vfs.push_dir("mod".into(), m).unwrap();
        vfs.push_dir("base".into(), b).unwrap();
        let layout = gui_layout(&vfs, "gui_test.cfg").unwrap();
        fs::remove_dir_all(root).unwrap();
        layout.colours.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, c)| (c.r, c.g, c.b))
    }

    #[test]
    fn a_mod_sheet_without_the_key_takes_the_base_layer_value() {
        assert_eq!(healthy("fill", Some("screenWidth=1600\nscreenHeight=1200\n"), Some("systemIconHealthyColor=0.25 0.5 1\n")), Some((0.25, 0.5, 1.0)));
    }

    #[test]
    fn a_mod_value_wins_over_the_base_layer() {
        assert_eq!(healthy("win", Some("systemIconHealthyColor=1 0 0\n"), Some("systemIconHealthyColor=0.25 0.5 1\n")), Some((1.0, 0.0, 0.0)));
    }

    #[test]
    fn every_key_of_the_family_is_filled_on_its_own() {
        let base = "systemIconLowColor=0.1 0.2 0.3\nweaponIconColor=0.4 0.5 0.6\nweaponIconCriticalColor=0.7 0.8 0.9\nofficerIconColor=1 1 0\n";
        let modded = Some("weaponIconCriticalColor=1 0 0\n");
        assert_eq!(key_of("k1", "systemIconLowColor", modded, Some(base)), Some((0.1, 0.2, 0.3)));
        assert_eq!(key_of("k2", "weaponIconColor", modded, Some(base)), Some((0.4, 0.5, 0.6)));
        assert_eq!(key_of("k3", "weaponIconCriticalColor", modded, Some(base)), Some((1.0, 0.0, 0.0)), "the mod's own key wins");
        assert_eq!(key_of("k4", "officerIconColor", modded, Some(base)), Some((1.0, 1.0, 0.0)));
        assert_eq!(key_of("k5", "weaponIconLowColor", modded, Some(base)), None);
    }

    #[test]
    fn neither_layer_stating_the_key_leaves_it_to_the_profile_constant() {
        assert_eq!(healthy("none", Some("screenWidth=1600\n"), Some("screenWidth=640\n")), None);
    }
}

#[cfg(test)]
mod music_tests {
    use super::*;
    use sta_content::Races;

    /// An Armada I race lists `track0..`: a match plays them as its calm playlist, a mission
    /// seat and an instant-action seat alike.
    #[test]
    fn a_race_with_a_track_list_sets_the_calm_playlist() {
        let (races, _) = Races::load_with(&mut |n, v| {
            if v != 0 {
                return None;
            }
            match n.to_ascii_lowercase().trim_end_matches(".odf") {
                "races" => Some("race0=fx".to_owned()),
                "fx" => Some("name=fx\ninstantActionSlot=0\ntrack0=\"a.wav\"\ntrack1=\"b.wav\"".to_owned()),
                _ => None,
            }
        });
        let local = local_race(&races, "fx");
        assert_eq!(local.music, ["a.wav", "b.wav"]);
        let mut app = App::new();
        app.init_resource::<crate::audio::MusicConfig>().insert_resource(local).add_systems(Update, apply_race);
        app.update();
        assert_eq!(app.world().resource::<crate::audio::MusicConfig>().calm, ["a.wav", "b.wav"]);
    }
}

#[cfg(test)]
mod convert_e2e_tests;
#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod ingame_menu_tests;
#[cfg(test)]
mod mission_tests;
#[cfg(test)]
mod net_match_tests;
#[cfg(test)]
mod save_menu_tests;
#[cfg(test)]
mod tests;
