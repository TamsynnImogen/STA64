//! The moving-field judge as the client's path debug overlay shows it ([`crate::path_debug`]).
//!
//! Recomputed on demand from the state now, with the same [`judge`] steering calls; nothing here
//! is stored or read back by the sim.

use sta_core::{EntityId, Fixed, Vec3};

use super::{Craft, HORIZON, MovingField, Way, dot, judged, tangent, unit};
use crate::Sim;
use crate::path_debug::{FieldNote, MovingDecision, MovingNote};

impl Sim {
    /// How the moving-field judge sees each of `ids` that has a target now; empty on a map
    /// without moving fields. `caps` are the speed caps the tick would apply (nebulae, freighters),
    /// ascending id; attack approach caps are left out.
    pub(crate) fn moving_notes(&self, ids: &[EntityId], caps: &[(EntityId, (Fixed, Fixed))]) -> Vec<(EntityId, MovingNote)> {
        let margin = Fixed::from_int(super::super::MARGIN);
        let Some(plan) = self.moving_plan(caps, &[], margin) else { return Vec::new() };
        let model = self.content.as_deref().map_or(crate::kinematics::Model::Native, crate::kinematics::Model::for_content);
        let mut out = Vec::new();
        for &id in ids {
            let Some(index) = self.units.iter().position(|u| u.id == id) else { continue };
            let Some(u) = self.units.get(id).filter(|u| u.mobile()) else { continue };
            let Some(target) = u.target else { continue };
            let turn = || crate::kinematics::cruise_turn_rate(self.content.as_deref(), u, model);
            let craft = Craft { pos: u.pos, target, speed: plan.speeds[index], moving: u.speed, body: self.body_radius(u.def), heading: u.heading, turn_rate: &turn };
            let j = plan.judge_member(id, &craft, margin);
            let (decision, pass) = match j.way {
                Way::Clear => (MovingDecision::Clear, None),
                Way::Pass(aim) => (MovingDecision::Pass, Some(aim)),
                Way::Wait => (MovingDecision::Wait, j.pass),
            };
            let side = if j.side < Fixed::ZERO { -1 } else { 1 };
            let fields = field_notes(&craft, margin, &plan.fields);
            out.push((id, MovingNote { decision, side, pass, may_wait: j.may_wait, fields }));
        }
        out
    }
}

/// Every field the judge weighs for `craft` (in the way and near enough to matter): where it is,
/// where it will be when the craft gets there (when the straight course meets it, as the judge
/// counts the meeting, else at the closest approach), and the tangent points of its ring on
/// either side.
pub(crate) fn field_notes(craft: &Craft, margin: Fixed, fields: &[MovingField]) -> Vec<FieldNote> {
    let (p, t, s) = (craft.pos, craft.target, craft.speed);
    let Some((len, dir)) = unit((t.x - p.x, t.z - p.z)) else { return Vec::new() };
    if s <= Fixed::ZERO {
        return Vec::new();
    }
    let horizon = (len / s).min(Fixed::from_int(HORIZON));
    judged(craft, margin, fields)
        .into_iter()
        .map(|(i, met)| {
            let f = &fields[i];
            let ring = f.radius + craft.body + margin;
            let at = met.unwrap_or_else(|| closest_time(p, dir, s, horizon, f));
            let ghost = Vec3 { x: f.centre.x + f.velocity.0 * at, z: f.centre.z + f.velocity.1 * at, ..f.centre };
            let tangents = [Fixed::ONE, -Fixed::ONE]
                .into_iter()
                .filter_map(|sign| tangent(p, f.centre, ring, sign))
                .map(|(e, l)| Vec3 { x: p.x + e.0 * l, y: p.y, z: p.z + e.1 * l })
                .collect();
            FieldNote { centre: f.centre, radius: f.radius, ring, velocity: f.velocity, met, at, ghost, tangents }
        })
        .collect()
}

/// When the craft flying straight at `s` along `dir` comes closest to the field (seen from it),
/// within `0..=horizon` seconds.
pub(crate) fn closest_time(p: Vec3, dir: (Fixed, Fixed), s: Fixed, horizon: Fixed, f: &MovingField) -> Fixed {
    let q = (p.x - f.centre.x, p.z - f.centre.z);
    let d = (dir.0 * s - f.velocity.0, dir.1 * s - f.velocity.1);
    let dd = dot(d, d);
    if dd < Fixed::from_f64(1e-6) {
        return Fixed::ZERO;
    }
    (-dot(q, d) / dd).max(Fixed::ZERO).min(horizon)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: i32, z: i32) -> Vec3 {
        Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
    }

    #[test]
    fn closest_time_meets_a_field_crossing_the_course() {
        // A craft at the origin flying +Z at 100; a field 1000 ahead and 300 to the left moving +X
        // at 100: seen from it the craft flies (-100, 100) from (300, -1000), nearest after 6.5 seconds.
        let f = MovingField { centre: v(-300, 1000), radius: Fixed::from_int(50), velocity: (Fixed::from_int(100), Fixed::ZERO) };
        let t = closest_time(v(0, 0), (Fixed::ZERO, Fixed::ONE), Fixed::from_int(100), Fixed::from_int(20), &f);
        assert!((t.to_f32() - 6.5).abs() < 0.01, "{t:?}");
        // A field behind the craft and moving away: the nearest time is now.
        let g = MovingField { centre: v(0, -500), radius: Fixed::from_int(50), velocity: (Fixed::ZERO, -Fixed::from_int(10)) };
        assert_eq!(closest_time(v(0, 0), (Fixed::ZERO, Fixed::ONE), Fixed::from_int(100), Fixed::from_int(20), &g), Fixed::ZERO);
    }

    #[test]
    fn field_notes_put_the_ghost_where_the_field_is_met_and_tangents_on_both_sides() {
        let turn = || Fixed::ZERO;
        let craft = Craft { pos: v(0, 0), target: v(0, 3000), speed: Fixed::from_int(100), moving: Fixed::from_int(100), body: Fixed::from_int(50), heading: (Fixed::ZERO, Fixed::ONE), turn_rate: &turn };
        // Comes from the left at 100 a second, on a line to meet the craft about 1000 ahead.
        let f = MovingField { centre: v(-1000, 1000), radius: Fixed::from_int(200), velocity: (Fixed::from_int(100), Fixed::ZERO) };
        let notes = field_notes(&craft, Fixed::from_int(12), &[f]);
        assert_eq!(notes.len(), 1);
        let n = &notes[0];
        let met = n.met.expect("the straight course meets the field");
        assert_eq!(n.at, met);
        assert!(met > Fixed::from_int(5) && met < Fixed::from_int(10), "{met:?}");
        assert_eq!(n.ghost.z, f.centre.z);
        assert_eq!(n.ghost.x, f.centre.x + f.velocity.0 * met);
        assert_eq!(n.tangents.len(), 2);
        assert_eq!(n.ring, Fixed::from_int(262));
        // Each tangent point lies on the ring round the field's centre now.
        for tp in &n.tangents {
            let (dx, dz) = (tp.x - f.centre.x, tp.z - f.centre.z);
            let d = (dx * dx + dz * dz).sqrt();
            assert!((d - Fixed::from_int(262)).abs() < Fixed::from_f64(0.5), "{d:?}");
        }
    }

    #[test]
    fn field_notes_list_the_fields_the_judge_weighs_not_every_field_near() {
        // Field A crosses the course; field B is near enough by distance but off to the side and
        // moving away: the judge does not weigh it (it is not in the way), so the overlay must not
        // list it either.
        let turn = || Fixed::ZERO;
        let (moving, speed) = (Fixed::from_int(100), Fixed::from_int(100));
        let craft = Craft { pos: v(0, 0), target: v(0, 3000), speed, moving, body: Fixed::from_int(50), heading: (Fixed::ZERO, Fixed::ONE), turn_rate: &turn };
        let a = MovingField { centre: v(-1000, 1000), radius: Fixed::from_int(200), velocity: (Fixed::from_int(100), Fixed::ZERO) };
        let b = MovingField { centre: v(2500, 2000), radius: Fixed::from_int(200), velocity: (Fixed::from_int(100), Fixed::ZERO) };
        let margin = Fixed::from_int(12);
        let notes = field_notes(&craft, margin, &[a, b]);
        assert_eq!(notes.iter().map(|n| n.centre).collect::<Vec<_>>(), vec![a.centre], "only the field in the way");
        // B makes no difference to the judgement.
        assert_eq!(super::super::judge(&craft, margin, &[a, b], None), super::super::judge(&craft, margin, &[a], None));
    }

    #[test]
    fn field_notes_count_a_meeting_while_speeding_up_as_the_judge_does() {
        // A craft at rest that may fly at 400: at that speed straight away it would clear the fast
        // field coming from the left, but speeding up takes it a second, and the field comes over
        // where it starts meanwhile. The judge counts that meeting (it does not go straight on),
        // and so must the overlay.
        let turn = || Fixed::ZERO;
        let (moving, speed) = (Fixed::ZERO, Fixed::from_int(400));
        let craft = Craft { pos: v(0, 0), target: v(0, 3000), speed, moving, body: Fixed::from_int(50), heading: (Fixed::ZERO, Fixed::ONE), turn_rate: &turn };
        let f = MovingField { centre: v(-400, 0), radius: Fixed::from_int(100), velocity: (Fixed::from_int(300), Fixed::ZERO) };
        let margin = Fixed::from_int(12);
        let reach = f.radius + craft.body + margin / Fixed::from_int(2);
        assert_eq!(super::super::meets(craft.pos, (Fixed::ZERO, Fixed::ONE), speed, Fixed::from_int(7), &f, reach), None, "at full speed at once it would not meet");
        assert_ne!(super::super::judge(&craft, margin, &[f], None).way, Way::Clear);
        let notes = field_notes(&craft, margin, &[f]);
        assert_eq!(notes.len(), 1);
        assert!(notes[0].met.is_some(), "the overlay missed the meeting the judge counts");
    }
}

