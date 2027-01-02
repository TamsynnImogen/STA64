//! The rules a planet's ODF keys give its body (#1740 R3), kept apart from the meshes and materials that draw them.
//!
//! Evidence grade for every rule below: read from the executable, static (stock Armada II; the Fleet Operations
//! builds and Roots run the same routines). Armada I's planets are model objects and its loader reads none of these
//! keys, so a planet class that reached this code under that profile would only get the defaults.
//!
//! - `groundDistance` (`g`, the body's radius `R`): above zero, a cloud shell at `R` and the ground hemispheres
//!   `g` below it; from -1 up to zero, no shell and the ground at `R - g`; below -1, the shell alone at `R`.
//! - `groundTextureName` absent: the engine's own default ground ([`DEFAULT_GROUND_TEXTURE`]).
//! - `relativeAtmosphereSpeed`: relative to the ground, the clouds turn on in the ground's own sense by that factor
//!   (spread per planet) times the ground's angle ([`cloud_factor`], [`cloud_yaw`]).
//! - `turbulence`: only whether it is above zero matters; then the shell's texture coordinates wobble with the
//!   vertex's polar angle and longitude and the planet's game time, away from the polar caps ([`wobble`]).
//! - `atmosphereTint` (a race key): the drawn race's tint blended in by the drawn population's share of the class's
//!   cap, the same drawn race and population the cities show ([`blend_tint`]).

use bevy::prelude::*;
use std::f32::consts::PI;

/// The ambient and diffuse shares of white of the lighting material the engine gives each layer of a planet: the
/// ground and the cloud shell, where the tint takes the white's place. The map's ambient is added to the first, each
/// light counts by the second, the sum is cut at 1 (read from the executable, static; seen on a planet between a white
/// and a coloured light in Armada II).
pub const MATERIAL_AMBIENT: f32 = 0.5;
pub const MATERIAL_DIFFUSE: f32 = 0.75;
/// The ground the engine uses when a planet class names none: a lookup name; the install holds the hemispheres
/// (`<name>1`, `<name>2`), read at run time (read from the executable, static).
pub const DEFAULT_GROUND_TEXTURE: &str = "PB_CLSSM";
/// The cloud texture the engine uses when a planet class names none (a lookup name, read from the executable, static).
pub const DEFAULT_ATMOSPHERE_TEXTURE: &str = "PA_ECFR0";
/// `groundDistance` when the key is absent (read from the executable, static).
const DEFAULT_GROUND_DISTANCE: f32 = 3.0;
/// `relativeAtmosphereSpeed` when the key is absent (read from the executable, static).
const DEFAULT_ATMOSPHERE_SPEED: f32 = 0.55;
/// The spread of the per-planet draw around the key's value: 1 + 0.4 r, r in [-1, 1] (read from the executable, static).
const ATMOSPHERE_SPEED_SPREAD: f32 = 0.4;
/// `turbulence` when the key is absent: on (read from the executable, static).
const DEFAULT_TURBULENCE: f32 = 1.0;
/// Largest texture-coordinate offset of the wobble, per coordinate (read from the executable, static).
pub const WOBBLE_AMPLITUDE: f32 = 0.01;
/// The wobble's multipliers of the polar angle, the longitude and the game time, for the u offset and the v offset
/// (read from the executable, static). The longitude's are whole numbers, so the offset closes round the planet.
const WOBBLE_U: [f32; 3] = [3.0, 7.0, 1.0];
const WOBBLE_V: [f32; 3] = [1.5, 5.0, 0.6];
/// The wobble leaves the polar caps alone: vertices nearer a pole than this polar angle (the band where the texture
/// pinches toward the pole) keep their coordinates (read from the executable, static).
const WOBBLE_CAP: f32 = PI * 0.25;

/// What a planet class's ODF says of its body, defaults filled in.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanetKeys {
    pub ground_texture: String,
    pub atmosphere_texture: String,
    /// Optional STA64 ground maps, in shader order. Each stem names two
    /// hemispheres using the same numbering as groundTextureName.
    pub ground_maps: [String; 4],
    /// `STA64_groundAlphaGlow`: the ground textures' alpha channel lights the ground from within (STA64 extension,
    /// off by default; the original draws the ground opaque and ignores its alpha).
    pub ground_alpha_glow: bool,
    pub ground_distance: f32,
    pub relative_atmosphere_speed: f32,
    pub turbulence: f32,
}

impl PlanetKeys {
    pub fn from_odf(odf: &sta_odf::Odf) -> Self {
        let name = |key: &str, default: &str| odf.str(key).map(str::trim).filter(|s| !s.is_empty()).unwrap_or(default).to_owned();
        PlanetKeys {
            ground_maps: ["STA64_groundBump", "STA64_groundLight", "STA64_groundEmissive", "STA64_groundSpecular"]
                .map(|key| name(key, "")),
            ground_alpha_glow: odf.bool("STA64_groundAlphaGlow").unwrap_or(false),
            ground_texture: name("groundTextureName", DEFAULT_GROUND_TEXTURE),
            atmosphere_texture: name("atmosphereTextureName", DEFAULT_ATMOSPHERE_TEXTURE),
            ground_distance: odf.f32("groundDistance").filter(|g| g.is_finite()).unwrap_or(DEFAULT_GROUND_DISTANCE),
            relative_atmosphere_speed: odf.f32("relativeAtmosphereSpeed").filter(|s| s.is_finite()).unwrap_or(DEFAULT_ATMOSPHERE_SPEED),
            turbulence: odf.f32("turbulence").filter(|t| t.is_finite()).unwrap_or(DEFAULT_TURBULENCE),
        }
    }

    /// A body with no class to read (no install mounted): the engine's cloud texture alone.
    pub fn clouds_only() -> Self {
        PlanetKeys {
            ground_maps: Default::default(),
            ground_alpha_glow: false,
            ground_texture: DEFAULT_GROUND_TEXTURE.to_owned(),
            atmosphere_texture: DEFAULT_ATMOSPHERE_TEXTURE.to_owned(),
            ground_distance: -100.0,
            relative_atmosphere_speed: DEFAULT_ATMOSPHERE_SPEED,
            turbulence: 0.0,
        }
    }

    pub fn layers(&self, radius: f32) -> Layers {
        layers(radius, self.ground_distance)
    }
}

/// The radii of a planet's two layers: the ground hemispheres and the cloud shell, each present or not.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layers {
    pub ground: Option<f32>,
    pub shell: Option<f32>,
}

/// Which layers `groundDistance` gives a body of bounding radius `radius`, and where.
pub fn layers(radius: f32, ground_distance: f32) -> Layers {
    let ground = |g: f32| (radius - g).max(radius * 0.01);
    if ground_distance > 0.0 {
        Layers { ground: Some(ground(ground_distance)), shell: Some(radius) }
    } else if ground_distance >= -1.0 {
        Layers { ground: Some(ground(ground_distance)), shell: None }
    } else {
        Layers { ground: None, shell: Some(radius) }
    }
}

/// The factor one planet's clouds turn at: the key's value spread by the planet's draw `r` in [-1, 1].
pub fn cloud_factor(relative_atmosphere_speed: f32, r: f32) -> f32 {
    (1.0 + ATMOSPHERE_SPEED_SPREAD * r.clamp(-1.0, 1.0)) * relative_atmosphere_speed
}

/// The clouds' yaw about the planet's vertical axis relative to the ground, once the ground has turned by
/// `ground_angle` (signed, in the ground's own sense): `factor` times that angle, in the same sense, so the clouds
/// run ahead of the ground. Only a body with ground has it.
pub fn cloud_yaw(factor: f32, ground_angle: f64) -> f32 {
    ((factor as f64 * ground_angle) % std::f64::consts::TAU) as f32
}

/// Whether the shell's coordinates wobble: `turbulence` above zero, whatever its size.
pub fn wobble_on(turbulence: f32) -> bool {
    turbulence > 0.0
}

/// The offset added to the texture coordinates of a shell vertex at polar angle `polar` (from the planet's up pole,
/// 0 to pi) and longitude `longitude` (radians, as `space::sphere` lays the quarters out), at game time `seconds`:
/// each coordinate moves by the amplitude times the sine of its own mix of the two angles and the time. Nothing
/// inside the polar caps.
pub fn wobble(polar: f32, longitude: f32, seconds: f64) -> [f32; 2] {
    // The cap's edge itself wobbles; allow for the rounding of a vertex placed on it.
    if !(WOBBLE_CAP - 1e-4..=PI - WOBBLE_CAP + 1e-4).contains(&polar) {
        return [0.0, 0.0];
    }
    let term = |k: [f32; 3]| {
        let time = ((k[2] as f64 * seconds) % std::f64::consts::TAU) as f32;
        WOBBLE_AMPLITUDE * (k[0] * polar + k[1] * longitude + time).sin()
    };
    [term(WOBBLE_U), term(WOBBLE_V)]
}

/// The polar angle and longitude of a `space::sphere` vertex from its outward unit direction in Bevy's frame (which
/// mirrors the engine's z).
pub fn sphere_angles(dir: [f32; 3]) -> (f32, f32) {
    let [x, y, z] = dir;
    (y.clamp(-1.0, 1.0).acos(), (-z).atan2(x).rem_euclid(2.0 * PI))
}

/// The race's tint blended in by the planet's population share (`population` over the class's cap): white for an
/// empty planet, the race's own tint for a full one.
pub fn blend_tint(race: [f32; 3], population: f32, cap: f32) -> [f32; 3] {
    let share = if cap > 0.0 { (population / cap).clamp(0.0, 1.0) } else { 0.0 };
    std::array::from_fn(|i| 1.0 + (race[i] - 1.0) * share)
}

/// A race ODF's `atmosphereTint`: three numbers.
pub fn parse_tint(odf: &sta_odf::Odf) -> Option<[f32; 3]> {
    let words = odf.list("atmosphereTint");
    let v: Vec<f32> = words.iter().flat_map(|w| w.split(',')).filter(|w| !w.is_empty()).map(|w| w.trim_matches(|c| c == '(' || c == ')').parse().ok()).collect::<Option<_>>()?;
    (v.len() >= 3).then(|| [v[0], v[1], v[2]])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn odf(text: &str) -> sta_odf::Odf {
        sta_odf::resolve("probe", &mut |_| Some(text.to_owned())).unwrap()
    }

    #[test]
    fn atmosphere_and_ground_when_the_distance_is_above_zero() {
        let l = layers(100.0, 4.0);
        assert_eq!(l, Layers { ground: Some(96.0), shell: Some(100.0) });
    }

    #[test]
    fn ground_only_from_minus_one_up_to_zero() {
        assert_eq!(layers(100.0, 0.0), Layers { ground: Some(100.0), shell: None });
        assert_eq!(layers(100.0, -0.5), Layers { ground: Some(100.5), shell: None });
        assert_eq!(layers(100.0, -1.0), Layers { ground: Some(101.0), shell: None });
    }

    #[test]
    fn atmosphere_only_below_minus_one() {
        assert_eq!(layers(100.0, -1.5), Layers { ground: None, shell: Some(100.0) });
        assert_eq!(layers(100.0, -80.0), Layers { ground: None, shell: Some(100.0) });
    }

    #[test]
    fn the_keys_default_as_the_engine_does() {
        let k = PlanetKeys::from_odf(&odf("[X]\nclassLabel = \"planet\"\n"));
        assert_eq!(k.ground_texture, DEFAULT_GROUND_TEXTURE);
        assert_eq!(k.atmosphere_texture, DEFAULT_ATMOSPHERE_TEXTURE);
        assert!(k.ground_distance > 0.0 && wobble_on(k.turbulence) && k.relative_atmosphere_speed > 0.0);
        let k = PlanetKeys::from_odf(&odf("[X]\ngroundTextureName = \"Rock\"\ngroundDistance = -20\nturbulence = 0\nrelativeAtmosphereSpeed = 2\n"));
        assert_eq!((k.ground_texture.as_str(), k.ground_distance, k.turbulence, k.relative_atmosphere_speed), ("Rock", -20.0, 0.0, 2.0));
        assert_eq!(k.layers(50.0), Layers { ground: None, shell: Some(50.0) });
    }

    #[test]
    fn the_clouds_run_ahead_of_the_ground_at_the_factor() {
        assert!((cloud_factor(0.5, 0.0) - 0.5).abs() < 1e-6);
        assert!((cloud_factor(0.5, 1.0) - 0.7).abs() < 1e-6, "the draw spreads the factor");
        assert!((cloud_factor(0.5, -3.0) - 0.3).abs() < 1e-6, "the draw is clamped");
        assert!((cloud_yaw(0.5, 2.0) - 1.0).abs() < 1e-6, "same sense as the ground");
        assert!((cloud_yaw(0.5, -2.0) + 1.0).abs() < 1e-6, "a reversed ground takes its clouds round the other way");
        assert_eq!(cloud_yaw(0.0, 5.0).abs(), 0.0);
        // No jump when the ground's angle passes a full turn: the factor scales the whole angle, not its remainder.
        let tau = std::f64::consts::TAU;
        let (before, after) = (cloud_yaw(0.25, tau - 1e-3), cloud_yaw(0.25, tau + 1e-3));
        assert!((after - before - 0.5e-3).abs() < 1e-4, "{before} -> {after}");
    }

    #[test]
    fn the_wobble_is_on_above_zero_whatever_its_size() {
        assert!(!wobble_on(0.0) && !wobble_on(-1.0));
        assert!(wobble_on(0.001) && wobble_on(7.0));
    }

    #[test]
    fn the_wobble_moves_with_time_and_stays_within_its_amplitude() {
        let (polar, lon) = (PI * 0.5, 1.0);
        assert_ne!(wobble(polar, lon, 0.0), wobble(polar, lon, 2.0));
        for s in 0..50 {
            let o = wobble(PI * 0.3 + s as f32 * 0.01, s as f32 * 0.13, s as f64 * 0.37);
            assert!(o.iter().all(|c| c.abs() <= WOBBLE_AMPLITUDE + 1e-6));
        }
        assert_eq!(wobble(polar, lon, 1.5), wobble(polar, lon, 1.5), "the same place at the same time moves the same");
    }

    /// Invented angles and time: each coordinate is the amplitude times the sine of its own mix of polar angle,
    /// longitude and time.
    #[test]
    fn the_wobble_mixes_polar_angle_longitude_and_time_per_coordinate() {
        let (polar, lon, t) = (1.2_f32, 0.4_f32, 3.0_f64);
        let [du, dv] = wobble(polar, lon, t);
        let want_u = WOBBLE_AMPLITUDE * (WOBBLE_U[0] * polar + WOBBLE_U[1] * lon + WOBBLE_U[2] * t as f32).sin();
        let want_v = WOBBLE_AMPLITUDE * (WOBBLE_V[0] * polar + WOBBLE_V[1] * lon + WOBBLE_V[2] * t as f32).sin();
        assert!((du - want_u).abs() < 1e-6 && (dv - want_v).abs() < 1e-6, "{du} {dv} vs {want_u} {want_v}");
    }

    #[test]
    fn the_wobble_leaves_the_polar_caps_and_closes_round_the_planet() {
        assert_eq!(wobble(0.3, 1.0, 2.0), [0.0, 0.0]);
        assert_eq!(wobble(PI - 0.3, 1.0, 2.0), [0.0, 0.0]);
        assert_ne!(wobble(WOBBLE_CAP, 1.0, 2.0), [0.0, 0.0], "the cap's edge wobbles");
        let (a, b) = (wobble(1.3, 0.0, 4.0), wobble(1.3, 2.0 * PI, 4.0));
        assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5), "the seam stays closed: {a:?} {b:?}");
    }

    #[test]
    fn sphere_angles_undo_the_sphere_layout() {
        for (polar, lon) in [(0.7_f32, 0.2_f32), (1.6, 2.5), (2.4, 5.0)] {
            let dir = [lon.cos() * polar.sin(), polar.cos(), -(lon.sin() * polar.sin())];
            let (p, l) = sphere_angles(dir);
            assert!((p - polar).abs() < 1e-5 && (l - lon).abs() < 1e-5, "{polar} {lon} -> {p} {l}");
        }
    }

    #[test]
    fn the_tint_blends_by_population_share() {
        let race = [0.2, 0.6, 1.0];
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6);
        assert!(near(blend_tint(race, 0.0, 100.0), [1.0, 1.0, 1.0]));
        assert!(near(blend_tint(race, 100.0, 100.0), race));
        let half = blend_tint(race, 50.0, 100.0);
        assert!((half[0] - 0.6).abs() < 1e-6 && (half[1] - 0.8).abs() < 1e-6 && (half[2] - 1.0).abs() < 1e-6);
        assert!(near(blend_tint(race, 500.0, 100.0), race), "past the cap is the cap");
        assert!(near(blend_tint(race, 50.0, 0.0), [1.0, 1.0, 1.0]), "no cap, no share");
    }

    #[test]
    fn a_race_tint_reads_three_numbers() {
        assert_eq!(parse_tint(&odf("[R]\natmosphereTint = 0.5 0.25 1\n")), Some([0.5, 0.25, 1.0]));
        assert_eq!(parse_tint(&odf("[R]\natmosphereTint = 0.5, 0.25, 1\n")), Some([0.5, 0.25, 1.0]));
        assert_eq!(parse_tint(&odf("[R]\nname = \"x\"\n")), None);
    }
}

#[test]
fn optional_ground_stems_are_independent_of_clouds_and_diffuse() {
    let odf = sta_odf::resolve("planet", &mut |_| Some(
        "groundTextureName = rock\natmosphereTextureName = clouds\nSTA64_groundBump = terrain\nSTA64_groundLight = shade\nSTA64_groundEmissive = lava\nSTA64_groundSpecular = ice".into()
    )).unwrap();
    let keys = PlanetKeys::from_odf(&odf);
    assert_eq!(keys.ground_texture, "rock");
    assert_eq!(keys.atmosphere_texture, "clouds");
    assert_eq!(keys.ground_maps, ["terrain", "shade", "lava", "ice"]);
    assert!(PlanetKeys::clouds_only().ground_maps.iter().all(String::is_empty));
}

#[test]
fn ground_alpha_glow_is_off_unless_the_key_says_one() {
    let keys = |text: &str| PlanetKeys::from_odf(&sta_odf::resolve("planet", &mut |_| Some(text.into())).unwrap());
    assert!(!keys("groundTextureName = rock").ground_alpha_glow, "absent: off");
    assert!(!keys("STA64_groundAlphaGlow = 0").ground_alpha_glow);
    assert!(!keys("STA64_groundAlphaGlow = maybe").ground_alpha_glow, "not a flag: off");
    assert!(keys("STA64_groundAlphaGlow = 1").ground_alpha_glow);
    assert!(keys("STA64_groundAlphaGlow = true").ground_alpha_glow);
    assert!(!PlanetKeys::clouds_only().ground_alpha_glow);
}
