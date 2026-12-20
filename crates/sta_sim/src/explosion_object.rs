//! The object a Fleet Operations rumble explosion builds (`createObject`, #1989).
//!
//! On its first frame the hooks' rumble explosion builds the ODF its `createObject` names at the
//! explosion (read from the hooks, static; every Fleet Operations build alike). STA64 builds it
//! in the tick the explosion starts: a unit's death (its `fireball`), a self-destruct or a
//! latinum freighter's load (its `selfDestruct` explosion), and a mine array's blast on its
//! target. The content table ([`ContentDb::explosion_object`]) is empty outside the Fleet
//! Operations profiles, so nothing here acts there.

use sta_content::ContentDb;
use sta_core::{EntityId, Vec3};

use crate::Sim;

impl Sim {
    /// Build the object of the explosion unit `id` goes with: its self-destruct explosion when
    /// `self_destruct`, else its `fireball`.
    pub(crate) fn build_explosion_object(&mut self, id: EntityId, self_destruct: bool) {
        let Some(db) = self.content.clone() else { return };
        let Some(unit) = self.units.get(id) else { return };
        let Some(def) = db.unit(unit.def) else { return };
        let explosion = if self_destruct { def.stats.self_destruct.as_deref() } else { def.fx.explosion.as_deref() };
        let (at, heading) = (unit.pos, unit.heading);
        self.build_object_of(&db, explosion, at, heading);
    }

    /// Build the object of a mine array's explosion (its `selfDestruct`) on its target at `at`.
    pub(crate) fn build_mine_explosion_object(&mut self, mine: EntityId, at: Vec3) {
        let Some(db) = self.content.clone() else { return };
        let Some(unit) = self.units.get(mine) else { return };
        let Some(def) = db.unit(unit.def) else { return };
        let heading = unit.heading;
        self.build_object_of(&db, def.stats.self_destruct.as_deref(), at, heading);
    }

    fn build_object_of(&mut self, db: &ContentDb, explosion: Option<&str>, at: Vec3, heading: (sta_core::Fixed, sta_core::Fixed)) {
        let Some(object) = explosion.and_then(|name| db.explosion_object(name)) else { return };
        self.spawn_def(object, EXPLOSION_OBJECT_OWNER, at, heading);
    }
}

/// The owner of an object a rumble explosion builds: the hooks build it on team 0, the no-player
/// team (read from the hooks, static), which STA64 maps to its neutral owner as it does for maps
/// and missions.
pub(crate) const EXPLOSION_OBJECT_OWNER: sta_core::PlayerId = crate::world::NEUTRAL;
