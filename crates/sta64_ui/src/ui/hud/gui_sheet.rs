//! The GUI cfg sheets of the mount.

use bevy::prelude::*;

/// Read a GUI cfg of the mount (`misc/<name>`, includes by name) as the HUD's layout.
pub fn gui_layout(vfs: &sta_vfs::Vfs, name: &str) -> Option<sta_content::GuiLayout> {
    let mut load = |n: &str| {
        let p = format!("misc/{}", n.rsplit(['/', '\\']).next()?);
        vfs.read(&p)?.ok().map(|b| String::from_utf8_lossy(&b).into_owned())
    };
    let (cfg, warnings) = sta_content::GuiCfg::load(name, &mut load);
    if cfg.files().is_empty() {
        warn!("hud: {name} not found; stock sizes");
        return None;
    }
    for w in warnings.iter().take(5) {
        debug!("hud cfg: {w}");
    }
    let mut layout = cfg.layout_auto();
    fill_from_base_layer(vfs, name, &mut layout);
    Some(layout)
}

/// The keys a mod's sheet may leave unstated while the base game's sheet of the same name states them (each key on its own).
const BASE_LAYER_KEYS: [&str; 12] = [
    "systemIconHealthyColor", "systemIconLowColor", "systemIconCriticalColor", "systemIconDisabledColor", "systemIconDestroyedColor",
    "weaponIconColor", "weaponIconLowColor", "weaponIconCriticalColor", "weaponIconDisabledColor", "weaponIconDestroyedColor",
    "specialEnergyIconColor", "officerIconColor",
];

/// Where the mod's sheet (as resolved above, includes and all) leaves a key of `BASE_LAYER_KEYS` unstated,
/// take it from the same file one layer down: each name is read from the next layer that has it
/// below the winning one (read from data; a mod's own value always wins).
fn fill_from_base_layer(vfs: &sta_vfs::Vfs, name: &str, layout: &mut sta_content::GuiLayout) {
    let missing: Vec<&str> = BASE_LAYER_KEYS.into_iter().filter(|k| !layout.colours.keys().any(|have| have.eq_ignore_ascii_case(k))).collect();
    if missing.is_empty() {
        return;
    }
    let mut load = |n: &str| {
        let p = format!("misc/{}", n.rsplit(['/', '\\']).next()?);
        let below = vfs.resolve_all(&p);
        let (layer, source) = *below.get(1).or_else(|| below.first())?;
        let bytes = vfs.read_from(vfs.layer_index(layer)?, source).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    };
    let (base, _) = sta_content::GuiCfg::load(name, &mut load);
    if base.files().is_empty() {
        return;
    }
    let base = base.layout_auto();
    for key in missing {
        if let Some((k, c)) = base.colours.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
            layout.colours.insert(k.clone(), *c);
        }
    }
}

/// The sheets that may stand for `name`: itself, then one per aspect the originals know.
pub fn gui_names(name: &str) -> Vec<String> {
    let Some(stem) = name.get(..name.len().saturating_sub(4)).filter(|_| name.to_ascii_lowercase().ends_with(".cfg")) else {
        return vec![name.to_owned()];
    };
    const ASPECTS: [&str; 4] = ["4x3", "5x4", "16x10", "16x9"];
    if ASPECTS.iter().any(|suffix| stem.to_ascii_lowercase().ends_with(suffix)) {
        return vec![name.to_owned()];
    }
    let mut names = vec![name.to_owned()];
    names.extend(ASPECTS.map(|suffix| format!("{stem}{suffix}.cfg")));
    names
}

/// Load the available aspect variants of a race's authored interface.
pub fn mounted_gui_candidates(
    vfs: &sta_vfs::Vfs,
    interface: &str,
) -> Vec<(String, sta_content::GuiLayout)> {
    let mut layouts = Vec::new();
    for name in gui_names(interface) {
        let basename = name.rsplit(['/', '\\']).next().unwrap_or(&name);
        if vfs.read(&format!("misc/{basename}")).is_some()
            && let Some(layout) = gui_layout(vfs, &name)
        {
            layouts.push((name, layout));
        }
    }
    layouts
}

/// Choose the sheet with the closest authored canvas ratio to the presentation target.
pub fn closest_gui(
    layouts: &[(String, sta_content::GuiLayout)],
    aspect: f32,
) -> Option<(&str, &sta_content::GuiLayout)> {
    let aspect = if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        16.0 / 9.0
    };
    layouts
        .iter()
        .filter_map(|(name, layout)| {
            let (w, h) = layout.canvas;
            (w > 0 && h > 0).then_some((
                name.as_str(),
                layout,
                (w as f32 / h as f32 - aspect).abs(),
            ))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(name, layout, _)| (name, layout))
}

/// Match the playable faction used to seed the installed HUD captures.
#[cfg(test)]
pub(crate) fn capture_race(races: &sta_content::Races) -> &sta_content::RaceDef {
    races.get_playable("federation")
        .or_else(|| races.get_playable("unitedfederation"))
        .or_else(|| races.playable().first().copied())
        .expect("playable capture faction")
}

#[cfg(test)]
pub(crate) fn capture_sheet(vfs: &sta_vfs::Vfs, size: UVec2) -> String {
    let (index, _) = sta_content::OdfIndex::build(vfs);
    let (races, _) = sta_content::Races::load(vfs, &index);
    let race = capture_race(&races);
    let interface = race
        .interface
        .as_deref()
        .expect("capture race must declare an interface");
    let candidates = mounted_gui_candidates(vfs, interface);
    let (name, _) = closest_gui(&candidates, size.x as f32 / size.y as f32).unwrap_or_else(|| {
        panic!("no mounted HUD sheet for capture interface {interface} at {size:?}")
    });
    name.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn mounted_federation_uses_its_own_sheet_family_at_each_aspect() {
        let root =
            std::env::temp_dir().join(format!("sta64_federation_sheet_{}", std::process::id()));
        let misc = root.join("Data/misc");
        let odf = root.join("Data/odf/system");
        fs::create_dir_all(&misc).unwrap();
        fs::create_dir_all(&odf).unwrap();
        fs::write(
            odf.join("races.odf"),
            "numberOfRaces=1\nrace0=\"federation.odf\"\n",
        )
        .unwrap();
        fs::write(
            odf.join("federation.odf"),
            "name=\"federation\"\ninstantActionSlot=1\ninterfaceConfiguration=\"captains.cfg\"\n",
        )
        .unwrap();
        fs::write(
            misc.join("captains.cfg"),
            "screenWidth=800\nscreenHeight=600\n",
        )
        .unwrap();
        fs::write(
            misc.join("captains16x9.cfg"),
            "screenWidth=1600\nscreenHeight=900\n",
        )
        .unwrap();
        fs::write(
            misc.join("gui_federation16x9.cfg"),
            "screenWidth=1600\nscreenHeight=900\n",
        )
        .unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();
        assert_eq!(capture_sheet(&vfs, UVec2::new(800, 600)), "captains.cfg");
        assert_eq!(
            capture_sheet(&vfs, UVec2::new(3440, 1440)),
            "captains16x9.cfg"
        );
        fs::remove_dir_all(root).unwrap();
    }
}
