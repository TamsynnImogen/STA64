//! The known A1 binary map layout. Native per-class object payload is not a save-game import.

use super::Header;
use crate::{BznError, Map, MapObject, Rec, records, strip_odf};

/// Original A1 source information not yet consumed by mission/AI adapters.
#[derive(Debug, Clone, PartialEq)]
pub struct MapData {
    pub header: Header,
    pub terrain_name: String,
    /// Minimum and maximum before an optional editor resize.
    pub source_bounds: ([f32; 3], [f32; 3]),
    pub resized: bool,
    pub declared_object_count: usize,
    /// Serialized reference tokens in the same order as `Map::objects`.
    /// These are data, never addresses to dereference in this process.
    pub object_refs: Vec<u32>,
    /// Per object, in the same order: the reference token the object's class payload opens with, when it
    /// opens with one (`None` otherwise; token 0 is a null reference). A wormhole's is its partner
    /// (the first field of its class payload in a map save; read from the executable, static, and from data),
    /// matching another object's `object_refs` token. Data, never an address. Empty when no object has
    /// one, and read as all `None`.
    pub payload_refs: Vec<Option<u32>>,
    /// Per object, in the same order: the asteroid-belt binding its class payload opens with, when it has one
    /// (#1482; [`BeltBinding`]). Empty when no object has one, and read as all `None`.
    pub belt_bindings: Vec<Option<BeltBinding>>,
    /// Resized prefix positions used by the native factory before the final matrix.
    pub initial_positions: Vec<[f32; 3]>,
    /// The records of the team table other than the colours (`Map::team_colours`), per block in the same
    /// order, as stored: start dilithium, maximum dilithium, officer limit, start crew, maximum crew (see
    /// [`team_starts`]). Empty when the map has no team table.
    pub team_values: Vec<[u32; 5]>,
    pub mission_title: [u8; 64],
    /// The mission block's serialized reference token (never a host address).
    pub mission_reference: u32,
    pub paths: Vec<AiPath>,
    pub areas: Vec<AreaOfInterest>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiPath {
    /// Serialized `old_ptr` token, never a host pointer.
    pub reference: u32,
    pub label: String,
    pub points: Vec<[f32; 3]>,
    pub path_type: i32,
    pub asteroid_belt_speed: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaOfInterest {
    pub object_ref: u32,
    pub team: i32,
    pub interesting: bool,
    pub inside: bool,
    pub value: i32,
    pub force: i32,
}

fn invalid(record: usize, expected: &'static str) -> BznError {
    BznError::InvalidArmada1Body { record, expected }
}

fn is(rec: &Rec<'_>, kind: u32, size: usize) -> bool {
    rec.kind & 255 == kind && rec.data.len() == size
}

fn text(bytes: &[u8]) -> Result<String, BznError> {
    let bytes = &bytes[..bytes.iter().position(|&c| c == 0).unwrap_or(bytes.len())];
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|_| BznError::UnsupportedArmada1Feature("non-UTF-8 text before NUL"))
}

struct Reader<'r, 'd> {
    recs: &'r [Rec<'d>],
    at: usize,
}

impl<'r, 'd> Reader<'r, 'd> {
    fn take(&mut self, kind: u32, size: Option<usize>, expected: &'static str) -> Result<Rec<'d>, BznError> {
        let r = self
            .recs
            .get(self.at)
            .filter(|r| r.kind & 255 == kind && size.is_none_or(|n| r.data.len() == n))
            .copied()
            .ok_or_else(|| invalid(self.at, expected))?;
        self.at += 1;
        Ok(r)
    }

    fn bytes(&mut self, kind: u32, size: usize, expected: &'static str) -> Result<&'d [u8], BznError> {
        Ok(self.take(kind, Some(size), expected)?.data)
    }

    fn string(&mut self, kind: u32, size: Option<usize>, expected: &'static str) -> Result<String, BznError> {
        text(self.take(kind, size, expected)?.data)
    }

    fn word(&mut self, kind: u32, expected: &'static str) -> Result<u32, BznError> {
        Ok(u32::from_le_bytes(self.bytes(kind, 4, expected)?.try_into().unwrap()))
    }

    fn integer(&mut self, expected: &'static str) -> Result<i32, BznError> {
        Ok(self.word(4, expected)? as i32)
    }

    fn count(&mut self, expected: &'static str) -> Result<usize, BznError> {
        let at = self.at;
        let n = self.integer(expected)?;
        if n < 0 || n as usize > self.recs.len().saturating_sub(self.at) {
            return Err(invalid(at, expected));
        }
        Ok(n as usize)
    }

    fn boolean(&mut self, expected: &'static str) -> Result<bool, BznError> {
        Ok(self.bytes(1, 1, expected)?[0] != 0)
    }

    fn scalar(&mut self, expected: &'static str) -> Result<f32, BznError> {
        let at = self.at;
        let f = f32::from_le_bytes(self.bytes(5, 4, expected)?.try_into().unwrap());
        if !f.is_finite() {
            return Err(invalid(at, expected));
        }
        Ok(f)
    }

    fn bounds(&mut self) -> Result<Bounds, BznError> {
        let at = self.at;
        let mut f = [0.0; 6];
        for v in &mut f {
            *v = self.scalar("finite bound scalar")?;
        }
        let b = Bounds {
            min: [f[0], f[2], f[4]],
            max: [f[1], f[3], f[5]],
        };
        if (0..3).any(|i| b.max[i] <= b.min[i] || !(b.max[i] - b.min[i]).is_finite()) {
            return Err(invalid(at, "finite positive bounds"));
        }
        Ok(b)
    }
}

#[derive(Clone, Copy)]
struct Bounds {
    min: [f32; 3],
    max: [f32; 3],
}

struct Coordinates {
    source: Bounds,
    target: Bounds,
    resized: bool,
}

impl Coordinates {
    fn point(&self, mut p: [f32; 3], at: usize) -> Result<[f32; 3], BznError> {
        if !p.iter().all(|v| v.is_finite()) {
            return Err(invalid(at, "finite position"));
        }
        if self.resized {
            for axis in [0, 2] {
                let (lo, hi) = (f64::from(self.source.min[axis]), f64::from(self.source.max[axis]));
                let (new_lo, new_hi) = (f64::from(self.target.min[axis]), f64::from(self.target.max[axis]));
                p[axis] = (new_lo + (f64::from(p[axis]) - lo) / (hi - lo) * (new_hi - new_lo)) as f32;
            }
        }
        if !p.iter().all(|v| v.is_finite()) {
            return Err(invalid(at, "finite resized position"));
        }
        Ok(p)
    }
}

fn floats<const N: usize>(bytes: &[u8], at: usize) -> Result<[f32; N], BznError> {
    let mut out = [0.0; N];
    for (v, b) in out.iter_mut().zip(bytes.chunks_exact(4)) {
        *v = f32::from_le_bytes(b.try_into().unwrap());
    }
    if !out.iter().all(|v| v.is_finite()) {
        return Err(invalid(at, "finite vector or transform"));
    }
    Ok(out)
}

fn placement(recs: &[Rec<'_>]) -> bool {
    recs.len() >= 7
        && is(&recs[0], 7, 8)
        && is(&recs[1], 4, 4)
        && is(&recs[2], 9, 12)
        && is(&recs[3], 4, 4)
        && is(&recs[4], 2, 40)
        && is(&recs[5], 8, 4)
        && is(&recs[6], 11, 48)
}

/// The per-object colour of a light (class `DLight`): the three floats the native
/// class payload opens with, right after the placement prefix (CON-41). The binary maps of the
/// Armada II line store the same records after the transform, in every format version
/// (read from data; that the class loads the colour first, read from the executable, static).
///
/// The payload is the class's own serialization, which is not otherwise imported
/// (CON-40). Its order is the one the A2 text maps name: `lightColorRed`,
/// `lightColorGreen`, `lightColorBlue`, then `pos`, `m_euler` (`velMag`,
/// `velMagInv`, `vel`, `omega`, `accel`), `name`. A light is recognised by that
/// record shape (three floats, a vector, two floats, three vectors, a 32-byte
/// text); in the stock install all 106 lights have it and no other object does.
/// `None` for anything else, and for a colour that is not finite.
pub(crate) fn light_colour(recs: &[Rec<'_>], from: usize) -> Option<[f32; 3]> {
    let p = recs.get(from..from + 10)?;
    let shape = is(&p[0], 5, 4)
        && is(&p[1], 5, 4)
        && is(&p[2], 5, 4)
        && is(&p[3], 9, 12)
        && is(&p[4], 5, 4)
        && is(&p[5], 5, 4)
        && is(&p[6], 9, 12)
        && is(&p[7], 9, 12)
        && is(&p[8], 9, 12)
        && is(&p[9], 2, 32);
    if !shape {
        return None;
    }
    let c = [0, 1, 2].map(|i| f32::from_le_bytes(p[i].data.try_into().unwrap()));
    c.iter().all(|v| v.is_finite()).then_some(c)
}

/// An Armada I asteroid field's binding to a belt path (#1482), as its class payload stores it.
#[derive(Debug, Clone, PartialEq)]
pub struct BeltBinding {
    /// The label of the path (`AiPath::label`) the field follows.
    pub label: String,
    /// `m_closest_offset`: the field's offset from the path, as stored (not resized).
    pub offset: [f32; 3],
    /// `m_closest_t_on_path` and `m_asteroid_belt_time`, as stored.
    pub closest_t: f32,
    pub time: f32,
    /// `m_asteroid_belt_speed_coefficient`, as stored.
    pub speed: f32,
}

/// The belt binding an asteroid field's class payload opens with: a `true` flag, the offset, three
/// floats, the label's length and the label (read from the executable, static, and from data). A
/// field with the flag `false`, and any other payload, has none.
fn belt_binding(recs: &[Rec<'_>], from: usize) -> Option<BeltBinding> {
    let p = recs.get(from..from + 6)?;
    let shape = is(&p[0], 1, 1) && p[0].data[0] != 0 && is(&p[1], 9, 12) && is(&p[2], 5, 4) && is(&p[3], 5, 4) && is(&p[4], 5, 4) && is(&p[5], 4, 4);
    if !shape {
        return None;
    }
    let f = |r: &Rec<'_>| f32::from_le_bytes(r.data.try_into().unwrap());
    let n = usize::try_from(i32::from_le_bytes(p[5].data.try_into().unwrap())).ok()?;
    let label = match n {
        0 => String::new(),
        n => {
            let r = recs.get(from + 6).filter(|r| is(r, 2, n))?;
            text(r.data).ok()?
        }
    };
    let offset = [0, 1, 2].map(|i| f32::from_le_bytes(p[1].data[4 * i..4 * i + 4].try_into().unwrap()));
    let b = BeltBinding { label, offset, closest_t: f(&p[2]), time: f(&p[3]), speed: f(&p[4]) };
    [b.offset[0], b.offset[1], b.offset[2], b.closest_t, b.time, b.speed].iter().all(|v| v.is_finite()).then_some(b)
}

/// The record types of one block of the team table.
pub(super) const TEAM_SHAPE: [u32; 7] = [5, 5, 4, 5, 5, 4, 4];

/// What an Armada I mission map stores for a placed craft (ships and stations are both
/// crafts), read from the object's native class payload.
///
/// The payload of a craft in a mission map (read from the executable, static: the craft and
/// game-object serializers) ends with the craft's three records `curShieldDelay`, `curCrew`,
/// `m_nameIndex` (stations put their own records before them), then the game object's block:
/// position, `euler` (two floats, three vectors), a 32-byte name, `isSelected`, `isVisible`,
/// `seen`, `Invincible`, `healthRatio`, `curHealth`, `maxHealth`, the three special energy
/// floats, `aiProcess`, `perceivedTeam` and the 64-byte race. On load the original takes
/// `maxHealth` from the map, sets the health to `maxHealth x healthRatio` (a ratio above 1 is
/// taken as 1; `curHealth` is not read back) and the crew to `curCrew`, then runs its derelict
/// check. In the stock campaign maps every craft with `healthRatio` 0 also has `curCrew` 0:
/// the map's derelicts (read from data; measured on the original: they load at health 0,
/// crew 0, derelict).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct A1CraftState {
    pub crew: f32,
    /// As stored; the importer applies the original's clamp.
    pub health_ratio: f32,
    pub max_health: f32,
}

/// The game-object block that closes every object payload of a mission map, as record type and size.
const GAME_OBJECT: [(u32, usize); 20] = [
    (9, 12), (5, 4), (5, 4), (9, 12), (9, 12), (9, 12), (2, 32), (1, 1), (4, 4), (4, 4),
    (1, 1), (5, 4), (5, 4), (5, 4), (5, 4), (5, 4), (5, 4), (1, 1), (4, 4), (2, 64),
];

/// [`A1CraftState`] of the object payload `recs[from..to]`: the game-object block, preceded by the
/// craft's `curShieldDelay`, `curCrew`, `m_nameIndex`. `None` for objects that are not crafts and for
/// values that are not finite.
fn craft_state(recs: &[Rec<'_>], from: usize, to: usize) -> Option<A1CraftState> {
    let at = (from + 3..=to.checked_sub(GAME_OBJECT.len())?).find(|&i| {
        GAME_OBJECT.iter().zip(&recs[i..]).all(|(&(k, n), r)| is(r, k, n))
    })?;
    if !(is(&recs[at - 3], 5, 4) && is(&recs[at - 2], 5, 4) && is(&recs[at - 1], 4, 4)) {
        return None;
    }
    let f = |r: &Rec<'_>| f32::from_le_bytes(r.data.try_into().unwrap());
    let state = A1CraftState { crew: f(&recs[at - 2]), health_ratio: f(&recs[at + 11]), max_health: f(&recs[at + 13]) };
    [state.crew, state.health_ratio, state.max_health].iter().all(|v| v.is_finite()).then_some(state)
}

/// The map's team table: nine blocks of seven numeric records right before the mission descriptor; the last two
/// records of a block are the hull and map colour entries. `None` when the records do not have that shape.
fn team_block(recs: &[Rec<'_>], mission_at: usize) -> Option<Vec<[u32; 7]>> {
    let block = &recs[mission_at.checked_sub(9 * TEAM_SHAPE.len())?..mission_at];
    if !block.iter().enumerate().all(|(i, r)| is(r, TEAM_SHAPE[i % TEAM_SHAPE.len()], 4)) {
        return None;
    }
    let word = |r: &Rec<'_>| u32::from_le_bytes(r.data.try_into().unwrap());
    Some(block.chunks_exact(TEAM_SHAPE.len()).map(|b| std::array::from_fn(|i| word(&b[i]))).collect())
}

/// What one team of an Armada I map starts with, read from the map's team table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct A1TeamStart {
    pub dilithium: f32,
    /// The team's maximum dilithium stock.
    pub max_dilithium: f32,
    /// The team's crew stock.
    pub crew: f32,
    /// The most crew the team's stock can hold.
    pub max_crew: f32,
    /// The team's officer limit.
    pub officers: i32,
}

impl A1TeamStart {
    /// Interpret the five non-colour words of a parsed team record.
    pub fn from_words(words: [u32; 5]) -> Self {
        let [dilithium, max_dilithium, officers, crew, max_crew] = words;
        Self {
            dilithium: f32::from_bits(dilithium),
            max_dilithium: f32::from_bits(max_dilithium),
            officers: officers as i32,
            crew: f32::from_bits(crew),
            max_crew: f32::from_bits(max_crew),
        }
    }
}

/// The start values of an Armada I map's team table: one entry per team 1 to 8 (index `n` is team `n + 1`;
/// block 0, the neutral team, is not returned). Empty when the map is not an Armada I binary map or its team
/// block does not have the nine-block shape of [`team_block`].
///
/// Per block the seven records are start dilithium (f32), maximum dilithium (f32), officer limit
/// (i32), start crew (f32), maximum crew (f32), then the two colour entries. Evidence: read from
/// data. Start crew and maximum crew: read from the executable, static, and measured. The meaning of the
/// dilithium and officer records is inferred, from agreement with the header keys `cfgStartingDilithium`
/// and `cfgMaxOfficers` on the maps read and from one player report. Interim for those two. For the officer limit the record's relation to the
/// starting stations is not uniform on the maps read, and whether the original shows the record itself at
/// the start is not measured.
pub fn team_starts(data: &[u8]) -> Vec<A1TeamStart> {
    match team_table(data) {
        A1StartTable::Found(t) => t,
        _ => Vec::new(),
    }
}

/// What [`team_table`] found.
#[derive(Debug, Clone, PartialEq)]
pub enum A1StartTable {
    /// Not a binary Armada I map, or no room for a team block before the mission descriptor.
    Absent,
    /// The records before the mission descriptor are not the team block's shape: nothing is read.
    Refused,
    /// Teams 1 to 8.
    Found(Vec<A1TeamStart>),
}

/// [`team_starts`] saying why it read nothing.
pub fn team_table(data: &[u8]) -> A1StartTable {
    let Ok(header) = super::inspect_header(data) else { return A1StartTable::Absent };
    if !header.binary_save {
        return A1StartTable::Absent;
    }
    let Ok(recs) = records(data, header.metadata_offset) else { return A1StartTable::Absent };
    let mut markers = recs.windows(5).enumerate().filter(|(_, w)| mission(w));
    let (Some((mission_at, _)), None) = (markers.next(), markers.next()) else { return A1StartTable::Absent };
    start_block(&recs, mission_at)
}

/// [`team_table`] of the records before the mission descriptor at `mission_at`.
fn start_block(recs: &[Rec<'_>], mission_at: usize) -> A1StartTable {
    if mission_at < 9 * TEAM_SHAPE.len() {
        return A1StartTable::Absent;
    }
    let Some(blocks) = team_block(recs, mission_at) else { return A1StartTable::Refused };
    A1StartTable::Found(blocks.iter().skip(1).map(|b| A1TeamStart::from_words([b[0], b[1], b[2], b[3], b[4]])).collect())
}

fn mission(recs: &[Rec<'_>]) -> bool {
    is(&recs[0], 2, 40) && is(&recs[1], 8, 4) && is(&recs[2], 2, 64) && is(&recs[3], 2, 64) && is(&recs[4], 0, 64)
}

pub(crate) fn parse_map(data: &[u8], header: Header) -> Result<Map, BznError> {
    if !header.binary_save {
        return Err(BznError::UnsupportedArmada1Import {
            version: header.version,
        });
    }
    let recs = records(data, header.metadata_offset)?;
    let mut r = Reader { recs: &recs, at: 0 };
    let file_name = r.string(2, Some(16), "msn_filename text16")?;
    if !r.boolean("missionSave bool")? {
        return Err(BznError::UnsupportedArmada1Feature(
            "saved-game state (missionSave=false)",
        ));
    }
    let terrain_name = r.string(2, Some(100), "TerrainName text100")?;
    let source = r.bounds()?;
    let resized = r.boolean("resize bool")?;
    let target = if resized { r.bounds()? } else { source };
    let coords = Coordinates {
        source,
        target,
        resized,
    };
    let ambient = [
        r.scalar("ambient red")?,
        r.scalar("ambient green")?,
        r.scalar("ambient blue")?,
    ];
    let background = r.string(2, Some(100), "BackgroundArt text100")?;
    let tech_tree_file = r.string(2, Some(128), "techTreeFilename text128")?;
    let race = r.string(2, Some(128), "race text128")?;
    let declared_object_count = r.count("nonnegative object count bounded by remaining records")?;
    let objects_at = r.at;
    let mut markers = recs
        .windows(5)
        .enumerate()
        .skip(objects_at)
        .filter(|(_, window)| mission(window));
    let mission_at = markers
        .next()
        .map(|(at, _)| at)
        .ok_or_else(|| invalid(objects_at, "mission descriptor"))?;
    if let Some((at, _)) = markers.next() {
        return Err(invalid(at, "one unambiguous mission descriptor"));
    }

    let mut indices = Vec::new();
    for at in objects_at..mission_at {
        if at + 7 <= mission_at && placement(&recs[at..at + 7]) {
            indices.push(at);
        }
    }
    if declared_object_count != indices.len() {
        return Err(BznError::Armada1ObjectCount {
            declared: declared_object_count,
            found: indices.len(),
        });
    }
    if indices.first().copied().unwrap_or(mission_at) != objects_at {
        return Err(invalid(
            objects_at,
            "object list begins with placement or empty mission block",
        ));
    }
    let mut objects = Vec::with_capacity(indices.len());
    let mut object_refs = Vec::with_capacity(indices.len());
    let mut payload_refs = Vec::with_capacity(indices.len());
    let mut belt_bindings = Vec::with_capacity(indices.len());
    let mut initial_positions = Vec::with_capacity(indices.len());
    let ends: Vec<usize> = indices.iter().skip(1).copied().chain([mission_at]).collect();
    for (at, end) in indices.into_iter().zip(ends) {
        let mut o = Reader { recs: &recs, at };
        let odf = strip_odf(&o.string(7, Some(8), "PrjID eight bytes")?);
        if odf.is_empty() {
            return Err(invalid(at, "nonempty PrjID"));
        }
        let entity_id = o.integer("EntityID")?;
        let pos_at = o.at;
        let position = floats::<3>(o.bytes(9, 12, "position vector3")?, pos_at)?;
        let position = coords.point(position, pos_at)?;
        initial_positions.push(position);
        let team = o.integer("team")?;
        let label = o.string(2, Some(40), "label text40")?;
        object_refs.push(o.word(8, "obj_addr reference")?);
        let matrix_at = o.at;
        let mut transform = floats::<12>(o.bytes(11, 48, "transform Matrix34")?, matrix_at)?;
        let p = coords.point([transform[9], transform[10], transform[11]], matrix_at)?;
        transform[9..12].copy_from_slice(&p);
        payload_refs.push(recs.get(matrix_at + 1).filter(|r| is(r, 8, 4)).map(|r| u32::from_le_bytes(r.data.try_into().unwrap())));
        belt_bindings.push(belt_binding(&recs, matrix_at + 1));
        objects.push(MapObject {
            odf,
            entity_id,
            team,
            label,
            instance_name: String::new(),
            instance_name_raw: Vec::new(),
            initial_position: Some(position),
            transform,
            light_colour: light_colour(&recs, matrix_at + 1),
            a1_state: craft_state(&recs, matrix_at + 1, end),
            a2_references: None,
            a2_class_handle: None,
        });
    }

    if payload_refs.iter().all(Option::is_none) {
        payload_refs.clear();
    }
    if belt_bindings.iter().all(Option::is_none) {
        belt_bindings.clear();
    }
    r.at = mission_at;
    let mission_type = r.string(2, Some(40), "mission class text40")?;
    if !matches!(mission_type.as_str(), "EmptyMission" | "Inst4XMission") {
        return Err(BznError::UnsupportedArmada1Feature(
            "mission class (expected EmptyMission or Inst4XMission)",
        ));
    }
    let mission_reference = r.word(8, "mission reference")?;
    let scripts = [
        r.string(2, Some(64), "scriptName text64")?,
        r.string(2, Some(64), "ruleName text64")?,
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect();
    let mut mission_title = [0; 64];
    mission_title.copy_from_slice(r.bytes(0, 64, "missionTitle raw64")?);
    let description = text(&mission_title)?;

    let area_count = r.count("nonnegative AOI count bounded by remaining records")?;
    if area_count > recs.len().saturating_sub(r.at) / 6 {
        return Err(invalid(r.at, "complete AOI list"));
    }
    let mut areas = Vec::with_capacity(area_count);
    for _ in 0..area_count {
        areas.push(AreaOfInterest {
            object_ref: r.word(8, "AOI object reference")?,
            team: r.integer("AOI team")?,
            interesting: r.boolean("AOI interesting")?,
            inside: r.boolean("AOI inside")?,
            value: r.integer("AOI value")?,
            force: r.integer("AOI force")?,
        });
    }
    let path_count = r.count("nonnegative AiPath count bounded by remaining records")?;
    if path_count > recs.len().saturating_sub(r.at) / 6 {
        return Err(invalid(r.at, "complete AiPath list"));
    }
    let mut paths = Vec::with_capacity(path_count);
    for _ in 0..path_count {
        let reference = r.word(0, "AiPath old_ptr raw4")?;
        let label_at = r.at;
        let label_len = r.integer("AiPath label length")?;
        if label_len < 0 {
            return Err(invalid(label_at, "nonnegative AiPath label length"));
        }
        let label = if label_len == 0 {
            String::new()
        } else {
            r.string(2, Some(label_len as usize), "AiPath label")?
        };
        let point_at = r.at;
        let n = r.integer("AiPath point count")?;
        let len = usize::try_from(n)
            .ok()
            .and_then(|n| n.checked_mul(12))
            .ok_or_else(|| invalid(point_at, "nonnegative bounded AiPath point count"))?;
        let payload_at = r.at;
        let bytes = r.bytes(9, len, "AiPath point array")?;
        let mut points = Vec::with_capacity(bytes.len() / 12);
        for b in bytes.chunks_exact(12) {
            points.push(coords.point(floats::<3>(b, payload_at)?, payload_at)?);
        }
        let path_type = r.word(0, "AiPath pathType raw4")? as i32;
        let asteroid_belt_speed = r.scalar("AiPath asteroid_belt_speed")?;
        paths.push(AiPath {
            reference,
            label,
            points,
            path_type,
            asteroid_belt_speed,
        });
    }
    if r.at != recs.len() {
        return Err(invalid(r.at, "end of map after AiPaths"));
    }
    let min_extent = target.min;
    let size = [0, 1, 2].map(|i| target.max[i] - target.min[i]);
    let teams = team_block(&recs, mission_at).unwrap_or_default();
    let team_colours = teams.iter().map(|b| [b[5], b[6]]).collect();
    let team_values = teams.iter().map(|b| [b[0], b[1], b[2], b[3], b[4]]).collect();
    Ok(Map {
        version: header.version,
        binary: true,
        team_colours,
        mission_type,
        description,
        file_name,
        tech_tree: tech_tree_file.clone(),
        tech_tree_file,
        race,
        min_extent,
        size,
        ambient,
        background,
        objects,
        scripts,
        a1: Some(MapData {
            header,
            terrain_name,
            source_bounds: (source.min, source.max),
            resized,
            declared_object_count,
            object_refs,
            payload_refs,
            belt_bindings,
            initial_positions,
            team_values,
            mission_title,
            mission_reference,
            paths,
            areas,
        }),
        ..Default::default()
    })
}

#[cfg(test)]
mod team_colour_tests {
    use super::*;

    fn rec(kind: u32, v: u32) -> (u32, Vec<u8>) {
        (kind, v.to_le_bytes().to_vec())
    }

    fn block(colours: &[[u32; 2]]) -> Vec<(u32, Vec<u8>)> {
        colours.iter().flat_map(|c| [rec(5, 0), rec(5, 0), rec(4, 0), rec(5, 0), rec(5, 0), rec(4, c[0]), rec(4, c[1])]).collect()
    }

    fn read(owned: &[(u32, Vec<u8>)]) -> Vec<[u32; 2]> {
        let recs: Vec<Rec<'_>> = owned.iter().map(|(k, d)| Rec { kind: *k, data: d }).collect();
        team_block(&recs, recs.len()).unwrap_or_default().iter().map(|b| [b[5], b[6]]).collect()
    }

    #[test]
    fn nine_blocks_before_the_mission_are_read() {
        let colours: Vec<[u32; 2]> = (0..9).map(|n| [n + 10, n]).collect();
        assert_eq!(read(&block(&colours)), colours);
    }

    #[test]
    fn start_values_come_from_records_one_three_four_and_five_of_teams_one_to_eight() {
        // Own-authored numbers; block 0 (neutral) is skipped, so index n is team n + 1.
        let owned: Vec<(u32, Vec<u8>)> = (0..9u32)
            .flat_map(|n| {
                let f = |v: f32| (5, v.to_le_bytes().to_vec());
                [f(n as f32 * 10.0 + 1.0), f(2.0), rec(4, n * 100 + 7), f(n as f32 * 1000.0 + 3.0), f(n as f32 * 1000.0 + 5.0), rec(4, 0), rec(4, 0)]
            })
            .collect();
        let recs: Vec<Rec<'_>> = owned.iter().map(|(k, d)| Rec { kind: *k, data: d }).collect();
        let A1StartTable::Found(got) = start_block(&recs, recs.len()) else { panic!("a table") };
        assert_eq!(got.len(), 8);
        assert_eq!(got[0], A1TeamStart { dilithium: 11.0, max_dilithium: 2.0, crew: 1003.0, max_crew: 1005.0, officers: 107 });
        assert_eq!(got[7], A1TeamStart { dilithium: 81.0, max_dilithium: 2.0, crew: 8003.0, max_crew: 8005.0, officers: 807 });
        assert_eq!(start_block(&recs[..recs.len() - 1], recs.len() - 1), A1StartTable::Absent, "a short table");
        let mut skew = owned.clone();
        skew[2].0 = 5;
        let skew: Vec<Rec<'_>> = skew.iter().map(|(k, d)| Rec { kind: *k, data: d }).collect();
        assert_eq!(start_block(&skew, skew.len()), A1StartTable::Refused, "a misshapen table is refused, not absent");
        assert_eq!(team_table(b"not a map"), A1StartTable::Absent);
    }

    #[test]
    fn a_missing_or_misshapen_block_reads_as_empty() {
        assert!(read(&[]).is_empty());
        let eight: Vec<[u32; 2]> = (0..8).map(|n| [n, n]).collect();
        let mut recs = block(&eight);
        assert!(read(&recs).is_empty(), "eight blocks are not the table");
        recs = block(&(0..9).map(|n| [n, n]).collect::<Vec<_>>());
        recs[12].0 = 5;
        assert!(read(&recs).is_empty(), "a record of the wrong kind");
    }
}
