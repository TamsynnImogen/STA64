//! ODF-driven map-editor placement palette.

use sta_content::{OdfIndex, Profile};
use sta_vfs::Vfs;

pub(super) const ENTRY_COUNT: usize = 12;
const MAX_DEPTH: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub slot: usize,
    pub label: String,
    pub kind: EntryKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Branch(Vec<Entry>),
    Leaf { odf: String, neutral: bool },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Palette {
    pub(crate) root: Vec<Entry>,
}

impl Palette {
    pub(crate) fn load(vfs: &Vfs) -> Self {
        let (index, _) = OdfIndex::build(vfs);
        let a2_first = Profile::detect(vfs) == Profile::Sta2Classic;
        let fetch = |name: &str, version| index.load(vfs, name, version).map(String::into_bytes);
        let load = |name: &str| {
            if a2_first {
                sta_assets::a2fmt::odf::Odf::load_layered_first(name, fetch)
            } else {
                sta_assets::a2fmt::odf::Odf::load_layered(name, fetch)
            }
            .ok()
        };

        if Profile::detect(vfs) == Profile::Sta1Classic {
            return Self::armada_one(&load);
        }
        let Some(menu) = load("editmenu.odf") else {
            return Self::default();
        };
        let mut root = Vec::new();
        let mut active = Vec::new();
        for slot in 0..ENTRY_COUNT {
            let Some(name) = menu.get_str(&format!("menuName{}", slot + 1)) else {
                continue;
            };
            let Some(file) = odf_file(name) else { continue };
            let Some((label, entries)) = load_page(&file, 0, &mut active, &load) else {
                continue;
            };
            root.push(Entry { slot, label, kind: EntryKind::Branch(entries) });
        }
        Self { root }
    }
}

impl Palette {
    /// Armada I's editor: a fixed table of build-list ODFs, one menu each, titled by its `buildName`, its objects
    /// `buildItem1` to the last `buildItem#` (every item read) and `forceToNeutral` placing them for the neutral team. A file
    /// the install lacks gives an empty menu in its place (read from the executable, static).
    fn armada_one(load: &impl Fn(&str) -> Option<sta_assets::a2fmt::odf::Odf>) -> Self {
        let root = A1_BUILD_LISTS.iter().enumerate().map(|(slot, file)| {
            let page = load(file);
            // The menu line shows `buildName` as written (empty when absent).
            let label = page.as_ref().and_then(|p| p.get_str("buildName")).unwrap_or_default().to_owned();
            let neutral = page.as_ref().is_some_and(|p| p.get_bool("forceToNeutral").unwrap_or(false));
            let entries = page.map(|page| (0..ENTRY_COUNT).filter_map(|item| {
                let odf = odf_stem(page.get_str(&format!("buildItem{}", item + 1))?)?;
                Some(Entry { slot: item, label: odf.clone(), kind: EntryKind::Leaf { odf, neutral } })
            }).collect()).unwrap_or_default();
            Entry { slot, label, kind: EntryKind::Branch(entries) }
        }).collect();
        Self { root }
    }
}

/// The build-list ODFs Armada I's editor opens, in menu order: the lookup names by which the engine finds the
/// install's own lists (read from the executable, static). A mod may provide its own files under these names.
const A1_BUILD_LISTS: [&str; ENTRY_COUNT] = [
    "b_list1.odf", "b_list2.odf", "b_list3.odf", "b_list4.odf", "b_list5.odf", "b_list6.odf",
    "b_list7.odf", "b_list8.odf", "b_list9.odf", "b_list0.odf", "b_list10.odf", "b_list11.odf",
];

fn load_page(
    file: &str,
    depth: usize,
    active: &mut Vec<String>,
    load: &impl Fn(&str) -> Option<sta_assets::a2fmt::odf::Odf>,
) -> Option<(String, Vec<Entry>)> {
    let key = file.to_ascii_lowercase();
    if depth >= MAX_DEPTH || active.iter().any(|ancestor| ancestor == &key) {
        return None;
    }
    active.push(key);
    let result = (|| {
        let page = load(file)?;
        let stem = file.strip_suffix(".odf").unwrap_or(file);
        let title = page.get_str("menuTitle").map(str::trim).filter(|s| !s.is_empty())
            .unwrap_or(stem).to_owned();
        let build_items: Vec<_> = (0..ENTRY_COUNT)
            .filter_map(|slot| {
                let file = odf_file(page.get_str(&format!("buildItem{}", slot + 1))?)?;
                Some((slot, file))
            })
            .collect();
        if !build_items.is_empty() {
            let mut entries = Vec::new();
            for (slot, child_file) in build_items {
                if let Some((label, children)) = load_page(&child_file, depth + 1, active, load) {
                    entries.push(Entry { slot, label, kind: EntryKind::Branch(children) });
                }
            }
            return Some((title, entries));
        }

        let neutral = page.get_bool("forceToNeutral").unwrap_or(false);
        let entries = (0..ENTRY_COUNT)
            .filter_map(|slot| {
                let odf = odf_stem(page.get_str(&format!("item{}", slot + 1))?)?;
                Some(Entry { slot, label: odf.clone(), kind: EntryKind::Leaf { odf, neutral } })
            })
            .collect();
        Some((title, entries))
    })();
    active.pop();
    result
}

fn odf_file(name: &str) -> Option<String> {
    let name = name.trim().replace('\\', "/");
    let basename = name.rsplit('/').next()?.trim();
    let stem = if basename.len() >= 4 && basename[basename.len() - 4..].eq_ignore_ascii_case(".odf") {
        &basename[..basename.len() - 4]
    } else {
        basename
    };
    (!stem.is_empty()).then(|| format!("{stem}.odf"))
}

fn odf_stem(name: &str) -> Option<String> {
    let file = odf_file(name)?;
    let stem = file.strip_suffix(".odf")?;
    (!stem.is_empty()).then(|| stem.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Install(PathBuf);

    impl Install {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("sta64_palette_{name}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn file(&self, name: &str, text: &str) {
            let path = self.0.join("odf/other").join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    impl Drop for Install {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn loads_nested_menu_and_stops_cycles() {
        let install = Install::new("nested");
        install.file("editmenu.odf", "menuName3 = e_root.odf\n");
        install.file("e_root.odf", "menuTitle = Root\nbuildItem2 = e_group.odf\n");
        install.file("e_group.odf", "menuTitle = Group\nbuildItem1 = e_leaf.odf\nbuildItem2 = e_root.odf\n");
        install.file("e_leaf.odf", "menuTitle = Objects\nforceToNeutral = 1\nitem5 = Ships/Scout.ODF\nitem12 = cruiser\n");
        let mut vfs = Vfs::default();
        vfs.push_dir("test".into(), install.0.clone()).unwrap();

        let palette = Palette::load(&vfs);
        assert_eq!(palette.root.len(), 1);
        assert_eq!(palette.root[0].slot, 2);
        assert_eq!(palette.root[0].label, "Root");
        let EntryKind::Branch(group) = &palette.root[0].kind else { panic!("root is a branch") };
        assert_eq!(group.len(), 1, "the cycle back to e_root is skipped");
        assert_eq!(group[0].slot, 1);
        assert_eq!(group[0].label, "Group");
        let EntryKind::Branch(objects) = &group[0].kind else { panic!("group is a branch") };
        assert_eq!(objects[0].label, "Objects");
        let EntryKind::Branch(leaves) = &objects[0].kind else { panic!("object page is a branch") };
        assert_eq!(leaves[0].kind, EntryKind::Leaf { odf: "Scout".into(), neutral: true });
        assert_eq!(leaves[0].slot, 4);
        assert_eq!(leaves[1].kind, EntryKind::Leaf { odf: "cruiser".into(), neutral: true });
        assert_eq!(leaves[1].slot, 11);
    }

    /// #1793: Armada I's editor builds every menu from the fixed build lists, in order, reading every item; a missing list gives an empty menu. Invented object names.
    #[test]
    fn armada_one_reads_the_fixed_build_lists() {
        let install = Install::new("armada_one");
        install.file(A1_BUILD_LISTS[0], "buildName = Ships\nbuildItem1 = scout\nbuildItem12 = Ships/Hauler.odf\n");
        install.file(A1_BUILD_LISTS[9], "buildName = Rocks\nforceToNeutral = 1\nbuildItem3 = boulder\n");
        let mut vfs = Vfs::default();
        vfs.push_dir("test".into(), install.0.clone()).unwrap();
        let load = |name: &str| {
            let (index, _) = OdfIndex::build(&vfs);
            sta_assets::a2fmt::odf::Odf::load_layered(name, |n, v| index.load(&vfs, n, v).map(String::into_bytes)).ok()
        };
        let palette = Palette::armada_one(&load);
        assert_eq!(palette.root.len(), ENTRY_COUNT);
        assert_eq!(palette.root[0].label, "Ships");
        let EntryKind::Branch(ships) = &palette.root[0].kind else { panic!("a list is a branch") };
        assert_eq!(ships.iter().map(|e| (e.slot, e.kind.clone())).collect::<Vec<_>>(), vec![
            (0, EntryKind::Leaf { odf: "scout".into(), neutral: false }),
            (11, EntryKind::Leaf { odf: "Hauler".into(), neutral: false }),
        ]);
        assert_eq!(palette.root[9].label, "Rocks");
        let EntryKind::Branch(rocks) = &palette.root[9].kind else { panic!("a list is a branch") };
        assert_eq!(rocks[0].kind, EntryKind::Leaf { odf: "boulder".into(), neutral: true });
        let EntryKind::Branch(empty) = &palette.root[1].kind else { panic!("a list is a branch") };
        assert!(empty.is_empty(), "a missing list is an empty menu");
        assert_eq!(palette.root[1].label, "");
    }

    /// #1793: only the Armada I profile takes the fixed build lists; any other profile keeps the edit menu, even
    /// when the install has both. Invented names.
    #[test]
    fn only_armada_one_takes_the_fixed_build_lists() {
        let palette_of = |name: &str, profile: Option<&str>| {
            let install = Install::new(name);
            install.file("editmenu.odf", "menuName1 = e_root.odf\n");
            install.file("e_root.odf", "menuTitle = EditRoot\nbuildItem1 = e_leaf.odf\n");
            install.file("e_leaf.odf", "menuTitle = Leaves\nitem1 = scout\n");
            install.file(A1_BUILD_LISTS[0], "buildName = Fixed\nbuildItem1 = scout\n");
            if let Some(profile) = profile {
                std::fs::write(install.0.join("info.ini"), format!("[mod]\nProfile={profile}\n")).unwrap();
            }
            let mut vfs = Vfs::default();
            vfs.push_dir("test".into(), install.0.clone()).unwrap();
            Palette::load(&vfs)
        };
        let first = palette_of("gate_a1", Some("sta1classic"));
        assert_eq!(first.root.len(), ENTRY_COUNT);
        assert_eq!(first.root[0].label, "Fixed");
        for (name, profile) in [("gate_a2", Some("sta2classic")), ("gate_none", None)] {
            let other = palette_of(name, profile);
            assert_eq!(other.root.len(), 1, "{name}: the edit menu's one entry");
            assert_eq!(other.root[0].label, "EditRoot", "{name}");
        }
    }
}
