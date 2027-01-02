//! Armada II's live and post-match log. The report is assembled from the local
//! match's views and events, without adding gameplay state or commands.

mod report;
mod rules;
mod scoring;
mod stock;
#[cfg(test)]
mod tests;

use bevy::prelude::*;
use sta_content::ContentDb;
use sta_sim::{PlayerId, SimEvent, WorldView};

use crate::app::{AppState, GameSet};
use crate::sim_link::{ContentRes, SimLink, StepSim, SteppedTicks};
use crate::shared::i18n::{Strings, tr};
use crate::shared::ui_profile::UiProfile;
use crate::ui::SEPARATOR;
use crate::ui::theme::{ButtonClicked, Theme, disabled_button, kit_button, kit_text};
use report::{Report, Tab};
pub use report::SavedLog;
use sta_content::admirals_log::individual::{BuildSort, SortKey, scroll_dragged};

const PAGE_ROWS: usize = 8;
/// The rules file the Armada II family parses for the scoring weights; its own includes bring in the
/// scoring header (read from the executable, static, and from data).
const RULES_CONFIG: &str = "RTS_CFG.h";
/// The campaign whose missions end without the log (the original skips the log after a tutorial: read
/// from the executable, static; the id is STA64's campaign table slot name, a lookup name used in code only).
const TUTORIAL_CAMPAIGN: &str = "tutorials";

#[derive(Component, Clone, Copy)]
pub enum OpenLog {
    Current,
    Last,
}

#[derive(Resource, Default)]
pub struct AdmiralsLog {
    current: Option<Report>,
    last: Option<Report>,
    last_campaign: bool,
    /// The log of the save being loaded, until the match's own log is up.
    import: Option<SavedLog>,
    dialog: Option<Dialog>,
    /// Each seat slot's economy total from the last log built, kept for the life of the process.
    economy_totals: scoring::Totals,
    /// The layout file of the last match's mount, which the classic looks draw the log from.
    classic: Option<stock::Classic>,
}

struct Dialog {
    source: OpenLog,
    tab: Tab,
    seat: PlayerId,
    page: usize,
    status: Option<String>,
    /// The Ships screen's filter button (0 shows every ship).
    filter: usize,
    /// What the Build screen is sorted by, and in which direction.
    sort: BuildSort,
    /// How far the current individual screen's list is scrolled, in canvas pixels.
    scroll: i32,
}

/// How far the last drawn individual screen can scroll and how tall its window is, which the scroll
/// buttons need.
#[derive(Resource, Default)]
struct ScrollRange { max: i32, view: i32 }

/// One press of a scroll button, in lines or in windows.
#[derive(Clone, Copy)]
enum Step { Line(i32), Page(i32) }

/// The scroll area of the list on screen, in canvas pixels: its height, where the slider stands in it and how tall the
/// slider is, and how far the list scrolls.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
struct ScrollTrack { height: i32, tab_top: i32, tab_height: i32, max: i32 }

/// A slider held with the pointer: where in the scroll area it was taken, in canvas pixels from the area's top, and
/// how far the list was scrolled then.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Grab { at: f32, scroll: i32 }

/// One frame of dragging the slider. `pointer` is where the pointer is in the scroll area, from its centre in units
/// of its size; `None` when it is not known. Returns the grab to keep and the list's new scroll offset, if it changes.
/// The slider is taken by a press on it and follows the pointer only while the pointer is on the scroll area (read
/// from the executable, static); it is let go when the button is.
fn drag(grab: Option<Grab>, held: bool, pressed_now: bool, pointer: Option<Vec2>, track: &ScrollTrack, scroll: i32) -> (Option<Grab>, Option<i32>) {
    if !held { return (None, None); }
    let Some(pointer) = pointer.filter(|p| p.x.abs() <= 0.5 && p.y.abs() <= 0.5) else { return (grab, None) };
    let at = (pointer.y + 0.5) * track.height as f32;
    match grab {
        None => {
            let on_slider = at >= track.tab_top as f32 && at <= (track.tab_top + track.tab_height) as f32;
            ((pressed_now && on_slider).then_some(Grab { at, scroll }), None)
        }
        Some(taken) => {
            let to = scroll_dragged(taken.scroll, (at - taken.at) as i32, track.height, track.tab_height, track.max);
            (grab, (to != scroll).then_some(to))
        }
    }
}

impl AdmiralsLog {
    pub fn is_open(&self) -> bool { self.dialog.is_some() }
    pub(crate) fn has_current(&self) -> bool { self.current.is_some() }
    pub fn has_last(&self) -> bool { self.last.is_some() }
    pub fn has_campaign(&self) -> bool { self.last_campaign && self.last.is_some() }

    /// The running match's log, as a save keeps it. Right after a load, before the log took it in, the loaded one.
    pub fn saved(&self) -> Option<SavedLog> { self.import.clone().or_else(|| self.current.as_ref().map(Report::save)) }

    /// The match just loaded goes on with `log`.
    pub fn load(&mut self, log: Option<SavedLog>) { self.import = log; }

    pub(crate) fn observe(&mut self, before: &WorldView, after: &WorldView, events: &[SimEvent], content: &ContentDb) {
        if let Some(report) = &mut self.current {
            report.observe(before, after, events, content);
        }
    }

    fn open(&mut self, source: OpenLog) {
        let report = match source {
            OpenLog::Current => &mut self.current,
            OpenLog::Last => &mut self.last,
        };
        if let Some(report) = report {
            report.build(&mut self.economy_totals);
            self.dialog = Some(Dialog { source, tab: Tab::Score, seat: report.local, page: 0, status: None, filter: 0, sort: BuildSort::default(), scroll: 0 });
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

/// A network match records the setup on its peer, not on the local link.
pub fn match_title(link: &SimLink, net: Option<&crate::shared::run::NetSetup>) -> String {
    if let Some(replay) = link.replay() {
        return replay.map.name.clone();
    }
    net.map_or_else(|| "Match".to_owned(), |game| game.map.clone())
}

#[allow(clippy::too_many_arguments)]
fn start(
    mut log: ResMut<AdmiralsLog>,
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    mounted: Option<Res<crate::shared::mounted::Mounted>>,
    net: Option<Res<crate::shared::run::NetSetup>>,
    editing: Option<Res<crate::shared::run::EditorOpen>>,
    authoring: Option<Res<crate::shared::run::AuthoringRun>>,
    mission: Option<Res<crate::shared::mission_run::MissionRun>>,
) {
    log.dialog = None;
    log.current = None;
    let (Some(link), Some(content)) = (link, content) else { return; };
    // Only the Armada II family has the log; a map-editor session never opens it. Multiplayer
    // matches keep one like any other game (read from the executable, static).
    if !content.0.profile().is_armada2() || editing.is_some() || authoring.is_some()
        || link.is_observer() || !link.player().is_player()
    {
        return;
    }
    let profile = content.0.profile();
    log.classic = mounted.as_ref().and_then(|v| sta_content::admirals_log::LogLayout::load(&v.0, profile))
        .map(|layout| stock::Classic { layout: std::sync::Arc::new(layout), profile });
    let cfg = mounted.and_then(|v| sta_content::layered::cfg_h(&v.0, RULES_CONFIG));
    let replay = link.replay();
    let title = match_title(&link, net.as_deref());
    let mut report = Report::new(link.real_curr(), &content.0, title, link.player(), replay, cfg.as_ref());
    report.campaign = mission.is_some();
    if replay.is_none() && let Some(net) = net {
        // A networked link keeps no replay; the seats' races come from the match setup.
        report.set_races(&net.races);
    }
    log.current = Some(report);
}

/// Whether the match that ends now opens no log: a tutorial, or a game left to load another (the
/// original skips the log after the map editor, a load or restart in game, a tutorial and Exit to
/// Windows; the editor has no report and Exit to Windows never leaves the state).
fn skips_log(mission: Option<&crate::shared::mission_run::MissionRun>, loading: bool) -> bool {
    loading || mission.is_some_and(|m| m.campaign == TUTORIAL_CAMPAIGN)
}

fn finish(
    mut log: ResMut<AdmiralsLog>,
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    mission: Option<Res<crate::shared::mission_run::MissionRun>>,
    loading: Option<Res<crate::shared::saves::LoadPending>>,
    state: Option<Res<State<AppState>>>,
) {
    log.dialog = None;
    log.import = None;
    let (Some(mut report), Some(link), Some(content)) = (log.current.take(), link, content) else { return; };
    if skips_log(mission.as_deref(), loading.is_some()) { return; }
    report.refresh(link.real_curr(), &content.0, true);
    let is_campaign = mission.is_some();
    let result = if let Some(mission) = mission {
        mission.outcome.as_ref().map(|result| if result.won { "Victory" } else { "Defeat" })
    } else {
        crate::shared::outcome::verdict(link.real_curr(), link.player()).map(|result| match result {
            crate::shared::outcome::Verdict::Victory => "Victory",
            crate::shared::outcome::Verdict::Defeat => "Defeat",
        })
    };
    report.result = Some(result.unwrap_or("Abandoned"));
    report.mark_winners(result.map(|r| r == "Victory"));
    log.last = Some(report);
    log.last_campaign = is_campaign;
    // Every game that ends opens the log, won, lost or quit to the main menu (the last INTERIM: the
    // original's menu path was not traced button by button). The dialog overlays whatever screen the
    // front end shows next, such as a campaign debrief.
    if state.is_some_and(|state| *state.get() == AppState::FrontEnd) {
        log.open(OpenLog::Last);
    }
}

#[derive(Component, Clone, Copy)]
enum Action { Tab(Tab), Seat(PlayerId), Page(isize), Filter(usize), Sort(SortKey), Scroll(Step), Export, Done }

/// Where the log's window stands: over the menus and pages of a match and of the front end.
pub const LOG_Z: i32 = 980;

#[derive(Component)]
struct LogRoot;

#[allow(clippy::too_many_arguments)]
fn input(
    mut log: ResMut<AdmiralsLog>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut clicks: MessageReader<ButtonClicked>,
    opens: Query<&OpenLog>,
    actions: Query<&Action>,
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    range: Res<ScrollRange>,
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
            Action::Tab(tab) => { dialog.tab = tab; dialog.page = 0; dialog.scroll = 0; }
            Action::Seat(seat) => { dialog.seat = seat; dialog.page = 0; dialog.scroll = 0; }
            Action::Filter(filter) => { dialog.filter = filter; dialog.scroll = 0; }
            Action::Sort(key) => { dialog.sort = dialog.sort.pressed(key); dialog.scroll = 0; }
            Action::Scroll(step) => {
                let delta = match step {
                    Step::Line(n) => n * sta_content::admirals_log::individual::LINE_HEIGHT,
                    Step::Page(n) => n * range.view,
                };
                dialog.scroll = dialog.scroll.saturating_add(delta).clamp(0, range.max);
            }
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

/// Moves the list with the slider while it is held.
fn drag_slider(
    mut log: ResMut<AdmiralsLog>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    tracks: Query<(&ScrollTrack, &bevy::ui::RelativeCursorPosition)>,
    mut grab: Local<Option<Grab>>,
) {
    let Some(mouse) = mouse else { return };
    let Some(scroll) = log.dialog.as_ref().map(|d| d.scroll) else { *grab = None; return };
    // The list is drawn anew after every step, and its new scroll area knows the pointer a frame later: the grab stays.
    let Some((track, pointer)) = tracks.iter().next() else {
        if !mouse.pressed(MouseButton::Left) { *grab = None; }
        return;
    };
    let (kept, to) = drag(*grab, mouse.pressed(MouseButton::Left), mouse.just_pressed(MouseButton::Left), pointer.normalized, track, scroll);
    *grab = kept;
    // Only a step writes to the log: every write draws the dialog anew.
    if let Some(to) = to && let Some(dialog) = log.dialog.as_mut() { dialog.scroll = to; }
}

fn export(report: &Report) -> std::io::Result<std::path::PathBuf> {
    let dir = crate::shared::user_dirs::data_dir().ok_or_else(|| std::io::Error::other("No user data folder"))?;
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

/// What the classic look's draw reads besides the log.
#[derive(bevy::ecs::system::SystemParam)]
struct ClassicParams<'w, 's> {
    profile: Option<Res<'w, UiProfile>>,
    strings: Option<Res<'w, Strings>>,
    colours: Option<Res<'w, crate::shared::team_colours::TeamColours>>,
    mounted: Option<Res<'w, crate::shared::mounted::Mounted>>,
    images: Option<ResMut<'w, Assets<Image>>>,
    art: ResMut<'w, stock::LogArt>,
    window: Query<'w, 's, &'static Window, With<bevy::window::PrimaryWindow>>,
    scale: Option<Res<'w, UiScale>>,
    range: ResMut<'w, ScrollRange>,
    /// The window size and look of the last draw.
    last: Local<'s, Option<(Vec2, bool)>>,
}

fn draw(mut commands: Commands, log: Res<AdmiralsLog>, theme: Res<Theme>, roots: Query<Entity, With<LogRoot>>, state: Res<State<AppState>>, mut classic: ClassicParams) {
    let avail = classic.window.single().map_or(Vec2::ZERO, |w| w.size() / classic.scale.as_ref().map_or(1.0, |s| s.0));
    let stock_look = classic.profile.as_deref().is_some_and(|p| p.is_stock()) && log.classic.is_some();
    let shape = Some((avail, stock_look));
    if !log.is_changed() && !theme.is_changed() && !state.is_changed() && !roots.is_empty() && *classic.last == shape { return; }
    *classic.last = shape;
    for root in &roots { commands.entity(root).despawn(); }
    let Some((report, dialog)) = log.report() else { return; };
    if !matches!(state.get(), AppState::InGame | AppState::FrontEnd) { return; }
    // The classic looks draw the layout-driven log; Native and the Remaster look keep the themed dialog.
    if stock_look && let Some(layout) = &log.classic {
        let colours = classic.colours.as_deref().cloned().unwrap_or_default();
        let mut frame = stock::Frame {
            theme: &theme, strings: classic.strings.as_deref(), colours: &colours,
            vfs: classic.mounted.as_deref().map(|m| &m.0), images: classic.images.as_deref_mut(), art: &mut classic.art, avail,
        };
        let (max, view) = stock::draw(&mut commands, report, dialog, layout, &mut frame);
        if (classic.range.max, classic.range.view) != (max, view) { *classic.range = ScrollRange { max, view }; }
        return;
    }
    let t = &theme;
    let rows = report.rows(dialog.tab, dialog.seat);
    let pages = rows.len().div_ceil(PAGE_ROWS).max(1);
    let page = dialog.page.min(pages - 1);
    commands.spawn((
        LogRoot, GlobalZIndex(LOG_Z), bevy::picking::Pickable { should_block_lower: true, is_hoverable: false },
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
            p.spawn(text(t, format!("{}{SEPARATOR}{}{SEPARATOR}{}", report.title, report.duration(), tr(report.result.unwrap_or("In progress")))));
            p.spawn(buttons_row()).with_children(|tabs| {
                for tab in Tab::ALL {
                    button(tabs, t, &tr(tab.title()), 92., Action::Tab(tab), tab == dialog.tab);
                }
            });
            if dialog.tab != Tab::Score {
                p.spawn(buttons_row()).with_children(|seats| {
                    for (id, label) in report.labelled_seats() {
                        button(seats, t, &label, 150., Action::Seat(id), id == dialog.seat);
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

/// Install art belongs to the mount it was read from.
fn forget_art(mounted: Option<Res<crate::shared::mounted::Mounted>>, mut art: ResMut<stock::LogArt>) {
    if mounted.is_some_and(|m| m.is_changed()) { art.clear(); }
}

/// The log follows every tick the link ran this frame.
fn follow_ticks(mut ticks: ResMut<SteppedTicks>, mut log: ResMut<AdmiralsLog>, content: Option<Res<ContentRes>>) {
    if log.import.is_some() && log.has_current() && let Some(content) = &content {
        let log = &mut *log;
        if let (Some(saved), Some(report)) = (log.import.take(), &mut log.current) {
            report.restore(&saved, &content.0);
            // Ticks of the world the save replaced.
            let first = ticks.0.iter().position(|t| t.before.tick == report.tick).unwrap_or(ticks.0.len());
            ticks.0.drain(..first);
        }
    }
    if ticks.0.is_empty() {
        return;
    }
    let ticks = std::mem::take(&mut ticks.0);
    let Some(content) = content else { return };
    if !log.has_current() {
        return;
    }
    for tick in ticks {
        log.observe(&tick.before, &tick.after, &tick.events, &content.0);
    }
}

pub struct AdmiralsLogPlugin;

impl Plugin for AdmiralsLogPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AdmiralsLog>()
            .init_resource::<stock::LogArt>()
            .init_resource::<ScrollRange>()
            .add_systems(Update, (forget_art, stock::press_art).in_set(GameSet::Ui))
            .add_systems(OnEnter(AppState::InGame), start)
            .add_systems(OnExit(AppState::InGame), finish)
            .init_resource::<SteppedTicks>()
            .add_systems(Update, follow_ticks.in_set(GameSet::SimLink).after(StepSim))
            // On Escape the pause menu must see that its overlay still owns the key.
            .add_systems(Update, input.in_set(GameSet::Ui).in_set(crate::app::UiStep::MatchLog))
            .add_systems(Update, drag_slider.in_set(GameSet::Ui).after(input).before(draw))
            .add_systems(Update, draw.in_set(GameSet::Ui).after(input));
    }
}
