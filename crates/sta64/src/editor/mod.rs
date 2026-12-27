//! Local map authoring. The live view, camera and simulation stay in place
//! when switching between editing and normal play.

mod document;
mod history;
mod inspector;
mod map_settings;
pub(crate) mod new_map;
mod palette;
mod panel;
mod planets;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use bevy::{input::InputSystems, prelude::*};
use sta_sim::source::PlacementEdit;
use sta_sim::{EntityId, Fixed, PlayerId, Vec3 as SimVec3};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod gesture_tests;
#[cfg(test)]
mod tilt_tests;

pub(crate) use document::Document;
use palette::{EntryKind, Palette};

use crate::app::{AppState, GameSet, InputStep};
use crate::frontend::loading::{LoadInfo, LoadProgress, LoadReport, LoadStage};
use crate::input::orders::{Aim, GroundAt};
use crate::input::select::{Drag, Targetable, unit_under_where};
use crate::map::{MapBrowser, MapSeat};
use crate::render::units::{EditedPoses, EditedRotation};
use crate::shared::run::EditorOpen;
use crate::sim_link::{CommandQueue, ContentRes, Selection, SelectionChanged, SimLink};
use crate::ui::hud::HudState;
use crate::shared::notices::{Notice, Severity};
use crate::ui::theme::{ButtonClicked, Checkbox, Dropdown, TextField};
use crate::shared::mounted::Mounted;

use crate::shared::run::AuthoringRun;

#[derive(Message)]
pub(crate) struct OpenMap(pub String);

#[derive(Resource)]
pub(crate) struct EditorLoad {
    pub path: String,
    frames: u32,
    requested: bool,
}

impl EditorLoad {
    pub(crate) fn requested(&self) -> bool {
        self.requested
    }
}

#[derive(Resource, Clone)]
pub(crate) struct AuthoredIds(pub BTreeMap<EntityId, usize>);

#[derive(Default, Resource)]
pub(crate) struct Editing {
    previous_fog: bool,
    palette: Palette,
    // Keep the HUD table for the editing session, including the original
    // values against which inspector drafts are compared on Apply.
    strings: std::sync::Arc<sta_content::StringTable>,
    directory: Vec<usize>,
    /// The team used for placement, with zero reserved for neutral objects.
    placement_team: u8,
    shortcut: Option<Shortcut>,
    gesture: Option<MoveGesture>,
    marquee: Option<Vec2>,
    last_click: Option<(EntityId, Vec2, f64)>,
    inspected: Option<EntityId>,
    inspector_error: String,
    map_settings: bool,
    history: history::History,
    clipboard: Option<(String, sta_sim::PlayerId)>,
    status: String,
}

// Armada II and Fleet Ops use the authored menu slot at every level (static).
const PALETTE_KEYS: [KeyCode; palette::ENTRY_COUNT] = [
    KeyCode::F1, KeyCode::F2, KeyCode::F3, KeyCode::F4, KeyCode::F5, KeyCode::F6,
    KeyCode::F7, KeyCode::F8, KeyCode::F9, KeyCode::F10, KeyCode::F11, KeyCode::F12,
];
const CLICK_RADIUS: f32 = 6.0;
const DOUBLE_CLICK_SECONDS: f64 = 0.4;

struct MoveGesture {
    id: EntityId,
    start: Vec2,
    offset: Option<SimVec3>,
    dragging: bool,
    preview: Option<SimVec3>,
}

impl MoveGesture {
    fn update(&mut self, aim: Option<crate::input::select::AimState>, bounds: Option<&crate::ui::hud::ghost::PlacementBounds>) {
        self.preview = None;
        let Some(aim) = aim else { return };
        self.dragging |= aim.cursor.distance(self.start) > CLICK_RADIUS;
        if !self.dragging { return }
        let Some(offset) = self.offset else { return };
        let Some(pointer) = GroundAt::Ray(aim.ray).on_plane(offset.y.to_f32()) else { return };
        let pointer = SimVec3::from_f32(pointer.to_array());
        let position = SimVec3::from_f32([
            pointer.x.to_f32() + offset.x.to_f32(),
            pointer.y.to_f32(),
            pointer.z.to_f32() + offset.z.to_f32(),
        ]);
        if let Some((lo, hi)) = bounds.and_then(|bounds| bounds.0)
            && (position.x < lo.x || position.x > hi.x || position.z < lo.z || position.z > hi.z)
        {
            return;
        }
        self.preview = Some(position);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shortcut {
    Entry(usize),
    Back,
    Cancel,
    CycleTeam(i8),
}

pub(crate) fn canvas_input_free(editing: Option<Res<Editing>>) -> bool {
    editing.is_none_or(|editing| editing.inspected.is_none() && !editing.map_settings)
}

/// Tell the renderer where and how the editor draws units when that differs from the simulation: the unit being
/// dragged, and those whose map record has a pitch or a roll.
fn share_poses(editing: Option<Res<Editing>>, document: Option<Res<Document>>, ids: Option<Res<AuthoredIds>>, mut poses: ResMut<EditedPoses>) {
    let Some(editing) = editing else {
        if poses.position.is_some() || !poses.rotation.is_empty() {
            *poses = EditedPoses::default();
        }
        return;
    };
    poses.position = editing.preview();
    poses.rotation.clear();
    let (Some(document), Some(ids)) = (document, ids) else { return };
    for (&unit, &object) in &ids.0 {
        if let Some(rotation) = document.object(object).and_then(edited_rotation) {
            poses.rotation.insert(unit, rotation);
        }
    }
}

fn edited_rotation(object: &sta_bzn::MapObject) -> Option<EditedRotation> {
    let [_, pitch, roll] = inspector::angles(Some(object), (Fixed::ZERO, Fixed::ONE));
    if pitch.abs() < LEVEL_DEGREES && roll.abs() < LEVEL_DEGREES {
        return None;
    }
    if pitch.abs() > 90.0 - LEVEL_DEGREES {
        // Straight up or down, yaw and roll are one angle: only the matrix has both.
        return Some(EditedRotation::Whole(crate::render::model_scene::to_bevy(&sta_assets::a2fmt::Matrix34 { m: object.transform }).rotation));
    }
    // The map's axes are mirrored in z, which turns the pitch's sign but not the roll's.
    Some(EditedRotation::Attitude([-pitch.to_radians(), roll.to_radians()]))
}

/// Angles below this are rounding left by reading them back from the matrix.
const LEVEL_DEGREES: f32 = 0.01;

impl Editing {
    /// The unit being dragged, and where to.
    fn preview(&self) -> Option<(EntityId, SimVec3)> {
        self.gesture.as_ref().and_then(|gesture| Some((gesture.id, gesture.preview?)))
    }

    #[cfg(test)]
    fn preview_position(&self, id: EntityId) -> Option<SimVec3> {
        self.preview().filter(|(unit, _)| *unit == id).map(|(_, at)| at)
    }
}

// Copies are editable from this picker regardless of the current mount. Keep
// them out of the playable map catalogues and the installed mod directories.
fn save_folder() -> Option<PathBuf> {
    crate::shared::user_dirs::data_dir().map(|p| p.join("bzn"))
}

pub(crate) fn saved_map_paths() -> Vec<String> {
    let Some(folder) = save_folder() else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut paths: Vec<_> = entries.flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| supported_name(name))
        .map(|name| format!("saved:{name}"))
        .collect();
    paths.sort();
    paths
}

fn supported_name(name: &str) -> bool {
    name.ends_with(".bzn") || name.ends_with(".sol")
}

pub(crate) fn map_stem(path: &str) -> Option<&str> {
    let file = Path::new(path.strip_prefix("saved:").unwrap_or(path));
    file.file_stem()?.to_str()
}

fn saved_map_file(path: &str) -> Result<PathBuf, String> {
    let name = path.strip_prefix("saved:").ok_or("Invalid saved map name")?;
    if Path::new(name).file_name().and_then(|file| file.to_str()) != Some(name) || name.contains(['/', '\\', ':']) || !supported_name(name) {
        return Err("Invalid saved map name".into());
    }
    let folder = save_folder().ok_or("The user data directory is unavailable")?;
    Ok(folder.join(name))
}

pub(crate) fn read_map(vfs: &sta_vfs::Vfs, path: &str) -> Result<Vec<u8>, String> {
    if let Some(spec) = path.strip_prefix("new:") {
        return new_map::bytes(spec);
    }
    if path.starts_with("saved:") {
        let file = saved_map_file(path)?;
        if !file.symlink_metadata().is_ok_and(|meta| meta.file_type().is_file()) {
            return Err(format!("{path} is not a saved map"));
        }
        return std::fs::read(file).map_err(|e| e.to_string());
    }
    if !path.starts_with("bzn/") || !supported_name(path) {
        return Err("Choose a BZN or SOL map from the map list".into());
    }
    vfs.read(path).ok_or_else(|| format!("{path} not found"))?.map_err(|e| e.to_string())
}

pub(crate) struct EditorPlugin;

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<OpenMap>()
            .add_systems(OnEnter(AppState::FrontEnd), clear)
            .add_systems(PreUpdate, palette_shortcut.after(InputSystems)
                .run_if(resource_exists::<Editing>).run_if(in_state(AppState::InGame)))
            .add_systems(Update, draw_marquee.in_set(GameSet::Ui).run_if(resource_exists::<Editing>))
            .add_systems(Update, open_map.in_set(GameSet::Ui).after(crate::frontend::screens::on_buttons).run_if(in_state(AppState::FrontEnd)))
            .add_systems(Update, load_map.in_set(GameSet::Ui).after(crate::map::MapRebuild).run_if(in_state(AppState::Loading)))
            .add_systems(Update, toggle_key.in_set(GameSet::Input).in_set(InputStep::EditorKey)
                .before(crate::input::select::select).run_if(in_state(AppState::InGame))
                .run_if(crate::shared::run::menu_closed)
                .run_if(crate::shared::text_entry::game_input_free)
                .run_if(not(crate::shared::run::cutscene_running)))
            .add_systems(Update, tools.in_set(GameSet::Input)
                // A menu opened this frame takes the click.
                .after_weak(InputStep::MenuKey).after(toggle_key).after(crate::input::orders::aim)
                .run_if(resource_exists::<Editing>).run_if(in_state(AppState::InGame))
                .run_if(crate::shared::run::menu_closed).run_if(crate::shared::text_entry::game_input_free))
            .add_systems(Update, planets::attach.in_set(GameSet::Interpolate)
                .after(crate::render::units::sync_units).before(crate::render::units::attach_models)
                .run_if(resource_exists::<Document>).run_if(resource_exists::<AuthoredIds>)
                .run_if(resource_exists::<crate::render::units::UnitModels>)
                .run_if(resource_exists::<Assets<crate::render::planet::PlanetMaterial>>))
            .init_resource::<EditedPoses>()
            .add_systems(Update, share_poses.in_set(GameSet::Interpolate).before(crate::render::units::place))
            .add_systems(Update, (panel::draw, panel::inspector_grid_update, panel::inspector_error).chain().in_set(GameSet::Ui));
    }
}

fn clear(mut commands: Commands) {
    commands.remove_resource::<EditorLoad>();
    commands.remove_resource::<Editing>();
    commands.remove_resource::<EditorOpen>();
    commands.remove_resource::<Document>();
    commands.remove_resource::<AuthoredIds>();
    commands.remove_resource::<AuthoringRun>();
}

fn open_map(
    mut requests: MessageReader<OpenMap>,
    mut commands: Commands,
    mut next: ResMut<NextState<AppState>>,
    info: Option<ResMut<LoadInfo>>,
    progress: Option<ResMut<LoadProgress>>,
) {
    let Some(OpenMap(path)) = requests.read().last() else { return };
    if let Some(mut info) = info {
        *info = LoadInfo { kicker: "Map editor".into(), title: map_stem(path).unwrap_or(path).into(), ..default() };
    }
    if let Some(mut progress) = progress {
        progress.begin();
    }
    commands.insert_resource(MapSeat(Some(0)));
    commands.insert_resource(AuthoringRun);
    commands.insert_resource(EditorLoad { path: path.clone(), frames: 0, requested: false });
    next.set(AppState::Loading);
}

#[allow(clippy::too_many_arguments)]
fn load_map(
    editing: Option<ResMut<EditorLoad>>,
    browser: Option<ResMut<MapBrowser>>,
    progress: Option<ResMut<LoadProgress>>,
    mut next: ResMut<NextState<AppState>>,
    link: Option<ResMut<SimLink>>,
    document: Option<Res<Document>>,
    mount: Option<Res<Mounted>>,
    strings: Option<Res<crate::shared::i18n::Strings>>,
    mut commands: Commands,
    mut notices: MessageWriter<Notice>,
) {
    let Some(mut request) = editing else { return };
    let Some(mut browser) = browser else {
        next.set(AppState::FrontEnd);
        return;
    };
    request.frames += 1;
    if !request.requested {
        if request.frames >= crate::game::flow::LEAD_FRAMES {
            request.requested = true;
            request.frames = 0;
            browser.dirty = true;
            // Hold tick zero before the map builder publishes the link.
            commands.init_resource::<Editing>();
            commands.init_resource::<EditorOpen>();
        }
        return;
    }
    if browser.dirty {
        return;
    }
    let Some(mut link) = link.filter(|_| document.is_some_and(|doc| doc.path == request.path)) else {
        notices.write(Notice::new(Severity::Bad, format!("Cannot edit {}: {}", request.path, browser.info.replace('\n', " "))));
        next.set(AppState::FrontEnd);
        return;
    };
    if let Some(mut p) = progress {
        if !p.is_complete() {
            for stage in LoadStage::ALL {
                p.report(&LoadReport::finished(stage));
            }
        }
        if p.is_active() {
            return;
        }
    }
    commands.insert_resource(begin_editing(&mut link, mount.as_deref(), strings.as_deref()));
    commands.insert_resource(EditorOpen);
    commands.remove_resource::<EditorLoad>();
    next.set(AppState::InGame);
}

fn begin_editing(link: &mut SimLink, mount: Option<&Mounted>, strings: Option<&crate::shared::i18n::Strings>) -> Editing {
    let previous_fog = link.fog_lifted();
    link.set_fog_lifted(true);
    let player = link.player();
    let placement_team = if player.is_player() { player.0 + 1 } else { 0 };
    let strings = strings.map(|s| s.game_table()).unwrap_or_default();
    Editing { previous_fog, placement_team, strings, palette: mount.map_or_else(Palette::default, |v| Palette::load(&v.0)), ..default() }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn toggle_key(
    keys: Res<ButtonInput<KeyCode>>,
    mut clicked: MessageReader<ButtonClicked>,
    actions: Query<&panel::Act>,
    editing: Option<Res<Editing>>,
    net: Option<Res<crate::game::net_match::NetGame>>,
    mount: Option<Res<Mounted>>,
    strings: Option<Res<crate::shared::i18n::Strings>>,
    link: Option<ResMut<SimLink>>,
    mut selection: ResMut<Selection>,
    mut changed: MessageWriter<SelectionChanged>,
    mut queue: ResMut<CommandQueue>,
    drag: Option<ResMut<Drag>>,
    hud: Option<ResMut<HudState>>,
    mut commands: Commands,
) {
    let play = clicked.read().any(|ButtonClicked(e)| actions.get(*e).is_ok_and(|a| matches!(a, panel::Act::Play)));
    let toggle = editor_chord(&keys, KeyCode::KeyE);
    if !(toggle || play) || net.is_some() {
        return;
    }
    let Some(mut link) = link else { return };
    if !link.can_edit_placements() {
        return;
    }
    if let Some(playing) = editing {
        link.set_fog_lifted(playing.previous_fog);
        commands.remove_resource::<Editing>();
        commands.remove_resource::<EditorOpen>();
    } else {
        commands.insert_resource(begin_editing(&mut link, mount.as_deref(), strings.as_deref()));
        commands.insert_resource(EditorOpen);
    }
    selection.0.clear();
    changed.write(SelectionChanged);
    queue.0.clear();
    if let Some(mut drag) = drag {
        *drag = default();
    }
    if let Some(mut hud) = hud {
        hud.placing = None;
        hud.targeting = None;
    }
}

fn editor_chord(keys: &ButtonInput<KeyCode>, key: KeyCode) -> bool {
    keys.just_pressed(key)
        && keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight])
        && !keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight, KeyCode::ShiftLeft, KeyCode::ShiftRight])
}

fn palette_shortcut(mut keys: ResMut<ButtonInput<KeyCode>>, mut editing: ResMut<Editing>) {
    let other_modifiers = keys.any_pressed([
        KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::AltLeft, KeyCode::AltRight,
        KeyCode::SuperLeft, KeyCode::SuperRight,
    ]);
    let shifted = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let dialog = editing.inspected.is_some() || editing.map_settings || editing.gesture.is_some() || editing.marquee.is_some();
    let mut shortcut = None;
    if !other_modifiers && shifted && !dialog {
        let up = keys.clear_just_pressed(KeyCode::ArrowUp);
        let down = keys.clear_just_pressed(KeyCode::ArrowDown);
        if up != down {
            shortcut = Some(Shortcut::CycleTeam(if up { 1 } else { -1 }));
        }
    } else if !other_modifiers && !shifted {
        // Reserve bare editor keys before the game's handlers see them
        // (including F10 to leave the match and Tab to toggle strategic icons).
        if keys.clear_just_pressed(KeyCode::Tab) && !dialog {
            shortcut = Some(Shortcut::Back);
        }
        if dialog && keys.clear_just_pressed(KeyCode::Escape) {
            shortcut = Some(Shortcut::Cancel);
        }
        for (slot, key) in PALETTE_KEYS.into_iter().enumerate() {
            if keys.clear_just_pressed(key) && shortcut.is_none() {
                shortcut = Some(Shortcut::Entry(slot));
            }
        }
    }
    if editing.shortcut != shortcut {
        editing.shortcut = shortcut;
    }
}

fn editable(content: &sta_content::ContentDb, key: sta_sim::ContentKey) -> bool {
    content.unit(key).is_some_and(sta_sim::source::editable_placement)
}

fn ground(aim: crate::input::select::AimState, y: f32, bounds: Option<&crate::ui::hud::ghost::PlacementBounds>) -> Option<SimVec3> {
    let p = GroundAt::Ray(aim.ray).on_plane(y)?;
    let pos = SimVec3::from_f32(p.to_array());
    if let Some((lo, hi)) = bounds.and_then(|b| b.0)
        && (pos.x < lo.x || pos.x > hi.x || pos.z < lo.z || pos.z > hi.z)
    {
        return None;
    }
    Some(pos)
}

impl Editing {
    /// Labels are presentation only. Clipboard entries and map objects keep
    /// their original ODF identifiers even when two classes share a caption.
    fn caption<'a>(&'a self, db: Option<&'a sta_content::ContentDb>, odf: &'a str) -> &'a str {
        db.and_then(|db| db.unit(db.key(odf)?)).map_or(odf, |def| {
            crate::shared::craft_names::localized(def, &self.strings, odf)
        })
    }

    fn entries(&self) -> &[palette::Entry] {
        let mut entries = self.palette.root.as_slice();
        for &index in &self.directory {
            let Some(palette::Entry { kind: EntryKind::Branch(children), .. }) = entries.get(index) else { break };
            entries = children;
        }
        entries
    }

    fn select_entry(&mut self, index: usize) -> Option<(String, bool)> {
        match self.entries().get(index).map(|e| &e.kind) {
            Some(EntryKind::Branch(_)) => {
                self.directory.push(index);
                self.status.clear();
                None
            }
            Some(EntryKind::Leaf { odf, neutral }) => Some((odf.clone(), *neutral)),
            None => None,
        }
    }

    fn finish_click(&mut self, id: EntityId, cursor: Vec2, now: f64) -> bool {
        if self.last_click.is_some_and(|(previous, at, time)| {
            id == previous && cursor.distance(at) <= CLICK_RADIUS && now - time <= DOUBLE_CLICK_SECONDS
        }) {
            self.last_click = None;
            self.inspected = Some(id);
            self.inspector_error.clear();
            return true;
        }
        self.last_click = Some((id, cursor, now));
        false
    }
}

type EditorInputs<'w> = (
    Res<'w, ButtonInput<KeyCode>>,
    Res<'w, ButtonInput<MouseButton>>,
    Res<'w, Time<Real>>,
);
type EditorFields<'w, 's> = (
    Query<'w, 's, (
        &'static panel::InspectorField, Option<&'static TextField>,
        Option<&'static Checkbox>, Option<&'static Dropdown>,
    )>,
    Query<'w, 's, (&'static map_settings::Field, &'static TextField)>,
);

#[allow(clippy::too_many_arguments)]
fn tools(
    (keys, buttons, time): EditorInputs<'_>,
    aim: Res<Aim>,
    targets: Targetable,
    content: Option<Res<ContentRes>>,
    bounds: Option<Res<crate::ui::hud::ghost::PlacementBounds>>,
    (hud_pointer, panel): (Option<Res<crate::ui::hud::HudPointer>>, Query<&bevy::ui::RelativeCursorPosition, With<panel::Root>>),
    (document, ids): (Option<ResMut<Document>>, Option<ResMut<AuthoredIds>>),
    link: Option<ResMut<SimLink>>,
    mut editing: ResMut<Editing>,
    mut clicked: MessageReader<ButtonClicked>,
    actions: Query<&panel::Act>,
    (fields, map_fields): EditorFields<'_, '_>,
    mut names: Option<ResMut<crate::shared::instance_names::InstanceNames>>,
    mut selection: ResMut<Selection>,
    mut changed: MessageWriter<SelectionChanged>,
    mut leave: MessageWriter<crate::shared::run::LeaveMatch>,
) {
    let (Some(mut link), Some(content)) = (link, content) else { return };
    let mut document = document;
    let mut ids = ids;
    let mut apply_group = false;
    let mut rotate = 0;
    let mut delete = false;
    let mut save = editor_chord(&keys, KeyCode::KeyS);
    let back_key = editing.shortcut == Some(Shortcut::Back);
    let mut actions = clicked.read().filter_map(|ButtonClicked(e)| actions.get(*e).ok());
    if editing.map_settings {
        let action = actions.find(|act| matches!(act, panel::Act::CloseStats | panel::Act::ApplyMap));
        if editing.shortcut == Some(Shortcut::Cancel) || matches!(action, Some(panel::Act::CloseStats)) {
            editing.map_settings = false;
        } else if matches!(action, Some(panel::Act::ApplyMap)) && let Some(doc) = document.as_deref_mut() {
            let before = history::Checkpoint::take(&mut link, Some(doc), ids.as_deref(), names.as_deref(), &selection);
            match map_settings::apply(doc, &map_fields) {
                Ok(()) => {
                    editing.history.record(before);
                    editing.map_settings = false;
                    editing.status = "Map updated. Save and reopen to preview.".into();
                }
                Err(error) => editing.inspector_error = error,
            }
        }
        return;
    }
    if let Some(id) = editing.inspected {
        let action = actions.find(|act| matches!(act,
            panel::Act::CloseStats | panel::Act::ApplyStats | panel::Act::RestoreStats));
        if editing.shortcut == Some(Shortcut::Cancel) || matches!(action, Some(panel::Act::CloseStats))
            || link.real_curr().unit(id).is_none() {
            editing.inspected = None;
        } else if let Some(action) = action {
            let restore = matches!(action, panel::Act::RestoreStats);
            let drafts: BTreeMap<_, _> = if restore { BTreeMap::new() } else {
                fields.iter().filter_map(|(field, text, check, dropdown)| {
                    let value = text.map(|text| text.text.clone())
                        .or_else(|| check.map(|check| u8::from(check.on).to_string()))
                        .or_else(|| dropdown.and_then(|dropdown| {
                            if field.0 == "race" {
                                if dropdown.selected == 0 { Some(String::new()) }
                                else { dropdown.value().map(str::to_owned) }
                            } else {
                                Some(dropdown.selected.to_string())
                            }
                        }))?;
                    Some((field.0, value))
                }).collect()
            };
            let inputs = drafts.iter().map(|(&key, value)| (key, value.as_str())).collect();
            let before = history::Checkpoint::take(&mut link, document.as_deref(), ids.as_deref(), names.as_deref(), &selection);
            let result = apply_inspector(id, &mut link, &content, bounds.as_deref(), document.as_deref_mut(),
                ids.as_deref_mut(), names.as_deref_mut(), &inputs, restore, &editing.strings);
            match result {
                Ok(updated) => {
                    if updated {
                        editing.history.record(before);
                        editing.status = if restore { "Class values restored".into() } else { "Object updated".into() };
                        changed.write(SelectionChanged);
                    }
                    editing.inspected = None;
                }
                Err(error) => editing.inspector_error = error,
            }
        }
        return;
    }

    let allow_topology = document.as_ref().is_none_or(|d| d.can_change_objects());
    if allow_topology && let Some(Shortcut::CycleTeam(step)) = editing.shortcut {
        // Stock A2 wraps its placement team over neutral and all eight seats.
        let teams = i16::from(PlayerId::MAX_PLAYERS) + 1;
        editing.placement_team = (i16::from(editing.placement_team) + i16::from(step)).rem_euclid(teams) as u8;
    }
    let undo = editor_chord(&keys, KeyCode::KeyZ);
    let redo = editor_chord(&keys, KeyCode::KeyY);
    if undo || redo {
        let result = editing.history.restore(redo, &mut link, &content, document.as_deref_mut(),
            ids.as_deref_mut(), names.as_deref_mut(), &mut selection);
        editing.status = match result {
            Ok(true) => {
                editing.last_click = None;
                editing.gesture = None;
                changed.write(SelectionChanged);
                if redo { "Edit redone".into() } else { "Edit undone".into() }
            }
            Ok(false) => if redo { "Nothing to redo".into() } else { "Nothing to undo".into() },
            Err(error) => error,
        };
        return;
    }
    if editing.shortcut == Some(Shortcut::Cancel) && editing.marquee.take().is_some() {
        return;
    }
    if editing.shortcut == Some(Shortcut::Cancel) && editing.gesture.take().is_some() {
        editing.last_click = None;
        return;
    }
    let over_panel = panel.iter().any(|pointer| pointer.cursor_over()) || hud_pointer.is_some_and(|pointer| pointer.0);
    let world_aim = aim.0.filter(|_| !over_panel);
    let mut back = back_key;
    let mut clicked_entry = None;
    for action in actions {
        match *action {
            panel::Act::Entry(i) => clicked_entry = Some(i),
            panel::Act::Back => back = true,
            panel::Act::Rotate => rotate = 1,
            panel::Act::ApplyGroup => apply_group = true,
            panel::Act::Delete => delete = true,
            panel::Act::Save => save = true,
            panel::Act::Exit => { leave.write(crate::shared::run::LeaveMatch); }
            panel::Act::MapSettings if document.as_ref().is_some_and(|d| d.can_change_objects()) => {
                editing.map_settings = true;
                editing.inspector_error.clear();
                return;
            }
            panel::Act::Play | panel::Act::CloseStats | panel::Act::ApplyStats
                | panel::Act::RestoreStats | panel::Act::MapSettings | panel::Act::ApplyMap => {}
        }
    }
    let mut product = None;
    if back {
        editing.directory.pop();
        editing.status.clear();
    } else if allow_topology && editor_chord(&keys, KeyCode::KeyV) {
        product = editing.clipboard.clone();
        if product.is_none() {
            editing.status = "Copy an object before pasting".into();
            return;
        }
    } else if allow_topology {
        let keyed_entry = editing.entries().iter().position(|entry| {
            editing.shortcut == Some(Shortcut::Entry(entry.slot))
        });
        if let Some(index) = keyed_entry.or(clicked_entry) {
            editing.gesture = None;
            editing.last_click = None;
            if let Some((odf, neutral)) = editing.select_entry(index) {
                if keyed_entry.is_none() {
                    let slot = editing.entries()[index].slot + 1;
                    editing.status = format!("Point at the map and press F{slot}");
                    return;
                }
                let owner = if neutral { sta_sim::world::NEUTRAL } else {
                    editing.placement_team.checked_sub(1).map_or(sta_sim::world::NEUTRAL, PlayerId)
                };
                product = Some((odf, owner));
            }
        }
    }
    if let Some((odf, owner)) = product {
        editing.gesture = None;
        editing.last_click = None;
        let team = if owner == sta_sim::world::NEUTRAL { 0 } else { i32::from(owner.0) + 1 };
        let before = history::Checkpoint::take(&mut link, document.as_deref(), ids.as_deref(), names.as_deref(), &selection);
        let placed = content.0.key(&odf).filter(|&key| editable(&content.0, key))
            .zip(world_aim.and_then(|aim| ground(aim, 0.0, bounds.as_deref())))
            .and_then(|(def, at)| {
                let edit = PlacementEdit::Place { def, owner, at };
                let Some(doc) = &mut document else { return link.edit_placement(edit) };
                let ids = ids.as_mut()?;
                let index = doc.push(&odf, team, at.to_f32(), [0.0, 1.0])?;
                let Some(id) = link.edit_placement(edit) else {
                    doc.remove(index);
                    return None;
                };
                ids.0.insert(id, index);
                Some(id)
            });
        if let Some(id) = placed {
            editing.history.record(before);
            selection.0 = vec![id];
            changed.write(SelectionChanged);
            editing.status = format!("Placed {}", editing.caption(Some(&content.0), &odf));
        } else {
            editing.status = format!("Could not place {} here", editing.caption(Some(&content.0), &odf));
        }
        return;
    }
    if save && let Some(doc) = &document {
        let saved = save_folder().ok_or_else(|| "The user data directory is unavailable".to_owned())
            .and_then(|folder| doc.save_copy(&folder));
        editing.status = match saved {
            Ok(p) => format!("Saved {}", p.display()),
            Err(e) => format!("Could not save: {e}"),
        };
    }
    if keys.just_pressed(KeyCode::BracketRight) {
        rotate = 1;
    } else if keys.just_pressed(KeyCode::BracketLeft) {
        rotate = -1;
    }
    delete |= keys.just_pressed(KeyCode::Delete);
    let index_for = |id| ids.as_ref().and_then(|ids| ids.0.get(&id).copied())
        .filter(|&index| document.as_ref().is_some_and(|doc| doc.object(index).is_some()));
    // A panel press must leave the widget tree alive until release. Writing
    // even None into Editing marks it changed and panel::draw rebuilds every
    // button, so picking cannot match release to the original press.
    if buttons.just_pressed(MouseButton::Left) && !over_panel {
        editing.gesture = None;
        if let Some(aim) = world_aim {
            let target = unit_under_where(aim.cursor, aim.ray, &targets, |id| {
                link.real_curr().unit(id).is_some_and(|unit| index_for(id).is_some() || editable(&content.0, unit.def))
            });
            let add = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
            editing.marquee = target.is_none().then_some(aim.cursor);
            if add && let Some(id) = target {
                if selection.0.contains(&id) {
                    selection.0.retain(|&other| other != id);
                } else {
                    selection.0.push(id);
                }
                editing.last_click = None;
                changed.write(SelectionChanged);
                return;
            }
            if !add {
                selection.0 = target.into_iter().collect();
            }
            changed.write(SelectionChanged);
            editing.gesture = target.and_then(|id| {
                let unit = link.real_curr().unit(id)?;
                let offset = (index_for(id).is_some() || allow_topology) && editable(&content.0, unit.def);
                let pointer = GroundAt::Ray(aim.ray).on_plane(unit.pos.y.to_f32()).map(|point| SimVec3::from_f32(point.to_array()));
                Some(MoveGesture {
                    id, start: aim.cursor,
                    offset: pointer.filter(|_| offset).map(|pointer| SimVec3::from_f32([
                        unit.pos.x.to_f32() - pointer.x.to_f32(), unit.pos.y.to_f32(), unit.pos.z.to_f32() - pointer.z.to_f32(),
                    ])),
                    dragging: false, preview: None,
                })
            });
            editing.status.clear();
        }
        if editing.gesture.is_none() {
            editing.last_click = None;
        }
    }

    if buttons.just_released(MouseButton::Left) && editing.marquee.is_some() {
        let start = editing.marquee.take().unwrap();
        if let Some(aim) = world_aim.filter(|a| a.cursor.distance(start) > CLICK_RADIUS) {
            let rect = Rect::from_corners(start, aim.cursor);
            let mut hits = Vec::new();
            for (sim, _, gt, strategic, _) in &targets {
                if link.real_curr().unit(sim.0).is_some_and(|u| editable(&content.0, u.def))
                    && aim.project(crate::input::select::visual_centre(gt, strategic)).is_some_and(|p| rect.contains(p))
                {
                    hits.push(sim.0);
                }
            }
            selection.0.extend(hits);
            selection.0.sort_unstable();
            selection.0.dedup();
            changed.write(SelectionChanged);
        }
        return;
    }

    let mut move_commit = None;
    // Updating the preview does not change the editor panel.
    if (buttons.pressed(MouseButton::Left) || buttons.just_released(MouseButton::Left))
        && let Some(gesture) = editing.bypass_change_detection().gesture.as_mut()
    {
        gesture.update(world_aim, bounds.as_deref());
    }
    if buttons.just_released(MouseButton::Left) && editing.gesture.is_some() && let Some(gesture) = editing.gesture.take() {
        if gesture.dragging {
            editing.last_click = None;
            if selection.0.first() == Some(&gesture.id) {
                move_commit = gesture.preview.map(|at| (gesture.id, at));
            }
        } else if let Some(aim) = world_aim.filter(|_| selection.0.first() == Some(&gesture.id)) {
            if editing.finish_click(gesture.id, aim.cursor, time.elapsed_secs_f64()) {
                return;
            }
        } else {
            editing.last_click = None;
        }
    }
    if selection.0.len() > 1 {
        // Never silently apply a single-object command to just the first member.
        if !allow_topology || (!apply_group && rotate == 0) { return; }
        let inputs: BTreeMap<_, _> = fields.iter().filter_map(|(field, text, _, _)| {
            let value = text?.text.trim();
            (apply_group && !value.is_empty()).then_some((field.0, value))
        }).collect();
        let Some(before) = history::Checkpoint::take(&mut link, document.as_deref(), ids.as_deref(), names.as_deref(), &selection) else {
            editing.status = "Cannot checkpoint this selection".into();
            return;
        };
        let mut updated = 0;
        let result = selection.0.iter().try_for_each(|&id| {
            let unit = link.real_curr().unit(id).filter(|u| editable(&content.0, u.def)).ok_or("Selection contains a non-editable object")?;
            let mut values = inputs.clone();
            let yaw;
            if rotate != 0 {
                let object = ids.as_ref().and_then(|a| a.0.get(&id)).and_then(|&i| document.as_ref()?.object(i));
                yaw = (inspector::angles(object, unit.heading)[0] + 90.0 * rotate as f32).to_string();
                values.insert("yaw", &yaw);
            }
            if apply_inspector(id, &mut link, &content, bounds.as_deref(), document.as_deref_mut(),
                ids.as_deref_mut(), names.as_deref_mut(), &values, false, &editing.strings)? {
                updated += 1;
            }
            Ok::<_, String>(())
        });
        if let Err(error) = result {
            // Keep undo and redo untouched if any member refuses the operation.
            let mut rollback = history::History::default();
            rollback.record(Some(before));
            editing.status = match rollback.restore(false, &mut link, &content, document.as_deref_mut(),
                ids.as_deref_mut(), names.as_deref_mut(), &mut selection) {
                Ok(_) => error,
                Err(reason) => format!("Could not undo selection edit: {reason}"),
            };
        } else if updated > 0 {
            editing.history.record(Some(before));
            editing.status = format!("Updated {updated} objects");
        }
        changed.write(SelectionChanged);
        return;
    }
    let Some(id) = selection.0.first().copied() else { return };
    let Some(unit) = link.real_curr().unit(id).cloned() else {
        selection.0.clear();
        changed.write(SelectionChanged);
        return;
    };
    let index = index_for(id);
    if !editable(&content.0, unit.def) || (!allow_topology && index.is_none()) {
        return;
    }

    let cut = allow_topology && editor_chord(&keys, KeyCode::KeyX);
    if (cut || editor_chord(&keys, KeyCode::KeyC)) && let Some(odf) = content.0.name(unit.def) {
        editing.clipboard = Some((odf.to_owned(), unit.owner));
        editing.status = format!("Copied {}", editing.caption(Some(&content.0), odf));
        if !cut {
            return;
        }
    }
    if (delete || cut) && allow_topology {
        let before = history::Checkpoint::take(&mut link, document.as_deref(), ids.as_deref(), names.as_deref(), &selection);
        if link.edit_placement(PlacementEdit::Remove(id)).is_some() {
            if let (Some(doc), Some(index), Some(ids)) = (&mut document, index, &mut ids) {
                doc.remove(index);
                ids.0.remove(&id);
            }
            editing.history.record(before);
            selection.0.clear();
            changed.write(SelectionChanged);
            editing.status = if cut { "Object cut".into() } else { "Object deleted".into() };
        }
        return;
    }

    let moved = move_commit.filter(|(moved_id, _)| *moved_id == id).map(|(_, at)| at);
    if moved.is_none() && rotate == 0 {
        return;
    }
    let prepared = if index.is_none() && let Some(doc) = document.as_ref() {
        let Some(name) = content.0.name(unit.def) else {
            editing.status = "Could not save this object's placement".into();
            return;
        };
        if ids.is_none() {
            editing.status = "Could not save this object's placement".into();
            return;
        }
        let team = if unit.owner == sta_sim::world::NEUTRAL { 0 } else { i32::from(unit.owner.0) + 1 };
        let heading = [unit.heading.0.to_f32(), unit.heading.1.to_f32()];
        let Some(object) = doc.prepare_placement(name, team, moved.unwrap_or(unit.pos).to_f32(), heading) else {
            editing.status = "Could not save this object's placement".into();
            return;
        };
        Some(object)
    } else { None };
    let before = history::Checkpoint::take(&mut link, document.as_deref(), ids.as_deref(), names.as_deref(), &selection);
    if link.edit_placement(PlacementEdit::Transform { id, at: moved.unwrap_or(unit.pos), quarter_turns: rotate }).is_some() {
        if let (Some(doc), Some(ids)) = (&mut document, &mut ids) {
            if let Some(index) = index {
                if let Some(at) = moved {
                    doc.move_to(index, at.to_f32());
                }
                if rotate != 0 {
                    doc.rotate(index, rotate);
                }
            } else if let (Some(mut object), Some(unit)) = (prepared, link.real_curr().unit(id)) {
                // Editing a unit built during play promotes it to a map placement.
                let [x, z] = [unit.heading.0.to_f32(), unit.heading.1.to_f32()];
                object.transform[0] = z;
                object.transform[2] = -x;
                object.transform[6] = x;
                object.transform[8] = z;
                object.transform[9..12].copy_from_slice(&unit.pos.to_f32());
                object.initial_position = Some(unit.pos.to_f32());
                let index = doc.append_placement(object, Default::default());
                ids.0.insert(id, index);
            }
        }
        editing.history.record(before);
        editing.status = if moved.is_some() { "Object moved" } else { "Object rotated" }.into();
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_inspector(
    id: EntityId,
    link: &mut SimLink,
    content: &ContentRes,
    bounds: Option<&crate::ui::hud::ghost::PlacementBounds>,
    document: Option<&mut Document>,
    ids: Option<&mut AuthoredIds>,
    names: Option<&mut crate::shared::instance_names::InstanceNames>,
    inputs: &BTreeMap<&str, &str>,
    restore: bool,
    strings: &sta_content::StringTable,
) -> Result<bool, String> {
    let index = ids.as_ref().and_then(|ids| ids.0.get(&id).copied())
        .filter(|&index| document.as_ref().is_some_and(|doc| doc.object(index).is_some()));
    let object = index.and_then(|index| document.as_ref()?.object(index));
    let prior = object.and_then(|object| document.as_ref()?.properties(object.entity_id));
    let can_change_identity = document.as_ref().is_none_or(|doc| doc.can_change_objects());
    let promoting = object.is_none() && document.as_ref().is_some_and(|doc| doc.can_change_objects());
    let new_placement = document.as_ref().filter(|_| promoting).and_then(|doc| {
        let unit = link.real_curr().unit(id)?;
        let odf = content.0.name(unit.def)?;
        let team = if unit.owner.is_player() { i32::from(unit.owner.0) + 1 } else { 0 };
        let heading = [unit.heading.0.to_f32(), unit.heading.1.to_f32()];
        doc.prepare_placement(odf, team, unit.pos.to_f32(), heading)
    });
    let plan = inspector::plan(id, link, content, object, new_placement, prior, can_change_identity, inputs, restore, strings)?;
    if !plan.changed {
        return Ok(false);
    }
    if promoting && (plan.object.is_none() || ids.is_none()) {
        return Err("A map placement could not be created for this object".into());
    }
    let at = plan.edit.at;
    if let Some((lo, hi)) = bounds.and_then(|bounds| bounds.0)
        && link.real_curr().unit(id).is_some_and(|unit| unit.pos != at)
        && (at.x < lo.x || at.x > hi.x || at.z < lo.z || at.z > hi.z)
    {
        return Err("The position is outside the map".into());
    }
    let name = plan.edit.name.clone();
    link.edit_placement(PlacementEdit::Inspect(Box::new(plan.edit))).ok_or("The object cannot use one or more of these values")?;
    if let Some(names) = names {
        names.set_overrides(id, name.as_deref(), plan.saved.captain.as_deref(), plan.saved.registry.as_deref());
    }
    if let (Some(doc), Some(object)) = (document, plan.object) {
        if plan.quad_craft && doc.map.a1.is_none() && doc.map.version != sta_bzn::sol::VERSION {
            if let Some(pools) = plan.saved.shields {
                doc.map.craft_overrides.entry(object.entity_id).or_default().shields =
                    Some(pools.map(|p| p.map(Fixed::to_f32)));
            } else if let Some(record) = doc.map.craft_overrides.get_mut(&object.entity_id) {
                record.shields = None;
                if record.captain.is_none() && record.registry.is_none() {
                    doc.map.craft_overrides.remove(&object.entity_id);
                }
            }
        }
        if let Some(index) = index {
            doc.update_object(index, object, plan.saved);
        } else if let Some(ids) = ids {
            let index = doc.append_placement(object, plan.saved);
            ids.0.insert(id, index);
        }
    }
    Ok(true)
}

/// Share the gameplay rectangle, but use the editor's own eligibility rules.
fn draw_marquee(
    editing: Res<Editing>, aim: Res<Aim>, scale: Option<Res<UiScale>>,
    mut boxes: Query<(&mut Node, &mut Visibility), With<crate::input::select::SelectBox>>,
) {
    let Ok((mut node, mut visibility)) = boxes.single_mut() else { return };
    let Some((start, aim)) = editing.marquee.zip(aim.0).filter(|(s, a)| s.distance(a.cursor) > CLICK_RADIUS) else {
        *visibility = Visibility::Hidden;
        return;
    };
    let (l, t, w, h) = crate::input::select::box_node(start, aim.cursor, scale.map_or(1.0, |v| v.0));
    (node.left, node.top, node.width, node.height) = (px(l), px(t), px(w), px(h));
    *visibility = Visibility::Visible;
}
