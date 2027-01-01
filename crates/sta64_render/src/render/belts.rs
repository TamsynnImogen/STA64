//! Armada I asteroid fields that move along a belt path (#1482): the drawn field (its rocks are its
//! children) follows the sim's centre (`WorldView::field_centres`), blended between the last two ticks,
//! and its fog region moves with it, so it is shown and hidden by where it is now.

use bevy::prelude::*;

use crate::render::fog_objects::FogRegions;

/// A drawn asteroid field the map binds to a belt: its index into `MapDef::regions`.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BeltField(pub u32);

/// Each belt field to its centre between the previous and the current view.
pub fn follow_belts(
    link: Option<Res<crate::sim_link::SimLink>>,
    clock: Option<Res<crate::clock::AnimClock>>,
    mut fields: Query<(&BeltField, &mut Transform)>,
    mut regions: Option<ResMut<FogRegions>>,
) {
    let Some(link) = link else { return };
    let (prev, curr) = (&link.prev().field_centres, &link.curr().field_centres);
    if curr.is_empty() {
        return;
    }
    if let Some(regions) = regions.as_mut() {
        for &(region, c) in curr {
            let centre = Vec2::new(c.x.to_f32(), c.z.to_f32());
            // Written only on a move, so the sights are not recomputed for nothing.
            if regions.0.get(region as usize).is_some_and(|r| r.centre != centre) {
                regions.0[region as usize].centre = centre;
            }
        }
    }
    let alpha = clock.as_deref().map_or(1.0, |c| c.alpha());
    let at = |rows: &[(u32, sta_core::Vec3)], region: u32| {
        rows.binary_search_by_key(&region, |r| r.0).ok().map(|i| {
            let c = rows[i].1;
            Vec3::new(c.x.to_f32(), c.y.to_f32(), -c.z.to_f32())
        })
    };
    for (field, mut tf) in &mut fields {
        let Some(now) = at(curr, field.0) else { continue };
        // A jump back to the path's start is not blended across the map.
        tf.translation = match at(prev, field.0) {
            Some(before) if before.distance(now) < JUMP => before.lerp(now, alpha),
            _ => now,
        };
    }
}

/// A step between two ticks longer than this (world units) is the belt's jump back to its start.
const JUMP: f32 = 500.0;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    struct Frozen(Arc<sta_sim::WorldView>);

    impl sta_sim::WorldSource for Frozen {
        sta_sim::stateless_source!();
        fn step(&mut self, _: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
            sta_sim::TickOutput { view: self.0.clone(), events: vec![] }
        }

        fn view(&self) -> Arc<sta_sim::WorldView> {
            self.0.clone()
        }
    }

    /// #1482: a field bound to a belt is drawn where the sim has moved it, and its fog region goes with it;
    /// another field stays.
    #[test]
    fn a_belt_field_follows_the_view() {
        use sta_core::{Fixed, Vec3 as V};
        let c = V { x: Fixed::from_int(400), y: Fixed::from_int(10), z: Fixed::from_int(300) };
        let view = Arc::new(sta_sim::WorldView { field_centres: vec![(3, c)], ..Default::default() });
        let link = crate::sim_link::SimLink::new(Box::new(Frozen(view)), Box::new(sta_sim::command::LocalRouter::new()), sta_sim::PlayerId(0));
        let mut map = sta_content::MapDef::empty();
        let at_origin = sta_content::RegionShape::Sphere { centre: V::ZERO, radius: Fixed::from_int(100) };
        map.regions = vec![sta_content::Region { kind: sta_content::RegionKind::AsteroidField, odf: "fx".into(), shape: at_origin }; 5];
        let mut app = App::new();
        app.insert_resource(FogRegions::of_map(&map));
        app.add_plugins(MinimalPlugins).insert_resource(link).add_systems(Update, follow_belts);
        let moving = app.world_mut().spawn((Transform::from_xyz(1.0, 2.0, 3.0), BeltField(3))).id();
        let other = app.world_mut().spawn((Transform::from_xyz(1.0, 2.0, 3.0), BeltField(4))).id();
        app.update();
        assert_eq!(app.world().get::<Transform>(moving).unwrap().translation, Vec3::new(400.0, 10.0, -300.0));
        assert_eq!(app.world().get::<Transform>(other).unwrap().translation, Vec3::new(1.0, 2.0, 3.0));
        let regions = &app.world().resource::<FogRegions>().0;
        assert_eq!((regions[3].centre, regions[4].centre), (Vec2::new(400.0, 300.0), Vec2::ZERO));
    }
}
