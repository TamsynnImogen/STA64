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
pub(crate) fn gui_names(name: &str) -> Vec<String> {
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
