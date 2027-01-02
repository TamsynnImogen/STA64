//! A2FOSquadrons build descriptors. The producer's physical command limit is 30 ships.
use std::collections::BTreeMap;

use crate::{Profile, UnitDef, Warning};
use sta_core::Fixed;
use sta_odf::Odf;

pub const MAX_MEMBERS: usize = 30;
pub const MAX_ROWS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Squadron {
    /// Ordered (ODF row number, member name, count). Vacancies keep this order.
    pub rows: Vec<(u8, String, u8)>,
    pub reinforce: bool,
}

impl Squadron {
    pub fn members(&self) -> impl Iterator<Item = &str> {
        self.rows
            .iter()
            .flat_map(|(_, name, count)| std::iter::repeat_n(name.as_str(), usize::from(*count)))
    }
}

pub(crate) fn enabled(profile: Profile, vfs: Option<&sta_vfs::Vfs>, features: &crate::Features) -> bool {
    match profile {
        Profile::Sta1Classic => false,
        Profile::Native => features.squadrons,
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {
            vfs.is_some_and(|v| crate::profile::a2fo_module_selected(v, "A2FOSquadrons"))
        }
    }
}

fn parse(odf: &Odf) -> Option<Squadron> {
    let reinforce = match odf.str("squadReinforceAtYard").map(str::trim) {
        None | Some("1") => true,
        Some("0") => false,
        _ => return None,
    };
    let mut rows = Vec::new();
    for key in odf
        .keys()
        .map(str::to_ascii_lowercase)
        .filter(|k| k.starts_with("squad"))
    {
        if key == "squadreinforceatyard" {
            continue;
        }
        let suffix = key
            .strip_prefix("squadmembercount")
            .or_else(|| key.strip_prefix("squadmember"))?;
        let index = suffix.parse::<usize>().ok()?;
        if index >= MAX_ROWS || suffix != index.to_string() {
            return None;
        }
    }
    let mut total = 0usize;
    for row in 0..MAX_ROWS {
        let name = odf.str(&format!("squadMember{row}"));
        let count = odf.str(&format!("squadMemberCount{row}"));
        if name.is_none() && count.is_none() {
            continue;
        }
        let name = name?.trim().to_ascii_lowercase();
        let name = name.strip_suffix(".odf").unwrap_or(&name);
        if name.is_empty()
            || name.len() > 127
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        {
            return None;
        }
        let count = count?.trim().parse::<u8>().ok()?;
        total += usize::from(count);
        if count == 0 || total > MAX_MEMBERS {
            return None;
        }
        rows.push((row as u8, name.to_owned(), count));
    }
    (!rows.is_empty()).then_some(Squadron { rows, reinforce })
}

fn is_descriptor(unit: &UnitDef) -> bool {
    unit.raw
        .class_label()
        .is_some_and(|c| c.trim().eq_ignore_ascii_case("squadron"))
}

/// Resolve against physical craft only, before the database assigns ContentKeys or resolves yard rosters.
pub(crate) fn resolve(units: &mut Vec<UnitDef>, warnings: &mut Vec<Warning>) {
    if !units.iter().any(is_descriptor) {
        return;
    }
    let classes: BTreeMap<_, _> = units
        .iter()
        .filter(|u| !is_descriptor(u) && u.class.is_craft())
        .map(|u| {
            (
                u.odf.clone(),
                (
                    u.build.cost.clone(),
                    u.crew,
                    u.build.officers,
                    u.build
                        .seconds()
                        .unwrap_or(u.build.ticks as f32 / sta_core::TICK_HZ as f32),
                ),
            )
        })
        .collect();
    units.retain_mut(|u| {
        if !is_descriptor(u) {
            return true;
        }
        let resolved = (|| {
            let squad = parse(&u.raw)?;
            let mut cost = vec![Fixed::ZERO; 4];
            let (mut crew, mut officers, mut seconds) = (Fixed::ZERO, Fixed::ZERO, 0.0_f64);
            fn add(total: &mut Fixed, member: Fixed) -> Option<()> {
                if member < Fixed::ZERO {
                    return None;
                }
                *total = Fixed::from_bits(total.to_bits().checked_add(member.to_bits())?);
                Some(())
            }
            for name in squad.members() {
                let (prices, member_crew, member_officers, time) = classes.get(name)?;
                cost.resize(cost.len().max(prices.len()), Fixed::ZERO);
                for (sum, price) in cost.iter_mut().zip(prices) {
                    add(sum, *price)?;
                }
                add(&mut crew, *member_crew)?;
                add(&mut officers, *member_officers)?;
                if !time.is_finite() || *time < 0.0 {
                    return None;
                }
                seconds += f64::from(*time);
            }
            if seconds > f64::from(i32::MAX) {
                return None;
            }
            Some((squad, cost, crew, officers, seconds))
        })();
        let Some((squad, cost, crew, officers, seconds)) = resolved else {
            warnings.push(Warning::new(
                format!("{}.odf", u.odf),
                "invalid squadron rows, physical member class or total price/time; descriptor omitted",
            ));
            return false;
        };
        u.squadron = Some(squad);
        u.build.cost = cost;
        u.crew = crew;
        u.build.officers = officers;
        u.build.seconds_bits = Some((seconds as f32).to_bits());
        u.build.ticks = sta_core::seconds_to_ticks(seconds).max(1);
        true
    });
}
