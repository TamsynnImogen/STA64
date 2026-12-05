//! Armada II's live and post-match log. The report is assembled from the local
//! match's views and events, without adding gameplay state or commands.

mod report;
#[cfg(test)]
mod tests;

use bevy::prelude::*;
use sta_content::{ContentDb, Profile};
use sta_sim::{PlayerId, SimEvent, WorldView};

use crate::app::{AppState, GameSet};
use crate::sim_link::{ContentRes, SimLink};
use crate::ui::i18n::tr;
use crate::ui::theme::{ButtonClicked, Theme, disabled_button, kit_button, kit_text};
use report::{Report, Tab};

const PAGE_ROWS: usize = 8;
// Armada II loads Admiral’s Log scoring weights from this file (read from stock data).
const SCORING_CONFIG: &str = "ADLOG_CFG.h";

#[derive(Component, Clone, Copy)]
pub(crate) enum OpenLog {
    Current,
    Last,
}

#[derive(Resource, Default)]
pub(crate) struct AdmiralsLog {
    current: Option<Report>,
    last: Option<Report>,
    last_campaign: bool,
    dialog: Option<Dialog>,
}

struct Dialog {
    source: OpenLog,
    tab: Tab,
    seat: PlayerId,
    page: usize,
    status: Option<String>,
}

impl AdmiralsLog {
    pub(crate) fn is_open(&self) -> bool { self.dialog.is_some() }
    pub(crate) fn has_current(&self) -> bool { self.current.is_some() }
    pub(crate) fn has_last(&self) -> bool { self.last.is_some() }
    pub(crate) fn has_campaign(&self) -> bool { self.last_campaign && self.last.is_some() }

    pub(crate) fn observe(&mut self, before: &WorldView, after: &WorldView, events: &[SimEvent], content: &ContentDb) {
        if let Some(report) = &mut self.current {
            report.observe(before, after, events, content);
        }
    }

    fn open(&mut self, source: OpenLog) {
        let report = match source {
            OpenLog::Current => &self.current,
            OpenLog::Last => &self.last,
        };
        if let Some(report) = report {
            self.dialog = Some(Dialog { source, tab: Tab::Score, seat: report.local, page: 0, status: None });
        }
    }

    fn report(&self) -> Option<(&Report, &Dialog)> {
        let dialog = self.dialog.as_ref()?;
        let report = match dialog.source {
            OpenLog::Current => self.current.as_ref()?,
            OpenLog::Last => self.last.as_ref()?,
        };
        Some((report, dialog))
    }
}

fn start(
    mut log: ResMut<AdmiralsLog>,
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    mounted: Option<Res<crate::viewer::Mounted>>,
    net: Option<Res<crate::game::net_match::NetGame>>,
    editing: Option<Res<crate::editor::Editing>>,
    authoring: Option<Res<crate::editor::AuthoringRun>>,
) {
    log.dialog = None;
    log.current = None;
    let (Some(link), Some(content)) = (link, content) else { return; };
    if content.0.profile() != Profile::Sta2Classic || net.is_some() || editing.is_some() || authoring.is_some()
        || link.is_observer() || !link.player().is_player()
    {
        return;
    }
    let Some(replay) = link.replay() else { return; };
    let cfg = mounted.and_then(|v| v.0.read(SCORING_CONFIG)).and_then(Result::ok);
    let cfg = cfg.as_deref().map(sta_content::strings::decode_text);
    log.current = Some(Report::new(link.real_curr(), &content.0, replay.map.name.clone(), link.player(), Some(replay), cfg.as_deref()));
}

fn finish(
    mut log: ResMut<AdmiralsLog>,
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    mission: Option<Res<crate::game::mission_host::MissionRun>>,
    state: Option<Res<State<AppState>>>,
) {
    log.dialog = None;
    let (Some(mut report), Some(link), Some(content)) = (log.current.take(), link, content) else { return; };
    report.refresh(link.real_curr(), &content.0, true);
    let is_campaign = mission.is_some();
    let result = if let Some(mission) = mission {
        mission.outcome.as_ref().map(|result| if result.won { "Victory" } else { "Defeat" })
    } else {
        crate::game::verdict(link.real_curr(), link.player()).map(|result| match result {
            crate::game::Verdict::Victory => "Victory",
            crate::game::Verdict::Defeat => "Defeat",
        })
    };
    report.result = Some(result.unwrap_or("Abandoned"));
    log.last = Some(report);
    log.last_campaign = is_campaign;
    // Campaign progression still owns its debrief screen. Instant Action
    // opens its completed report once the player accepts the match result.
    if !is_campaign && result.is_some() && state.is_some_and(|state| *state.get() == AppState::FrontEnd) {
        log.open(OpenLog::Last);
    }
}

#[derive(Component, Clone, Copy)]
enum Action { Tab(Tab), Seat(PlayerId), Page(isize), Export, Done }

#[derive(Component)]
struct LogRoot;

fn input(
    mut log: ResMut<AdmiralsLog>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut clicks: MessageReader<ButtonClicked>,
    opens: Query<&OpenLog>,
    actions: Query<&Action>,
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
) {
    if log.is_open() && keys.as_ref().is_some_and(|keys| keys.just_pressed(KeyCode::Escape)) {
        log.dialog = None;
        clicks.clear();
        return;
    }
    for ButtonClicked(entity) in clicks.read() {
        if !log.is_open() && let Ok(&source) = opens.get(*entity) {
            if matches!(source, OpenLog::Current)
                && let (Some(report), Some(link), Some(content)) = (&mut log.current, &link, &content)
            {
                report.refresh(link.real_curr(), &content.0, false);
            }
            log.open(source);
            continue;
        }
        let Ok(&action) = actions.get(*entity) else { continue; };
        let Some((report, dialog)) = log.report() else { continue; };
        let pages = report.rows(dialog.tab, dialog.seat).len().div_ceil(PAGE_ROWS).max(1);
        let saved = matches!(action, Action::Export).then(|| export(report));
        let dialog = log.dialog.as_mut().expect("open dialog");
        match action {
            Action::Tab(tab) => { dialog.tab = tab; dialog.page = 0; }
            Action::Seat(seat) => { dialog.seat = seat; dialog.page = 0; }
            Action::Page(delta) => { dialog.page = dialog.page.saturating_add_signed(delta).min(pages - 1); }
            Action::Export => {
                dialog.status = saved.map(|result| match result {
                    Ok(path) => format!("{} {}", tr("Saved to"), path.display()),
                    Err(e) => format!("{} {e}", tr("Could not save the log.")),
                });
            }
            Action::Done => log.dialog = None,
        }
    }
}

fn export(report: &Report) -> std::io::Result<std::path::PathBuf> {
    let dir = crate::platform::data_dir().ok_or_else(|| std::io::Error::other("No user data folder"))?;
    let suffix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    let path = dir.join("admirals-log").join(format!("log-{suffix}-{}.txt", std::process::id()));
    crate::ui::settings::write_atomic(&path, &report.text())?;
    Ok(path)
}

type Box_<'a> = ChildSpawnerCommands<'a>;

fn buttons_row() -> Node {
    Node { flex_wrap: FlexWrap::Wrap, column_gap: px(6), row_gap: px(4), ..default() }
}

fn text(theme: &Theme, label: impl Into<String>) -> impl Bundle {
    kit_text(theme, label, theme.small_size, theme.text)
}

fn button(parent: &mut Box_, theme: &Theme, label: &str, width: f32, action: Action, active: bool) {
    if active {
        parent.spawn(disabled_button(theme, label, width));
    } else {
        parent.spawn((kit_button(theme, label, width), action));
    }
}

fn chart(parent: &mut Box_, theme: &Theme, report: &Report, seat: PlayerId) {
    let mut samples: Vec<_> = report.samples(seat).rev().take(40).collect();
    samples.reverse();
    if samples.is_empty() { return; }
    let highest = samples.iter().map(|(_, count)| *count).max().unwrap_or(1).max(1);
    parent.spawn(Node { width: percent(100), height: px(76), align_items: AlignItems::FlexEnd, column_gap: px(2), ..default() })
        .with_children(|bars| {
            for (_, count) in samples {
                bars.spawn((Node { flex_grow: 1., height: percent(count as f32 * 100. / highest as f32), ..default() }, BackgroundColor(theme.accent2)));
            }
        });
}

fn draw(mut commands: Commands, log: Res<AdmiralsLog>, theme: Res<Theme>, roots: Query<Entity, With<LogRoot>>, state: Res<State<AppState>>) {
    if !log.is_changed() && !theme.is_changed() && !state.is_changed() && !roots.is_empty() { return; }
    for root in &roots { commands.entity(root).despawn(); }
    let Some((report, dialog)) = log.report() else { return; };
    if !matches!(state.get(), AppState::InGame | AppState::FrontEnd) { return; }
    let t = &theme;
    let rows = report.rows(dialog.tab, dialog.seat);
    let pages = rows.len().div_ceil(PAGE_ROWS).max(1);
    let page = dialog.page.min(pages - 1);
    commands.spawn((
        LogRoot, GlobalZIndex(980), bevy::picking::Pickable { should_block_lower: true, is_hoverable: false },
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100),
            align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() },
        BackgroundColor(Color::srgba(0., 0., 0., 0.75)),
    )).with_children(|root| {
        root.spawn((
            Node { width: percent(94), max_width: px(1000), max_height: percent(96), overflow: Overflow::clip(),
                padding: UiRect::all(px(16)), border: UiRect::all(px(2)),
                flex_direction: FlexDirection::Column, row_gap: px(8), ..default() },
            BorderColor::all(t.accent2), BackgroundColor(t.panel),
        )).with_children(|p| {
            p.spawn(kit_text(t, tr("Admiral’s Log"), t.title_size, t.title));
            p.spawn(text(t, format!("{} · {} · {}", report.title, report.duration(), tr(report.result.unwrap_or("In progress")))));
            p.spawn(buttons_row()).with_children(|tabs| {
                for tab in Tab::ALL {
                    button(tabs, t, &tr(tab.title()), 92., Action::Tab(tab), tab == dialog.tab);
                }
            });
            if dialog.tab != Tab::Score {
                p.spawn(buttons_row()).with_children(|seats| {
                    for (id, label) in report.seats() {
                        button(seats, t, label, 150., Action::Seat(id), id == dialog.seat);
                    }
                });
            }
            if dialog.tab == Tab::Timeline {
                p.spawn(text(t, tr("Ships and stations over time")));
                chart(p, t, report, dialog.seat);
            }
            p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(3), margin: UiRect::vertical(px(4)), min_height: px(22), overflow: Overflow::scroll_y(), ..default() })
                .with_children(|table| {
                    if rows.is_empty() { table.spawn(text(t, tr("No entries yet"))); }
                    for (label, detail) in rows.iter().skip(page * PAGE_ROWS).take(PAGE_ROWS) {
                        table.spawn((
                            Node { justify_content: JustifyContent::SpaceBetween, column_gap: px(8),
                                padding: UiRect::horizontal(px(8)), ..default() },
                            BackgroundColor(t.accent2.with_alpha(0.13)),
                        )).with_children(|r| {
                            r.spawn(text(t, label.clone()));
                            r.spawn(text(t, detail.clone()));
                        });
                    }
                });
            p.spawn(buttons_row()).with_children(|footer| {
                if pages > 1 {
                    button(footer, t, &tr("Previous"), 108., Action::Page(-1), page == 0);
                    footer.spawn(text(t, format!("{} / {pages}", page + 1)));
                    button(footer, t, &tr("Next"), 92., Action::Page(1), page + 1 == pages);
                }
                button(footer, t, &tr("Save to text"), 145., Action::Export, false);
                button(footer, t, &tr("Done"), 100., Action::Done, false);
            });
            if let Some(status) = &dialog.status {
                p.spawn(text(t, status.clone()));
            }
        });
    });
}

pub(crate) struct AdmiralsLogPlugin;

impl Plugin for AdmiralsLogPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AdmiralsLog>()
            .add_systems(OnEnter(AppState::InGame), start)
            .add_systems(OnExit(AppState::InGame), finish)
            // On Escape the pause menu must see that its overlay still owns the key.
            .add_systems(Update, input.in_set(GameSet::Ui).after(crate::game::flow::leave_keys))
            .add_systems(Update, draw.in_set(GameSet::Ui).after(input));
    }
}
