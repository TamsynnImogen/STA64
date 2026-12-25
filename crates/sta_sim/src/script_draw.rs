//! What mission scripts change in how units and seats are drawn (#2028 batch H1): a unit's draw scale
//! and a seat's team colour. Read from the Roots loader's source and the executable, static:
//!
//! - `entity.scale = v` switches the unit's scaling on and sets its scale vector. Only drawing reads it
//!   (the model, its selection marker, its shield-hit shell); collision, the selection radius, sensors
//!   and weapons do not. A unit whose class animates its own scale (a wormhole gate opening, a special's
//!   field growing) keeps its animation: the client draws that instead. A replacement is a new unit and
//!   starts unscaled.
//! - `player.color = c` writes the colour to the seat's team colour and to its minimap colour, which
//!   clients draw its hulls, marks and minimap blips in; `player.color` reads the team colour.
//!
//! Every peer must draw the same, so both are simulation state, set by script edits
//! ([`Edit::EntityScale`](crate::command::Edit::EntityScale),
//! [`Edit::SeatColour`](crate::command::Edit::SeatColour)), shown in the view
//! ([`AppearanceView::script_scales`](crate::appearance::AppearanceView::script_scales),
//! [`AppearanceView::seat_colours`](crate::appearance::AppearanceView::seat_colours)), saved and in the
//! digest once any is written. No rule of the simulation reads them.

use std::collections::BTreeMap;

use sta_core::{EntityId, Fixed, PlayerId};

use crate::view::UnitFlags;
use crate::world::{Entities, Fnv};
use crate::Sim;

/// The snapshot record of [`ScriptDraw`]: the scales by unit, the colours by seat, each ascending.
pub(crate) type ScriptDrawRows = (Vec<(EntityId, [Fixed; 3])>, Vec<(PlayerId, [Fixed; 3])>);

/// The draw scales and seat colours scripts wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ScriptDraw {
    scales: BTreeMap<EntityId, [Fixed; 3]>,
    seat_colours: BTreeMap<PlayerId, [Fixed; 3]>,
}

impl ScriptDraw {
    pub(crate) fn is_empty(&self) -> bool {
        self.scales.is_empty() && self.seat_colours.is_empty()
    }

    /// Scales of units that are dying or gone go with them (at the end of each update, so a snapshot
    /// holds none).
    pub(crate) fn retain_live(&mut self, units: &Entities) {
        if !self.scales.is_empty() {
            self.scales.retain(|id, _| units.get(*id).is_some_and(|u| !u.flags.contains(UnitFlags::DYING)));
        }
    }

    /// The scale of a unit that is removed goes with it.
    pub(crate) fn forget(&mut self, id: EntityId) {
        self.scales.remove(&id);
    }

    pub(crate) fn rows(&self) -> ScriptDrawRows {
        let ScriptDraw { scales, seat_colours } = self;
        (scales.iter().map(|(&id, &s)| (id, s)).collect(), seat_colours.iter().map(|(&p, &c)| (p, c)).collect())
    }

    /// The scales, ascending unit.
    pub(crate) fn scale_rows(&self) -> Vec<(EntityId, [Fixed; 3])> {
        self.scales.iter().map(|(&id, &s)| (id, s)).collect()
    }

    /// The seat colours, ascending seat.
    pub(crate) fn colour_rows(&self) -> Vec<(PlayerId, [Fixed; 3])> {
        self.seat_colours.iter().map(|(&p, &c)| (p, c)).collect()
    }

    /// Restore [`ScriptDraw::rows`]; `None` for rows out of order, a scale of a unit that is gone or
    /// dying, or a colour of a seat the match does not have.
    pub(crate) fn restore(rows: ScriptDrawRows, units: &Entities, seats: &[PlayerId]) -> Option<ScriptDraw> {
        let (scales, colours) = rows;
        let valid = scales.windows(2).all(|w| w[0].0 < w[1].0)
            && colours.windows(2).all(|w| w[0].0 < w[1].0)
            && scales.iter().all(|r| units.get(r.0).is_some_and(|u| !u.flags.contains(UnitFlags::DYING)))
            && colours.iter().all(|r| seats.contains(&r.0));
        valid.then(|| ScriptDraw { scales: scales.into_iter().collect(), seat_colours: colours.into_iter().collect() })
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() {
            return;
        }
        h.str("script-draw-v1");
        h.u64(self.scales.len() as u64);
        for (id, s) in &self.scales {
            h.u64(u64::from(id.0));
            for v in s {
                h.u64(v.to_bits() as u64);
            }
        }
        h.u64(self.seat_colours.len() as u64);
        for (p, c) in &self.seat_colours {
            h.u64(u64::from(p.0));
            for v in c {
                h.u64(v.to_bits() as u64);
            }
        }
    }
}

impl Sim {
    /// [`Edit::EntityScale`](crate::command::Edit::EntityScale): false for anything gone or dying.
    pub(crate) fn edit_entity_scale(&mut self, id: EntityId, scale: [Fixed; 3]) -> bool {
        if !self.units.get(id).is_some_and(|u| !u.flags.contains(UnitFlags::DYING)) {
            return false;
        }
        self.script_draw.scales.insert(id, scale);
        true
    }

    /// [`Edit::SeatColour`](crate::command::Edit::SeatColour): false for a seat the match does not have.
    pub(crate) fn edit_seat_colour(&mut self, seat: PlayerId, rgb: [Fixed; 3]) -> bool {
        if !self.players.iter().any(|p| p.0 == seat) {
            return false;
        }
        self.script_draw.seat_colours.insert(seat, rgb);
        true
    }
}

#[cfg(test)]
#[path = "script_draw_tests.rs"]
mod tests;
