//! What a Fleet Operations replacement weapon shows (`replaceweapon`; read from the three hooks, static):
//!
//! - `replacementAnimate`: each new object's model plays its animation once when it appears ([`PlayOnArrival`]).
//! - `replacementFractionSOD`: the model it names appears where the old object was, in its owner's team colour, and at
//!   once breaks into pieces. A name with no model shows nothing.
//!
//! [`SimEvent::Replaced`] does not name the weapon, so it is found as the old object's weapon whose list holds the new
//! object's class.

use bevy::prelude::*;
use sta_content::{ContentDb, Profile, UnitDef, WeaponDef};
use sta_sim::{ContentKey, SimEvent};

use crate::render::anim::PlayOnArrival;
use crate::render::build_visuals::CocoonMesh;
use crate::render::unbuild::BreaksUp;
use crate::render::units::{NeedsModel, TeamColour};
use crate::sim_link::{ContentRes, SimEntities, SimLink, SimMsg};

/// Whether the game reads the two keys (read from the hooks and executables, static).
fn shows_replacements(profile: Profile) -> bool {
    match profile {
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Native => false,
    }
}

/// The weapon of `old` that makes a `new`.
fn replacing_weapon<'a>(db: &'a ContentDb, old: &UnitDef, new: &UnitDef) -> Option<&'a WeaponDef> {
    old.hardpoints.iter().filter_map(|h| db.weapon(h.weapon.key)).find(|w| {
        w.replace.as_ref().is_some_and(|r| r.entries.iter().flat_map(|e| &e.classes).any(|c| c.odf.eq_ignore_ascii_case(&new.odf)))
    })
}

/// The model `replacementFractionSOD` names, until it is drawn and breaks up.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct FractionModel(pub(super) String);

/// Read this frame's replacements, while the old objects are still drawn (before `units::sync_units`).
pub(super) fn read_replacements(
    mut cmds: Commands,
    mut msgs: MessageReader<SimMsg>,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    ents: Res<SimEntities>,
    roots: Query<(&Transform, &TeamColour)>,
    mut arrivals: ResMut<PlayOnArrival>,
) {
    let db = &content.0;
    if !shows_replacements(db.profile()) {
        msgs.clear();
        return;
    }
    let def = |id| link.curr().unit(id).or_else(|| link.prev().unit(id)).map(|u| u.def);
    let weapon = |old, new| replacing_weapon(db, db.unit(def(old)?)?, db.unit(def(new)?)?);
    for SimMsg(event) in msgs.read() {
        let (old, results): (_, &[_]) = match event {
            SimEvent::Replaced { old, new, .. } => (*old, std::slice::from_ref(new)),
            SimEvent::ReplacementSelect { old, results, .. } => (*old, results),
            _ => continue,
        };
        for &new in results {
            if weapon(old, new).is_some_and(|w| w.raw.bool("replacementAnimate") == Some(true)) {
                arrivals.0.insert(new);
            }
        }
        let SimEvent::Replaced { new, .. } = event else { continue };
        let Some(name) = weapon(old, *new).and_then(|w| w.raw.str("replacementFractionSOD")).map(str::trim).filter(|n| !n.is_empty()) else { continue };
        // An old object the player does not see is not drawn, and shows nothing.
        let Some(Ok((at, colour))) = ents.0.get(&old).map(|e| roots.get(*e)) else { continue };
        cmds.spawn((
            Name::new("replacement debris model"),
            crate::shared::match_markers::MatchEntity,
            FractionModel(name.to_owned()),
            NeedsModel(def(old).unwrap_or(ContentKey::NONE)),
            *colour,
            *at,
            Visibility::Inherited,
        ));
    }
}

/// Debris models whose model was looked up.
type LoadedFraction = (With<FractionModel>, Without<NeedsModel>);

/// The frame after its model was attached it stands where it belongs and breaks up; one without a model goes.
pub(super) fn break_fractions(mut cmds: Commands, models: Query<(Entity, Has<CocoonMesh>), LoadedFraction>) {
    for (e, drawn) in &models {
        if drawn {
            cmds.entity(e).insert(BreaksUp);
        } else {
            cmds.entity(e).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_content::{ContentBuilder, DefRef, Hardpoint};

    fn odf(text: &str) -> std::sync::Arc<sta_odf::Odf> {
        let text = text.to_owned();
        std::sync::Arc::new(sta_odf::resolve("w", &mut |_| Some(text.clone())).unwrap())
    }

    /// The weapon is told by what it makes, and only the Fleet Operations games read the keys.
    #[test]
    fn the_weapon_that_makes_the_new_class_is_the_one_that_shows() {
        let mut other = WeaponDef::new("t_other", "replaceweapon", sta_content::WeaponKind::Beam);
        other.replace = sta_content::lifecycle::replace_def(&odf("classLabel = \"replaceweapon\"\nreplacement0class0 = \"t_third\""));
        let mut maker = WeaponDef::new("t_maker", "replaceweapon", sta_content::WeaponKind::Beam);
        maker.replace = sta_content::lifecycle::replace_def(&odf("classLabel = \"replaceweapon\"\nreplacement0class0 = \"t_second\""));
        let mut old = UnitDef::new("t_first", "craft");
        old.hardpoints = ["t_other", "t_maker"].map(|w| Hardpoint { weapon: DefRef::new(w), node: "hp01".into(), arc: None }).to_vec();
        let db = ContentBuilder::default().profile(Profile::Fo3).unit(old).unit(UnitDef::new("t_second", "craft"))
            .unit(UnitDef::new("t_third", "craft")).weapon(other).weapon(maker).build().unwrap();
        let unit = |odf| db.unit(db.key(odf).unwrap()).unwrap();
        assert_eq!(replacing_weapon(&db, unit("t_first"), unit("t_second")).map(|w| w.odf.as_str()), Some("t_maker"));
        assert!(replacing_weapon(&db, unit("t_second"), unit("t_first")).is_none());
        assert!(shows_replacements(Profile::Fo4) && !shows_replacements(Profile::Sta2Classic));
    }
}
