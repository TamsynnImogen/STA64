//! The client's record in a save (ADR 0010 V2: one opaque, versioned record written and read by the
//! client). JSON, so a field can be added or dropped without a new version: unknown fields are
//! ignored, a missing or unreadable field takes its default and is reported, and only another
//! `version` or text that is not JSON gives up the whole record. A record the client cannot read
//! never makes a save unloadable: the match loads with defaults and a notice says what was left out.

use bevy::math::{Quat, Vec3};
use serde_json::{Value, json};
use sta_sim::{ContentKey, EntityId, Fixed, PlayerId};

use crate::clock::MatchSpeed;
use crate::frontend::screens::SetupFog;
use crate::render::cull::ScriptView;
use crate::render::fog::ExploredRecord;
use crate::render::station_copies::{CopyRecord, Spot};
use crate::render::units::CrewState;
use crate::shared::selection::GROUPS;
use crate::ui::admirals_log::SavedLog;

/// The record layout this build writes and reads. Still 1: the record has not been released, and the
/// commands in flight it briefly held moved to the container (they change the game, so damage must
/// refuse); a field that is no longer written is ignored on reading anyway.
pub const VERSION: u32 = 1;

/// The orbit camera's pose (the capture index records the same fields).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraRec {
    pub focus: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
}

/// The tactical camera, while it has the view: where it looks, whom it follows and how.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TacticalRec {
    pub focus: [f32; 3],
    pub subject: Option<EntityId>,
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
}

/// What the client saves for itself. Not in it, and rebuilt as on a fresh start: selection, HUD mode
/// and pages, minimap, notices, music, cursor.
#[derive(Debug, Clone, PartialEq)]
pub struct ClientRecord {
    pub camera: Option<CameraRec>,
    /// The local seat's explored memory.
    pub explored: Option<ExploredRecord>,
    /// The player's speed choice at the match's setup, kept for the setup it restores; the
    /// session's game-speed setting itself is sim state and comes back with the snapshot.
    pub speed: MatchSpeed,
    /// The setup's shroud and fog choice (presentation only, so it is the client's to keep).
    pub fog: SetupFog,
    /// The control groups, in their own order (`ControlGroups::groups`).
    pub groups: [Vec<EntityId>; GROUPS],
    /// The team colours chosen at the match's setup, by name, in display values; `None`: the mount's.
    pub colours: Option<Vec<(String, [f32; 3])>>,
    /// `None`: the overview camera has the view.
    pub tactical: Option<TacticalRec>,
    /// The player had paused the match.
    pub paused: bool,
    /// The view distances the mission's script set.
    pub script_view: ScriptView,
    /// The stations drawn where they were last seen.
    pub copies: Vec<CopyRecord>,
    /// The Admiral's Log so far; `None` in a game without one.
    pub log: Option<SavedLog>,
}

impl Default for ClientRecord {
    fn default() -> Self {
        ClientRecord {
            camera: None,
            explored: None,
            speed: MatchSpeed::Normal,
            fog: SetupFog::default(),
            groups: Default::default(),
            colours: None,
            tactical: None,
            paused: false,
            script_view: ScriptView::default(),
            copies: Vec::new(),
            log: None,
        }
    }
}

/// The most bytes of a client record read: a few MiB cover the runs of any map grid ([`MAX_CELLS`]
/// squared cells), and the file around it may be anything up to the container's limit.
///
/// [`MAX_CELLS`]: crate::render::fog::MAX_CELLS
pub const MAX_RECORD: usize = 4 << 20;

fn speed_name(s: MatchSpeed) -> &'static str {
    match s {
        MatchSpeed::Slow => "slow",
        MatchSpeed::Normal => "normal",
        MatchSpeed::Fast => "fast",
    }
}

impl ClientRecord {
    pub fn encode(&self) -> Vec<u8> {
        let camera = self.camera.map(|c| json!({"focus": c.focus, "yaw": c.yaw, "pitch": c.pitch, "dist": c.dist}));
        let explored = self.explored.as_ref().map(|e| {
            let runs: Vec<u64> = e.runs.iter().flat_map(|&(v, n)| [u64::from(v), u64::from(n)]).collect();
            json!({"min": e.min, "w": e.w, "h": e.h, "runs": runs})
        });
        let v = json!({
            "camera": camera,
            "explored": explored,
            "speed": speed_name(self.speed),
            "fog": self.fog.key(),
            "groups": self.groups.iter().map(|g| g.iter().map(|id| id.0).collect()).collect::<Vec<Vec<u32>>>(),
            "colours": self.colours,
            "tactical": self.tactical.map(|t| json!({
                "focus": t.focus, "subject": t.subject.map(|id| id.0), "yaw": t.yaw, "pitch": t.pitch, "zoom": t.zoom,
            })),
            "paused": self.paused,
            "script_view": {"cull": self.script_view.cull, "far": self.script_view.far},
            "copies": self.copies.iter().map(copy_json).collect::<Vec<_>>(),
            "log": self.log.as_ref().map(SavedLog::json),
        });
        v.to_string().into_bytes()
    }

    /// The record, and what was left out of it. `Err` when the version is not this build's or the
    /// bytes are not a record at all: the caller then starts with [`ClientRecord::default`].
    pub fn decode(version: u32, bytes: &[u8]) -> Result<(ClientRecord, Vec<String>), String> {
        if version != VERSION {
            return Err(format!("the client record is version {version}, this build reads version {VERSION}"));
        }
        if bytes.len() > MAX_RECORD {
            return Err(format!("the client record is {} bytes, more than the {MAX_RECORD} this build reads", bytes.len()));
        }
        let v: Value = serde_json::from_slice(bytes).map_err(|e| format!("the client record is damaged: {e}"))?;
        if !v.is_object() {
            return Err("the client record is damaged: not an object".into());
        }
        let mut notes = Vec::new();
        let mut rec = ClientRecord::default();
        match &v["camera"] {
            Value::Null => {}
            c => match camera_of(c) {
                Some(c) => rec.camera = Some(c),
                None => notes.push("the camera position".to_owned()),
            },
        }
        match &v["explored"] {
            Value::Null => {}
            e => match explored_of(e) {
                Some(e) => rec.explored = Some(e),
                None => notes.push("the explored map".to_owned()),
            },
        }
        match v["speed"].as_str() {
            Some("slow") => rec.speed = MatchSpeed::Slow,
            Some("normal") | None => {}
            Some("fast") => rec.speed = MatchSpeed::Fast,
            Some(_) => notes.push("the game speed".to_owned()),
        }
        match v["fog"].as_str() {
            None => {}
            Some(k) => match [SetupFog::Both, SetupFog::FogOnly, SetupFog::Neither, SetupFog::ShroudOnly].into_iter().find(|f| f.key() == k) {
                Some(f) => rec.fog = f,
                None => notes.push("the shroud and fog choice".to_owned()),
            },
        }
        fn take<T>(v: &Value, name: &str, read: impl FnOnce(&Value) -> Option<T>, into: &mut T, notes: &mut Vec<String>) {
            if !v.is_null() {
                match read(v) {
                    Some(t) => *into = t,
                    None => notes.push(name.to_owned()),
                }
            }
        }
        take(&v["groups"], "the control groups", groups_of, &mut rec.groups, &mut notes);
        take(&v["colours"], "the team colours", |v| colours_of(v).map(Some), &mut rec.colours, &mut notes);
        take(&v["tactical"], "the tactical camera", |v| tactical_of(v).map(Some), &mut rec.tactical, &mut notes);
        take(&v["paused"], "the pause", Value::as_bool, &mut rec.paused, &mut notes);
        take(&v["script_view"], "the mission's view distances", script_view_of, &mut rec.script_view, &mut notes);
        take(&v["copies"], "the stations last seen", |v| v.as_array()?.iter().map(copy_of).collect(), &mut rec.copies, &mut notes);
        take(&v["log"], "the Admiral's Log", |v| SavedLog::read(v).map(Some), &mut rec.log, &mut notes);
        Ok((rec, notes))
    }
}

/// A finite number.
fn float(v: &Value) -> Option<f32> {
    v.as_f64().map(|f| f as f32).filter(|f| f.is_finite())
}

fn id_of(v: &Value) -> Option<EntityId> {
    v.as_u64().and_then(|n| u32::try_from(n).ok()).map(EntityId)
}

/// `Some(None)` for a value left out, `None` for one that cannot be read.
fn optional<T>(v: &Value, read: impl FnOnce(&Value) -> Option<T>) -> Option<Option<T>> {
    if v.is_null() { Some(None) } else { read(v).map(Some) }
}

fn groups_of(v: &Value) -> Option<[Vec<EntityId>; GROUPS]> {
    let groups: Vec<Vec<EntityId>> = v.as_array()?.iter().map(|g| g.as_array()?.iter().map(id_of).collect()).collect::<Option<_>>()?;
    groups.try_into().ok()
}

fn colours_of(v: &Value) -> Option<Vec<(String, [f32; 3])>> {
    v.as_array()?.iter().map(|c| Some((c[0].as_str()?.to_owned(), floats(&c[1])?))).collect()
}

fn tactical_of(v: &Value) -> Option<TacticalRec> {
    Some(TacticalRec {
        focus: floats(&v["focus"])?,
        subject: optional(&v["subject"], id_of)?,
        yaw: float(&v["yaw"])?,
        pitch: float(&v["pitch"])?,
        zoom: float(&v["zoom"])?,
    })
}

fn script_view_of(v: &Value) -> Option<ScriptView> {
    let distance = |v: &Value| optional(v, |v| float(v).filter(|d| *d > 0.0));
    v.is_object().then_some(())?;
    Some(ScriptView { cull: distance(&v["cull"])?, far: distance(&v["far"])? })
}

/// Places and the progress in the sim's own bits: whether a copy is in sight again is asked with the sim's answer.
fn copy_json(c: &CopyRecord) -> Value {
    json!({
        "id": c.id.0,
        "pos": [c.spot.pos.0.to_bits(), c.spot.pos.1.to_bits()],
        "owner": c.spot.owner.0,
        "edge": c.spot.edge.to_bits(),
        // The key is of the content the save was made on, which the header holds the load to.
        "def": c.spot.def.0,
        "progress": c.spot.progress.map(Fixed::to_bits),
        "at": c.translation.to_array(),
        "turn": c.rotation.to_array(),
        "hull": c.hull,
        "systems": c.systems,
        "crew": [c.crew.share, c.crew.threshold],
        "derelict": c.crew.derelict,
        "assimilated": c.assimilated,
    })
}

fn copy_of(v: &Value) -> Option<CopyRecord> {
    let fixed = |v: &Value| v.as_i64().map(Fixed::from_bits);
    let [share, _] = floats(&v["crew"])?;
    let turn = Quat::from_array(floats(&v["turn"])?);
    Some(CopyRecord {
        id: id_of(&v["id"])?,
        spot: Spot {
            pos: (fixed(&v["pos"][0])?, fixed(&v["pos"][1])?),
            owner: PlayerId(u8::try_from(v["owner"].as_u64()?).ok()?),
            edge: fixed(&v["edge"])?,
            def: ContentKey(u32::try_from(v["def"].as_u64()?).ok()?),
            progress: optional(&v["progress"], fixed)?,
        },
        translation: Vec3::from_array(floats(&v["at"])?),
        rotation: turn.is_normalized().then_some(turn)?,
        hull: float(&v["hull"])?,
        systems: u8::try_from(v["systems"].as_u64()?).ok()?,
        crew: CrewState { share, threshold: v["crew"][1].as_f64()?, derelict: v["derelict"].as_bool()? },
        // A record without it (an older build's): the look of the class's race.
        assimilated: v["assimilated"].as_bool(),
    })
}

fn floats<const N: usize>(v: &Value) -> Option<[f32; N]> {
    let a = v.as_array().filter(|a| a.len() == N)?;
    let mut out = [0.0; N];
    for (o, x) in out.iter_mut().zip(a) {
        *o = x.as_f64().filter(|f| f.is_finite())? as f32;
    }
    Some(out)
}

fn camera_of(v: &Value) -> Option<CameraRec> {
    let f = |k: &str| v[k].as_f64().filter(|f| f.is_finite()).map(|f| f as f32);
    Some(CameraRec { focus: floats(&v["focus"])?, yaw: f("yaw")?, pitch: f("pitch")?, dist: f("dist")? })
}

fn explored_of(v: &Value) -> Option<ExploredRecord> {
    let flat = v["runs"].as_array()?;
    if flat.len() % 2 != 0 {
        return None;
    }
    // The shape and the runs must fit the largest grid there is before anything is allocated from them.
    let (w, h) = (usize::try_from(v["w"].as_u64()?).ok()?, usize::try_from(v["h"].as_u64()?).ok()?);
    let cells = crate::render::fog::MAX_CELLS;
    if w == 0 || h == 0 || w > cells || h > cells {
        return None;
    }
    let mut runs = Vec::with_capacity(flat.len() / 2);
    let mut total = 0usize;
    for pair in flat.chunks(2) {
        let n = u32::try_from(pair[1].as_u64()?).ok()?;
        total = total.checked_add(n as usize)?;
        if total > w * h {
            return None;
        }
        runs.push((u8::try_from(pair[0].as_u64()?).ok()?, n));
    }
    Some(ExploredRecord { min: floats(&v["min"])?, w, h, runs })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn full() -> ClientRecord {
        ClientRecord {
            camera: Some(CameraRec { focus: [1.5, 0.0, -300.25], yaw: 0.3, pitch: -0.7, dist: 812.5 }),
            explored: Some(ExploredRecord { min: [-100.0, -50.5], w: 3, h: 2, runs: vec![(0, 2), (255, 1), (130, 3)] }),
            speed: MatchSpeed::Fast,
            fog: SetupFog::ShroudOnly,
            groups: std::array::from_fn(|n| (0..n as u32).map(EntityId).collect()),
            colours: Some(vec![("rust".into(), [0.7, 0.25, 0.1]), ("sky".into(), [0.1, 0.5, 1.0])]),
            tactical: Some(TacticalRec { focus: [10.0, 2.5, -3.0], subject: Some(EntityId(7)), yaw: 1.25, pitch: 0.4, zoom: 12.0 }),
            paused: true,
            script_view: ScriptView { cull: Some(1800.0), far: None },
            copies: vec![copy(4, None), copy(9, Some(Fixed::from_f64(0.35)))],
            log: Some(log()),
        }
    }

    pub(crate) fn log() -> SavedLog {
        SavedLog::read(&json!({
            "tick": 40, "from_tick": 0, "players": [], "history": [], "next_sample": 60, "sample_ticks": 30,
            "snapshots": [[0, [120, 80]]], "ships": [], "holders": [], "last_row": 0, "battles": [], "hits": [[7, 12]],
        })).expect("a log")
    }

    #[test]
    fn a_damaged_log_is_left_out_and_named() {
        let mut value: Value = serde_json::from_slice(&full().encode()).unwrap();
        value["log"]["ships"] = json!("none");
        let (rec, notes) = ClientRecord::decode(VERSION, value.to_string().as_bytes()).unwrap();
        assert_eq!((rec.log, notes), (None, vec!["the Admiral's Log".to_owned()]));
        assert_eq!(rec.copies, full().copies);
    }

    fn copy(id: u32, progress: Option<Fixed>) -> CopyRecord {
        CopyRecord {
            id: EntityId(id),
            spot: Spot { pos: (Fixed::from_f64(-1200.7), Fixed::from_f64(33.1)), owner: PlayerId(2), edge: Fixed::from_int(40), def: ContentKey(3), progress },
            translation: Vec3::new(-1200.7, 5.0, -33.1),
            rotation: Quat::from_rotation_y(0.8),
            hull: 0.6,
            systems: 0b101,
            crew: CrewState { share: 0.3, threshold: 0.45, derelict: false },
            assimilated: (id == 4).then_some(true),
        }
    }

    #[test]
    fn a_record_over_the_cap_and_a_grid_larger_than_any_are_not_parsed() {
        let big = vec![b' '; MAX_RECORD + 1];
        assert!(ClientRecord::decode(VERSION, &big).unwrap_err().contains("more than"));
        let mut v: Value = serde_json::from_slice(&full().encode()).unwrap();
        v["explored"]["w"] = json!(1_000_000);
        let (rec, notes) = ClientRecord::decode(VERSION, v.to_string().as_bytes()).unwrap();
        assert_eq!((rec.explored, notes), (None, vec!["the explored map".to_owned()]));
        let mut v: Value = serde_json::from_slice(&full().encode()).unwrap();
        v["explored"]["runs"] = json!([0, 4_000_000_000u64]);
        assert!(ClientRecord::decode(VERSION, v.to_string().as_bytes()).unwrap().0.explored.is_none(), "runs longer than the grid");
    }

    #[test]
    fn a_record_round_trips_exactly() {
        let r = full();
        let (back, notes) = ClientRecord::decode(VERSION, &r.encode()).unwrap();
        assert_eq!(back, r);
        assert!(notes.is_empty());
    }

    /// A copy's assimilated look is kept; a record without it (an older build's) still gives the copy, drawn by its
    /// class's race.
    #[test]
    fn a_copy_keeps_its_assimilated_look_and_is_read_without_one() {
        let mut value: Value = serde_json::from_slice(&full().encode()).unwrap();
        assert_eq!(value["copies"][0]["assimilated"], json!(true));
        assert_eq!(value["copies"][1]["assimilated"], Value::Null);
        value["copies"][0].as_object_mut().unwrap().remove("assimilated");
        let (rec, notes) = ClientRecord::decode(VERSION, value.to_string().as_bytes()).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(rec.copies, [CopyRecord { assimilated: None, ..full().copies[0] }, full().copies[1]]);
    }

    #[test]
    fn another_version_or_garbage_gives_up_the_whole_record() {
        assert!(ClientRecord::decode(VERSION + 1, &full().encode()).unwrap_err().contains("version"));
        assert!(ClientRecord::decode(VERSION, b"\x00 not json").is_err());
        assert!(ClientRecord::decode(VERSION, b"[1]").is_err());
    }

    #[test]
    fn an_unreadable_field_is_left_out_and_named_and_the_rest_survives() {
        let mut v: Value = serde_json::from_slice(&full().encode()).unwrap();
        v["camera"] = json!({"focus": "up"});
        v["future_field"] = json!(7);
        let (rec, notes) = ClientRecord::decode(VERSION, v.to_string().as_bytes()).unwrap();
        assert_eq!(rec.camera, None);
        assert_eq!(rec.explored, full().explored);
        assert_eq!(rec.speed, MatchSpeed::Fast);
        assert_eq!(notes, ["the camera position"]);
    }

    /// Each of the match's own settings by itself: a value that makes no sense is named, and takes nothing else with it.
    #[test]
    fn each_unreadable_setting_is_named_alone() {
        for (key, bad, note) in [
            ("groups", json!([[1], [2]]), "the control groups"),
            ("groups", json!("all"), "the control groups"),
            ("colours", json!([["rust", [0.1, 0.2]]]), "the team colours"),
            ("tactical", json!({"focus": [0, 0, 0], "yaw": 0, "pitch": 0}), "the tactical camera"),
            ("paused", json!("yes"), "the pause"),
            ("script_view", json!({"cull": -5}), "the mission's view distances"),
            ("copies", json!([{"id": 1}]), "the stations last seen"),
        ] {
            let mut v: Value = serde_json::from_slice(&full().encode()).unwrap();
            v[key] = bad;
            let (rec, notes) = ClientRecord::decode(VERSION, v.to_string().as_bytes()).unwrap();
            assert_eq!(notes, [note], "{key}");
            let fresh = ClientRecord::default();
            let mut want = full();
            match key {
                "groups" => want.groups = fresh.groups,
                "colours" => want.colours = fresh.colours,
                "tactical" => want.tactical = fresh.tactical,
                "paused" => want.paused = fresh.paused,
                "script_view" => want.script_view = fresh.script_view,
                _ => want.copies = fresh.copies,
            }
            assert_eq!(rec, want, "{key}");
        }
    }

    #[test]
    fn a_missing_field_is_the_default_without_a_note() {
        let (rec, notes) = ClientRecord::decode(VERSION, b"{}").unwrap();
        assert_eq!(rec, ClientRecord::default());
        assert!(notes.is_empty());
    }
}
