//! Map writer (CON-32): a [`Map`] back to BZN bytes that [`crate::parse`]
//! reads as the same [`Map`].
//!
//! Two bodies, chosen by [`Map::binary`], each in the layout the reader's
//! anchors expect (see the crate docs):
//!
//! - **binary**: the header text, then records `u32 type, u32 size, data`:
//!   five length-prefixed header strings (mission type, a spare, description,
//!   a spare, file name), the tech tree and script names, the extent and size
//!   vectors, the start-location count and table, the three ambient floats, the
//!   four fixed background buffers (100, 100, 128, 128 bytes), the object count
//!   and the objects (`PrjIdLen`, `PrjID`, id, position, team, label buffer,
//!   opaque id, transform);
//! - **text**: `name [1] =` fields, strings as a length then a hex value,
//!   vectors as nested `x`, `y`, `z`.
//!
//! The round trip is exact for what [`Map`] holds, and that is all of what the
//! reader takes from a file. It is not a byte copy of the original: unread
//! parts of a file (records the reader skips, formatting, the spare strings)
//! are written in a canonical form, so [`write`] of a map read from an install
//! is not byte-equal to its file. Armada 1 bodies ([`Map::a1`]) are written by
//! [`crate::a1`] (CON-38, light colours CON-41). Text maps hold two scripts.
//!
//! The native save format for editor-made maps is `MapDef` as JSON5
//! (`sta_content::json5::save_map`).

use crate::{Map, MapObject, StartLoc};

/// Why a map could not be written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WriteError {
    #[error("the Armada 1 map does not reproduce through its own record layout (a count, a bound or a resized position that float rounding cannot map back)")]
    A1NotExact,
    #[error("the Armada 1 body written for this map does not read back: {0}")]
    A1Reparse(String),
    #[error(
        "Star Trek: Legacy SOL maps are not written; the BZN writer would produce a file that reads back as a broken SOL"
    )]
    Sol,
    #[error("{0} start locations are announced but none are given")]
    StartCount(i32),
    #[error("{field} is {len} bytes; the format holds {max}")]
    TooLong {
        field: &'static str,
        len: usize,
        max: usize,
    },
    #[error("object {index} has no ODF name")]
    EmptyOdf { index: usize },
    #[error("invalid object-editor record for entity {0}")]
    ObjectEditor(i32),
    #[error("{0} is not a finite number")]
    NotFinite(&'static str),
    #[error("a text map holds at most two scripts, this one has {0}")]
    TooManyScripts(usize),
}

/// Fixed buffer sizes of the binary background block.
const BACKGROUND: usize = 100;
const STARFIELD: usize = 100;
const TECH_TREE_FILE: usize = 128;
const RACE: usize = 128;
/// An object's label buffer, at least.
const LABEL: usize = 40;

/// Write `map` in its own format ([`Map::binary`]).
pub fn write(map: &Map) -> Result<Vec<u8>, WriteError> {
    if let Some(data) = &map.a1 {
        return crate::a1::write_map(map, data);
    }
    if map.version == crate::sol::VERSION {
        return Err(WriteError::Sol);
    }
    check(map)?;
    if map.binary && map.start_locs.is_empty() && map.start_count != 0 {
        return Err(WriteError::StartCount(map.start_count));
    }
    if map.binary {
        binary(map)
    } else {
        text(map).map(String::into_bytes)
    }
}

fn check(map: &Map) -> Result<(), WriteError> {
    let vectors = [
        ("min_extent", &map.min_extent),
        ("size", &map.size),
        ("ambient", &map.ambient),
    ];
    for (name, v) in vectors {
        if !v.iter().all(|f| f.is_finite()) {
            return Err(WriteError::NotFinite(name));
        }
    }
    for s in &map.start_locs {
        if !s.pos.iter().all(|f| f.is_finite()) {
            return Err(WriteError::NotFinite("start location"));
        }
    }
    for p in &map.paths {
        if !p.points.iter().flatten().all(|f| f.is_finite()) || !p.belt_speed.is_finite() {
            return Err(WriteError::NotFinite("path point"));
        }
        if p.label.contains('\0') || p.label.contains(['\r', '\n']) {
            return Err(WriteError::NotFinite("path label"));
        }
    }
    for (index, o) in map.objects.iter().enumerate() {
        if o.odf.len() >= i16::MAX as usize {
            return Err(WriteError::TooLong {
                field: "odf name",
                len: o.odf.len(),
                max: i16::MAX as usize - 1,
            });
        }
        if o.odf.is_empty() {
            return Err(WriteError::EmptyOdf { index });
        }
        if !o
            .transform
            .iter()
            .chain(o.initial_position.iter().flatten())
            .all(|f| f.is_finite())
        {
            return Err(WriteError::NotFinite("object transform"));
        }
        if !o.light_colour.iter().flatten().all(|f| f.is_finite()) {
            return Err(WriteError::NotFinite("light colour"));
        }
    }
    Ok(())
}

fn header(map: &Map, binary: bool) -> Vec<u8> {
    format!(
        "version [1] =\r\n{}\r\nBinaryMode [1] =\r\n{binary}\r\n",
        map.version
    )
    .into_bytes()
}

// ---------------------------------------------------------------- binary

struct Records(Vec<u8>);

impl Records {
    fn rec(&mut self, kind: u32, data: &[u8]) {
        self.0.extend(kind.to_le_bytes());
        self.0.extend((data.len() as u32).to_le_bytes());
        self.0.extend(data);
    }
    fn i32(&mut self, v: i32) {
        self.rec(4, &v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.rec(5, &v.to_le_bytes());
    }
    fn vec3(&mut self, v: [f32; 3]) {
        let b: Vec<u8> = v.iter().flat_map(|f| f.to_le_bytes()).collect();
        self.rec(9, &b);
    }
    /// Length (with the NUL), then the string, even when empty: the header
    /// strings are found by their position.
    fn string(&mut self, s: &str) {
        let mut b = s.as_bytes().to_vec();
        b.push(0);
        self.i32(b.len() as i32);
        self.rec(0, &b);
    }
    /// As [`Records::string`], but an empty string is only its zero length.
    fn lp_string(&mut self, s: &str) {
        if s.is_empty() {
            self.i32(0);
        } else {
            self.string(s);
        }
    }
    /// A zero-padded text buffer of `n` bytes.
    fn buffer(&mut self, field: &'static str, s: &str, n: usize) -> Result<(), WriteError> {
        self.bytes_buffer(field, s.as_bytes(), n)
    }

    fn bytes_buffer(&mut self, field: &'static str, s: &[u8], n: usize) -> Result<(), WriteError> {
        if s.len() >= n {
            return Err(WriteError::TooLong {
                field,
                len: s.len(),
                max: n - 1,
            });
        }
        let mut b = s.to_vec();
        b.resize(n, 0);
        self.rec(2, &b);
        Ok(())
    }
}

fn binary(map: &Map) -> Result<Vec<u8>, WriteError> {
    let mut r = Records(header(map, true));
    // Header strings, by position: mission type, spare, description, spare,
    // file name; then the tech tree and scripts, which are found by extension.
    for s in [&map.mission_type, "", &map.description, "", &map.file_name] {
        r.string(s);
    }
    if !map.tech_tree.is_empty() {
        r.string(&map.tech_tree);
    }
    for s in &map.scripts {
        r.string(s);
    }
    r.vec3(map.min_extent);
    r.vec3(map.size);

    if !map.start_locs.is_empty() {
        if map.latinum_goal.is_some() || map.defend_time.is_some() {
            for _ in 0..3 {
                r.rec(1, &[0]);
            }
            r.f32(map.defend_time.unwrap_or_default());
            r.f32(map.latinum_goal.unwrap_or_default());
            r.i32(0);
        }
        r.i32(map.start_count);
        for s in &map.start_locs {
            r.vec3(s.pos);
            r.lp_string(&s.kind);
            r.i32(s.team);
            r.lp_string(&s.race);
            for _ in 0..4 {
                r.f32(-1.0);
            }
            r.lp_string("");
            r.lp_string("empty");
        }
    }

    for v in map.ambient {
        r.f32(v);
    }
    r.buffer("background", &map.background, BACKGROUND)?;
    r.buffer("starfield", &map.starfield_odf, STARFIELD)?;
    r.buffer("tech tree file", &map.tech_tree_file, TECH_TREE_FILE)?;
    r.buffer("race", &map.race, RACE)?;

    r.i32(map.objects.len() as i32);
    for o in &map.objects {
        let mut name = o.odf.as_bytes().to_vec();
        name.push(0);
        r.rec(3, &(name.len() as i16).to_le_bytes());
        r.rec(2, &name);
        r.i32(o.entity_id);
        r.vec3(
            o.initial_position
                .unwrap_or([o.transform[9], o.transform[10], o.transform[11]]),
        );
        r.i32(o.team);
        r.buffer("label", &o.label, LABEL.max(o.label.len() + 1))?;
        // The stored bytes while they still read as `instance_name`, so a round trip keeps them as
        // written; a name edited since is written as edited.
        let raw = &o.instance_name_raw;
        let name = if !raw.is_empty() && String::from_utf8_lossy(raw).trim() == o.instance_name { raw } else { o.instance_name.as_bytes() };
        if !name.is_empty() {
            r.bytes_buffer("instance name", name, 128)?;
        }
        let references = o.a2_references;
        r.rec(8, &references.map_or(0, |refs| refs.object).to_le_bytes());
        let t: Vec<u8> = o.transform.iter().flat_map(|f| f.to_le_bytes()).collect();
        r.rec(11, &t);
        if let Some(partner) = references.and_then(|refs| refs.payload) {
            r.rec(8, &partner.to_le_bytes());
        } else if let Some(handle) = o.a2_class_handle {
            r.i32(handle);
        } else if let Some(colour) = o.light_colour {
            light(&mut r, colour, o.transform);
        }
        if let Some(value) = map.craft_overrides.get(&o.entity_id) {
            r.rec(0, &value.encoded().ok_or(WriteError::ObjectEditor(o.entity_id))?);
        }
    }
    // The path list ends the file (see `crate::paths`); the pointer word is 0.
    r.i32(map.paths.len() as i32);
    for p in &map.paths {
        r.rec(0, &0u32.to_le_bytes());
        r.i32(p.label.len() as i32);
        if !p.label.is_empty() {
            r.rec(0, p.label.as_bytes());
        }
        r.i32(p.points.len() as i32);
        if !p.points.is_empty() {
            let b: Vec<u8> = p.points.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
            r.rec(9, &b);
        }
        r.rec(0, &p.path_type.to_le_bytes());
        r.f32(p.belt_speed);
        r.i32(p.nebula_type);
    }
    Ok(r.0)
}

/// A light's class data in the records the reader knows it by ([`crate::a1::light_colour`]): the colour, the
/// position, a speed and its inverse, three vectors and the 32-byte name.
fn light(r: &mut Records, colour: [f32; 3], transform: [f32; 12]) {
    for c in colour {
        r.f32(c);
    }
    r.vec3([transform[9], transform[10], transform[11]]);
    // A light at rest: no speed, the "infinite" inverse the games store for it, no motion.
    r.f32(0.0);
    r.f32(f32::from_bits(0x7149_F2CA));
    for _ in 0..3 {
        r.vec3([0.0; 3]);
    }
    let mut name = b"Directional light".to_vec();
    name.resize(32, 0);
    r.rec(2, &name);
}

// ---------------------------------------------------------------- text

fn hex(s: &str) -> String {
    s.bytes()
        .chain(std::iter::once(0))
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `NAME [1] =` / length / `NAME = hex`.
fn text_string(out: &mut String, name: &str, s: &str) {
    if s.is_empty() {
        out.push_str(&format!("{name} [1] =\r\n0\r\n{name} = \r\n"));
    } else {
        out.push_str(&format!(
            "{name} [1] =\r\n{}\r\n{name} = {}\r\n",
            s.len() + 1,
            hex(s)
        ));
    }
}

fn text_vec3(out: &mut String, name: &str, v: [f32; 3]) {
    out.push_str(&format!(
        "{name} [1] =\r\n  x [1] =\r\n{}\r\n  y [1] =\r\n{}\r\n  z [1] =\r\n{}\r\n",
        v[0], v[1], v[2]
    ));
}

fn text_start(out: &mut String, s: &StartLoc) {
    text_vec3(out, "SLPos", s.pos);
    text_string(out, "SLType", &s.kind);
    out.push_str(&format!("SLLkTeam [1] =\r\n{}\r\n", s.team));
    text_string(out, "SLLkRace", &s.race);
    out.push_str("SLLat [1] =\r\n-1\r\n");
}

const TRANSFORM: [&str; 12] = [
    "right_x",
    "right_y",
    "right_z",
    "up_x",
    "up_y",
    "up_z",
    "front_x",
    "front_y",
    "front_z",
    "position.x",
    "position.y",
    "position.z",
];

fn text_object(out: &mut String, o: &MapObject) {
    out.push_str("[GameObject]\r\n");
    out.push_str(&format!(
        "PrjIdLen [1] =\r\n{}\r\nPrjID = {}\r\n",
        o.odf.len() + 1,
        hex(&o.odf)
    ));
    // After a `name = value` line, so the label is never read as hex.
    out.push_str(&format!("label = {}\r\n", o.label));
    out.push_str(&format!(
        "EntityID [1] =\r\n{}\r\nteam [1] =\r\n{}\r\n",
        o.entity_id, o.team
    ));
    if let Some(p) = o.initial_position {
        text_vec3(out, "pos", p);
    }
    if let Some(c) = o.light_colour {
        out.push_str(&format!("lightColorRed [1] =\r\n{}\r\nlightColorGreen [1] =\r\n{}\r\nlightColorBlue [1] =\r\n{}\r\n", c[0], c[1], c[2]));
    }
    out.push_str("transform [1] =\r\n");
    for (name, v) in TRANSFORM.iter().zip(o.transform) {
        out.push_str(&format!("  {name} [1] =\r\n{v}\r\n"));
    }
    // This crate does not know classes: another class's handle gets the name too, and nothing reads it.
    if let Some(handle) = o.a2_class_handle {
        out.push_str(&format!("{} [1] =\r\n{handle}\r\n", crate::PLANET_HANDLE));
    }
}

fn text(map: &Map) -> Result<String, WriteError> {
    if map.scripts.len() > 2 {
        return Err(WriteError::TooManyScripts(map.scripts.len()));
    }
    let mut out = String::from_utf8(header(map, false)).expect("ASCII");
    text_string(&mut out, "MPDType", &map.mission_type);
    text_string(&mut out, "MPDDescription", &map.description);
    text_string(&mut out, "MPDFilename", &map.file_name);
    text_string(&mut out, "MPDTechTree", &map.tech_tree);
    text_string(
        &mut out,
        "MPDScriptFile",
        map.scripts.first().map_or("", String::as_str),
    );
    if let Some(rule) = map.scripts.get(1) {
        text_string(&mut out, "MPDRuleFile", rule);
    }
    text_vec3(&mut out, "MPDMinExtent", map.min_extent);
    text_vec3(&mut out, "MPDSize", map.size);
    if let Some(seconds) = map.defend_time {
        out.push_str(&format!("MPDDefTime [1] =\r\n{seconds}\r\n"));
    }
    if let Some(goal) = map.latinum_goal {
        out.push_str(&format!("MPDLatCollect [1] =\r\n{goal}\r\n"));
    }
    out.push_str(&format!("MPDStLoc [1] =\r\n{}\r\n", map.start_count));
    for s in &map.start_locs {
        text_start(&mut out, s);
    }
    for (name, v) in ["AmbientRed", "AmbientGreen", "AmbientBlue"]
        .iter()
        .zip(map.ambient)
    {
        out.push_str(&format!("{name} [1] =\r\n{v}\r\n"));
    }
    out.push_str(&format!("BackgroundArt = {}\r\n", map.background));
    out.push_str(&format!("StarfieldOdf = {}\r\n", map.starfield_odf));
    out.push_str(&format!("techTreeFilename = {}\r\n", map.tech_tree_file));
    out.push_str(&format!("raceName = {}\r\n", map.race));
    for o in &map.objects {
        text_object(&mut out, o);
        if let Some(value) = map.craft_overrides.get(&o.entity_id) {
            use std::fmt::Write;
            out.push_str("a2fo_objectEditor = ");
            for byte in value.encoded().ok_or(WriteError::ObjectEditor(o.entity_id))? {
                write!(out, "{byte:02X}").expect("writing a string");
            }
            out.push_str("\r\n");
        }
    }
    out.push_str(&format!("[AiPaths]\r\ncount [1] =\r\n{}\r\n", map.paths.len()));
    for p in &map.paths {
        out.push_str(&format!(
            "[AiPath]\r\nold_ptr = 00000000\r\nsize [1] =\r\n{}\r\nm_pLabel = {}\r\npointCount [1] =\r\n{}\r\npoints [{}] =\r\n",
            p.label.len(),
            p.label,
            p.points.len(),
            p.points.len()
        ));
        for v in &p.points {
            out.push_str(&format!("  x [1] =\r\n{}\r\n  y [1] =\r\n{}\r\n  z [1] =\r\n{}\r\n", v[0], v[1], v[2]));
        }
        let t = p.path_type.to_le_bytes();
        out.push_str(&format!(
            "pathType = {:02x}{:02x}{:02x}{:02x}\r\nasteroid_belt_speed [1] =\r\n{}\r\nm_nebula_type [1] =\r\n{}\r\n",
            t[0], t[1], t[2], t[3], p.belt_speed, p.nebula_type
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The records of a binary map as `(kind, byte range of the record, data range)`.
    fn records(bytes: &[u8]) -> Vec<(u32, std::ops::Range<usize>)> {
        let mut at = bytes.windows(4).position(|w| w == b"true").expect("binary header") + 4;
        while matches!(bytes[at], b'\r' | b'\n') {
            at += 1;
        }
        let mut out = Vec::new();
        while at + 8 <= bytes.len() {
            let kind = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
            out.push((kind, at..at + 8 + size));
            at += 8 + size;
        }
        out
    }

    /// `instance_name` of an object is the 128-byte buffer after its label, trimmed; a blank
    /// buffer and an absent one give nothing, and the next object's buffer is not taken.
    #[test]
    fn a_binary_maps_instance_name_buffer_is_read_after_the_label() {
        let bytes = write(&sample(true)).unwrap();
        let recs = records(&bytes);
        // The first object's label record: a 40-byte string whose text is "Baku".
        let label = recs.iter().position(|(k, r)| *k == 2 && r.len() == 8 + 40 && bytes[r.start + 8..].starts_with(b"Baku")).expect("label record");
        let with = |buffer: &[u8]| {
            let mut out = bytes[..recs[label].1.end].to_vec();
            out.extend_from_slice(&2u32.to_le_bytes());
            out.extend_from_slice(&(buffer.len() as u32).to_le_bytes());
            out.extend_from_slice(buffer);
            out.extend_from_slice(&bytes[recs[label].1.end..]);
            crate::parse(&out).unwrap()
        };
        let mut buffer = b"Tester Prime \0junk".to_vec();
        buffer.resize(128, 0);
        let map = with(&buffer);
        assert_eq!(map.objects[0].instance_name, "Tester Prime");
        assert_eq!(map.objects[1].instance_name, "", "the second object has none");
        assert_eq!(crate::parse(&write(&map).unwrap()).unwrap().objects, map.objects);
        assert_eq!(map.objects[0].label, "Baku", "the script label is not replaced");
        // Blank (spaces) and a buffer of another length are no name.
        assert_eq!(with(&[b' '; 128]).objects[0].instance_name, "");
        assert_eq!(with(&[b'x'; 127]).objects[0].instance_name, "");
        // Non-ASCII bytes do not panic and keep what decodes (lossily).
        let mut high = vec![0xC3, 0xA9, 0xFF, 0xFE, b'z'];
        high.resize(128, 0);
        assert!(!with(&high).objects[0].instance_name.is_empty());
        // The sample as written has no name buffer at all.
        assert!(crate::parse(&bytes).unwrap().objects.iter().all(|o| o.instance_name.is_empty()));
    }

    /// `instance_name_raw` keeps the buffer's bytes up to the NUL as stored (blanks and bytes that
    /// are no UTF-8 included), and a write gives them back unless the name was edited since.
    #[test]
    fn a_binary_maps_instance_name_bytes_are_kept_as_stored() {
        let bytes = write(&sample(true)).unwrap();
        let recs = records(&bytes);
        let label = recs.iter().position(|(k, r)| *k == 2 && r.len() == 8 + 40 && bytes[r.start + 8..].starts_with(b"Baku")).expect("label record");
        let mut buffer = b"  Gr\xE9ault \0junk".to_vec();
        buffer.resize(128, 0);
        let mut out = bytes[..recs[label].1.end].to_vec();
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&128u32.to_le_bytes());
        out.extend_from_slice(&buffer);
        out.extend_from_slice(&bytes[recs[label].1.end..]);
        let mut map = crate::parse(&out).unwrap();
        assert_eq!(map.objects[0].instance_name_raw, b"  Gr\xE9ault ");
        assert_eq!(map.objects[0].instance_name, "Gr\u{FFFD}ault");
        let again = crate::parse(&write(&map).unwrap()).unwrap();
        assert_eq!(again.objects[0].instance_name_raw, b"  Gr\xE9ault ", "written back as stored");
        map.objects[0].instance_name = "Garply".into();
        let edited = crate::parse(&write(&map).unwrap()).unwrap();
        assert_eq!(edited.objects[0].instance_name_raw, b"Garply", "an edited name is written as edited");
    }

    /// Truncated and damaged maps, and the finder over arbitrary records, never panic.
    #[test]
    fn damaged_maps_and_random_records_never_panic_the_name_reader() {
        let bytes = write(&sample(true)).unwrap();
        for cut in (0..bytes.len()).step_by(7) {
            let _ = crate::parse(&bytes[..cut]);
        }
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..200 {
            let mut damaged = bytes.clone();
            for _ in 0..8 {
                let at = (next() as usize) % damaged.len();
                damaged[at] = next() as u8;
            }
            let _ = crate::parse(&damaged);
        }
        let blobs: Vec<Vec<u8>> = [0usize, 1, 2, 4, 12, 48, 127, 128, 129].iter().map(|&n| (0..n).map(|_| next() as u8).collect()).collect();
        for round in 0..300 {
            let recs: Vec<(u32, &[u8])> = (0..(round % 60)).map(|_| ((next() % 14) as u32, blobs[(next() as usize) % blobs.len()].as_slice())).collect();
            for from in [0, 1, recs.len() / 2, recs.len(), recs.len() + 3, usize::MAX - 5, usize::MAX] {
                let _ = crate::instance_name_of(&recs, from);
            }
        }
    }


    fn sample(binary: bool) -> Map {
        let loc = |x: f32, kind: &str, team: i32, race: &str| StartLoc {
            pos: [x, 0.0, x * 2.0],
            kind: kind.into(),
            team,
            race: race.into(),
        };
        Map {
            craft_overrides: Default::default(),
            version: 3013,
            binary,
            mission_type: "mp".into(),
            description: "A test map".into(),
            file_name: "test.bzn".into(),
            tech_tree: "borg.tt".into(),
            scripts: vec!["mmm_loader.dll".into(), "rules.drl".into()],
            min_extent: [-100.0, -5.5, -200.0],
            size: [2000.0, 100.0, 4000.0],
            ambient: [0.25, 0.5, 1.0],
            background: "MbgBaku.SOD".into(),
            starfield_odf: "ststars.odf".into(),
            tech_tree_file: "borg.tt".into(),
            race: "borg".into(),
            latinum_goal: None,
            defend_time: None,
            start_count: 2,
            team_colours: Vec::new(),
            start_locs: vec![
                loc(1000.0, "empty", -1, ""),
                loc(10.5, "player", 1, "race-unspecified"),
                loc(30.25, "ai-easy", -1, ""),
            ],
            objects: vec![
                MapObject {
                    odf: "mbaku".into(),
                    entity_id: 7,
                    team: 2,
                    label: "Baku".into(),
                    instance_name: String::new(),
                    instance_name_raw: Vec::new(),
                    initial_position: Some([15.5, -4.0, 33.0]),
                    transform: [
                        0.0, 0.0, -1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 15.5, -4.0, 33.0,
                    ],
                    light_colour: None,
                    a1_state: None,
                    a2_references: None,
                    a2_class_handle: None,
                },
                MapObject {
                    odf: "fcruiser".into(),
                    entity_id: -9,
                    team: 0,
                    label: String::new(),
                    instance_name: String::new(),
                    instance_name_raw: Vec::new(),
                    initial_position: Some([1.0, 2.0, 3.0]),
                    transform: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 3.0],
                    light_colour: None,
                    a1_state: None,
                    a2_references: None,
                    a2_class_handle: None,
                },
            ],
            paths: vec![
                crate::MapPath {
                    label: "pat_1".into(),
                    points: vec![[1.0, 2.0, 3.0], [-4.5, 0.0, 9.25], [7.0, 0.5, 8.0]],
                    path_type: 2,
                    belt_speed: 0.01,
                    nebula_type: 1,
                },
                crate::MapPath { label: "abcd".into(), points: vec![[10.0, 0.0, 20.0]], path_type: 0, belt_speed: 0.0, nebula_type: 0 },
                crate::MapPath { label: String::new(), points: Vec::new(), path_type: 0, belt_speed: 0.5, nebula_type: -1 },
            ],
            a1: None,
        }
    }

    #[test]
    fn the_objective_parameters_survive_binary_and_text_round_trips() {
        for binary in [true, false] {
            let mut original = sample(binary);
            original.mission_type = "mp-collect_latinum".into();
            original.latinum_goal = Some(12_345.5);
            original.defend_time = Some(1_230.25);
            let parsed = crate::parse(&write(&original).unwrap()).unwrap();
            assert_eq!(parsed.latinum_goal, original.latinum_goal);
            assert_eq!(parsed.defend_time, original.defend_time);
            assert_eq!(parsed.start_locs, original.start_locs);
        }
    }

    #[test]
    fn a_map_without_paths_round_trips_and_reads_none() {
        for binary in [true, false] {
            let mut m = sample(binary);
            m.paths.clear();
            assert_eq!(crate::parse(&write(&m).unwrap()).unwrap(), m);
        }
    }

    #[test]
    fn path_labels_are_found_exactly_then_ignoring_case() {
        let m = sample(true);
        assert_eq!(crate::paths::find(&m.paths, "pat_1").unwrap().points.len(), 3);
        assert_eq!(crate::paths::find(&m.paths, "PAT_1").unwrap().label, "pat_1");
        assert!(crate::paths::find(&m.paths, "nope").is_none());
    }

    #[test]
    fn binary_round_trip() {
        let mut m = sample(true);
        m.objects[0].a2_references = Some(crate::A2ObjectReferences { object: 100, payload: Some(200) });
        m.objects[1].a2_references = Some(crate::A2ObjectReferences { object: 200, payload: Some(0) });
        let bytes = write(&m).unwrap();
        assert_eq!(crate::parse(&bytes).unwrap(), m);
        // Writing is deterministic and a fixed point.
        assert_eq!(write(&crate::parse(&bytes).unwrap()).unwrap(), bytes);
    }

    /// A binary map keeps each light's colour and the objects beside it; an object whose class data only begins like
    /// a light's is none.
    #[test]
    fn light_colours_survive_in_a_binary_map() {
        let mut m = sample(true);
        m.objects[1].odf = "dlight".into();
        m.objects[1].light_colour = Some([1.0, 0.5, 0.25]);
        m.objects.push(MapObject { odf: "zz_backdrop".into(), ..m.objects[0].clone() });
        let bytes = write(&m).unwrap();
        assert_eq!(crate::parse(&bytes).unwrap(), m);
        assert_eq!(write(&crate::parse(&bytes).unwrap()).unwrap(), bytes);

        let name = bytes.windows(17).position(|w| w == b"Directional light").unwrap();
        let mut broken = bytes;
        broken[name - 4..name].copy_from_slice(&31u32.to_le_bytes());
        broken.remove(name + 31);
        assert_eq!(crate::parse(&broken).unwrap().objects[1].light_colour, None);

        m.objects[1].light_colour = Some([f32::NAN, 0.0, 0.0]);
        assert!(matches!(write(&m), Err(WriteError::NotFinite("light colour"))));
    }

    /// The handle that opens an object's class data (an orbital station's planet) survives; a plain number there is
    /// no handle.
    #[test]
    fn a_class_handle_round_trips() {
        for binary in [true, false] {
            let mut m = sample(binary);
            // On the first object: a text field must not run into the next one.
            m.objects[0].a2_class_handle = Some(i32::MIN + 7);
            let bytes = write(&m).unwrap();
            assert_eq!(crate::parse(&bytes).unwrap(), m, "binary {binary}");
            m.objects[0].a2_class_handle = Some(7);
            assert_eq!(crate::parse(&write(&m).unwrap()).unwrap().objects[0].a2_class_handle, None, "binary {binary}");
        }
    }

    #[test]
    fn text_round_trip() {
        let mut m = sample(false);
        m.objects[1].initial_position = None;
        m.objects[1].light_colour = Some([1.0, 0.5, 0.25]);
        let bytes = write(&m).unwrap();
        assert_eq!(crate::parse(&bytes).unwrap(), m);
        assert_eq!(write(&crate::parse(&bytes).unwrap()).unwrap(), bytes);
    }

    #[test]
    fn minimal_maps_round_trip() {
        for binary in [true, false] {
            let m = Map {
                version: 3012,
                binary,
                ..Default::default()
            };
            assert_eq!(
                crate::parse(&write(&m).unwrap()).unwrap(),
                m,
                "binary {binary}"
            );
        }
    }

    #[test]
    fn a_sol_map_is_refused() {
        let m = crate::parse(&crate::sol::tests::fixture()).unwrap();
        assert_eq!(write(&m), Err(WriteError::Sol));
    }

    #[test]
    fn what_cannot_be_written_is_refused() {
        let mut m = sample(true);
        m.background = "x".repeat(100);
        assert!(matches!(
            write(&m),
            Err(WriteError::TooLong {
                field: "background",
                ..
            })
        ));
        let mut m = sample(true);
        m.objects[0].odf.clear();
        assert_eq!(write(&m), Err(WriteError::EmptyOdf { index: 0 }));
        let mut m = sample(true);
        m.size[1] = f32::NAN;
        assert_eq!(write(&m), Err(WriteError::NotFinite("size")));
        let mut m = sample(false);
        m.scripts.push("third.lua".into());
        assert_eq!(write(&m), Err(WriteError::TooManyScripts(3)));
    }

    /// Install-gated, like the reader's own: with `STA64_TEST_BZN_DIRS`
    /// (colon-separated dirs), every A2/FO map reads, writes and reads again
    /// to an equal `Map`, Armada 1 maps included.
    #[test]
    fn installed_maps_round_trip() {
        let Ok(dirs) = std::env::var("STA64_TEST_BZN_DIRS") else {
            eprintln!("SKIP: set STA64_TEST_BZN_DIRS to colon-separated map directories");
            return;
        };
        let (mut ok, mut a1, mut sol, mut bin) = (0, 0, 0, 0);
        let mut failed = Vec::new();
        for dir in dirs.split(':') {
            let Ok(rd) = std::fs::read_dir(dir) else {
                continue;
            };
            for e in rd.flatten() {
                let p = e.path();
                if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("bzn")) {
                    continue;
                }
                let Ok(m) = crate::parse(&std::fs::read(&p).unwrap()) else {
                    continue;
                };
                a1 += m.a1.is_some() as usize;
                if m.version == crate::sol::VERSION {
                    sol += 1;
                }
                let back = write(&m)
                    .map_err(|e| e.to_string())
                    .and_then(|b| crate::parse(&b).map_err(|e| e.to_string()));
                match back {
                    Ok(back) if back == m => {
                        ok += 1;
                        bin += m.binary as usize;
                    }
                    Ok(back) => failed.push(format!(
                        "{}: differs: {}",
                        p.display(),
                        first_difference(&m, &back)
                    )),
                    Err(e) => failed.push(format!("{}: {e}", p.display())),
                }
            }
        }
        eprintln!(
            "round trip: {ok} equal ({bin} binary), {a1} of them Armada 1, {sol} SOL, {} failed",
            failed.len()
        );
        for f in failed.iter().take(15) {
            eprintln!("  {f}");
        }
        assert!(
            failed.is_empty(),
            "{} maps did not round-trip",
            failed.len()
        );
    }

    fn first_difference(a: &Map, b: &Map) -> String {
        macro_rules! field {
            ($($f:ident),*) => { $( if a.$f != b.$f { return format!("{}: {:?} -> {:?}", stringify!($f), a.$f, b.$f).chars().take(200).collect(); } )* };
        }
        field!(
            version,
            binary,
            mission_type,
            description,
            file_name,
            tech_tree,
            scripts,
            min_extent,
            size,
            ambient,
            background,
            starfield_odf,
            tech_tree_file,
            race,
            latinum_goal,
            defend_time,
            start_count,
            start_locs,
            a1
        );
        for (i, (x, y)) in a.objects.iter().zip(&b.objects).enumerate() {
            if x != y {
                return format!("object {i}: {x:?} -> {y:?}");
            }
        }
        format!("objects {} -> {}", a.objects.len(), b.objects.len())
    }
}
