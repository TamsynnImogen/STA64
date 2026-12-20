//! Optional A2FO campaign catalogue. Resolve names and map overrides before
//! opening the map so the script, validation and progress all use the same BZN.
use super::*;
use sta_vfs::mods::Ini;
use std::collections::BTreeSet;

pub(super) const PATHS: [&str; 2] = ["mission_selector.ini", "misc/mission_selector.ini"];

/// A layer may override one field without repeating its parent's catalogue.
#[derive(Default)]
struct Metadata(BTreeMap<String, BTreeMap<String, String>>);

impl Metadata {
    fn read(src: &dyn CampaignSource) -> Self {
        let mut data = Self::default();
        for bytes in src.selector_files() {
            let ini = Ini::parse(&sta_content::strings::decode_text(&bytes));
            for name in ini.sections() {
                let row = data.0.entry(name.into()).or_default();
                for (key, value) in ini.section(name) {
                    row.insert(key.to_ascii_lowercase(), value.replace("\\n", "\n"));
                }
            }
        }
        data
    }

    fn value(&self, section: &str, key: &str) -> Option<&str> {
        self.0.get(section)?.get(key).map(String::as_str).filter(|v| !v.is_empty())
    }

    fn locked(&self, section: &str) -> bool {
        self.value(section, "unlocked").is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"))
    }
}

fn briefing(m: &mut CampaignMission, meta: &Metadata, section: &str) {
    let title = meta.value(section, "title");
    let text = meta.value(section, "description");
    let goals = meta.value(section, "objectives");
    if let Some(title) = title {
        m.title = Some(title.into());
    }
    if (text.is_some() || goals.is_some()) && m.briefing.is_none() {
        m.briefing = Some(Briefing {
            file: PATHS[0].into(), title: m.title.clone().unwrap_or_default(),
            text: String::new(), goals: vec![],
        });
    }
    if let Some(b) = &mut m.briefing {
        if let Some(t) = title { b.title = t.into(); }
        if let Some(t) = text { b.text = t.into(); }
        if let Some(t) = goals { b.goals = t.lines().map(str::to_owned).collect(); }
    }
}

/// Merge the selector layers and validate indices once, before reading any maps.
pub(super) struct Catalogue {
    meta: Metadata,
    configured: BTreeMap<usize, BTreeSet<usize>>,
    replace: bool,
}

impl Catalogue {
    /// A replacement tree outside the stock slots cannot inherit any stock
    /// filenames. Mixed trees may still use metadata-only overrides.
    pub(super) fn independent(&self) -> bool {
        self.replace && self.configured.keys().all(|slot| *slot >= A2_SLOTS.len())
    }
}

pub(super) fn read(src: &dyn CampaignSource) -> Option<Catalogue> {
    let meta = Metadata::read(src);
    let mut configured: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for section in meta.0.keys() {
        let Some(rest) = section.strip_prefix("campaign") else { continue };
        let (slot, mission) = rest.split_once(".mission").map_or((rest, None), |(s, m)| (s, Some(m)));
        let Some(slot) = slot.parse::<usize>().ok().filter(|v| *v < 128) else { continue };
        if let Some(mission) = mission {
            if let Ok(i @ 0..512) = mission.parse::<usize>() {
                configured.entry(slot).or_default().insert(i);
            }
        } else {
            configured.entry(slot).or_default();
        }
    }
    // An empty INI catalogue falls back to the native shell.
    if configured.is_empty() { return None; }
    let replace = meta.value("selector", "catalogmode").is_some_and(|s| s.eq_ignore_ascii_case("ini"));
    Some(Catalogue { meta, configured, replace })
}

pub(super) fn apply(
    catalogue: Catalogue, src: &dyn CampaignSource, labels: &LabelMap, campaigns: &mut Vec<Campaign>, warnings: &mut Vec<String>,
) {
    let Catalogue { meta, configured, replace } = catalogue;
    if replace { campaigns.retain(|c| configured.contains_key(&c.slot)); }
    for (slot, rows) in configured {
        let key = format!("campaign{slot}");
        let native = A2_SLOTS.get(slot);
        let mut campaign = match campaigns.iter().position(|c| c.slot == slot) {
            Some(i) => campaigns.remove(i),
            None => Campaign {
                id: native.map_or_else(|| key.clone(), |s| s.id.into()), slot, name: None,
                requires: native.and_then(|s| s.requires).map(|(n, _)| A2_SLOTS[n].id.into()),
                locked_text: None, missions: vec![], overview: None, custom_locks: BTreeMap::new(),
            },
        };
        if let Some(title) = meta.value(&key, "title") { campaign.name = Some(title.into()); }
        campaign.overview = meta.value(&key, "overview").map(str::to_owned);
        let mut entries: BTreeMap<_, _> = std::mem::take(&mut campaign.missions).into_iter()
            .filter(|m| !replace || rows.contains(&m.index)).map(|m| (m.index, m)).collect();
        for i in rows {
            let section = format!("{key}.mission{i}");
            if let Some(file) = meta.value(&section, "file") {
                // The original launch table takes a filename, never a host path.
                if file.contains(['/', '\\', ':', '\0']) || !file.to_ascii_lowercase().ends_with(".bzn") || file.len() <= 4 {
                    warnings.push(format!("{section}: expected a BZN filename"));
                } else if entries.get(&i).is_none_or(|m| !m.bzn.eq_ignore_ascii_case(file)) {
                    entries.insert(i, load_mission(src, labels, i, file));
                }
            }
            if let Some(m) = entries.get_mut(&i) {
                briefing(m, &meta, &section);
            }
        }
        // Use dense indices in the existing campaign APIs. Sparse INI numbers
        // identify source rows only, never offsets into a mission vector.
        for (source_index, mut mission) in entries {
            mission.index = campaign.missions.len();
            if native.is_none() || source_index >= 10 {
                let locked = (native.is_none() && meta.locked(&key))
                    || meta.locked(&format!("{key}.mission{source_index}"));
                campaign.custom_locks.insert(mission.index, locked);
            }
            campaign.missions.push(mission);
        }
        if !campaign.missions.is_empty() || native.is_some() {
            campaigns.push(campaign);
        }
    }
    campaigns.sort_by_key(|c| c.slot);
}
