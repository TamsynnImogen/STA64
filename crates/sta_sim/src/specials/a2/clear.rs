//! `clearEffects` of a nebula: it takes the special-weapon effects off what is inside.

use super::*;

/// Whether the original keeps `status` as an effect on the craft, which the clearing ends. The rest is a switch of the
/// craft's own weapon (a self-destruct countdown, a regeneration, a boost, an aura), an object of its own, a weapon it has
/// taken, a mine's slow, or a state of the Fleet Operations hooks whose place was not read.
fn is_an_effect(db: &ContentDb, effect: &Effect) -> bool {
    match effect.status {
        // The flux wave stops the systems' own timers, not through an effect.
        Status::Disable(_) => !db.weapon(effect.weapon).and_then(|w| w.a2_special)
            .is_some_and(|special| matches!(special.effect, A2Effect::Stock(StockSpecial::FluxWave { .. }))),
        Status::Remodulate | Status::Drain | Status::Chant | Status::Boarding { .. } | Status::GiveView { .. } => true,
        Status::Destruct(_) | Status::Regenerate(_) => false,
        Status::Stock(status) => match status {
            stock::Status::Intel { .. } | stock::Status::Override { .. } | stock::Status::Drift { .. }
            | stock::Status::Disguise { .. } | stock::Status::Drones => true,
            // A scrambled HUD passes on to another craft of the same player when its craft loses it, so it goes on.
            stock::Status::Nanites(_) => false,
            stock::Status::Slow(_) | stock::Status::Boost(_) | stock::Status::Aura(_) | stock::Status::Field { .. }
            | stock::Status::Assimilated(_) | stock::Status::Portal | stock::Status::Rogue => false,
        },
        Status::Fleet(status) => matches!(status, fleet_ops4::Status::Drain { .. } | fleet_ops4::Status::Boarding { .. }),
    }
}

impl Sim {
    /// Ends every special-weapon effect on unit `id`, each as it ends when its time is up; a boarding party on its way
    /// is lost (read from the executables, static; every game alike).
    pub(crate) fn clear_special_effects(&mut self, db: &ContentDb, id: EntityId) {
        self.specials.a1.clear_holds(id);
        let effects = &mut self.specials.a2.effects;
        let ended: Vec<Effect> = effects.iter().copied().filter(|e| e.target == id && is_an_effect(db, e)).collect();
        effects.retain(|e| e.target != id || !is_an_effect(db, e));
        for effect in ended {
            match effect.status {
                Status::Stock(status) => self.expire_stock(effect, status),
                Status::Remodulate => self.end_remodulation(id),
                _ => {}
            }
        }
    }
}
