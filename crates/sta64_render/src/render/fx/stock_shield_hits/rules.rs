//! Whose shield drawing each game has. What follows from that, the shield effects ask here and not the game.
//!
//! **S** means read from the game's executable or hook, static; **ours** STA64's own choice, not chosen from an
//! original.
//!
//! Rules of their own, each beside its function, because they part the games differently: what Roots alone does (an
//! unknown type, `shieldScale`), the doubling of the Fleet Operations 4 family, how a stored tint multiplies, STA64's
//! own shape of the cap, the letter case of type names, and stock Armada II's refresh of a beam's tint.

use sta_content::{Profile, UnitDef};

use super::models::{FLEET_OPS_SHIELD_TYPES, SHIELD_TYPES, cap_model_name};

/// Whose shield drawing a game has: the hits, the bubbles of specials and the shields-down bands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::render::fx) enum ShieldDrawing {
    /// The engine's own: `types` are its shield-effect types by model name, a craft's model keys are not read, a cap
    /// draws no sprites, and every flipbook runs on the shared game clock.
    Engine { types: &'static [&'static str] },
    /// The Fleet Operations hooks': the first types renamed, a craft's own model keys, the sprites on the cap's model,
    /// and each flipbook runs from its hit.
    Hooks,
}

impl ShieldDrawing {
    pub(in crate::render::fx) fn of(profile: Profile) -> Self {
        match profile {
            Profile::Native => Self::Engine { types: &SHIELD_TYPES }, // ours
            // S: the table has no last type.
            Profile::Sta1Classic => Self::Engine { types: &SHIELD_TYPES[..SHIELD_TYPES.len() - 1] },
            Profile::Sta2Classic => Self::Engine { types: &SHIELD_TYPES }, // S
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::Hooks, // S
        }
    }

    /// The shield-effect types by name, the plain hit first and the shields-down model second.
    pub(in crate::render::fx) fn types(self) -> &'static [&'static str] {
        match self {
            Self::Engine { types } => types,
            Self::Hooks => &FLEET_OPS_SHIELD_TYPES,
        }
    }

    /// Whether a cap also draws the sprites on its model.
    pub(in crate::render::fx) fn cap_sprites(self) -> bool {
        match self {
            Self::Engine { .. } => false,
            Self::Hooks => true,
        }
    }

    /// The model `def` names with `key`, where a craft may name its own.
    pub(in crate::render::fx) fn craft_model(self, def: &UnitDef, key: &str) -> Option<String> {
        match self {
            Self::Engine { .. } => None,
            Self::Hooks => cap_model_name(def, key),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn craft() -> UnitDef {
        let mut unit = UnitDef::new("fixture", "craft");
        unit.raw = Arc::new(sta_odf::resolve("fixture", &mut |_| Some("ownModel = \"Mine.SOD\"".into())).unwrap());
        unit
    }

    #[test]
    fn an_engine_has_the_types_of_its_list_no_craft_model_and_no_sprites() {
        let engine = ShieldDrawing::Engine { types: &["hit", "down"] };
        assert_eq!(engine.types(), ["hit", "down"]);
        assert_eq!(engine.craft_model(&craft(), "ownModel"), None);
        assert!(!engine.cap_sprites());
    }

    #[test]
    fn the_hooks_draw_sprites_and_take_a_crafts_own_model_when_it_names_one() {
        assert!(ShieldDrawing::Hooks.cap_sprites());
        assert_eq!(ShieldDrawing::Hooks.craft_model(&craft(), "ownModel").as_deref(), Some("mine"));
        assert_eq!(ShieldDrawing::Hooks.craft_model(&craft(), "otherModel"), None);
    }
}
