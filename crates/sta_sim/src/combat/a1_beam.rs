//! Armada I phasers carry a target location and two model-space attachments.

use serde::{Deserialize, Serialize};
use sta_content::UnitDef;
use sta_core::{Fixed, Vec3};

use crate::world::{Entity, Fnv};
use crate::view::BeamAttachment;

use super::casualty::A1Location;
use super::ordnance_motion::{difference, length};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct BeamAim {
    pub(super) attachment: BeamAttachment,
    pub(super) location: Option<A1Location>,
}

impl BeamAim {
    pub(super) fn new(
        attacker: &Entity, def: &UnitDef, mount: usize,
        victim: &Entity, victim_def: Option<&UnitDef>, location: Option<A1Location>,
    ) -> Option<Self> {
        let origins = &def.a1_beam_hardpoints.origins;
        let source = origins.binary_search_by_key(&mount, |&(index, _)| index)
            .map_or(Vec3::ZERO, |index| origins[index].1);
        let start = attached(attacker, source);
        let target = victim_def.zip(location).and_then(|(def, loc)| {
            // Hull and critical hits aim at the model root: Armada I reads
            // `hullTargetHardpoints` and `criticalTargetHardpoints` but never resolves them
            // (executable, static), so those keys are ignored on purpose.
            let group = match loc {
                A1Location::System(n) => def.a1_beam_hardpoints.systems.get(n)?,
                A1Location::Hull | A1Location::Critical => return None,
            };
            // Craft chooses the nearest node in the rolled group from the muzzle,
            // with the first authored node winning ties (Armada I executable, static).
            group.iter().copied().min_by_key(|&point| length(difference(attached(victim, point), start)))
        }).unwrap_or(Vec3::ZERO);
        (location.is_some() || source != Vec3::ZERO || target != Vec3::ZERO)
            .then_some(Self { attachment: BeamAttachment { mount: mount as u8, muzzle: source, target }, location })
    }

    pub(super) fn endpoints(self, attacker: &Entity, victim: &Entity) -> (Vec3, Vec3) {
        (attached(attacker, self.attachment.muzzle), attached(victim, self.attachment.target))
    }

    pub(super) fn valid(self) -> bool {
        !matches!(self.location, Some(A1Location::System(n)) if n >= 5)
    }

    pub(super) fn hash_into(self, hash: &mut Fnv) {
        let location = match self.location {
            None => 0,
            Some(A1Location::Hull) => 1,
            Some(A1Location::Critical) => 2,
            Some(A1Location::System(n)) => 3 + n as u64,
        };
        hash.u64(location);
        hash.u64(u64::from(self.attachment.mount));
        for offset in [self.attachment.muzzle, self.attachment.target] {
            hash.fixed(offset.x);
            hash.fixed(offset.y);
            hash.fixed(offset.z);
        }
    }
}

fn attached(unit: &Entity, local: Vec3) -> Vec3 {
    let offset = crate::kinematics::a1::flight::model_offset(unit, local);
    let add = |a: Fixed, b: Fixed| Fixed::from_bits(a.to_bits().saturating_add(b.to_bits()));
    Vec3 { x: add(unit.pos.x, offset.x), y: add(unit.pos.y, offset.y), z: add(unit.pos.z, offset.z) }
}
