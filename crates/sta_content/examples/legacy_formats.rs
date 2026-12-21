//! Read-only census of the visible legacy files on one mount.
//!
//! Run with an install directory and optionally a mod name. Counts describe
//! individual documents, before includes. The default CSV has no asset values.
//! The inventory bridge is private to tools/data_inventory.py and its output
//! can carry original source names and raw archive frames. Keep it local.
//! See docs/data/formats.md for the units and limits of each reader.

#[path = "legacy_formats/bridge.rs"]
mod bridge;
#[path = "legacy_formats/inspect.rs"]
mod inspect;

use inspect::inspect;
use sta_content::profile::mount_install;
use sta_vfs::Vfs;
use std::collections::BTreeMap;

const FORMATS: [&str; 16] = [
    "odf", "cfg", "h", "spr", "aip", "tt", "xml", "dat", "map", "ini", "set", "frm", "bzn", "dsl",
    "dsr", "lua",
];

#[derive(Default)]
struct Counts {
    visible: usize,
    layered: usize,
    inspected: usize,
    nonempty: usize,
    records: usize,
}

fn count(path: &str, ext: &str, bytes: &[u8]) -> Option<usize> {
    inspect(path, ext, bytes).records
}

fn census(vfs: &Vfs) -> std::io::Result<BTreeMap<&'static str, Counts>> {
    let mut rows: BTreeMap<_, _> = FORMATS
        .into_iter()
        .map(|name| (name, Counts::default()))
        .collect();
    for path in vfs.list("") {
        let Some((_, ext)) = path.rsplit_once('.') else {
            continue;
        };
        let Some(row) = rows.get_mut(ext) else {
            continue;
        };
        row.visible += 1;
        row.layered += usize::from(vfs.resolve_all(&path).len() > 1);
        let bytes = vfs.read(&path).ok_or(std::io::ErrorKind::NotFound)??;
        if let Some(n) = count(&path, ext, &bytes) {
            row.inspected += 1;
            row.nonempty += usize::from(n > 0);
            row.records += n;
        }
    }
    Ok(rows)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let root = args.next().ok_or("expected INSTALL [MOD]")?;
    if root == "--mount" || root == "--archive" || root == "--inspect" {
        return bridge::run(&root, args);
    }
    let name = args
        .next()
        .map(|s| s.into_string().map_err(|_| "invalid mod name"))
        .transpose()?;
    if args.next().is_some() {
        return Err("expected INSTALL [MOD]".into());
    }
    let (vfs, profile) = mount_install(root.as_ref(), name.as_deref())?;
    let rows = census(&vfs)?;
    println!("profile,format,visible,layered,inspected,nonempty,records");
    for (ext, c) in rows {
        println!(
            "{profile:?},{ext},{},{},{},{},{}",
            c.visible, c.layered, c.inspected, c.nonempty, c.records
        );
    }
    Ok(())
}

#[test]
fn dispatch_does_not_assume_a_single_schema() {
    assert_eq!(
        count("misc/gui_demo.cfg", "cfg", b"ScreenWidth = 800\n"),
        Some(1)
    );
    assert_eq!(count("misc/other.cfg", "cfg", b"ScreenWidth = 800\n"), None);
    let xml = b"<techtree><object ODF='probe'/></techtree>";
    assert_eq!(count("techtree/test.xml", "xml", xml), Some(1));
    assert_eq!(count("settings.xml", "xml", xml), None);
    assert_eq!(count("addon/tech1.tt", "tt", b"probe 0\n"), Some(1));
    assert_eq!(count("a.h", "h", b"#define YES 1\n"), Some(1));
    assert_eq!(count("a.aip", "aip", b"int score = 1;"), Some(1));
    assert_eq!(count("a.odf", "odf", b"classLabel = craft"), Some(1));
    assert_eq!(
        count("a.spr", "spr", b"@reference=64\nicon atlas 0 0 8 8\n"),
        Some(1)
    );
}

#[test]
fn unknown_data_and_compiled_files_have_no_implicit_reader() {
    for name in [
        "shell.set",
        "rules.dsr",
        "script.dsl",
        "entry.lua",
        "opaque.dat",
        "keys.map",
    ] {
        let ext = name.rsplit_once('.').unwrap().1;
        assert_eq!(count(name, ext, b"MZ\0\0"), None, "{name}");
    }
    assert_eq!(count("file.ini", "ini", b"[Mod]\nName=Example\n"), Some(1));
    assert_eq!(
        count("label.map", "map", b"sample {\n+x {Example}\n}\n"),
        Some(1)
    );
    assert_eq!(count("events.dat", "dat", b"Ping {\nGlobal\n}\n"), Some(1));
    assert_eq!(count("events.odf", "odf", b"Ping {\nGlobal\n}\n"), Some(1));
    assert_eq!(
        count("odf/events.odf", "odf", b"Ping {\nGlobal\n}\n"),
        Some(0)
    );
    let formation = b"char formationName[8] = \"Orbit\";\nint m_formationID = 1;\nfloat m_shipRadius = 1;\nFormationSpecElement formationSpec[1] = { 0, 0, 1, 2, 'S','F','D','C','B','X','?' };";
    assert_eq!(count("orbit.frm", "frm", formation), Some(1));
    assert_eq!(count("rules.h", "h", b"\xff\xfeA\0"), None);
}

#[test]
fn record_tags_preserve_unknown_kinds_and_offsets_before_map_interpretation() {
    let text = b"version [1] =\n2\nBinaryMode [1] =\nfalse\n";
    assert!(sta_bzn::record_layout(text).is_err());
    let mut data = b"version [1] =\n2\nBinaryMode [1] =\ntrue\n".to_vec();
    let header = data.len();
    for tag in [76u32, 4, 76] {
        data.extend(tag.to_le_bytes());
        data.extend(4u32.to_le_bytes());
        data.extend(8u32.to_le_bytes());
    }
    let layout = sta_bzn::record_layout(&data).unwrap().collect::<Vec<_>>();
    assert_eq!(layout.len(), 3);
    assert_eq!(layout[1].offset, header + 12);
    assert_eq!(layout[0].kind, 76);
    let result = serde_json::to_value(inspect("probe.bzn", "bzn", &data)).unwrap();
    assert_eq!(
        result["map"]["record_types"]["76"],
        serde_json::json!([2, header, 4, 4])
    );
    data.pop();
    assert!(sta_bzn::record_layout(&data).is_err());
    assert_eq!(count("probe.bzn", "bzn", &data), None);
}
