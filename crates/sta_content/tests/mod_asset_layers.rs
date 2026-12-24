//! #2213: a mod's own assets win over its `ParentMod` chain, which wins over
//! base `Data`, for every asset kind and through each consumer's own lookup
//! (ADR 0004 D2, D6; the `sta_vfs` module docs). Loose files win over `.sta`
//! entries, which win over `.fpq` entries, inside one layer; lookups ignore
//! letter case. Synthetic fixtures only: every file here is invented.
//!
//! Each asset kind exists in three versions (base, parent, child). The child
//! is removed step by step to show the parent's copy, then the base's.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use sta_content::index::OdfIndex;
use sta_content::Profile;
use sta_content::profile::DetectStep;
use sta_content::strings::StringTable;
use sta_vfs::{SourceKind, Vfs};

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Install(PathBuf);

impl Install {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("sta64-mod-layers-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("Data/Mods")).unwrap();
        Install(root)
    }

    fn write(&self, rel: &str, bytes: impl AsRef<[u8]>) {
        let p = self.0.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }

    fn remove(&self, rel: &str) {
        fs::remove_file(self.0.join(rel)).unwrap();
    }

    fn mount(&self) -> Vfs {
        Vfs::mount_install(&self.0, Some("Child")).unwrap()
    }
}

impl Drop for Install {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Folder of each layer under the install root.
const LAYERS: [(&str, &str); 3] = [("child", "Data/Mods/Child"), ("parent", "Data/Mods/Parent"), ("base", "Data")];

/// One file per asset kind, as a consumer looks it up. `{who}` is the layer's tag.
const KINDS: [(&str, &str); 7] = [
    ("texture", "textures/rgb/hullplate.tga"),
    ("sod", "sod/cruiser.sod"),
    ("sprite table", "sprites/sprites.spr"),
    ("odf", "odf/ships/cruiser.odf"),
    ("gui layout", "misc/gui_test16x12.cfg"),
    ("sound", "sounds/hail.wav"),
    ("strings", "Dynamic_Localized_Strings.h"),
];

fn content(kind: &str, who: &str) -> String {
    match kind {
        "sprite table" => format!("sprite_table\n@sprite_node beacon_{who} sample const (1,1) (1,1,1)\n@sprite_node beacon sample const (1,1) (1,1,1)\n"),
        "strings" => format!("String_Table_Entry translations[2] =\n{{\n\t\"GUI_HELLO\", \"hello from {who}\",\n}};\n"),
        "odf" => format!("unitName = \"{who}\"\n"),
        _ => format!("{kind} from {who}"),
    }
}

fn install() -> Install {
    let t = Install::new();
    t.write("Data/Mods/Parent/info.ini", "[Mod]\nName=Parent\n");
    t.write("Data/Mods/Child/info.ini", "[Mod]\nName=Child\nParentMod=Parent\n");
    for (who, dir) in LAYERS {
        for (kind, path) in KINDS {
            t.write(&format!("{dir}/{path}"), content(kind, who));
        }
    }
    t
}

/// Which layer's copy each consumer sees.
fn seen(vfs: &Vfs) -> Vec<(&'static str, String)> {
    let text = |p: &str| String::from_utf8(vfs.read(p).unwrap().unwrap()).unwrap();
    let who = |s: String| s.rsplit(' ').next().unwrap().trim_matches(['"', '\n']).to_owned();
    let mut out = Vec::new();
    let (tex, _) = sta_assets::find_texture(vfs, "HullPlate").unwrap();
    out.push(("texture", who(text(&tex))));
    let (sod, _) = sta_assets::find_model(vfs, "Cruiser").unwrap();
    out.push(("sod", who(text(&sod))));
    let table = sta_assets::load_sprite_table(vfs);
    let node = ["child", "parent", "base", "sta", "fpq"].into_iter().find(|w| table.sprite_node(&format!("beacon_{w}")).is_some()).unwrap();
    out.push(("sprite table", node.to_owned()));
    let (index, _) = OdfIndex::build(vfs);
    let odf = index.load(vfs, "cruiser", 0).unwrap();
    out.push(("odf", who(odf)));
    out.push(("gui layout", who(text("Misc/GUI_Test16x12.cfg"))));
    let (sound, _) = sta_assets::audio::find_sound(vfs, "Hail").unwrap();
    out.push(("sound", who(text(&sound))));
    let strings = StringTable::load(vfs);
    out.push(("strings", strings.get("GUI_HELLO").unwrap().rsplit(' ').next().unwrap().to_owned()));
    out
}

fn all(who: &str) -> Vec<(&'static str, String)> {
    KINDS.iter().map(|(kind, _)| (*kind, who.to_owned())).collect()
}

#[test]
fn child_then_parent_then_base_for_every_asset_kind() {
    let t = install();
    let vfs = t.mount();
    assert_eq!(vfs.layers().iter().map(|l| l.name()).collect::<Vec<_>>(), ["Child", "Parent", "Data"]);
    assert_eq!(seen(&vfs), all("child"));

    for (_, path) in KINDS {
        t.remove(&format!("Data/Mods/Child/{path}"));
    }
    assert_eq!(seen(&t.mount()), all("parent"), "the parent's copy when the child has none");

    for (_, path) in KINDS {
        t.remove(&format!("Data/Mods/Parent/{path}"));
    }
    assert_eq!(seen(&t.mount()), all("base"), "the base's copy when no mod has one");
}

#[test]
fn provenance_names_the_winning_layer_and_the_hidden_copies() {
    let t = install();
    let vfs = t.mount();
    let p = vfs.provenance("SOD\\Cruiser.SOD");
    assert_eq!(p.path, "sod/cruiser.sod");
    let names: Vec<_> = p.layers.iter().map(|o| (o.layer, o.layer_name.as_str(), o.kind)).collect();
    assert_eq!(names, [(0, "Child", SourceKind::Loose), (1, "Parent", SourceKind::Loose), (2, "Data", SourceKind::Loose)]);
    assert_eq!(p.winner().unwrap().file, t.0.join("Data/Mods/Child/sod/cruiser.sod"));
    let shown = p.to_string();
    assert!(shown.starts_with("sod/cruiser.sod: uses layer 0 \"Child\""), "{shown}");
    assert_eq!(shown.lines().count(), 3, "{shown}");
    assert_eq!(vfs.provenance("sod/absent.sod").to_string(), "sod/absent.sod: not found");
}

#[test]
fn loose_beats_sta_beats_fpq_in_one_layer_and_case_is_ignored() {
    let t = install();
    // The child mod also packs every kind, in a `.sta` and an `.fpq`, with other text.
    let files = |tag: &str| KINDS.iter().map(|(kind, path)| (path.to_string(), content(kind, tag).into_bytes())).collect::<Vec<_>>();
    let sta = sta_vfs::sta_write::pack(
        files("sta").into_iter().map(|(p, b)| (p.to_ascii_uppercase(), sta_vfs::sta_write::Content::Data(b))).collect(),
        sta_vfs::sta_write::Compression::None,
    )
    .unwrap();
    t.write("Data/Mods/Child/Pack.STA", sta);
    // FPQ entries mount under the archive's stem; name the archives after each top folder.
    let mut by_root: std::collections::BTreeMap<String, Vec<(String, Vec<u8>)>> = Default::default();
    for (path, bytes) in files("fpq") {
        if let Some((root, rest)) = path.split_once('/') {
            by_root.entry(root.to_owned()).or_default().push((rest.to_owned(), bytes));
        }
    }
    for (root, entries) in by_root {
        let fpq = sta_fpq::write::write(2, &entries, sta_fpq::write::Compression::None).unwrap();
        t.write(&format!("Data/Mods/Child/{}.FPQ", root.to_ascii_uppercase()), fpq);
    }

    assert_eq!(seen(&t.mount()), all("child"), "loose files win inside the layer");
    for (_, path) in KINDS {
        t.remove(&format!("Data/Mods/Child/{path}"));
    }
    let vfs = t.mount();
    assert_eq!(seen(&vfs), all("sta"), ".sta entries win over .fpq entries and over the parent");
    assert_eq!(vfs.provenance("sod/cruiser.sod").winner().unwrap().kind, SourceKind::Sta);

    t.remove("Data/Mods/Child/Pack.STA");
    let vfs = t.mount();
    let mut expect = all("fpq");
    // `Dynamic_Localized_Strings.h` sits at the layer root, which an FPQ cannot hold (it mounts under its stem).
    expect.last_mut().unwrap().1 = "parent".into();
    assert_eq!(seen(&vfs), expect, ".fpq entries still win over the parent");
    assert_eq!(vfs.provenance("SOUNDS/HAIL.WAV").winner().unwrap().kind, SourceKind::Fpq);
}

#[test]
fn a_child_without_asset_version_reports_the_layer_that_decided_its_profile() {
    // The investigation's first hypothesis: a mod that states no AssetVersion
    // takes the profile from the nearest layer that does. Detection reports
    // which layer and step decided, so a tester's log shows it.
    let t = install();
    t.write("Data/info.ini", "[Mod]\nName=Host\nAssetVersion=50000\n");
    let d = Profile::detect_with_source(&t.mount());
    assert_eq!((d.profile, d.step), (Profile::Fo4, DetectStep::AssetVersion));
    assert_eq!(d.file.as_deref(), Some(t.0.join("Data/info.ini").as_path()));

    t.write("Data/Mods/Parent/info.ini", "[Mod]\nName=Parent\nAssetVersion=20101\n");
    let d = Profile::detect_with_source(&t.mount());
    assert_eq!((d.profile, d.step), (Profile::Sta2Classic, DetectStep::AssetVersion), "the parent's own value is nearer than the host's");
    assert_eq!(d.file.as_deref(), Some(t.0.join("Data/Mods/Parent/info.ini").as_path()));
    assert!(d.to_string().contains("AssetVersion = 20101"), "{d}");
}
