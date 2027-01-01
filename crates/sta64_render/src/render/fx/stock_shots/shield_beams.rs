//! The shield effects that stand at the ends of the energy-shield converter's and shield inversion's beams (Armada II
//! family; read from the executable, static; the same code in FO 3.x, FO 4 and Roots but for the two Roots rules in
//! [`super::rules`]):
//!
//! - The converter keeps the "add" type on its target. It asks only that the target has shields at all, not how full
//!   they are. Shield inversion keeps the "sub" type on its target and the "add" type on its owner, from a target
//!   whose shields are above zero, and never with `ignoreShield`.
//! - Whether they are made is decided once, when the beam is launched. From then on they stand for as long as the beam,
//!   whatever `shieldDuration` says, turn with the beam every tick, and take the colour of their craft's shield
//!   fraction as it is.
//! - The effect at the target faces where the beam meets its shield shape; the owner's faces where the line back from
//!   the target's centre to the firing hardpoint enters the owner's own shield shape.
//!
//! INTERIM: a beam that stops crossing a shield shape turns its effect to a fixed direction in the engine; here it
//! keeps its last one.

use bevy::prelude::*;
use sta_content::{Profile, UnitDef, WeaponDef};
use sta_sim::UnitView;

use super::rules::roots_shield_beams;
use super::{Body, StockShot, shield_fraction_of};
use crate::render::fx::stock_shield_hits::{self, PLAIN_HIT, SHIELD_ADD, SHIELD_SUB};

/// A special beam that ends on its target's shield shape whatever the shields' level and the ordnance's `ignoreShield`,
/// and keeps shield effects at its ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShieldBeam {
    Converter,
    Inversion,
}

/// The end of a beam a standing shield effect sits at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeamEnd {
    Target,
    Owner,
}

impl ShieldBeam {
    /// The shield-effect types after the plain hit that the beam may raise.
    pub(in crate::render::fx) fn types(self) -> &'static [usize] {
        match self {
            Self::Converter => &[SHIELD_ADD],
            Self::Inversion => &[SHIELD_SUB, SHIELD_ADD],
        }
    }

    /// The effects a beam of `def` launched at `target` (a craft of `target_def`) raises, with their types.
    pub(super) fn effects(self, profile: Profile, def: &WeaponDef, target: &UnitView, target_def: &UnitDef) -> Vec<(BeamEnd, usize)> {
        let shields = target.shields.map(|[now, max]| [now.to_f32(), max.to_f32()]);
        let fraction = shield_fraction_of(&shields);
        let ignores = def.base.ignore_shield.unwrap_or(false);
        let roots = roots_shield_beams(profile);
        match self {
            Self::Converter => {
                // The engine compares the fraction with the maximum itself, so this holds for any real pool.
                let has_shields = fraction < shields.iter().map(|s| s[1]).sum::<f32>();
                if has_shields && !(roots && ignores) { vec![(BeamEnd::Target, SHIELD_ADD)] } else { Vec::new() }
            }
            Self::Inversion if ignores || fraction <= 0.0 => Vec::new(),
            Self::Inversion => {
                let at_target = if roots && does_damage(def, target_def) { PLAIN_HIT } else { SHIELD_SUB };
                vec![(BeamEnd::Target, at_target), (BeamEnd::Owner, SHIELD_ADD)]
            }
        }
    }
}

/// Whether `def`'s damage on `target` is other than zero, its row for the craft first.
fn does_damage(def: &WeaponDef, target: &UnitDef) -> bool {
    let row = |rows: &Option<sta_content::Lookup>, plain| rows.as_ref().and_then(|l| l.row(&target.odf)).unwrap_or(plain);
    let zero = sta_sim::Fixed::ZERO;
    row(&def.base.damage_base, def.damage) != zero || row(&def.base.damage_variance, def.damage_variance) != zero
}

/// Where the line from `from` to `to` enters `body`'s shield shape; `None` when it starts inside it or does not reach it.
pub fn shield_entry(from: Vec3, to: Vec3, body: &Body) -> Option<Vec3> {
    let (centre, rot, axes) = body.shield_frame();
    let axes = axes * body.shield_scale;
    let unit = |p: Vec3| (rot.inverse() * (p - centre)) / axes;
    let (a, b) = (unit(from), unit(to));
    let dir = (b - a).try_normalize()?;
    let nearest = -a.dot(dir);
    let half = 1.0 - (a.length_squared() - nearest * nearest);
    if half < 0.0 {
        return None;
    }
    let t = nearest - half.sqrt();
    (0.0..=a.distance(b)).contains(&t).then(|| centre + rot * ((a + dir * t) * axes))
}

/// Where a shield beam from `start` ends on `body`: where the line to its centre enters its shield shape, the centre
/// itself when it does not, as from a hardpoint inside the shape (read from the executable, static).
pub fn shield_beam_end(start: Vec3, body: &Body) -> Vec3 {
    shield_entry(start, body.centre, body).unwrap_or(body.centre)
}

impl StockShot {
    /// The pole, in the unit-sphere space of `body`'s shields, of the standing effect at the beam's `end`; `body` is the
    /// craft there. `None` while the beam does not cross the shield shape.
    pub(in crate::render::fx) fn standing_dir(&self, end: BeamEnd, body: &Body) -> Option<Vec3> {
        let (centre, rot, axes) = body.shield_frame();
        let at = match end {
            BeamEnd::Target => shield_entry(self.origin, body.centre, body),
            BeamEnd::Owner => shield_entry(self.last_body.as_ref()?.centre, self.origin, body),
        }?;
        Some(stock_shield_hits::dir_toward(rot, axes, at - centre))
    }
}
