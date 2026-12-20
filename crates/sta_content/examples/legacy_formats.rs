//! Read-only census of the visible legacy files on one mount.
//!
//! Run with an install directory and optionally a mod name. Counts describe
//! individual documents, before includes. No names or asset values are output.
//! See docs/data/formats.md for the units and limits of each reader.

use sta_content::{Aip, GuiCfg, Profile, TechTree, layered, strings::decode_text};
use sta_vfs::Vfs;
use std::collections::BTreeMap;

const FORMATS: [&str; 7] = ["odf", "cfg", "h", "spr", "aip", "tt", "xml"];

#[derive(Default)]
struct Counts {
    visible: usize,
    layered: usize,
    inspected: usize,
    nonempty: usize,
    records: usize,
}

/// Dispatch by document family as well as extension. In particular, a
/// settings XML or a network CFG is not an empty technology tree or HUD.
fn count(path: &str, ext: &str, bytes: &[u8]) -> Option<usize> {
    let file = path.rsplit('/').next()?;
    if ext == "spr" {
        return Some(a2fmt::spr::SpriteTable::parse(bytes).sprites.len());
    }
    let text = decode_text(bytes);
    match ext {
        "odf" => Some(sta_odf::parse(&text).entries.len()),
        "h" => Some(layered::scan(&text).len()),
        "cfg" if file.starts_with("gui_") => Some(GuiCfg::parse(path, &text).0.values().count()),
        "aip" => {
            let (aip, _) = Aip::parse(path, &text);
            Some(aip.vars().count() + aip.lists().count())
        }
        "tt" => Some(TechTree::parse(path, &text).0.len()),
        "xml" if path.starts_with("techtree/") => Some(TechTree::parse(path, &text).0.len()),
        _ => None,
    }
}

fn census(vfs: &Vfs) -> std::io::Result<BTreeMap<&'static str, Counts>> {
    let mut rows: BTreeMap<_, _> = FORMATS.into_iter().map(|name| (name, Counts::default())).collect();
    for path in vfs.list("") {
        let Some((_, ext)) = path.rsplit_once('.') else { continue };
        let Some(row) = rows.get_mut(ext) else { continue };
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
    let name = args.next().map(|s| s.into_string().map_err(|_| "invalid mod name")).transpose()?;
    if args.next().is_some() { return Err("expected INSTALL [MOD]".into()); }
    let vfs = Vfs::mount_install(root.as_ref(), name.as_deref())?;
    let profile = Profile::detect(&vfs);
    let rows = census(&vfs)?;
    println!("profile,format,visible,layered,inspected,nonempty,records");
    for (ext, c) in rows {
        println!("{profile:?},{ext},{},{},{},{},{}", c.visible, c.layered, c.inspected, c.nonempty, c.records);
    }
    Ok(())
}

#[test]
fn dispatch_does_not_assume_a_single_schema() {
    assert_eq!(count("misc/gui_demo.cfg", "cfg", b"ScreenWidth = 800\n"), Some(1));
    assert_eq!(count("misc/other.cfg", "cfg", b"ScreenWidth = 800\n"), None);
    let xml = b"<techtree><object ODF='probe'/></techtree>";
    assert_eq!(count("techtree/test.xml", "xml", xml), Some(1));
    assert_eq!(count("settings.xml", "xml", xml), None);
    assert_eq!(count("addon/tech1.tt", "tt", b"probe 0\n"), Some(1));
    assert_eq!(count("a.h", "h", b"#define YES 1\n"), Some(1));
    assert_eq!(count("a.aip", "aip", b"int score = 1;"), Some(1));
    assert_eq!(count("a.odf", "odf", b"classLabel = craft"), Some(1));
    assert_eq!(count("a.spr", "spr", b"@reference=64\nicon atlas 0 0 8 8\n"), Some(1));
}
