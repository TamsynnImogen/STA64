//! Presentation around an offline load. The authoritative map builder and link own all
//! gameplay objects. A deployment holds the tick loop while its independent visuals run.
//!
//! The briefing panel, its cinematic and the arrival are STA64's own and belong to its own look.
//! Under a stock look there is none of it ([`Deployment::enters_directly`]): every original starts
//! a loaded game by itself, a campaign mission and Instant Action alike, after its loading screen's
//! fixed hold and with no key or click (Armada I, Armada II, Fleet Operations 4 and Roots: read
//! from the executables, static; Fleet Operations 3.x: its hook only, the engine not read). The
//! deployment then only prepares the map in the background.

mod visuals;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use bevy::input::mouse::MouseScrollPixelsPerLine;
use bevy::picking::events::PointerScroll;
use bevy::platform::cell::SyncCell;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures_lite::future};
use sta_content::{ContentDb, ContentKey, MapDef, Profile, Races, UnitDef};
use sta_sim::setup::GameSetup;
use sta_sim::{EntityId, Fixed, PlayerId, UnitView};

use super::loading::{LoadInfo, LoadProgress, LoadReport, LoadStage};
use super::scene::MenuMap;
use super::screens::{ScreenData, preview::PreviewCache};
use crate::shared::settings::Settings;
use crate::app::{AppState, GameSet};
use crate::game::flow::ActiveMatch;
use crate::map::{Catalogue, PreparedMatch};
use crate::shared::settings::DeploymentOptions as Options;
use crate::sim_link::{SimLink, StepSim};
use crate::render::sprite_font::{SpriteText, SpriteTextStyle, sprite_text_styled};
use crate::ui::SEPARATOR;
use crate::ui::theme::{ButtonClicked, Theme, ToggleChanged, button, disabled_button, font_role, kit_text, toggle};
use crate::shared::widgets::WidgetState;
use crate::shared::mounted::Mounted;

const ARRIVAL_SECONDS: f64 = 0.65;
const TIPS: &[&str] = &[
    "Assign a control group with Ctrl and a number. Press the number to select it again.",
    "Use the radar to keep track of activity beyond the main view.",
    "Scout before sending construction ships to an unprotected expansion.",
    "Pull damaged ships out of combat so they can fight again.",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Effect {
    None,
    Conventional,
    Warp,
}

impl Effect {
    fn read(value: Option<&str>, default: Self) -> Self {
        match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
            Some("none") => Self::None,
            Some("conventional") => Self::Conventional,
            Some("warp") => Self::Warp,
            _ => default,
        }
    }
}

/// Presentation-only mount configuration. These are effect identifiers, independent of race IDs.
#[derive(Clone, Copy)]
struct Effects {
    departure: Effect,
    travel: Effect,
    arrival: Effect,
}

impl Effects {
    fn read(mount: Option<&Mounted>, race: &str) -> Self {
        let mut out = Self {
            departure: Effect::Warp,
            travel: Effect::Warp,
            arrival: Effect::Warp,
        };
        let per_race = format!("menu/deployment/{race}.ini");
        let race_file = !race.is_empty()
            && race
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
        for path in ["menu/deployment.ini"]
            .into_iter()
            .chain(race_file.then_some(per_race.as_str()))
        {
            let Some(Ok(bytes)) = mount.and_then(|m| m.0.read(path)) else {
                continue;
            };
            let odf = sta_odf::parse(&String::from_utf8_lossy(&bytes));
            let value = |key: &str| {
                odf.entries
                    .iter()
                    .rev()
                    .find(|entry| entry.key.eq_ignore_ascii_case(key))
                    .map(|entry| entry.value.as_str())
            };
            out.departure = Effect::read(value("departure"), out.departure);
            out.travel = Effect::read(value("travel"), out.travel);
            out.arrival = Effect::read(value("arrival"), out.arrival);
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StartingShip {
    key: ContentKey,
    at: sta_sim::Vec3,
    warp: bool,
}

fn mobile(def: &UnitDef) -> bool {
    sta_sim::world::EntityKind::of_def(def) == sta_sim::world::EntityKind::Craft
        && !def.hidden
        && !def.model.trim().is_empty()
        && def.movement.max_speed > Fixed::ZERO
}

fn fleet(setup: &GameSetup, races: &Races, local: PlayerId) -> Vec<StartingShip> {
    // These profiles can replace their placeholder fleet once an avatar is chosen in-game.
    if setup.content.profile().has_fo_hook() {
        return Vec::new();
    }
    let Some(player) = setup.players.iter().find(|p| p.id == local) else {
        return Vec::new();
    };
    let Some(start) = setup.map.start_for(local.0) else {
        return Vec::new();
    };
    let loadout = sta_sim::start::match_loadout(setup, races, player);
    let places = start.spawn_points(
        loadout.units.len(),
        Fixed::from_int(sta_sim::start::START_SPACING),
    );
    let profile = setup.content.profile();
    let warp_allowed = setup.content.rules().warp_enabled()
        && (profile != Profile::Sta2Classic || setup.options.allow_warp);
    loadout
        .units
        .iter()
        .zip(places)
        .filter_map(|(&key, (at, _))| {
            let def = setup.content.unit(key).filter(|def| mobile(def))?;
            let movement = &def.movement;
            let warp = warp_allowed
                && movement.warp_speed > movement.max_speed
                && (profile != Profile::Sta1Classic || movement.too_close_for_warp > Fixed::ZERO);
            Some(StartingShip { key, at, warp })
        })
        .collect()
}

fn arrival_units(
    fleet: &[StartingShip],
    units: &[UnitView],
    local: PlayerId,
    effect: Effect,
) -> Vec<EntityId> {
    fleet
        .iter()
        .filter(|ship| effect == Effect::Conventional || (effect == Effect::Warp && ship.warp))
        .filter_map(|ship| {
            // Loadout units are spawned after authored map objects. If a map authored a
            // matching ship on the same spot, the later ID belongs to the loadout.
            units
                .iter()
                .filter(|u| u.owner == local && u.def == ship.key && u.pos == ship.at)
                .map(|unit| unit.id)
                .max()
        })
        .collect()
}

type MapResult = Result<PreparedMatch, String>;

struct Preload {
    path: String,
    job: Option<Task<MapResult>>,
    result: SyncCell<Option<MapResult>>,
}

impl Preload {
    fn start(
        mount: &Mounted,
        catalogue: &mut Catalogue,
        active: &ActiveMatch,
        mission: Option<&crate::game::mission_host::MissionLaunch>,
    ) -> Option<Self> {
        let workers = AsyncComputeTaskPool::try_get()?;
        let vfs = mount.0.clone();
        let cached = catalogue.content(&vfs).ok()?.clone();
        let active = active.clone();
        let mission = mission.cloned();
        let path = crate::map::match_map_path(&vfs, &active.setup.map.name);
        let map_path = path.clone();
        let job = workers.spawn(async move {
            crate::map::prepare_match(
                &vfs,
                &active.setup.map.name,
                &map_path,
                &cached,
                &active,
                mission.as_ref(),
            )
        });
        Some(Self {
            path,
            job: Some(job),
            result: SyncCell::new(None),
        })
    }

    fn poll(&mut self) -> bool {
        if let Some(job) = &mut self.job {
            let Some(result) = future::block_on(future::poll_once(job)) else {
                return false;
            };
            *self.result.get() = Some(result);
            self.job = None;
        }
        true
    }
}

#[derive(Debug, Default, PartialEq)]
enum Phase {
    #[default]
    Loading,
    Ready,
    Arriving {
        since: f64,
        ships: Vec<EntityId>,
    },
}

#[derive(Resource)]
pub(crate) struct Deployment {
    phase: Phase,
    options: Options,
    effects: Effects,
    skipped: bool,
    enter: bool,
    tip: usize,
    options_open: bool,
    local: Option<PlayerId>,
    fleet: Vec<StartingShip>,
    content: Arc<ContentDb>,
    map: Arc<MapDef>,
    faction: String,
    configuration: String,
    preview: Option<Handle<Image>>,
    preload: Option<Preload>,
    scene: MenuMap,
    /// No briefing, cinematic or arrival: the match is entered as soon as it is loaded.
    direct: bool,
}

impl Deployment {
    /// Whether the match is entered as soon as it is loaded, with nothing of the deployment shown.
    pub(crate) fn enters_directly(&self) -> bool {
        self.direct
    }

    pub(crate) fn show_briefing(&self) -> bool {
        !self.direct && !matches!(self.phase, Phase::Arriving { .. })
    }

    pub(crate) fn show_scene(&self) -> bool {
        self.show_briefing() && self.options.cinematics && !self.skipped
    }

    pub(crate) fn sky(&self) -> Option<&str> {
        self.show_scene()
            .then_some(self.scene.sky.as_str())
            .filter(|name| !name.is_empty())
    }

    pub(crate) fn map_prepared(&mut self) -> bool {
        self.preload.as_mut().is_none_or(Preload::poll)
    }

    pub(crate) fn prepared_in_background(&self) -> bool {
        self.preload
            .as_ref()
            .is_some_and(|preload| preload.job.is_none())
    }

    pub(crate) fn take_map(&mut self, path: &str) -> Option<MapResult> {
        self.preload
            .as_mut()
            .filter(|prepared| prepared.path == path)?
            .result
            .get()
            .take()
    }

    pub(crate) fn advance(&mut self, link: &SimLink, now: f64) -> bool {
        if self.phase == Phase::Loading {
            let count = link.real_curr().units.len();
            info!(
                "deployment ready at tick {} with {count} units",
                link.real_curr().tick
            );
            self.phase = Phase::Ready;
        }
        if self.direct {
            return true;
        }
        if let Phase::Arriving { since, .. } = self.phase {
            return now >= since + ARRIVAL_SECONDS;
        }
        if !self.enter && !self.options.auto_entry {
            return false;
        }
        if self.options.arrival
            && self.options.cinematics
            && !self.skipped
            && let Some(local) = self.local
        {
            let ships = arrival_units(
                &self.fleet,
                &link.real_curr().units,
                local,
                self.effects.arrival,
            );
            if !ships.is_empty() {
                self.phase = Phase::Arriving { since: now, ships };
                return false;
            }
        }
        true
    }
}

pub(crate) struct DeploymentPlugin;

impl Plugin for DeploymentPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Loading), start)
            .add_systems(OnExit(AppState::Loading), clear)
            .add_systems(
                Update,
                // A click or key that enters the match counts in this frame's step of the load.
                (actions.before_weak(crate::game::flow::drive_load), refresh_controls).chain().in_set(GameSet::Ui),
            )
            // The match stands still behind the briefing.
            .configure_sets(Update, StepSim.run_if(not(resource_exists::<Deployment>)));
        visuals::register(app);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn start(
    mut commands: Commands,
    active: Option<Res<ActiveMatch>>,
    settings: Option<Res<Settings>>,
    data: Option<Res<ScreenData>>,
    mounted: Option<Res<Mounted>>,
    strings: Option<Res<crate::shared::i18n::Strings>>,
    mission: Option<Res<crate::game::mission_host::MissionLaunch>>,
    pending_save: Option<Res<crate::save::PendingLoad>>,
    network: Option<Res<crate::game::net_match::NetStart>>,
    editor: Option<Res<crate::editor::EditorLoad>>,
    mut progress: Option<ResMut<LoadProgress>>,
    (images, catalogue, preview_cache, look): (
        Option<ResMut<Assets<Image>>>,
        Option<ResMut<Catalogue>>,
        Option<Res<PreviewCache>>,
        Option<Res<crate::shared::ui_profile::UiProfile>>,
    ),
) {
    let Some(active) = active else { return };
    if editor.is_some() || pending_save.is_some() || network.is_some_and(|net| net.0.is_some()) {
        return;
    }
    let (setup, local) = (&active.setup, active.local);
    let player = local.and_then(|id| setup.players.iter().find(|p| p.id == id));
    let race = player
        .map(|p| p.race.as_str())
        .filter(|race| !race.is_empty())
        .or_else(|| {
            let (mission, data) = mission.as_deref().zip(data.as_deref())?;
            let race = data
                .races
                .get_playable(&mission.campaign)
                .or_else(|| data.races.get(&mission.campaign))?;
            Some(race.name.as_str())
        })
        .unwrap_or_default();
    let faction = match (player, data.as_deref()) {
        (Some(_), Some(data)) if !race.is_empty() => data.race_label(race, strings.as_deref()),
        (Some(_), _) if mission.is_some() => "Campaign force".to_owned(),
        (Some(_), _) => race.to_owned(),
        _ => "Observer".to_owned(),
    };
    let fleet = match (local, data.as_deref()) {
        (Some(id), Some(data)) if mission.is_none() => fleet(setup, &data.races, id),
        _ => Vec::new(),
    };
    let configuration = if mission.is_some() {
        "Campaign mission".to_owned()
    } else {
        let resources = match setup.options.armada_one_start.filter(|_| setup.content.profile() == Profile::Sta1Classic) {
            Some(start) => super::a1_start::units_caption(start.units, strings.as_deref()),
            None => format!("{:?} resources", setup.options.starting_resources),
        };
        let mut configuration = format!(
            "{} seats{SEPARATOR}{}{SEPARATOR}{}{SEPARATOR}{}",
            setup.players.len(),
            active.speed.label(),
            resources,
            active.fog.label()
        );
        if setup.content.profile() == Profile::Sta1Classic && setup.options.directors_cut {
            configuration.push_str(&format!("{SEPARATOR}Director's Cut"));
        }
        if sta_sim::setup::GameOptions::warp_offered(&setup.content) && !setup.options.allow_warp {
            configuration.push_str(&format!("{SEPARATOR}Warp disabled"));
        }
        match setup.options.map_depth_counted(&setup.content) {
            sta_content::MapDepth::Skinny => configuration.push_str(&format!("{SEPARATOR}Skinny map")),
            sta_content::MapDepth::Deep => configuration.push_str(&format!("{SEPARATOR}Deep map")),
            sta_content::MapDepth::Normal => {}
        }
        for slider in sta_content::setup_sliders::Slider::ALL {
            let percent = setup.options.slider_counted(&setup.content, slider);
            if percent != sta_content::setup_sliders::DEFAULT_PERCENT {
                configuration.push_str(SEPARATOR);
                configuration.push_str(&super::build_time::slider_caption(setup.content.profile(), slider, percent));
            }
        }
        if setup.content.profile() != Profile::Sta1Classic && let Some(limit) = setup
            .content
            .rules()
            .officer_limit(setup.options.officer_limit as usize)
        {
            configuration.push_str(&format!("{SEPARATOR}{limit} officers"));
        }
        configuration
    };
    let options = settings.map_or_else(Options::default, |s| s.deployment);
    let scene = MenuMap::deployment(mounted.as_deref().map(|m| &m.0), &setup.content);
    let preload = mounted
        .as_deref()
        .zip(catalogue)
        .and_then(|(m, mut catalogue)| {
            Preload::start(m, &mut catalogue, &active, mission.as_deref())
        });
    let preview = preview_cache
        .and_then(|cache| cache.image(&setup.map.name))
        .or_else(|| {
            let (mount, mut images) = mounted.as_deref().zip(images)?;
            super::screens::preview::load_image(&mount.0, &setup.map.name)
                .map(|image| images.add(image))
        });
    if let Some(progress) = &mut progress {
        progress.report(&LoadReport::finished(LoadStage::Mount));
        progress.report(&LoadReport::finished(LoadStage::Content));
    }
    commands.insert_resource(Deployment {
        phase: Phase::Loading,
        options,
        effects: Effects::read(mounted.as_deref(), race),
        skipped: false,
        enter: false,
        tip: 0,
        options_open: false,
        local,
        fleet,
        content: setup.content.clone(),
        map: setup.map.clone(),
        faction,
        configuration,
        preview,
        preload,
        scene,
        direct: look.is_some_and(|look| look.is_stock()),
    });
}

fn clear(
    mut commands: Commands,
    deployment: Option<Res<Deployment>>,
    clock: Option<ResMut<crate::clock::AnimClock>>,
    queue: Option<ResMut<crate::sim_link::CommandQueue>>,
    selection: Option<ResMut<crate::sim_link::Selection>>,
    progress: Option<ResMut<LoadProgress>>,
) {
    if deployment.is_some() {
        if let Some(mut clock) = clock {
            clock.start_fresh();
        }
        if let Some(mut queue) = queue {
            queue.0.clear();
        }
        if let Some(mut selection) = selection {
            selection.0.clear();
        }
        if let Some(mut progress) = progress {
            progress.dismiss();
        }
        commands.remove_resource::<Deployment>();
    }
}

#[derive(Clone, Copy, Component, Debug)]
enum Act {
    Previous,
    Next,
    Skip,
    Options,
    Enter,
}

#[derive(Component)]
struct TipText;

#[derive(Component)]
struct OptionsPanel;

#[derive(Component)]
enum Preference {
    Cinematics,
    AutoEntry,
    Arrival,
}

fn actions(
    deployment: Option<ResMut<Deployment>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut clicked: MessageReader<ButtonClicked>,
    controls: Query<&Act>,
    preferences: Query<&Preference>,
    mut toggles: MessageReader<ToggleChanged>,
    mut settings: Option<ResMut<Settings>>,
) {
    let Some(mut d) = deployment else {
        clicked.clear();
        toggles.clear();
        return;
    };
    for change in toggles.read() {
        let Ok(preference) = preferences.get(change.entity) else {
            continue;
        };
        match preference {
            Preference::Cinematics => d.options.cinematics = change.on,
            Preference::AutoEntry => d.options.auto_entry = change.on,
            Preference::Arrival => d.options.arrival = change.on,
        }
        if let Some(settings) = settings.as_mut() {
            settings.deployment = d.options;
        }
    }
    for act in clicked
        .read()
        .filter_map(|click| controls.get(click.0).ok())
    {
        match act {
            Act::Previous => d.tip = (d.tip + TIPS.len() - 1) % TIPS.len(),
            Act::Next => d.tip = (d.tip + 1) % TIPS.len(),
            Act::Skip => d.skipped = true,
            Act::Options => d.options_open = !d.options_open,
            Act::Enter if d.phase == Phase::Ready => d.enter = true,
            Act::Enter => {}
        }
    }
    if let Some(keys) = keys {
        if d.phase == Phase::Ready
            && (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter))
        {
            d.enter = true;
        }
        if d.show_scene() && keys.just_pressed(KeyCode::Space) {
            d.skipped = true;
        }
    }
}

fn refresh_controls(
    deployment: Option<Res<Deployment>>,
    mut tips: Query<&mut SpriteText, With<TipText>>,
    mut controls: Query<(&Act, &mut WidgetState)>,
    mut options: Query<&mut Node, With<OptionsPanel>>,
) {
    let Some(d) = deployment else { return };
    for mut text in &mut tips {
        if text.text != TIPS[d.tip] {
            text.text = TIPS[d.tip].to_owned();
        }
    }
    for mut panel in &mut options {
        let display = if d.options_open {
            Display::Flex
        } else {
            Display::None
        };
        if panel.display != display {
            panel.display = display;
        }
    }
    for (act, mut widget) in &mut controls {
        let enabled = match act {
            Act::Enter => d.phase == Phase::Ready,
            Act::Skip => d.show_scene(),
            _ => continue,
        };
        if enabled == (*widget == WidgetState::Disabled) {
            *widget = if enabled {
                WidgetState::Normal
            } else {
                WidgetState::Disabled
            };
        }
    }
}

const BRIEFING_WIDTH: f32 = 560.0;
const BRIEFING_INSET: f32 = 22.0;
const BRIEFING_BORDER: f32 = 1.0;
const BRIEFING_TEXT_WIDTH: f32 = BRIEFING_WIDTH - 2.0 * (BRIEFING_INSET + BRIEFING_BORDER);

fn briefing_text(theme: &Theme, text: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    // The briefing owns its text width. The text node can already be stretched
    // to that width by the column even when its glyphs still need wrapping.
    sprite_text_styled(
        text,
        size,
        color,
        SpriteTextStyle::role(font_role(theme, size)).wrapped(BRIEFING_TEXT_WIDTH),
    )
}

fn scroll_objectives(
    mut event: On<PointerScroll>,
    mut views: Query<(&ComputedNode, &mut ScrollPosition)>,
    units: Res<MouseScrollPixelsPerLine>,
) {
    let Ok((node, mut pos)) = views.get_mut(event.entity) else {
        return;
    };
    event.propagate(false);
    let max = ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.0);
    pos.0.y = (pos.0.y - event.to_pixels(&units).y).clamp(0.0, max);
}

pub(super) fn spawn_briefing(
    p: &mut ChildSpawnerCommands,
    t: &Theme,
    d: &Deployment,
    info: &LoadInfo,
) {
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(32.0),
            right: Val::Px(32.0),
            width: Val::Px(BRIEFING_WIDTH),
            max_width: Val::Percent(90.0),
            max_height: Val::Percent(84.0),
            overflow: Overflow::clip(),
            border: UiRect::all(Val::Px(BRIEFING_BORDER)),
            padding: UiRect::all(Val::Px(BRIEFING_INSET)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(13.0),
            ..default()
        },
        BackgroundColor(t.panel.with_alpha(0.96)),
        BorderColor::all(t.accent2.with_alpha(0.40)),
    ))
    .with_children(|panel| {
        panel.spawn(briefing_text(t, &info.title, t.title_size, t.title));
        panel.spawn(briefing_text(t, &d.faction, t.heading_size, t.title));
        panel.spawn(briefing_text(t, &d.configuration, t.small_size, t.text));
        spawn_preview(panel, t, d);
        if !info.briefing.is_empty() || !info.objectives.is_empty() {
            panel
                .spawn((
                    Node {
                        max_height: Val::Px(222.0),
                        overflow: Overflow::scroll_y(),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(7.0),
                        ..default()
                    },
                    ScrollPosition::default(),
                ))
                .observe(scroll_objectives)
                .with_children(|mission| {
                    for paragraph in &info.briefing {
                        mission.spawn(briefing_text(t, paragraph, t.small_size, t.text));
                    }
                    if !info.objectives.is_empty() {
                        mission.spawn(briefing_text(t, "Objectives", t.heading_size, t.title));
                        for objective in &info.objectives {
                            mission.spawn(briefing_text(t, objective, t.small_size, t.text));
                        }
                    }
                });
        }
        panel
            .spawn(Node {
                min_height: Val::Px(58.0),
                ..default()
            })
            .with_child((TipText, briefing_text(t, TIPS[d.tip], t.text_size, t.text)));
        panel
            .spawn(Node {
                column_gap: Val::Px(8.0),
                flex_wrap: FlexWrap::Wrap,
                ..default()
            })
            .with_children(|row| {
                row.spawn((Act::Previous, button(t, "Previous tip", 172.0)));
                row.spawn((Act::Next, button(t, "Next tip", 132.0)));
                row.spawn((Act::Skip, button(t, "Skip cinematic", 184.0)));
            });
        panel
            .spawn(Node {
                column_gap: Val::Px(8.0),
                flex_wrap: FlexWrap::Wrap,
                ..default()
            })
            .with_children(|row| {
                row.spawn((Act::Enter, disabled_button(t, "Enter Battle", 204.0)));
                row.spawn((Act::Options, button(t, "Deployment options", 246.0)));
            });
        panel
            .spawn((
                OptionsPanel,
                Node {
                    display: Display::None,
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    ..default()
                },
            ))
            .with_children(|choices| {
                choices.spawn((
                    Preference::Cinematics,
                    toggle(t, "Cinematics", d.options.cinematics, 225.0),
                ));
                choices.spawn((
                    Preference::AutoEntry,
                    toggle(t, "Automatic entry", d.options.auto_entry, 225.0),
                ));
                choices.spawn((
                    Preference::Arrival,
                    toggle(t, "Arrival effects", d.options.arrival, 225.0),
                ));
            });
    });
}

fn spawn_preview(panel: &mut ChildSpawnerCommands, t: &Theme, d: &Deployment) {
    let area = Node {
        width: Val::Percent(100.0),
        height: Val::Px(150.0),
        flex_shrink: 0.0,
        ..default()
    };
    if let Some(preview) = &d.preview {
        panel.spawn((area, ImageNode::new(preview.clone())));
        return;
    }
    if d.map.starts.is_empty() {
        return;
    }
    // Same map coordinates as Instant Action's preview markers if there is no authored image.
    let (lo, hi) = d.map.bounds;
    let fraction = |v: Fixed, min: Fixed, max: Fixed| {
        ((v - min).to_f32() / (max - min).to_f32().max(1.0)).clamp(0.03, 0.94) * 100.0
    };
    panel
        .spawn((area, BackgroundColor(t.track)))
        .with_children(|preview| {
            for start in &d.map.starts {
                preview
                    .spawn(Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(fraction(start.pos.x, lo.x, hi.x)),
                        top: Val::Percent(100.0 - fraction(start.pos.z, lo.z, hi.z)),
                        ..default()
                    })
                    .with_child(kit_text(
                        t,
                        (start.slot as u32 + 1).to_string(),
                        t.small_size,
                        t.accent,
                    ));
            }
        });
}
