//! Per-document reader probes. A count means a reader ran, not that a rule
//! executed. In particular an XML file outside a tech tree has no default reader.

use serde::Serialize;
use serde_json::{Value, json};
use sta_content::{
    Aip, Formation, GuiCfg, TechTree, layered,
    strings::{LabelMap, StringTable, decode_text},
};
use sta_vfs::mods::Ini;

#[derive(Default, Serialize)]
pub struct Inspection {
    reader: Option<&'static str>,
    pub records: Option<usize>,
    warnings: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    map: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    assignments: Option<Vec<(usize, String)>>,
}

fn observed(reader: &'static str, n: usize, warnings: usize) -> Inspection {
    Inspection {
        reader: Some(reader),
        records: Some(n),
        warnings,
        ..Inspection::default()
    }
}

fn failed(reader: &'static str, reason: String) -> Inspection {
    Inspection {
        reader: Some(reader),
        error: Some(reason),
        ..Inspection::default()
    }
}

fn map_records(bytes: &[u8]) -> Inspection {
    const PARSER: &str = "sta_bzn::parse";
    let map = match sta_bzn::parse(bytes) {
        Err(e) => return failed(PARSER, e.to_string()),
        Ok(map) => map,
    };
    let mut result = observed(PARSER, map.objects.len(), 0);
    let mut kinds = std::collections::BTreeMap::new();
    if map.binary && !sta_bzn::sol::is_sol(bytes) {
        let records = match sta_bzn::record_layout(bytes) {
            Ok(records) => records,
            Err(e) => return failed(PARSER, e.to_string()),
        };
        for entry in records {
            let (count, _, min, max) =
                kinds
                    .entry(entry.kind)
                    .or_insert((0usize, entry.offset, entry.size, entry.size));
            *count += 1;
            *min = (*min).min(entry.size);
            *max = (*max).max(entry.size);
        }
    }
    result.map = Some(json!({
        "record_types": kinds,
        "version": map.version,
        "binary": map.binary,
        "mission": map.mission_type,
        "starts": map.start_locs.len(),
        "declared_starts": map.start_count,
        "paths": map.paths.len(),
        "teams": map.team_colours.len(),
        "defend_time": map.defend_time,
        "latinum_goal": map.latinum_goal,
        "background": map.background,
        "scripts": map.scripts,
        "tree": map.tech_tree_file,
        "starfield": map.starfield_odf,
        "a1_declared_objects": map.a1.as_ref().map(|a| a.declared_object_count),
        "objects": map.objects.iter().map(|o| &o.odf).collect::<Vec<_>>(),
        "transforms": map.objects.iter().filter(|o| o.initial_position.is_some()).count(),
        "lights": map.objects.iter().filter(|o| o.light_colour.is_some()).count(),
        "a1_state": map.objects.iter().filter(|o| o.a1_state.is_some()).count(),
        "a2_references": map.objects.iter().filter(|o| o.a2_references.is_some()).count()
    }));
    result
}

fn event_records(text: &str) -> Inspection {
    observed(
        "sta_assets::audio::Events",
        sta_assets::audio::Events::parse(text).len(),
        0,
    )
}

pub fn inspect(path: &str, ext: &str, bytes: &[u8]) -> Inspection {
    let path = sta_vfs::normalize(path);
    let file = path.rsplit('/').next().unwrap_or_default();
    match ext {
        "bzn" | "sol" => return map_records(bytes),
        "dsl" | "dsr" | "drl" | "prf" | "lua" | "set" => return Inspection::default(),
        "dat" if file != "events.dat" => return Inspection::default(),
        "map" if file != "label.map" => return Inspection::default(),
        _ => {}
    }
    // decode_text accepts UTF-8 and a Windows-1252 fallback. Do not give
    // UTF-16 or an opaque file to a permissive single-byte line reader.
    if bytes.starts_with(&[0xff, 0xfe])
        || bytes.starts_with(&[0xfe, 0xff])
        || bytes.iter().take(4096).any(|&c| c == 0)
    {
        return Inspection::default();
    }
    if ext == "spr" {
        let table = a2fmt::spr::SpriteTable::parse(bytes);
        return observed(
            "a2fmt::spr::SpriteTable",
            table.sprites.len(),
            table.warnings.len(),
        );
    }
    let text = decode_text(bytes);
    match ext {
        "odf" if path == "events.odf" => event_records(&text),
        "odf" | "list" => {
            let raw = sta_odf::parse(&text);
            let mut result = observed("sta_odf::parse", raw.entries.len(), 0);
            result.assignments = Some(raw.entries.into_iter().map(|x| (x.line, x.key)).collect());
            result
        }
        "h" if file == "dynamic_localized_strings.h" => {
            let table = StringTable::parse(&text);
            observed(
                "sta_content::strings::StringTable",
                table.len(),
                table.warnings().len(),
            )
        }
        "h" => {
            let keys = layered::scan(&text);
            let mut result = observed("sta_content::layered::scan", keys.len(), 0);
            result.assignments = Some(keys.into_iter().map(|(key, _, line)| (line, key)).collect());
            result
        }
        "cfg" if file.starts_with("gui_") => {
            let (gui, warnings) = GuiCfg::parse(&path, &text);
            observed("sta_content::GuiCfg", gui.values().count(), warnings.len())
        }
        "aip" => {
            let (aip, warnings) = Aip::parse(&path, &text);
            observed(
                "sta_content::Aip",
                aip.vars().count() + aip.lists().count(),
                warnings.len(),
            )
        }
        "tt" | "xml" if ext == "tt" || path.starts_with("techtree/") => {
            let (tree, warnings) = TechTree::parse(&path, &text);
            observed("sta_content::TechTree", tree.len(), warnings.len())
        }
        "map" => observed(
            "sta_content::strings::LabelMap",
            LabelMap::parse(&text).len(),
            0,
        ),
        "dat" => event_records(&text),
        "ini" => {
            let ini = Ini::parse(&text);
            let count = ini
                .sections()
                .map(|section| ini.section(section).len())
                .sum();
            observed("sta_vfs::mods::Ini", count, 0)
        }
        "frm" => {
            const PARSER: &str = "sta_content::Formation";
            let (formation, warnings) = Formation::parse(&path, &text);
            match formation {
                Some(f) => observed(PARSER, f.slots.len(), warnings.len()),
                None => failed(
                    PARSER,
                    format!("no formation produced ({} warnings)", warnings.len()),
                ),
            }
        }
        _ => Inspection::default(),
    }
}
