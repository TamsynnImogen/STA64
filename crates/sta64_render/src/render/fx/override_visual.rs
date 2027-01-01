//! The computer override's visual (sweep slice R5), every profile and look.
//!
//! The rules and their grades (read from the executables, static; the same code in every game):
//!
//! - **What.** When a computer override hits, its ordnance's `particleArt` model is drawn on the firer for
//!   `ownerSystemDuration` seconds, then nowhere for `timeBetweenSystems`, then on the target
//!   ([`sta_content::OverrideVisual`]; Armada I, not re-checked, for `targetSystemDuration`). A phase the ordnance does not time is skipped. No model
//!   name: nothing is drawn.
//! - **Where.** On a target hardpoint of the craft, picked at random when the phase begins; the model hangs on that
//!   node and follows it, and is drawn only while the craft is. The pick comes from a hash of the target, the tick of
//!   the hit and the phase (presentation only, INTERIM: the original draws from its own random stream). A craft
//!   whose model has none of those nodes takes its centre (INTERIM).
//! - **When it ends.** When the takeover itself ends (STA64 lists an override only while its takeover runs) or the
//!   target is gone: in the Armada II family the model belongs to the takeover's effect, which nothing clears before
//!   that, so `targetSystemDuration` (which only times the hidden ordnance's own expiry) does not end it. Armada I
//!   also ends it after `targetSystemDuration`.

use std::collections::BTreeMap;

use bevy::prelude::*;
use sta_content::{ContentDb, OverridePhase};
use sta_sim::{EntityId, TICK_HZ, Tick};

use super::a1::OrdnanceModel;
use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::sim_link::{ContentRes, SimEntities, SimLink};

/// One override visual on one craft: the override is keyed by its target and the tick of its hit.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverrideFx {
    pub target: EntityId,
    pub hit: Tick,
    /// The craft it hangs on now (the firer, then the target).
    pub on: EntityId,
}

/// Which craft the visual of an override fired by `source` at `target` hangs on in `phase`.
pub fn bearer(phase: OverridePhase, source: EntityId, target: EntityId) -> Option<EntityId> {
    match phase {
        OverridePhase::Owner => Some(source),
        OverridePhase::Target => Some(target),
        OverridePhase::Between | OverridePhase::Done => None,
    }
}

/// The target hardpoint names of `def`'s craft, in subsystem order, without empties.
fn target_hardpoints(db: &ContentDb, view: &sta_sim::WorldView, id: EntityId) -> Vec<String> {
    let Some(def) = view.unit(id).and_then(|u| db.unit(u.def)) else { return Vec::new() };
    def.stats.system_target_hardpoints.iter().flatten().filter(|n| !n.trim().is_empty()).cloned().collect()
}

/// The node of `root` named `name`, if its model has it.
fn find_node(profile: sta_content::Profile, root: Entity, name: &str, children: &Query<&Children>, names: &Query<(&Name, Option<&crate::render::appearance::ModelNode>)>) -> Option<Entity> {
    crate::render::named_node::find(Some(profile), root, name, children, names)
}

#[allow(clippy::too_many_arguments)]
fn sync(
    mut commands: Commands,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    clock: Res<AnimClock>,
    ents: Option<Res<SimEntities>>,
    children: Query<&Children>,
    names: Query<(&Name, Option<&crate::render::appearance::ModelNode>)>,
    live: Query<(Entity, &OverrideFx)>,
) {
    let view = link.curr();
    let now = clock.now() * f64::from(TICK_HZ);
    // What should be drawn now, by (target, hit): the craft it hangs on and the model's name.
    let mut wanted: BTreeMap<(EntityId, Tick), (EntityId, String, OverridePhase)> = BTreeMap::new();
    for row in &view.appearance.overrides {
        let Some(visual) = content.0.weapon(row.weapon).and_then(|w| w.look.override_visual.as_ref()) else { continue };
        let Some(art) = visual.art.as_deref() else { continue };
        if view.unit(row.target).is_none() {
            continue;
        }
        let age = ((now - row.hit as f64) / f64::from(TICK_HZ)).max(0.0) as f32;
        let phase = visual.phase(age);
        if let Some(on) = bearer(phase, row.source, row.target) {
            wanted.insert((row.target, row.hit), (on, art.to_owned(), phase));
        }
    }
    let mut kept = std::collections::BTreeSet::new();
    for (e, fx) in &live {
        match wanted.get(&(fx.target, fx.hit)) {
            Some((on, _, _)) if *on == fx.on => {
                kept.insert((fx.target, fx.hit));
            }
            _ => commands.entity(e).try_despawn(),
        }
    }
    let Some(ents) = ents else { return };
    for ((target, hit), (on, art, phase)) in wanted {
        if kept.contains(&(target, hit)) {
            continue;
        }
        let Some(&root) = ents.0.get(&on) else { continue };
        let nodes = target_hardpoints(&content.0, view, on);
        let salt = if phase == OverridePhase::Owner { 1 } else { 2 };
        let pick = super::impacts::rand(target, hit, 0, salt);
        let node = (!nodes.is_empty())
            .then(|| &nodes[((pick * nodes.len() as f32) as usize).min(nodes.len() - 1)])
            .and_then(|name| find_node(content.0.profile(), root, name, &children, &names));
        commands.spawn((
            Name::new("computer override visual"),
            crate::shared::match_markers::MatchEntity,
            OverrideFx { target, hit, on },
            OrdnanceModel { name: art, field: None },
            Transform::IDENTITY,
            Visibility::Inherited,
            ChildOf(node.unwrap_or(root)),
        ));
    }
}

pub struct OverrideVisualPlugin;

impl Plugin for OverrideVisualPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            sync.in_set(GameSet::Interpolate).distributive_run_if(resource_exists::<SimLink>).distributive_run_if(resource_exists::<ContentRes>),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R5: the firer bears the visual first, then nobody, then the target.
    #[test]
    fn the_firer_then_nobody_then_the_target_bears_the_visual() {
        let (a, b) = (EntityId(1), EntityId(2));
        assert_eq!(bearer(OverridePhase::Owner, a, b), Some(a));
        assert_eq!(bearer(OverridePhase::Between, a, b), None);
        assert_eq!(bearer(OverridePhase::Target, a, b), Some(b));
        assert_eq!(bearer(OverridePhase::Done, a, b), None);
    }
}
