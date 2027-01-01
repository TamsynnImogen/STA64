//! The colonizer pods of a colony ship in flight (Armada II family), every look.
//!
//! - **What.** The pod's `shotGeometry` model, as the other ordnance models ([`super::a1::OrdnanceModel`]).
//! - **Where.** The sim flies it (`appearance.colony_pods`): straight from the ship to the planet's centre, its nose
//!   along that course. Between two simulation steps it is drawn on the way from the last place to the present one.
//! - **Size.** 1 until it is within `orbitRange` of the surface, then the fraction that also slows it down (read from
//!   the executable, static).
//! - **When.** While the sim lists it; a pod the local player cannot see is drawn only for the player who launched it
//!   (STA64's rule, as for the other special-weapon drawings).

use bevy::prelude::*;
use sta_sim::appearance::ColonyPodRow;
use sta_sim::{ContentKey, EntityId, TICK_HZ};

use super::a1::{OrdnanceModel, facing};
use super::scaled_ordnance::model_name;
use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::fog::FogState;
use crate::render::units::to_bevy;
use crate::shared::local_player::LocalPlayer;
use crate::sim_link::{ContentRes, SimLink};

/// One drawn pod: its ship, its weapon and its number among that ship's pods, oldest first. When the oldest lands the
/// others move up; they are all alike.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ColonyPod {
    pub ship: EntityId,
    pub weapon: ContentKey,
    pub nth: usize,
}

/// Where a pod is drawn, `alpha` of the way through the present simulation step.
pub fn placed(row: &ColonyPodRow, alpha: f32) -> Transform {
    let at = to_bevy(row.at.to_f32());
    let course = (to_bevy(row.toward.to_f32()) - at).normalize_or_zero();
    let step = row.speed.to_f32() * row.scale.to_f32() / TICK_HZ as f32;
    Transform {
        translation: at - course * step * (1.0 - alpha),
        rotation: facing(Vec3::ZERO, course, Quat::IDENTITY),
        scale: Vec3::splat(row.scale.to_f32()),
    }
}

fn sync(
    mut commands: Commands,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    clock: Option<Res<AnimClock>>,
    local: Option<Res<LocalPlayer>>,
    fog: Option<Res<FogState>>,
    mut live: Query<(Entity, &ColonyPod, &mut Transform)>,
) {
    let alpha = clock.as_deref().map_or(1.0, AnimClock::alpha);
    let me = local.as_ref().and_then(|l| l.0);
    let mut rows = std::collections::BTreeMap::new();
    for row in &link.curr().appearance.colony_pods {
        let seen = me.is_none_or(|p| {
            p == row.owner || fog.as_ref().is_none_or(|f| f.grid.visible_at(row.at.x.to_f32(), row.at.z.to_f32()))
        });
        if seen {
            let nth = rows.range(first(row)..).take_while(|(pod, _): &(&ColonyPod, _)| pod.ship == row.ship && pod.weapon == row.weapon).count();
            rows.insert(ColonyPod { nth, ..first(row) }, row);
        }
    }
    for (entity, pod, mut transform) in &mut live {
        match rows.remove(pod) {
            Some(row) => *transform = placed(row, alpha),
            None => commands.entity(entity).try_despawn(),
        }
    }
    for (pod, row) in rows {
        let Some(name) = content.0.weapon(row.weapon).and_then(model_name) else { continue };
        commands.spawn((
            Name::new("colonizer pod"),
            crate::shared::match_markers::MatchEntity,
            pod,
            OrdnanceModel { name, field: None },
            placed(row, alpha),
            Visibility::Inherited,
        ));
    }
}

fn first(row: &ColonyPodRow) -> ColonyPod {
    ColonyPod { ship: row.ship, weapon: row.weapon, nth: 0 }
}

pub struct ColonyPodPlugin;

impl Plugin for ColonyPodPlugin {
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
    use sta_sim::{Fixed, PlayerId, TickOutput, WorldSource, WorldView};
    use std::sync::Arc;
    use std::time::Duration;

    fn row(weapon: ContentKey, x: i32, scale: Fixed) -> ColonyPodRow {
        let at = |x| sta_sim::Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO };
        ColonyPodRow { ship: EntityId(1), weapon, owner: PlayerId(0), at: at(x), toward: at(1000), speed: Fixed::from_int(60), scale }
    }

    #[test]
    fn a_pod_is_drawn_on_its_course_and_shrinks_near_the_planet() {
        let key = ContentKey::NONE;
        let far = placed(&row(key, 100, Fixed::ONE), 0.5);
        // 60 a second is 2 a step: half a step back from where it is now.
        assert!((far.translation - Vec3::new(99.0, 0.0, 0.0)).length() < 1e-3, "{far:?}");
        assert!((far.rotation * Vec3::NEG_Z - Vec3::X).length() < 1e-3, "nose along the course: {far:?}");
        let near = placed(&row(key, 100, Fixed::ONE / Fixed::from_int(2)), 0.0);
        assert!((near.translation.x - 99.0).abs() < 1e-3 && (near.scale.x - 0.5).abs() < 1e-3, "{near:?}");
    }

    /// Two pods on ticks 2 to 9, then one until tick 19.
    struct Pods(ScriptedSource, ContentKey);

    impl Pods {
        fn patch(&self, view: Arc<WorldView>) -> Arc<WorldView> {
            let mut v = (*view).clone();
            let pods: &[i32] = match v.tick {
                2..10 => &[300, 200],
                10..20 => &[400],
                _ => &[],
            };
            v.appearance.colony_pods = pods.iter().map(|&x| row(self.1, x, Fixed::ONE)).collect();
            Arc::new(v)
        }
    }

    impl WorldSource for Pods {
        sta_sim::stateless_source!();
        fn step(&mut self, c: &[sta_sim::command::Command]) -> TickOutput {
            let mut out = self.0.step(c);
            out.view = self.patch(out.view);
            out
        }
        fn view(&self) -> Arc<WorldView> {
            self.patch(self.0.view())
        }
    }

    #[test]
    fn every_pod_in_the_view_is_drawn_as_its_model_until_it_is_gone() {
        let mut pod = WeaponDef::new("t_pod", "colonizerpod", WeaponKind::Projectile);
        pod.look.geometry = Some("TPod.sod".into());
        let db = ContentDb::builder().weapon(pod).unit(UnitDef::new("t_ship", "cruiser")).build().unwrap();
        let text = "{ units: [{ id: 1, def: \"t_ship\", owner: 0, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }], events: [] }";
        let source = Pods(ScriptedSource::from_json5(text, &db).unwrap(), db.key("t_pod").unwrap());
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(0.5 / TICK_HZ as f64)))
            .add_plugins(SimLinkPlugin)
            .insert_resource(ContentRes(Arc::new(db)))
            .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)))
            .add_plugins(ColonyPodPlugin);
        configure_sets(&mut app);
        let mut counts = Vec::new();
        for _ in 0..60 {
            app.update();
            let drawn: Vec<String> = app.world_mut().query_filtered::<&OrdnanceModel, With<ColonyPod>>().iter(app.world()).map(|m| m.name.clone()).collect();
            assert!(drawn.iter().all(|name| name == "tpod"), "{drawn:?}");
            counts.push(drawn.len());
        }
        counts.dedup();
        assert_eq!(counts, [0, 2, 1, 0]);
    }
}
