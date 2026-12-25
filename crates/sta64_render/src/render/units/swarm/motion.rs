//! Local-space motion for a single visual definition. No queries or simulation state.
use super::Vec3;

// Squared-length threshold used by A2FOSwarmSystem for motion and normals.
const EPSILON_SQ: f32 = 1e-6;

fn unit(vector: Vec3) -> Option<Vec3> {
    (vector.length_squared() > EPSILON_SQ).then(|| vector.as_dvec3().normalize().as_vec3())
}

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    pub(super) centre: Vec3,
    pub(super) exclusion: f32,
    pub(super) outer: f32,
}

impl Bounds {
    pub(super) fn new(centre: Vec3, host: f32, member: f32, gap: Option<f32>, radius: f32) -> Self {
        let exclusion = gap.filter(|_| host > 0.0).map_or(0.0, |gap| host + member + gap);
        let centre = if exclusion > 0.0 { centre } else { Vec3::ZERO };
        Self { centre, exclusion, outer: exclusion + radius }
    }

    /// Project an authored point or a displaced member back out of the hull.
    pub(super) fn outside(self, point: Vec3, fallback: Vec3) -> Vec3 {
        if self.exclusion == 0.0 {
            return point;
        }
        // Projection reads a stored relative vector and squared length.
        // Segment contact below compares before either of those stores.
        let delta = point - self.centre;
        if delta.as_dvec3().length_squared() as f32 >= self.exclusion * self.exclusion {
            return point;
        }
        let normal = unit(delta).or_else(|| unit(fallback)).unwrap_or(Vec3::Z);
        (self.centre.as_dvec3() + normal.as_dvec3() * f64::from(self.exclusion)).as_vec3()
    }

    /// When a step enters the hull, keep the part up to contact and only the
    /// tangential component of the remaining step. Testing the endpoint alone
    /// misses a fast member entering and leaving the hull on the same tick.
    fn slide(self, from: Vec3, to: Vec3) -> Option<Vec3> {
        if self.exclusion == 0.0 {
            return None;
        }
        // The Windows controller keeps extra precision through the contact
        // comparison. Subtracting in f32 first can round an interior endpoint
        // onto the surface and wrongly start the point's dwell timer.
        let start = from.as_dvec3() - self.centre.as_dvec3();
        let end = to.as_dvec3() - self.centre.as_dvec3();
        let radius_sq = f64::from(self.exclusion).powi(2);
        let endpoint = || (end.length_squared() < radius_sq)
            .then(|| self.outside(to, start.as_vec3()));
        let step = end - start;
        let length_sq = step.length_squared();
        if start.length_squared() < radius_sq || length_sq <= f64::from(EPSILON_SQ) {
            return endpoint();
        }
        let closest = -start.dot(step) / length_sq;
        if closest <= 0.0 {
            return endpoint();
        }
        let chord_sq = radius_sq - (start + step * closest).length_squared();
        if chord_sq < 0.0 {
            return endpoint();
        }
        let entry = (closest - (chord_sq / length_sq).sqrt()).max(0.0);
        if entry > 1.0 {
            return endpoint();
        }
        // Contact and the step fraction are stored on the controller at
        // single precision. Use that same contact when continuing the slide.
        let normal = unit((start + step * entry).as_vec3())
            .or_else(|| unit(start.as_vec3())).unwrap_or(Vec3::Z);
        let contact = (from.as_dvec3() + step * entry).as_vec3();
        let step = step.as_vec3();
        let rest = step.as_dvec3() * (1.0 - f64::from(entry as f32));
        let slid = contact.as_dvec3() + rest.reject_from_normalized(normal.as_dvec3());
        Some(self.outside(slid.as_vec3(), normal))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Motion {
    pub(super) position: Vec3,
    pub(super) direction: Vec3,
}

impl Motion {
    /// Arrival tolerance is in model units. Speed is sampled once per leg.
    pub(super) fn fly(&mut self, target: Vec3, speed: f32, turn: f32, dt: f32, tolerance: f32, bounds: Bounds) -> bool {
        let start = self.position.as_dvec3();
        let delta = target.as_dvec3() - start;
        let travel = f64::from(speed) * f64::from(dt);
        let distance = delta.length();
        let arrived = distance <= travel + f64::from(tolerance);
        if distance > f64::from(tolerance) {
            let desired = delta / distance;
            self.direction = if arrived {
                desired.as_vec3()
            } else {
                let blend = (f64::from(turn) * f64::from(dt)).min(1.0);
                let heading = self.direction.as_dvec3().lerp(desired, blend).as_vec3();
                unit(heading).unwrap_or_else(|| desired.as_vec3())
            };
        }
        let next = if arrived { target } else { (start + self.direction.as_dvec3() * travel).as_vec3() };
        if let Some(slid) = bounds.slide(self.position, next) {
            self.position = slid;
            if let Some(normal) = unit(slid - bounds.centre) {
                // The end of a slide can already be heading away from the
                // hull. Only remove the part that points into the surface.
                let facing = self.direction.as_dvec3();
                let inward = facing.dot(normal.as_dvec3()).min(0.0);
                let tangent = facing - normal.as_dvec3() * inward;
                self.direction = unit(tangent.as_vec3()).unwrap_or_else(|| {
                    // On a head-on impact, cross the least aligned axis with
                    // the normal. Ties start with Y, then X, then Z.
                    let axis = [Vec3::Y, Vec3::X, Vec3::Z].into_iter()
                        .min_by(|a, b| a.dot(normal).abs().total_cmp(&b.dot(normal).abs()))
                        .expect("three candidate axes");
                    axis.cross(normal).normalize()
                });
            }
            return false;
        }
        self.position = next;
        arrived
    }

    pub(super) fn constrain(&mut self, bounds: Bounds, roaming: Option<Vec3>) {
        self.position = bounds.outside(self.position, self.direction);
        if let Some(target) = roaming {
            let offset = self.position - bounds.centre;
            if offset.length_squared() > bounds.outer * bounds.outer {
                self.position = bounds.centre + offset.normalize_or_zero() * bounds.outer;
                self.direction = (target - self.position).try_normalize().unwrap_or(self.direction);
            }
        }
    }

    /// A correction never consumes the route's random sequence. Identical
    /// positions (common at launch) need a stable axis of their own.
    pub(super) fn separate(&mut self, other: &mut Self, spacing: f32, axis: impl FnOnce() -> Vec3) {
        let offset = self.position - other.position;
        if offset.length_squared() >= spacing * spacing {
            return;
        }
        let normal = offset.try_normalize().unwrap_or_else(axis);
        let correction = normal * ((spacing - offset.length()) * 0.5);
        self.position += correction;
        other.position -= correction;
        self.direction = (self.direction + normal * 0.35).normalize_or_zero();
        other.direction = (other.direction - normal * 0.35).normalize_or_zero();
    }
}

/// The extension's stage 8 controller reduces the guide's three passes for large groups.
pub(super) fn passes(count: usize) -> usize {
    match count {
        0..=1 => 0,
        2..=16 => 3,
        17..=64 => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_work_limit_changes_at_the_documented_source_boundaries() {
        assert_eq!([0, 1, 2, 16, 17, 64, 65, 256].map(passes), [0, 0, 3, 3, 2, 2, 1, 1]);
    }

    #[test]
    fn off_centre_hosts_limit_roaming_but_allow_points_outside_the_roaming_volume() {
        let centre = Vec3::new(20.0, 5.0, -12.0);
        let bounds = Bounds::new(centre, 5.0, 2.0, Some(1.0), 8.0);
        assert_eq!(bounds.outside(centre, Vec3::Y), centre + Vec3::Y * 8.0);
        let start = centre + Vec3::X * 24.0;
        let mut member = Motion { position: start, direction: Vec3::X };
        member.constrain(bounds, None);
        assert_eq!(member.position, start);
        member.constrain(bounds, Some(centre - Vec3::X * 8.0));
        assert_eq!(member.position, centre + Vec3::X * 16.0);
        assert_eq!(member.direction, -Vec3::X);
        member.position = centre + Vec3::X;
        member.constrain(bounds, None);
        assert_eq!(member.position, centre + Vec3::X * 8.0);
    }

    #[test]
    fn glancing_contact_keeps_the_rest_of_the_step_along_the_surface() {
        let centre = Vec3::new(7.0, 8.0, -4.0);
        let bounds = Bounds::new(centre, 5.0, 0.0, Some(0.0), 14.0);
        // A 3-4-5 triangle gives a known first contact at (4,3).
        let start = centre + Vec3::new(8.0, 3.0, 0.0);
        let end = centre + Vec3::new(-7.0, 3.0, 0.0);
        let contact = centre + Vec3::new(4.0, 3.0, 0.0);
        let after = bounds.slide(start, end).unwrap();
        assert!((after - contact).dot(contact - centre).abs() < 1e-4);
        assert!(((after - contact).length() - 6.6).abs() < 1e-4);
        assert!(bounds.slide(start, start + Vec3::X).is_none());
        assert!(bounds.slide(start, start).is_none());
    }

    #[test]
    fn a_member_already_leaving_the_hull_keeps_its_outward_heading() {
        let bounds = Bounds::new(Vec3::ZERO, 5.0, 0.0, Some(0.0), 24.0);
        let mut m = Motion { position: Vec3::new(8.0, 3.0, 0.0), direction: -Vec3::X };
        assert!(!m.fly(Vec3::new(-15.0, 3.0, 0.0), 100.0, 2.0, 0.2, 0.25, bounds));
        assert!(m.position.dot(m.direction) > 0.0);
        assert_eq!(m.direction, -Vec3::X);
    }

    #[test]
    fn head_on_contact_uses_a_stable_tangent() {
        let bounds = Bounds::new(Vec3::ZERO, 5.0, 0.0, Some(0.0), 40.0);
        for (axis, tangent) in [(Vec3::X, -Vec3::Z), (Vec3::Y, Vec3::Z), (Vec3::Z, Vec3::X)] {
            let mut m = Motion { position: axis * 10.0, direction: -axis };
            assert!(!m.fly(-m.position, 100.0, 2.0, 0.25, 0.25, bounds));
            assert_eq!(m.direction, tangent);
            assert_eq!(m.position, axis * 5.0);
        }
    }

    #[test]
    fn a_projected_point_can_complete_a_visit_at_the_surface() {
        let bounds = Bounds::new(Vec3::ZERO, 5.0, 0.0, Some(0.0), 40.0);
        let goal = bounds.outside(Vec3::X, Vec3::Z);
        let mut m = Motion { position: goal + Vec3::X * 1e-6, direction: -Vec3::X };
        assert!(m.fly(goal, 8.0, 2.0, 1.0 / 30.0, 0.25, bounds));
        // In single precision the relative coordinate here rounds to 5.
        let shifted = Bounds { centre: Vec3::X * 0.2, ..bounds };
        let inside = Vec3::X * 5.2;
        assert_eq!(inside - shifted.centre, goal);
        m.position = inside;
        assert!(!m.fly(inside, 8.0, 2.0, 1.0 / 30.0, 0.25, shifted));
        let no_host = Bounds::new(Vec3::Y, 0.0, 1.0, Some(2.0), 40.0);
        assert_eq!(no_host.exclusion, 0.0);
        assert_eq!(no_host.centre, Vec3::ZERO);
    }

    #[test]
    fn coincident_and_nearby_pairs_keep_their_midpoint_and_facing() {
        for delta in [Vec3::ZERO, Vec3::Z, Vec3::new(-1.0, 0.5, -1.5)] {
            let mut left = Motion { position: Vec3::X * 7.0, direction: Vec3::Z };
            let mut right = Motion { position: left.position + delta, ..left };
            let sum = left.position + right.position;
            left.separate(&mut right, 3.0, || Vec3::Y);
            assert!((left.position.distance(right.position) - 3.0).abs() < 1e-5);
            assert!((left.position + right.position).distance(sum) < 1e-5);
            assert!(left.direction.is_normalized() && right.direction.is_normalized());
        }
    }
}
