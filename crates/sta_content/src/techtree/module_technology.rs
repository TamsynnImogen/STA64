//! A2FOFeaturePack's symbolic BuildYard gates in the selected technology tree.

use super::{Node, TeamRequirement, TechState, stem};
use crate::{ContentDb, Warning, digest::{Canon, group, quoted}};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default)]
pub(super) struct ModuleTechnology {
    requirements: Vec<ModuleRequirement>,
    unsupported: bool,
}

#[derive(Debug, Clone)]
struct ModuleRequirement {
    groups: Vec<i32>,
    race: Option<String>,
    objects: Vec<(String, bool)>,
    peers: Vec<TeamRequirement>,
}

fn allowed_attributes(node: &Node, allowed: &[&str]) -> bool {
    let mut seen = BTreeSet::new();
    node.attrs.iter().all(|(name, _)| {
        let name = name.to_ascii_lowercase();
        allowed.contains(&name.as_str()) && seen.insert(name)
    })
}

fn parse_object(node: &Node) -> Option<(String, bool)> {
    if !node.name.eq_ignore_ascii_case("obj") || !node.children.is_empty()
        || !allowed_attributes(node, &["mustnothave"])
    {
        return None;
    }
    let odf = stem(&node.text);
    let absent = match node.attr("mustNotHave").map(|value| value.trim().to_ascii_lowercase()).as_deref() {
        None | Some("false" | "no" | "0") => false,
        Some("true" | "yes" | "1") => true,
        _ => return None,
    };
    (!odf.is_empty()).then_some((odf, absent))
}

fn race(node: &Node) -> Option<String> {
    node.attr("race").map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

fn parse_peer(node: &Node) -> Option<TeamRequirement> {
    if !node.text.trim().is_empty() || !allowed_attributes(node, &["race"]) {
        return None;
    }
    Some(TeamRequirement {
        ally: node.name.eq_ignore_ascii_case("ally"),
        race: race(node),
        objects: node.children.iter().map(parse_object).collect::<Option<_>>()?,
    })
}

fn parse_requirement(node: &Node) -> Option<ModuleRequirement> {
    if !node.name.eq_ignore_ascii_case("requirement") || !node.text.trim().is_empty()
        || !allowed_attributes(node, &["logicgroups", "race"])
    {
        return None;
    }
    let groups = match node.attr("logicGroups").map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => value.split(',').map(|group| group.trim().parse::<i32>().ok()).collect::<Option<_>>()?,
        None => Vec::new(),
    };
    let mut requirement = ModuleRequirement { groups, race: race(node), objects: Vec::new(), peers: Vec::new() };
    for child in &node.children {
        match child.name.to_ascii_lowercase().as_str() {
            "obj" => requirement.objects.push(parse_object(child)?),
            "ally" | "enemy" => requirement.peers.push(parse_peer(child)?),
            _ => return None,
        }
    }
    Some(requirement)
}

impl ModuleTechnology {
    pub(super) fn load(file: &str, node: &Node, definitions: &mut BTreeMap<String, Self>, warnings: &mut Vec<Warning>) {
        let Some(label) = node.attr("MODULE").map(stem).filter(|label| !label.is_empty()) else {
            warnings.push(Warning::new(file, "empty MODULE name"));
            return;
        };
        let entry = definitions.entry(label.clone()).or_default();
        let supported = node.text.trim().is_empty() && allowed_attributes(node, &["module"]);
        let requirements = supported.then(|| node.children.iter().map(parse_requirement).collect::<Option<Vec<_>>>()).flatten();
        match requirements {
            Some(requirements) => entry.requirements.extend(requirements),
            None => {
                entry.unsupported = true;
                warnings.push(Warning::new(file, format!("{label}: unsupported MODULE requirement")));
            }
        }
    }

    /// Missing alternatives in source order. A satisfied alternative hides the others.
    pub(super) fn missing(&self, db: &ContentDb, state: &dyn TechState, label: &str) -> Option<String> {
        if self.unsupported {
            return Some(label.to_owned());
        }
        if self.requirements.is_empty() {
            return None;
        }
        let mut groups = BTreeMap::<i32, Vec<String>>::new();
        let grouped = self.requirements.iter().any(|requirement| !requirement.groups.is_empty());
        let mut alternatives = Vec::new();
        for requirement in &self.requirements {
            if grouped && requirement.groups.is_empty() {
                continue;
            }
            let missing = requirement.missing(db, state);
            if grouped {
                for &group in &requirement.groups {
                    let group = groups.entry(group).or_default();
                    for text in &missing {
                        if !group.contains(text) {
                            group.push(text.clone());
                        }
                    }
                }
            } else if missing.is_empty() {
                return None;
            } else {
                alternatives.push(missing);
            }
        }
        if grouped {
            alternatives.extend(groups.into_values());
        }
        if alternatives.iter().any(Vec::is_empty) {
            return None;
        }
        let alternatives: Vec<_> = alternatives.into_iter().map(|parts| {
            let text = parts.join(" AND ");
            if parts.len() > 1 { format!("({text})") } else { text }
        }).collect();
        Some(alternatives.join(" OR "))
    }

    pub(super) fn rules_text(&self) -> String {
        let requirements = self.requirements.iter().map(ModuleRequirement::rules_text);
        group(Canon::new().flag("supported", !self.unsupported).list("requirements", requirements))
    }
}

impl ModuleRequirement {
    fn rules_text(&self) -> String {
        let peers = self.peers.iter().map(|peer| {
            group(Canon::new().flag("ally", peer.ally)
                .raw("race", &peer.race.as_deref().map_or_else(|| "-".into(), quoted))
                .list("objects", peer.objects.iter().map(object_text)))
        });
        group(Canon::new().list("groups", self.groups.iter().map(i32::to_string))
            .raw("race", &self.race.as_deref().map_or_else(|| "-".into(), quoted))
            .list("objects", self.objects.iter().map(object_text)).list("peers", peers))
    }
}

fn object_text((odf, absent): &(String, bool)) -> String {
    group(Canon::new().text("object", odf).flag("absent", *absent))
}

pub(crate) fn object_label(db: &ContentDb, odf: &str) -> String {
    db.key(odf).and_then(|key| db.unit(key)).and_then(|def| def.raw.quoted("unitName"))
        .filter(|name| !name.is_empty()).unwrap_or(odf).to_owned()
}

fn object_text_for_player(db: &ContentDb, (odf, absent): &(String, bool)) -> String {
    let name = object_label(db, odf);
    if *absent { format!("Not {name}") } else { name }
}

impl ModuleRequirement {
    fn missing(&self, db: &ContentDb, state: &dyn TechState) -> Vec<String> {
        let mut missing = Vec::new();
        if let Some(race) = &self.race && state.module_race() != race {
            missing.push(race.clone());
        }
        for object in &self.objects {
            let (odf, absent) = object;
            let exists = db.key(odf).is_some_and(|key| db.unit(key).is_some());
            if !exists || (state.module_count(odf) != 0) == *absent {
                missing.push(object_text_for_player(db, object));
            }
        }
        for peer in &self.peers {
            let defined = peer.objects.iter().all(|(odf, _)| db.key(odf).is_some_and(|key| db.unit(key).is_some()));
            if !defined || !state.has_module_peer(peer) {
                let peer_name = if peer.ally { "Ally" } else { "Enemy" };
                let race = peer.race.as_deref().map_or_else(String::new, |race| format!(" {race}"));
                let objects = peer.objects.iter().map(|object| object_text_for_player(db, object)).collect::<Vec<_>>().join(" AND ");
                missing.push(if objects.is_empty() { format!("{peer_name}{race}") } else { format!("{peer_name}{race} ({objects})") });
            }
        }
        missing
    }
}
