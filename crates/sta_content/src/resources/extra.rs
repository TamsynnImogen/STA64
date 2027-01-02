//! Independent A2FOResources producer balances. The first four *material* indices remain stock.
//! The native panel also counts crew and officers, so its added entries start at six.
use std::collections::BTreeMap;

use sta_core::Fixed;
use sta_odf::Odf;

use crate::{OdfIndex, Profile, Races, StartingResources};

pub const KEYS: [&str; 4] = ["tritanium", "supply", "credits", "collectiveconnections"];
pub const NAMES: [&str; 4] = ["Tritanium", "Supply", "Credits", "Collective Connections"];
/// Font picture bytes mapped to their Windows-1252 characters, in native panel order.
/// Officers use their existing compact label unless a race supplies an icon.
pub const ICONS: [Option<&str>; 10] = [Some("ˆ"), None, Some("„"), Some("\u{81}"), Some("€"), Some("‚"), Some("‡"), Some("†"), Some("‰"), Some("…")];
const PRESENTATION: [&str; 10] = ["crew", "officer", "dilithium", "latinum", "metal", "biomatter", "tritanium", "supply", "credits", "collectiveconnections"];

#[derive(Debug, Clone, Default)]
pub struct Text {
    pub name: Option<String>,
    pub icon: Option<String>,
    pub tooltip: Option<String>,
    pub verbose: Option<String>,
}

#[derive(Debug, Clone)]
struct Race {
    normal: [i32; 4],
    lots: [i32; 4],
    text: [Text; 10],
}

#[derive(Debug, Clone, Default)]
pub struct ExtraResources {
    races: BTreeMap<String, Race>,
}

fn amount(odf: &Odf, key: &str) -> i32 {
    odf.str(key).and_then(|v| v.trim().parse::<i32>().ok()).unwrap_or(0).max(0)
}

pub(crate) fn cost(odf: &Odf) -> [Fixed; 4] {
    KEYS.map(|key| Fixed::from_int(amount(odf, &format!("{key}Cost"))))
}

pub(crate) fn enabled(vfs: &sta_vfs::Vfs, profile: Profile) -> bool {
    match profile {
        Profile::Sta1Classic | Profile::Native => false,
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 =>
            ["A2FOResources", "A2FOFeaturePack"].iter().all(|module| crate::profile::a2fo_module_selected(vfs, module)),
    }
}

impl ExtraResources {
    pub(crate) fn load(vfs: &sta_vfs::Vfs, profile: Profile, index: &OdfIndex, races: &Races) -> Option<Self> {
        if !enabled(vfs, profile) { return None; }
        let mut out = Self::default();
        for race in races.iter() {
            let Ok(odf) = crate::odf::resolve_for_profile(&race.stem, profile, &mut |n, v| index.load(vfs, n, v)) else { continue };
            let starts = |mode| KEYS.map(|key| amount(&odf, &format!("{mode}{key}")));
            let text = PRESENTATION.map(|key| {
                let field = |suffix| odf.str(&format!("{key}{suffix}")).map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned);
                Text { name: field("Res"), icon: field("Icon"), tooltip: field("Tooltip"), verbose: field("VerboseTooltip") }
            });
            let values = Race { normal: starts("normal"), lots: starts("lots"), text };
            if races.get_playable(&race.name).or_else(|| races.get(&race.name)).is_some_and(|chosen| chosen.stem == race.stem) {
                out.races.insert(race.name.clone(), values.clone());
            }
            out.races.entry(race.stem.clone()).or_insert(values);
        }
        Some(out)
    }

    pub fn start(&self, race: &str, mode: StartingResources) -> [Fixed; 4] {
        self.races.get(&race.trim().to_ascii_lowercase())
            .map_or([0; 4], |r| if mode == StartingResources::Lots { r.lots } else { r.normal }).map(Fixed::from_int)
    }

    pub fn text(&self, race: &str, panel_id: usize) -> Option<&Text> {
        self.races.get(&race.trim().to_ascii_lowercase())?.text.get(panel_id)
    }

    pub(crate) fn starts(&self) -> impl Iterator<Item = (&str, [i32; 4], [i32; 4])> {
        self.races.iter().map(|(key, r)| (key.as_str(), r.normal, r.lots))
    }
}
