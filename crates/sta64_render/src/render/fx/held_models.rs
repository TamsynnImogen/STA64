//! The model on the target of a micro-organism drain or a psionic disruption beam, under every look.
//!
//! The Armada II family draws the ordnance's `particleArt` ([`sta_content::ShotLook::held_model`]) at the target's own
//! place and orientation from the hit until the drain or the disruption ends (read from the executables, static). The
//! disruption outlives its ribbon, and so does the model. An ordnance without the key draws nothing there. The model
//! hangs on the drawn unit, so it is seen only while its target is, and takes a scale effect on the unit with it
//! (INTERIM: not read whether the original does).

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use sta_content::ContentKey;
use sta_sim::EntityId;
use sta_sim::specials::StatusKind;

use super::a1::OrdnanceModel;
use crate::app::GameSet;
use crate::sim_link::{ContentRes, SimEntities, SimLink};

/// One effect on one target: the weapon it comes from and who fired it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct HeldModel {
    pub target: EntityId,
    pub weapon: ContentKey,
    pub source: EntityId,
}

fn sync(
    mut commands: Commands,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    ents: Option<Res<SimEntities>>,
    live: Query<(Entity, &HeldModel)>,
) {
    // What should be drawn now, and its model's name.
    let mut wanted: BTreeMap<HeldModel, String> = link
        .curr()
        .a1_specials
        .statuses
        .iter()
        .filter_map(|s| {
            let StatusKind::Held { weapon, source } = s.kind else { return None };
            let name = content.0.weapon(weapon)?.look.held_model.clone()?;
            Some((HeldModel { target: s.unit, weapon, source }, name))
        })
        .collect();
    let mut kept = BTreeSet::new();
    for (e, held) in &live {
        if wanted.contains_key(held) {
            kept.insert(*held);
        } else {
            commands.entity(e).try_despawn();
        }
    }
    wanted.retain(|held, _| !kept.contains(held));
    let Some(ents) = ents else { return };
    for (held, name) in wanted {
        let Some(&root) = ents.0.get(&held.target) else { continue };
        commands.spawn((
            Name::new("model on a special's target"),
            crate::shared::match_markers::MatchEntity,
            held,
            OrdnanceModel { name, field: None },
            Transform::IDENTITY,
            Visibility::Inherited,
            ChildOf(root),
        ));
    }
}

pub struct HeldModelPlugin;

impl Plugin for HeldModelPlugin {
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
    use crate::app::configure_sets;
    use crate::sim_link::SimLinkPlugin;
    use bevy::time::TimeUpdateStrategy;
    use sta_content::{ContentDb, UnitDef, WeaponDef, WeaponKind};
    use sta_sim::command::LocalRouter;
    use sta_sim::fake::ScriptedSource;
    use sta_sim::specials::StatusView;
    use sta_sim::{PlayerId, TICK_HZ, TickOutput, WorldSource, WorldView};
    use std::sync::Arc;
    use std::time::Duration;

    /// Two weapons of one ship work on unit 1 on ticks 5 to 19; only the first names a model.
    struct Held {
        inner: ScriptedSource,
        weapons: [ContentKey; 2],
    }

    impl Held {
        fn patch(&self, view: Arc<WorldView>) -> Arc<WorldView> {
            let mut v = (*view).clone();
            if (5..20).contains(&v.tick) {
                v.a1_specials.statuses = self
                    .weapons
                    .map(|weapon| StatusView { unit: EntityId(1), kind: StatusKind::Held { weapon, source: EntityId(7) }, until: None })
                    .to_vec();
            }
            Arc::new(v)
        }
    }

    impl WorldSource for Held {
        sta_sim::stateless_source!();
        fn step(&mut self, c: &[sta_sim::command::Command]) -> TickOutput {
            let mut o = self.inner.step(c);
            o.view = self.patch(o.view);
            o
        }
        fn view(&self) -> Arc<WorldView> {
            self.patch(self.inner.view())
        }
    }

    /// The model hangs on the target while the effect is listed and is gone with it; no key, no model.
    #[test]
    fn a_drained_or_disrupted_unit_carries_the_ordnances_model_while_it_lasts() {
        let mut cloud = WeaponDef::new("w_cloud", "micro", WeaponKind::Projectile);
        cloud.look.held_model = Some("fx_cloud".into());
        let bare = WeaponDef::new("w_bare", "micro", WeaponKind::Projectile);
        let db = ContentDb::builder().weapon(cloud).weapon(bare).unit(UnitDef::new("t_ship", "cruiser")).build().unwrap();
        let text = "{ units: [{ id: 1, def: \"t_ship\", owner: 0, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }], events: [] }";
        let inner = ScriptedSource::from_json5(text, &db).unwrap();
        let source = Held { inner, weapons: [db.key("w_cloud").unwrap(), db.key("w_bare").unwrap()] };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ as f64)))
            .add_plugins(SimLinkPlugin)
            .insert_resource(ContentRes(Arc::new(db)))
            .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)))
            .add_plugins(HeldModelPlugin);
        configure_sets(&mut app);
        let root = app.world_mut().spawn((Transform::from_xyz(3.0, 0.0, 0.0), Visibility::Inherited)).id();
        app.insert_resource(SimEntities([(EntityId(1), root)].into()));
        let mut frames = 0;
        for _ in 0..40 {
            app.update();
            let listed = !app.world().resource::<SimLink>().curr().a1_specials.statuses.is_empty();
            let drawn: Vec<_> = app.world_mut().query::<(&HeldModel, &OrdnanceModel, &ChildOf)>().iter(app.world())
                .map(|(h, m, parent)| (h.target, m.name.clone(), parent.parent())).collect();
            if listed {
                assert_eq!(drawn, [(EntityId(1), "fx_cloud".to_owned(), root)]);
                frames += 1;
            } else {
                assert!(drawn.is_empty(), "{drawn:?}");
            }
        }
        assert!(frames > 5, "listed for {frames} frames");
    }
}
