//! A field of a definition that the simulation reads must be in the content digest, or two players whose files differ
//! there start a match and run apart. The digest names every field of a definition, but a rule that begins to read a
//! field which was "not read yet" goes unnoticed there; this test compares the sources instead.
//!
//! It goes by names: a field counts as digested when the code that writes the digest uses its name at all. So it does
//! not see a field that is digested in one game only, nor one that shares its name with a digested field. Values that a
//! method in `def.rs` takes from a definition's raw keys are compared by the method's name, with the same limits.
//!
//! What only mission scripts and computer players read is left out on purpose (a script's `unitName`, for example): in a
//! network match the host alone runs them, and the other players get their commands.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// `(struct, field, why it is left out)`. An entry that is no longer needed fails too.
const LEFT_OUT: &[(&str, &str, &str)] = &[
    // Other things of the same name in the simulation.
    ("UnitDef", "model", "the simulation's own `model` is a unit it stands for"),
    ("WeaponDef", "look", "the picture of a shot; the watchdog has a `look` of its own"),
    ("ShotScale", "length", "the picture of a shot"),
    ("ShotLook", "length", "the picture of a shot"),
    ("ShotLook", "roll_rate", "the picture of a shot"),
    ("CommandoFall", "stay", "the picture of a landing"),
    ("OverrideVisual", "owner", "the picture of a shot"),
    ("ReplaceOptions", "event", "a voice line"),
    // Read for the players' eyes and ears alone.
    ("UnitStatsDef", "percent_nebula_warn", "when the crew warns of a nebula"),
    ("WeaponDef", "fire_sound", "the sound a replacement makes"),
    ("WeaponDef", "force_audio_visual", "the sound and animation of a volley without a shot"),
    ("WeaponDef", "a1_utritium_scale", "the size a field's model is drawn at"),
    // Digested by another name.
    ("MoveStats", "brake_accel", "the unit's switch of that name, in `features`"),
];

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() && name != "tests" {
            sources(&path, out);
        } else if name.ends_with(".rs") && !name.ends_with("tests.rs") && !name.ends_with("test.rs") {
            out.push(path);
        }
    }
}

/// The file without comments and without the unit tests at its end.
fn code(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    let end = text.find("\n#[cfg(test)]\nmod ").filter(|&at| text[at..].lines().nth(2).is_some_and(|l| l.ends_with('{'))).unwrap_or(text.len());
    text[..end].lines().map(|l| l.split("//").next().unwrap()).collect::<Vec<_>>().join("\n")
}

/// Every identifier with the characters before and after it.
fn words(text: &str) -> impl Iterator<Item = (Option<char>, &str, &str)> {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut from = 0;
    std::iter::from_fn(move || {
        let start = from + text[from..].find(part)?;
        let end = text[start..].find(|c| !part(c)).map_or(text.len(), |n| start + n);
        from = end;
        Some((text[..start].chars().next_back(), &text[start..end], &text[end..]))
    })
}

#[test]
fn every_field_the_simulation_reads_is_digested_or_named_here() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    sources(&root.join("../sta_sim/src"), &mut files);
    assert!(files.len() > 50, "the simulation's sources are not where this test looks");
    let sim: Vec<String> = files.iter().map(|path| code(path)).collect();
    // `.name`, not a call.
    let read: BTreeSet<&str> = sim.iter().flat_map(|text| words(text))
        .filter(|(before, _, after)| *before == Some('.') && !after.trim_start().starts_with('('))
        .map(|(_, word, _)| word).collect();

    let db = code(&root.join("src/db.rs"));
    let def = code(&root.join("src/def.rs"));
    let digest = format!("{}{}{}", &db[db.find("fn features_text").unwrap()..], code(&root.join("src/db/sim_fields.rs")),
        &def[def.find("fn smooth_fields").unwrap()..def.find("pub const STATIC").unwrap()]);
    // `name: _` in a pattern leaves the field out.
    let digested: BTreeSet<&str> = words(&digest).filter(|(_, _, after)| !after.starts_with(": _")).map(|(_, word, _)| word).collect();

    let mut undigested = BTreeSet::new();
    let structs = format!("{def}{}", code(&root.join("src/lifecycle.rs")));
    for block in structs.split("\npub struct ").skip(1) {
        let Some((head, rest)) = block.split_once("{\n") else { continue };
        if head.contains([';', '(']) { continue; }
        for field in rest.split("\n}").next().unwrap().lines().filter_map(|l| l.strip_prefix("    pub ")) {
            let Some((field, _)) = field.split_once(':') else { continue };
            if read.contains(field) && !digested.contains(field) {
                undigested.insert((head.trim(), field));
            }
        }
    }
    let raw: Vec<&str> = def.split("\n    pub ").skip(1).filter_map(|item| {
        let (name, rest) = item.trim_start_matches("(crate) ").strip_prefix("fn ")?.split_once('(')?;
        let body = rest.split("\n    }\n").next()?;
        let call = format!(".{name}(");
        (body.contains("self.raw.") && sim.iter().any(|text| text.contains(&call)) && !digested.contains(name)).then_some(name)
    }).collect();
    assert!(raw.is_empty(), "the simulation calls methods that read raw keys the content digest leaves out: {raw:?}");

    let named: BTreeSet<_> = LEFT_OUT.iter().map(|&(owner, field, _)| (owner, field)).collect();
    let new: Vec<_> = undigested.difference(&named).collect();
    assert!(new.is_empty(), "the simulation reads fields the content digest leaves out: {new:?}. Digest them in \
        src/db/sim_fields.rs, or name them in LEFT_OUT with the reason.");
    let stale: Vec<_> = named.difference(&undigested).collect();
    assert!(stale.is_empty(), "no longer needed in LEFT_OUT: {stale:?}");
}
