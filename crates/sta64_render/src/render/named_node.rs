//! Which node a name means where a model has several nodes of that name: what is drawn at an
//! attachment point (the start of a shot, a spark, a spray) must use the node the rules use.

use bevy::prelude::*;
use sta_content::Profile;
use sta_content::target_hardpoints::last_of_a_name;

use super::appearance::ModelNode;

/// Of the entities of one name found under a unit, in the order of the entity tree, the one the
/// rules take: the node with the highest place in its model file in the games' profiles, the lowest
/// in ours and without a profile. Only the model of the first entity found counts (a unit can carry
/// other models); an entity that is no model node is taken only when no model node has the name.
pub fn pick(profile: Option<Profile>, found: impl IntoIterator<Item = (Entity, Option<ModelNode>)>) -> Option<Entity> {
    let last = profile.is_some_and(last_of_a_name);
    let mut plain = None;
    let mut best: Option<(Entity, ModelNode)> = None;
    for (entity, node) in found {
        match (node, best) {
            (None, _) => plain = plain.or(Some(entity)),
            (Some(n), None) => best = Some((entity, n)),
            (Some(n), Some((_, b))) if n.root == b.root && (if last { n.index > b.index } else { n.index < b.index }) => best = Some((entity, n)),
            _ => {}
        }
    }
    best.map(|(e, _)| e).or(plain)
}

/// The place in `nodes` of the node named `name`, by the same rule.
pub fn index(profile: Profile, nodes: &[sta_assets::model::Node], name: &str) -> Option<usize> {
    let is = |n: &sta_assets::model::Node| n.name.eq_ignore_ascii_case(name);
    if last_of_a_name(profile) { nodes.iter().rposition(is) } else { nodes.iter().position(is) }
}

/// The entity named `name` (letter case ignored) under `root`, by the same rule.
pub fn find(
    profile: Option<Profile>, root: Entity, name: &str, children: &Query<&Children>, names: &Query<(&Name, Option<&ModelNode>)>,
) -> Option<Entity> {
    pick(profile, children.iter_descendants(root).filter_map(|e| {
        let (n, node) = names.get(e).ok()?;
        n.as_str().eq_ignore_ascii_case(name).then_some((e, node.copied()))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drawn_point_of_a_doubled_name_is_the_point_the_rules_take() {
        let mut world = World::new();
        let root = world.spawn_empty().id();
        let other = world.spawn_empty().id();
        let [a, b, c, d] = [0; 4].map(|_| world.spawn_empty().id());
        // The tree gives them in another order than the file: the place in the file decides.
        let found = [(a, Some(ModelNode { root, index: 5 })), (d, None), (b, Some(ModelNode { root, index: 9 })), (c, Some(ModelNode { root, index: 2 })), (d, Some(ModelNode { root: other, index: 40 }))];
        // The rules: the last node of the name in the games' profiles, the first in ours.
        let node = |name: &str| sta_assets::model::Node { name: name.into(), parent: None, children: vec![], transform: sta_assets::a2fmt::Matrix34::IDENTITY, kind: sta_assets::model::NodeKind::Null };
        let mut nodes = vec![node("x"); 10];
        for i in [2, 5, 9] {
            nodes[i] = node("hp01");
        }
        for profile in Profile::ALL {
            let rules = index(profile, &nodes, "HP01").unwrap();
            let drawn = pick(Some(profile), found).unwrap();
            let want = if profile == Profile::Native { (2, c) } else { (9, b) };
            assert_eq!((rules, drawn), want, "{profile:?}");
        }
        assert_eq!(pick(None, found), Some(c));
        assert_eq!(pick(Some(Profile::Fo4), [(d, None), (a, None)]), Some(d));
        assert_eq!(pick(Some(Profile::Fo4), []), None);
    }
}
