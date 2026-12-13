//! Cloak-capable fake content, for the specials tests and the `cloak`
//! bench scenario. Add it to `fake::db()`'s content with a builder; no game
//! data. The values sit in the typed fields the ODF loader fills from the
//! keys named in [`super`].
//!
//! | name | role |
//! |---|---|
//! | `fx_cloaker` | frigate with a beam and a cloak: 600 energy (+6/s), cost 50, drain 15/s, 1 s to engage and disengage, weapons off while cloaked |
//! | `fx_cloaker_frail` | 100 energy, cost 10, drain 30/s, no regeneration: runs dry |
//! | `fx_cloaker_loud` | instant cloak that leaves weapons on: a hit decloaks it, firing does not |
//!
//! [`stock_defs`] (tests only, kept out of [`db`] so the bench goldens' content stays):
//!
//! | name | role |
//! |---|---|
//! | `fx_cloaker_plain` | as `fx_cloaker` on a stock `cloakingdevice` (no drain) |
//! | `fx_cloaker_phase` | as `fx_cloaker` on a stock `phasecloakdevice` (drain 15/s) |

use sta_content::{
    DefRef, FireArc, Fixed, Hardpoint, MoveStats, ShieldDef, UnitDef, WeaponDef, WeaponKind,
};

/// A cloaking device: `effectTimer` seconds, `energyDrainRate`,
/// `specialEnergyCost`, `disableWeapons`, `decloakOnHit`.
fn device(name: &str, seconds: f64, drain: i32, cost: i32, disable_weapons: bool, decloak_on_hit: bool) -> WeaponDef {
    device_of("cloakingdeviceimp", name, seconds, drain, cost, disable_weapons, decloak_on_hit)
}

fn device_of(class: &str, name: &str, seconds: f64, drain: i32, cost: i32, disable_weapons: bool, decloak_on_hit: bool) -> WeaponDef {
    let mut w = WeaponDef::new(name, class, WeaponKind::Beam);
    w.effect_ticks = sta_core::seconds_to_ticks(seconds);
    w.energy_drain = Fixed::from_int(drain);
    w.energy_cost = Fixed::from_int(cost);
    w.disable_weapons = disable_weapons;
    w.decloak_on_hit = decloak_on_hit;
    w
}

/// `energy`: `maxSpecialEnergy` and `specialEnergyRate`.
fn cloaker(name: &str, device_name: &str, energy: (Fixed, Fixed)) -> UnitDef {
    let mut u = UnitDef::new(name, "craft");
    u.race = "fx".into();
    u.model = "fx_frigate".into();
    u.movement = MoveStats::from_f32(200.0, 1.5, 1.6, 1.6, 0.3);
    u.hull = Fixed::from_int(300);
    u.shields = ShieldDef {
        max: Fixed::from_int(150),
        recharge: Fixed::from_f64(0.25),
    };
    u.crew = Fixed::from_int(80);
    u.sensor = Fixed::from_int(1200);
    let fore = FireArc {
        dir: (Fixed::ZERO, Fixed::ONE),
        min_dot: Fixed::from_f64(std::f64::consts::FRAC_1_SQRT_2),
    };
    u.hardpoints = vec![
        Hardpoint {
            weapon: DefRef::new("fx_beam"),
            node: "hp01".into(),
            arc: Some(fore),
        },
        Hardpoint {
            weapon: DefRef::new(device_name),
            node: "hp02".into(),
            arc: None,
        },
    ];
    (u.special_energy_max, u.special_energy_rate) = energy;
    u
}

/// The units and weapons to add; `fx_beam` must come from `fake::db()`.
pub fn defs() -> (Vec<UnitDef>, Vec<WeaponDef>) {
    let weapons = vec![
        device("fx_cloak", 1.0, 15, 50, true, false),
        device("fx_cloak_frail", 1.0, 30, 10, true, false),
        device("fx_cloak_loud", 0.0, 0, 0, false, true),
    ];
    let int = Fixed::from_int;
    let units = vec![
        cloaker("fx_cloaker", "fx_cloak", (int(600), int(6))),
        cloaker("fx_cloaker_frail", "fx_cloak_frail", (int(100), Fixed::ZERO)),
        cloaker("fx_cloaker_loud", "fx_cloak_loud", (Fixed::ZERO, Fixed::ZERO)),
    ];
    (units, weapons)
}

/// Cloakers on the stock engines' own device classes, for the per-profile tests.
#[cfg(test)]
pub(crate) fn stock_defs() -> (Vec<UnitDef>, Vec<WeaponDef>) {
    let int = Fixed::from_int;
    let hook = |mut w: WeaponDef, refire_seconds: f64| {
        w.fleet_cloak = Some(sta_content::def::FleetCloak {
            initial: false, phase: false, disable_shields: false, shield_delay: 0, disable_weapons: w.disable_weapons, drain: w.energy_drain,
        });
        w.refire = sta_core::seconds_to_ticks(refire_seconds);
        w
    };
    let weapons = vec![
        // The hook's cloak as the ODF loader fills it: no drain unless the ODF says so, a recloak
        // delay from `shotDelay`.
        hook(device("fx_cloak_cool", 1.0, 0, 50, true, false), 5.0),
        hook(device("fx_cloak_cool_open", 1.0, 0, 50, false, false), 5.0),
        hook(device("fx_cloak_cool_drain", 1.0, 15, 50, true, false), 5.0),
        device_of("cloakingdevice", "fx_cloak_plain", 1.0, 0, 50, true, false),
        device_of("phasecloakdevice", "fx_cloak_phase", 1.0, 15, 50, true, false),
    ];
    let units = vec![
        cloaker("fx_cloaker_cool", "fx_cloak_cool", (int(600), int(6))),
        cloaker("fx_cloaker_cool_open", "fx_cloak_cool_open", (int(600), int(6))),
        cloaker("fx_cloaker_cool_drain", "fx_cloak_cool_drain", (int(600), int(6))),
        // Refills 10 a second; the tests lower the pool below the cost of 50.
        cloaker("fx_cloaker_poor", "fx_cloak_cool", (int(100), int(10))),
        cloaker("fx_cloaker_plain", "fx_cloak_plain", (int(600), int(6))),
        cloaker("fx_cloaker_phase", "fx_cloak_phase", (int(600), int(6))),
    ];
    (units, weapons)
}

/// `fake::db()` plus [`defs`].
pub fn db() -> sta_content::ContentDb {
    let fake = sta_content::fake::db();
    let (units, weapons) = defs();
    let mut b = sta_content::ContentDb::builder()
        .profile(fake.profile())
        .features(fake.features().clone());
    for w in fake.weapons().cloned().chain(weapons) {
        b = b.weapon(w);
    }
    for u in fake.units().cloned().chain(units) {
        b = b.unit(u);
    }
    b.build().expect("fake content plus cloakers is consistent")
}
