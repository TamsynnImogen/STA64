//! Craft names as the client shows them. The simulation draws a craft's name (`sta_sim::craft_names`:
//! the draw, the first-unused rule, heroes and the repeat suffix); this module turns the row it
//! drew into text and picks the companion rows (`possibleCaptainNames`, `possibleCraftRegistry`,
//! `logoFileNames`, extension keys no shipped engine reads) that line up with it.

use sta_content::UnitDef;
use sta_content::strings::StringTable;
use sta_sim::craft_names::CraftName;
use sta_sim::{EntityId, WorldView};

/// The definition's `unitName`, or `None` when it authors none.
pub fn unit_name(def: &UnitDef) -> Option<&str> {
    def.raw
        .quoted("unitName")
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

/// A definition's type caption in the installed language: its `unitName` value looked up in the game's
/// string table (a value that is no key shows as written), or `fallback` when it authors none. The one
/// route every HUD site that names a unit takes, as the tooltips do.
pub fn localized<'a>(def: &'a UnitDef, table: &'a StringTable, fallback: &'a str) -> &'a str {
    unit_name(def).map_or(fallback, |name| table.get_or_key(name))
}

/// The row and text of the craft name the simulation drew for a unit of `def`, with the repeat suffix,
/// or `None` when it drew none (the definition authors no name, or the unit is not in the view's names).
fn drawn(def: &UnitDef, assigned: Option<CraftName>) -> Option<(usize, String)> {
    let assigned = assigned?;
    let row = usize::from(assigned.row);
    let base = def.stats.possible_craft_names.get(row)?.trim();
    (!base.is_empty()).then(|| (row, assigned.display(base)))
}

/// The name the simulation holds as text for a unit (set by a script or the map file, or handed on by another craft),
/// or `None` when it holds none or a blank one.
pub fn given(view: &WorldView, id: EntityId) -> Option<&str> {
    let set = &view.attrs.names;
    let at = set.binary_search_by_key(&id, |name| name.0).ok()?;
    Some(set[at].1.as_str()).filter(|name| !name.trim().is_empty())
}

/// The craft name the simulation drew for a unit from its definition's `possibleCraftNames`, or `None`
/// when it drew none: then [`identity`] falls back to the type caption, which is not a craft name.
pub fn pool_name(def: &UnitDef, assigned: Option<CraftName>) -> Option<String> {
    drawn(def, assigned).map(|(_, name)| name)
}

/// The name alone of [`identity_in`].
pub fn instance(def: &UnitDef, assigned: Option<CraftName>, table: &StringTable) -> String {
    identity_in(def, assigned, table).name
}

/// Whether the profile's engine reads `logoFileNames`: the Fleet Operations hooks do; neither the Armada I nor the
/// stock Armada II engine has the key (read from the executable, static), so those profiles ignore it. STA64's own
/// profile keeps it.
pub fn reads_logo_file_names(profile: sta_content::Profile) -> bool {
    !profile.is_stock_armada()
}

/// How a craft is named: worked out for each reader, kept nowhere.
pub struct Identity {
    pub name: String,
    pub captain: Option<String>,
    pub registry: Option<String>,
    pub logo: Option<String>,
}

/// The name, captain, registry and logo of a unit of `def`, by the craft name the simulation drew for it.
pub fn identity(def: &UnitDef, assigned: Option<CraftName>) -> Identity {
    identity_in(def, assigned, &StringTable::default())
}

/// [`identity`], with the type caption it falls back to read through the game's string table.
pub fn identity_in(def: &UnitDef, assigned: Option<CraftName>, table: &StringTable) -> Identity {
    let Some((row, name)) = drawn(def, assigned) else {
        return Identity {
            name: localized(def, table, &def.odf).to_owned(),
            captain: None,
            registry: None,
            logo: None,
        };
    };
    Identity {
        name,
        captain: companion(def, "possibleCaptainNames", row),
        registry: companion(def, "possibleCraftRegistry", row),
        logo: companion(def, "logoFileNames", row),
    }
}

fn companion(def: &UnitDef, key: &str, row: usize) -> Option<String> {
    rows(def.raw.raw(key).unwrap_or_default())
        .get(row)
        .copied()
        .filter(|value| !value.trim().is_empty())
        .map(str::to_owned)
}

/// Quoted items are whole names, not whitespace-separated words. ODF parsing
/// already removes comments and joins continuation rows before inheritance.
#[cfg(test)]
fn list(raw: &str) -> Vec<&str> {
    rows(raw)
        .into_iter()
        .filter(|name| !name.trim().is_empty())
        .collect()
}

/// Parse row entries without dropping intentionally blank quoted values.
fn rows(raw: &str) -> Vec<&str> {
    let mut remaining = raw.trim();
    let mut names = Vec::new();
    while !remaining.is_empty() {
        if let Some(quoted) = remaining.strip_prefix('"') {
            let Some(end) = quoted.find('"') else { break };
            let name = &quoted[..end];
            names.push(name);
            remaining = &quoted[end + 1..];
        } else {
            let end = remaining
                .find(|c: char| c.is_whitespace() || c == ';')
                .unwrap_or(remaining.len());
            if end > 0 {
                names.push(&remaining[..end]);
            }
            remaining = &remaining[end..];
        }
        remaining = remaining.trim_start_matches(|c: char| c.is_whitespace() || c == ';');
    }
    names
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn at(row: u16, repeat: u32) -> Option<CraftName> {
        Some(CraftName { row, repeat })
    }

    /// The craft name with no string table loaded (type captions as written).
    fn instance(def: &UnitDef, assigned: Option<CraftName>) -> String {
        super::instance(def, assigned, &StringTable::default())
    }

    /// `unit` with the typed name list the content layer reads from its `possibleCraftNames` key.
    fn typed(mut unit: UnitDef) -> UnitDef {
        unit.stats.possible_craft_names = rows(unit.raw.raw("possibleCraftNames").unwrap_or_default())
            .into_iter()
            .map(|name| name.trim().to_owned())
            .collect();
        unit
    }

    fn def(text: &str) -> UnitDef {
        let mut unit = UnitDef::new("fx_constructor", "constructionrig");
        unit.raw = Arc::new(sta_odf::resolve("unit", &mut |_| Some(text.to_owned())).unwrap());
        typed(unit)
    }

    #[test]
    fn quoted_names_preserve_spaces_case_and_punctuation() {
        assert_eq!(
            list("\"USS O'Toole\" \"USS M.L.King, Jr.\" \"Étoile = // 2\""),
            ["USS O'Toole", "USS M.L.King, Jr.", "Étoile = // 2"]
        );
        assert_eq!(list("\"\" \"  \" \"USS Last\";"), ["USS Last"]);
        assert!(list("\"unterminated").is_empty());
    }

    #[test]
    fn fallback_uses_authored_type_then_odf() {
        let unit = def("unitName = \"Construction Ship\"\npossibleCraftNames = \"\"\n");
        assert_eq!(instance(&unit, None), "Construction Ship");
        assert_eq!(instance(&unit, at(0, 0)), "Construction Ship", "a drawn row that is no name shows the caption");
        assert_eq!(unit_name(&unit), Some("Construction Ship"));
        assert_eq!(instance(&def("unitName = \"\""), None), "fx_constructor");
    }

    /// A type caption that is a string-table key shows as the installed language's text at every site
    /// that names a unit; a caption that is no key shows as written (#1590). Invented strings only.
    #[test]
    fn a_type_caption_that_is_a_key_is_localized_and_one_that_is_not_stays() {
        let table = StringTable::parse("\"CAPTION_KEY\", \"Beispielschiff\"");
        let keyed = def("unitName = \"CAPTION_KEY\"\n");
        assert_eq!(localized(&keyed, &table, "fallback"), "Beispielschiff");
        assert_eq!(identity_in(&keyed, None, &table).name, "Beispielschiff");
        assert_eq!(super::instance(&keyed, None, &table), "Beispielschiff");
        let plain = def("unitName = \"Plain Caption\"\n");
        assert_eq!(localized(&plain, &table, "fallback"), "Plain Caption");
        assert_eq!(localized(&def(""), &table, "fallback"), "fallback");
        // Without a table the raw value shows, as before.
        assert_eq!(localized(&keyed, &StringTable::default(), "fallback"), "CAPTION_KEY");
    }

    /// The row the simulation drew picks the name; the repeat count the simulation gave it adds the suffix.
    #[test]
    fn the_drawn_row_and_repeat_make_the_shown_name() {
        let unit = def("possibleCraftNames =\n \"USS First\" \"USS Second\"\n \"USS Third\"\nunitName = \"Construction Ship\"");
        assert_eq!(instance(&unit, at(0, 0)), "USS First");
        assert_eq!(instance(&unit, at(1, 0)), "USS Second");
        assert_eq!(instance(&unit, at(2, 1)), "USS Third-A");
        assert_eq!(instance(&unit, at(2, 27)), "USS Third-A", "the suffix wraps after Z");
        assert_eq!(pool_name(&unit, at(1, 2)).as_deref(), Some("USS Second-B"));
        assert_eq!(pool_name(&unit, None), None, "no draw, no craft name");
        assert_eq!(instance(&unit, None), "Construction Ship");
        assert_eq!(instance(&unit, at(9, 0)), "Construction Ship", "a row past the list is no name");
    }

    #[test]
    fn name_pool_inherits_and_child_replaces_the_whole_list() {
        let parent = "possibleCraftNames =\n \"USS First\" \"USS Second\"\n \"USS Third\"\nunitName = \"Construction Ship\"";
        let mut unit = def("");
        unit.raw = Arc::new(
            sta_odf::resolve("child", &mut |name| match name {
                "child.odf" => Some("#include \"parent\"\n".to_owned()),
                "parent.odf" => Some(parent.to_owned()),
                _ => None,
            })
            .unwrap(),
        );
        let unit = typed(unit);
        assert_eq!(unit.stats.possible_craft_names, ["USS First", "USS Second", "USS Third"]);
        assert_eq!(instance(&unit, at(2, 0)), "USS Third");
        let mut unit = unit;
        unit.raw = Arc::new(
            sta_odf::resolve("child", &mut |name| match name {
                "child.odf" => {
                    Some("#include \"parent\"\npossibleCraftNames = \"USS Override\"".to_owned())
                }
                "parent.odf" => Some(parent.to_owned()),
                _ => None,
            })
            .unwrap(),
        );
        assert_eq!(instance(&typed(unit), at(0, 0)), "USS Override");
    }

    #[test]
    fn duplicate_names_and_blank_craft_rows_keep_companion_source_rows() {
        let unit = def(
            "possibleCraftNames = \"Duplicate\" \"\" \"Duplicate\"\npossibleCaptainNames = \"First\" \"Blank row\" \"Third\"\npossibleCraftRegistry = \"NCC-1\" \"NCC-blank\" \"NCC-3\"",
        );
        let first = identity(&unit, at(0, 0));
        let third = identity(&unit, at(2, 0));
        assert_eq!((first.name.as_str(), first.captain.as_deref(), first.registry.as_deref()), ("Duplicate", Some("First"), Some("NCC-1")));
        assert_eq!((third.name.as_str(), third.captain.as_deref(), third.registry.as_deref()), ("Duplicate", Some("Third"), Some("NCC-3")));
        assert_eq!(identity(&unit, at(1, 0)).name, "fx_constructor", "the blank row is no name");
    }

    #[test]
    fn short_and_blank_companion_rows_do_not_shift_or_wrap() {
        let unit = def(
            "possibleCraftNames = \"First\" \"Second\" \"Third\"\npossibleCaptainNames = \"Captain 1\" \"\"\npossibleCraftRegistry = \"Registry 1\"",
        );
        let first = identity(&unit, at(0, 0));
        assert_eq!((first.captain.as_deref(), first.registry.as_deref()), (Some("Captain 1"), Some("Registry 1")));
        for row in [1, 2] {
            let other = identity(&unit, at(row, 0));
            assert_eq!((other.captain, other.registry), (None, None), "row {row}");
        }
    }

    #[test]
    fn companions_keep_their_text_and_follow_the_row_not_the_suffix() {
        let unit = def(
            "possibleCraftNames = \"First\" \"Second\" \"Third\"\npossibleCaptainNames = \"  Élise  \" \"Second captain\" \"Third captain\"\npossibleCraftRegistry = \"R-1\" \"R-2\" \"R-3\"",
        );
        let repeated = identity(&unit, at(0, 1));
        assert_eq!(repeated.name, "First-A");
        assert_eq!(repeated.captain.as_deref(), Some("  Élise  "));
        assert_eq!(repeated.registry.as_deref(), Some("R-1"));
    }

    #[test]
    fn companion_lists_inherit_and_explicit_empty_child_lists_override() {
        let mut unit = def("");
        unit.raw = Arc::new(sta_odf::resolve("child", &mut |name| match name {
            "child.odf" => Some("#include \"parent\"\npossibleCaptainNames = \"\"".to_owned()),
            "parent.odf" => Some("possibleCraftNames = \"Ship\"\npossibleCaptainNames = \"Inherited Captain\"\npossibleCraftRegistry = \"Inherited Registry\"".to_owned()),
            _ => None,
        }).unwrap());
        let actual = identity(&typed(unit), at(0, 0));
        assert_eq!(actual.name, "Ship");
        assert_eq!(actual.captain, None);
        assert_eq!(actual.registry.as_deref(), Some("Inherited Registry"));
    }

    #[test]
    fn fallback_name_has_no_companions() {
        let unit = def(
            "unitName = \"Fallback\"\npossibleCraftNames = \"\"\npossibleCaptainNames = \"Captain\"\npossibleCraftRegistry = \"Registry\"",
        );
        for assigned in [None, at(0, 0)] {
            let first = identity(&unit, assigned);
            assert_eq!(first.name, "Fallback");
            assert_eq!(first.captain, None);
            assert_eq!(first.registry, None);
        }
    }

    /// The typed list holds each raw name without the blanks around it. A list of nothing but blank names is no pool:
    /// it gives no name.
    #[test]
    fn installed_name_pools_are_read_without_splitting_craft_names() {
        let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
        let root = found.root_string();
        let active_mod = found.active_mod.clone();
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), active_mod.as_deref())
            .unwrap();
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (db, _) = sta_content::ContentDb::load(&vfs, &index).unwrap();
        let mut checked = 0;
        for unit in db.units() {
            let Some(raw) = unit
                .raw
                .raw("possibleCraftNames")
                .filter(|v| !v.trim().is_empty())
            else {
                continue;
            };
            assert!(!rows(raw).is_empty(), "{} has a nonempty but unreadable pool", unit.odf);
            let names: Vec<&str> = list(raw).into_iter().map(str::trim).collect();
            if names.is_empty() {
                assert!(!instance(unit, at(0, 0)).trim().is_empty(), "{}: a blank pool leaves the unit without a name", unit.odf);
            }
            let typed: Vec<&str> = unit.stats.possible_craft_names.iter().map(String::as_str).filter(|n| !n.trim().is_empty()).collect();
            assert_eq!(typed, names, "{}: the typed list is the raw list", unit.odf);
            for (row, name) in unit.stats.possible_craft_names.iter().enumerate().filter(|(_, n)| !n.trim().is_empty()) {
                assert_eq!(instance(unit, at(row as u16, 0)), *name, "{} row {row}", unit.odf);
            }
            checked += usize::from(!names.is_empty());
        }
        assert!(
            checked > 0,
            "the requested install contains no nonempty craft-name pools"
        );
        eprintln!("{checked} installed craft-name pools checked");
    }
}
