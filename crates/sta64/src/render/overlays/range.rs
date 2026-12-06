//! Issue 1624: the area of effect of a sensor station, a flat translucent disc on the map plane.
//!
//! Rules (grades: "reported" is a player's playtest report of the original, not measured):
//! - Which units: the local player's own finished units whose class is `sensor`, while selected. The
//!   original draws such a circle [reported]; when it shows (selected, hovered, always, while placing)
//!   was not reported, so selected only: INTERIM.
//! - Radius: the unit's `sensor` value from the content ([`sta_content::UnitDef::sensor`]) [read from
//!   data]; whether the original draws that value or another per-station one is not established.
//! - Look: a flat disc at the unit's height, unlit, blue, low opacity: INTERIM, colour and opacity not
//!   measured.

use std::collections::BTreeMap;

use bevy::prelude::*;
use sta_content::{ContentDb, UnitDef};
use sta_sim::view::UnitFlags;
use sta_sim::{EntityId, PlayerId, WorldView};

use crate::sim_link::{ContentRes, Selection, SimLink};

/// Class whose stations show their range.
const SENSOR_CLASS: &str = "sensor";

/// Colour of the disc: INTERIM, not measured.
const DISC_COLOUR: Color = Color::srgba(0.3, 0.6, 1.0, 0.12);

/// One disc, by the unit it belongs to.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RangeDisc {
    pub unit: EntityId,
}

/// The radius a unit of this definition shows: its sensor range when it is of the sensor class.
pub fn range_of(def: &UnitDef) -> Option<f32> {
    let r = def.sensor.to_f32();
    (def.class.0 == SENSOR_CLASS && r > 0.0).then_some(r)
}

/// The discs to draw: `(unit, centre, radius)` for each selected, finished, live unit of `player`
/// whose class is the sensor class and whose range is positive.
pub fn discs(view: &WorldView, content: &ContentDb, player: PlayerId, selection: &[EntityId]) -> BTreeMap<EntityId, (Vec3, f32)> {
    view.units
        .iter()
        .filter(|u| u.owner == player && selection.contains(&u.id))
        .filter(|u| u.hull[0] > sta_sim::Fixed::ZERO && !u.flags.contains(UnitFlags::DYING))
        .filter(|u| u.progress.is_none_or(|p| p >= sta_sim::Fixed::ONE))
        .filter_map(|u| {
            let r = range_of(content.unit(u.def)?)?;
            Some((u.id, (Vec3::new(u.pos.x.to_f32(), u.pos.y.to_f32(), u.pos.z.to_f32()), r)))
        })
        .collect()
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn sync_range_discs(
    mut commands: Commands,
    link: Res<SimLink>,
    content: Option<Res<ContentRes>>,
    selection: Res<Selection>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut handles: Local<Option<(Handle<Mesh>, Handle<StandardMaterial>)>>,
    mut existing: Query<(Entity, &RangeDisc, &mut Transform)>,
) {
    let want = content.map(|c| discs(link.curr(), &c.0, link.player(), &selection.0)).unwrap_or_default();
    let mut have = std::collections::BTreeSet::new();
    for (e, d, mut tf) in &mut existing {
        let Some(&(centre, r)) = want.get(&d.unit).filter(|_| have.insert(d.unit)) else {
            commands.entity(e).try_despawn();
            continue;
        };
        let next = disc_transform(centre, r);
        if *tf != next {
            *tf = next;
        }
    }
    if want.keys().all(|id| have.contains(id)) {
        return;
    }
    let (mesh, material) = handles
        .get_or_insert_with(|| {
            let material = StandardMaterial { base_color: DISC_COLOUR, unlit: true, cull_mode: None, alpha_mode: AlphaMode::Blend, ..default() };
            (meshes.add(Circle::new(1.0)), mats.add(material))
        })
        .clone();
    for (id, (centre, r)) in want {
        if have.contains(&id) {
            continue;
        }
        commands.spawn((Name::new("sensor range"), RangeDisc { unit: id }, Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), disc_transform(centre, r)));
    }
}

/// A unit-radius disc (facing +Z) lying flat, scaled to `radius`.
fn disc_transform(centre: Vec3, radius: f32) -> Transform {
    Transform { translation: centre, rotation: Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), scale: Vec3::new(radius, radius, 1.0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_sim::{Fixed, UnitView};

    fn def_of_class(class: &str) -> UnitDef {
        let db = sta_content::fake::db();
        let mut d = db.units().find(|d| d.sensor > Fixed::ZERO).expect("fake content has a sensor").clone();
        d.class.0 = class.to_owned();
        d
    }

    #[test]
    fn only_the_sensor_class_with_a_range_shows_one() {
        let d = def_of_class("sensor");
        assert_eq!(range_of(&d), Some(d.sensor.to_f32()));
        assert_eq!(range_of(&def_of_class("starbase")), None);
        let mut none = def_of_class("sensor");
        none.sensor = Fixed::ZERO;
        assert_eq!(range_of(&none), None);
    }

    #[test]
    fn no_unit_of_the_fake_content_shows_a_disc_unselected_or_foreign() {
        let db = sta_content::fake::db();
        let key = db.key("fx_station").unwrap();
        let u = UnitView {
            id: EntityId(1),
            def: key,
            owner: PlayerId(1),
            pos: sta_sim::Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::ZERO },
            heading: (Fixed::ZERO, Fixed::ONE),
            speed: Fixed::ZERO,
            hull: [Fixed::ONE, Fixed::ONE],
            shields: [[Fixed::ZERO; 2]; 4],
            flags: UnitFlags::SELECTABLE,
            progress: None,
            crew: None,
            energy: None,
            autonomy: None,
        };
        let view = WorldView { units: vec![u], ..Default::default() };
        assert!(discs(&view, &db, PlayerId(1), &[EntityId(1)]).is_empty(), "not the sensor class");
        assert!(discs(&view, &db, PlayerId(1), &[]).is_empty());
    }

    #[test]
    fn disc_lies_flat_at_the_radius() {
        let tf = disc_transform(Vec3::new(1.0, 2.0, 3.0), 50.0);
        assert!((tf.rotation * Vec3::Z - Vec3::Y).length() < 1e-4);
        assert_eq!(tf.scale.x, 50.0);
        assert_eq!(tf.translation, Vec3::new(1.0, 2.0, 3.0));
    }
}
