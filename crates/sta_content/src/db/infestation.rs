//! Resolved rules for delayed infestation. Both the module and the weapon opt in.
use super::*;
use sta_core::{Tick, seconds_to_ticks};
use sta_odf::Odf;

#[derive(Debug, Clone)]
pub struct Rule {
    pub delay: Tick,
    pub damage: Fixed,
    pub bypass: bool,
    pub larva: Option<ContentKey>,
    pub count: u8,
    pub radius: Fixed,
    pub explosion: Option<String>,
}

pub(crate) fn enabled(profile: Profile, vfs: &sta_vfs::Vfs, native_breeders: bool) -> bool {
    match profile {
        Profile::Fo3 | Profile::Fo4 | Profile::FleetOps4 | Profile::Sta2Classic => {
            crate::profile::a2fo_module_selected(vfs, "A2FOInfestation")
        }
        Profile::Native => native_breeders,
        Profile::Sta1Classic => false,
    }
}

fn flag(odf: &Odf, key: &str, default: bool) -> bool {
    match odf
        .str(key)
        .unwrap_or("")
        .trim()
        .trim_matches('"')
        .to_ascii_lowercase()
        .as_str()
    {
        "1" | "true" | "on" | "yes" => true,
        "0" | "false" | "off" | "no" => false,
        _ => default,
    }
}

pub(crate) fn marked(odf: &Odf) -> bool {
    flag(odf, "noxterInfestation", false)
}

pub(crate) fn explosion(odf: &Odf) -> Option<String> {
    odf.str("infestationExplosion")
        .map(crate::odf::stem)
        .filter(|s| !s.is_empty())
}

impl ContentDb {
    pub(super) fn load_infestations(&mut self, vfs: &sta_vfs::Vfs) {
        if !enabled(self.profile, vfs, self.features().breeders) {
            return;
        }
        for (_, def) in &mut self.defs {
            if let Def::Unit(u) = def {
                u.breeder_mother = crate::unit::breeder_mother(&u.raw);
            }
        }
        self.infestations = Arc::new(
            self.weapons()
                .filter(|w| marked(&w.raw))
                .map(|w| {
                    let odf = &w.raw;
                    let number = |key, default: f64| {
                        odf.str(key)
                            .and_then(|s| s.trim().parse::<f64>().ok())
                            .filter(|n| n.is_finite())
                            .unwrap_or(default)
                            .max(0.)
                    };
                    let larva = odf
                        .str("infestationLarva")
                        .and_then(|name| self.key(&crate::odf::stem(name)))
                        .filter(|&id| self.unit(id).is_some_and(|u| u.class.is_craft()));
                    (
                        w.key,
                        Rule {
                            delay: seconds_to_ticks(number("infestationDelay", 10.)),
                            damage: Fixed::from_f64(number("infestationDamage", 0.)),
                            bypass: flag(odf, "infestationBypassShields", true),
                            larva,
                            count: odf
                                .str("infestationLarvaCount")
                                .and_then(|s| s.trim().parse::<i64>().ok())
                                .unwrap_or(1)
                                .clamp(0, 64) as u8,
                            radius: Fixed::from_f64(number("infestationSpawnRadius", 20.)),
                            explosion: explosion(odf),
                        },
                    )
                })
                .collect(),
        );
    }

    /// Explosion definition and visual scale for two positioned impact events.
    pub fn impact_explosion(&self, weapon: ContentKey, hatch: bool) -> Option<(&str, Fixed)> {
        if hatch {
            Some((self.infestation(weapon)?.explosion.as_deref()?, Fixed::ONE))
        } else {
            let ground = self.weapon(weapon)?.ground_ordnance.as_ref()?;
            Some((&ground.explosion, ground.radius))
        }
    }

    pub fn infestation(&self, weapon: ContentKey) -> Option<&Rule> {
        self.infestations.get(&weapon)
    }

    pub(super) fn infestation_digest(&self) -> impl Iterator<Item = DigestEntry> + '_ {
        self.infestations.iter().map(|(&key, r)| {
            let mut canon = Canon::new();
            canon
                .raw("delay", &r.delay.to_string())
                .fixed("damage", r.damage)
                .flag("bypass", r.bypass)
                .fixed("radius", r.radius)
                .raw("count", &r.count.to_string());
            if let Some(name) = r.larva.and_then(|k| self.name(k)) {
                canon.raw("larva", &quoted(name));
            }
            if let Some(name) = &r.explosion {
                canon.raw("explosion", &quoted(name));
            }
            DigestEntry::new(
                format!("infestation:{}", self.name(key).unwrap_or("")),
                canon.finish(),
            )
        })
    }
}
