//! Profile detection, the per-profile defaults table and feature overrides
//! (CON-05). [`Profile`] and [`Features`] are the S5 seam types in
//! `features.rs`; this file gives them behaviour.
//!
//! # Detection ([`Profile::detect`], [`Profile::detect_with_source`])
//!
//! Layers are the mounted [`Vfs`] layers, top-most (child mod) first; the
//! last one is normally `Data`. The first step that matches wins
//! (`docs/FO_PROFILE_DETECTION.md`):
//!
//! 1. **Layer declarations.** On each layer, check `manifest.toml` (loose or in a
//!    root `.sta`) for `profile`, then `info.ini` for `[Mod] Profile`, then
//!    `[Mod] AssetVersion` for a defined range (see [`Profile::from_asset_version`]).
//!    A child can override the behaviour of a parent whose assets it uses.
//!    When an `AssetVersion` of a `HOSTED_BY_ROOTS` range decides and the host
//!    install is Roots (`roots_host`), the profile is Roots': the
//!    original engine never picks rules by that number.
//! 2. **Armada I layout.** Any layer holds a `.zfs` archive. (An `addon/`
//!    directory is not a signature: Armada II and FO ship one too, and a
//!    real FO Roots install detected as Armada I on it.)
//! 3. **Host base `Data/info.ini`.** For a mount with no declared numeric
//!    `AssetVersion`, the install's base `Data/info.ini` is read for its
//!    `[Mod] Name`, then for an `AssetVersion` that declares Roots, even when
//!    D6 does not mount `Data` under a `standalone` mod. It is never mounted
//!    or merged.
//! 4. **`Data/packages.ini`.** `[FleetOps] Version=` of the host `Data`
//!    is recorded in [`Detection::fleetops_version`]. A major number of 3
//!    (3.2.7 on Fleet Operations 3.x and Dominion War, which have no
//!    `info.ini`) selects [`Profile::Fo3`] (CON-44, D5); the Roots install's
//!    own file says 4.0.0 and selects nothing by itself; it only identifies a
//!    Roots host for step 1.
//!    An early 3.0/3.1 host without either base INI can identify itself by matching
//!    release and credits titles before the generic layout heuristics.
//!
//! 5. **Fleet Operations heuristics.** Any layer whose `info.ini` `Name`
//!    contains `fleet op`/`fleetop`/`fo4`/`fo 4`, including `Data`; a non-Data
//!    layer's folder name with that signature; or the existing
//!    `mmm_loader.dll` (FO's mission loader) hints at a mod layer or above
//!    `Data`.
//! 6. **Stock Armada II.** Any other install: a `Data` layer, or a plain game
//!    folder with an `odf/` directory, `ODF.fpq` or `Armada2.exe`, possibly
//!    with mods that match nothing above.
//! 7. **Native.** No `Data` layer and nothing matched (also the fallback for
//!    unknown or custom content).
//!
//! [`Detection`] reports which step and which file decided. Malformed versions
//! and conflicting declarations in the deciding layer warn without stopping the load.
//!
//! The FO and A1 signatures are heuristics from the documented layouts.
//! Content-selection checks, including the install-gated test, do not prove
//! original-game runtime compatibility.
//!
//! # Precedence ([`resolve_features`])
//!
//! profile defaults < mod overrides (`[Features]` of `info.ini`, child mod
//! over parent) < per-ODF overrides (`Feature_<name>` keys). Each source is an
//! [`Overrides`]; later sources win per feature.
//!
//! Hookup: `ContentDb::load` calls `Profile::detect_with_source(vfs)` and
//! `Overrides::from_vfs(vfs)`; db-wide features are
//! `resolve_features(profile, &[&mod_ov])`, and a def's own are
//! `resolve_features(profile, &[&mod_ov, &Overrides::from_odf_keys(..)])`,
//! stored in `UnitDef::features` / `WeaponDef::features`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sta_vfs::Vfs;

use crate::Warning;
use crate::features::{Features, Profile};

/// Profile names as written in `info.ini` (`Profile=`) and `.sta` manifests.
const PROFILE_NAMES: &[(&str, Profile)] = &[
    ("native", Profile::Native),
    ("sta64", Profile::Native),
    ("fo4", Profile::Fo4),
    ("fo", Profile::Fo4),
    ("roots", Profile::Fo4),
    ("janb", Profile::Fo4),
    ("janbengineedits", Profile::Fo4),
    ("fleetops4", Profile::FleetOps4),
    ("fleetoperations4", Profile::FleetOps4),
    ("fo3", Profile::Fo3),
    ("fo327", Profile::Fo3),
    ("fleetops3", Profile::Fo3),
    ("sta2", Profile::Sta2Classic),
    ("sta2classic", Profile::Sta2Classic),
    ("sta1", Profile::Sta1Classic),
    ("sta1classic", Profile::Sta1Classic),
];

struct LayerInfo {
    file: PathBuf,
    ini: Ini,
    asset_version: Option<u32>,
}

/// Earlier Fleet Operations asset versions hosted by the Roots engine (ADR 0006).
const HOSTED_BY_ROOTS: &[Profile] = &[Profile::FleetOps4, Profile::Fo3];

/// [`Profile::ALL`] from the one list below, which the compiler checks: a new profile does not
/// compile until it is in it.
macro_rules! every_profile {
    ($($profile:ident),+ $(,)?) => {
        impl Profile {
            /// Every profile, for tables and tests.
            pub const ALL: [Profile; [$(Profile::$profile),+].len()] = [$(Profile::$profile),+];
        }

        const _: fn(Profile) = |profile| match profile {
            $(Profile::$profile => {})+
        };
    };
}

every_profile!(Native, Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic);

/// Groups of games. Each is a full match, so that a new profile is decided here and not by a default.
/// `tools/profile_guard.py` lists them (`FAMILIES`).
impl Profile {
    /// Armada II and every game built on its engine.
    pub fn is_armada2(self) -> bool {
        match self {
            Self::Sta2Classic | Self::Fo3 | Self::FleetOps4 | Self::Fo4 => true,
            Self::Sta1Classic | Self::Native => false,
        }
    }

    /// The game runs a Fleet Operations hook. Every hook build (3.x, Evolution, Roots) reads the
    /// same Fleet Operations craft and weapon keys: each has its string and a code reference in all
    /// three hooks (read from the hooks, static). Rules a hook build changes stay per profile.
    pub fn has_fo_hook(self) -> bool {
        match self {
            Self::Fo3 | Self::FleetOps4 | Self::Fo4 => true,
            Self::Sta1Classic | Self::Sta2Classic | Self::Native => false,
        }
    }

    /// Fleet Operations 4 or Roots, which is built on it.
    pub fn is_fleet_ops4_family(self) -> bool {
        match self {
            Self::FleetOps4 | Self::Fo4 => true,
            Self::Sta1Classic | Self::Sta2Classic | Self::Fo3 | Self::Native => false,
        }
    }

    /// One of the two Armada games without a Fleet Operations hook.
    pub fn is_stock_armada(self) -> bool {
        match self {
            Self::Sta1Classic | Self::Sta2Classic => true,
            Self::Fo3 | Self::FleetOps4 | Self::Fo4 | Self::Native => false,
        }
    }

    /// An original game or a build of one, whose rules STA64 follows, as opposed to STA64's own.
    pub fn is_original_game(self) -> bool {
        match self {
            Self::Sta1Classic | Self::Sta2Classic | Self::Fo3 | Self::FleetOps4 | Self::Fo4 => true,
            Self::Native => false,
        }
    }
}

impl Profile {
    /// Stable lower-case key used in saves and content hashes.
    pub fn name(self) -> &'static str {
        match self {
            Profile::Native => "native",
            Profile::Fo4 => "fo4",
            Profile::FleetOps4 => "fleetops4",
            Profile::Fo3 => "fo3",
            Profile::Sta2Classic => "sta2classic",
            Profile::Sta1Classic => "sta1classic",
        }
    }

    /// The behaviour profile selected by `[Mod] AssetVersion` in `info.ini`.
    pub fn from_asset_version(version: u32) -> Option<Self> {
        match version / 10_000 {
            0 => None,
            1 => Some(Self::Sta1Classic),
            2 => Some(Self::Sta2Classic),
            3 => Some(Self::Fo3),
            4 => Some(Self::FleetOps4),
            5 => Some(Self::Fo4),
            _ => Some(Self::Native),
        }
    }

    /// Human-readable behaviour profile name.
    pub fn behaviour_name(self) -> &'static str {
        match self {
            Self::Sta1Classic => "Star Trek Armada I",
            Self::Sta2Classic => "Star Trek Armada II",
            Self::Fo3 => "Fleet Operations 3",
            Self::FleetOps4 => "Fleet Operations 4",
            Self::Fo4 => "Jan_B Engine Edits",
            Self::Native => "STA64",
        }
    }

    /// Parse a profile name; ignores case, spaces, `_` and `-`
    /// (`"STA2 Classic"`, `"sta2_classic"`).
    pub fn from_name(s: &str) -> Option<Profile> {
        let k: String = s.chars().filter(|c| !matches!(c, ' ' | '_' | '-')).collect::<String>().to_ascii_lowercase();
        PROFILE_NAMES.iter().find(|(n, _)| *n == k).map(|(_, p)| *p)
    }

    /// The play-physics file (CON-52): the one physics ODF whose integrator
    /// keys every steered Armada I craft flies by (the executable names it
    /// `fastphys.odf`). `None` for the other profiles, which have no such
    /// model. A mod overrides the file by layering one of the same name.
    pub fn play_physics_file(self) -> Option<&'static str> {
        (self == Profile::Sta1Classic).then_some("fastphys")
    }

    /// Total station build jobs, including the active head (SIM-20).
    /// Original A1 uses five; stock A2 and FO use ten. Native retains
    /// STA64's five-job policy. A producer ODF can override every default.
    pub fn build_queue_limit(self) -> u32 {
        match self {
            Profile::Native | Profile::Sta1Classic => 5,
            Profile::Fo4 | Profile::FleetOps4 | Profile::Fo3 | Profile::Sta2Classic => 10,
        }
    }

    /// The defaults table: which rule switches this profile turns on.
    ///
    /// First-pass values from docs/NATIVE_FEATURES.md (Source and Profile
    /// columns); tune per row as the sims land. Every row is pinned by a test.
    pub fn features(self) -> Features {
        let off = Features::default();
        match self {
            // Most of what STA64 implements (not the stock engine rules, nor
            // `crew_loss_on_hit`), except A1 compatibility.
            Profile::Native => Features {
                weapon_damage_controls: true,
                point_defense_cycles: true,
                fire_arcs: true,
                directional_shields: true,
                energy_systems: true,
                turrets: true,
                team_change_weapons: true,
                extra_resources: true,
                officer_capacity: true,
                multi_yard_builds: true,
                construction_rigs: true,
                upgrade_pods: true,
                hybrid_yards: true,
                breeders: true,
                collective_xp: true,
                squadrons: true,
                station_rotation: true,
                wreckage: true,
                craft_identity: true,
                cheats: true,
                a1_compat: false,
                pay_on_queue: true,
                ..off
            },
            Profile::FleetOps4 | Profile::Fo4 => {
                let roots = self == Profile::Fo4;
                Features {
                    warp_gates: true,
                    weapon_damage_controls: true,
                    point_defense_cycles: true,
                    // The stock point-defence laser's energy toggle: FO 4 off Roots runs the
                    // stock routine (the hook only moves the object's allocation; read from the
                    // executable and the hook, static). The FO data's own ordnance-defence class
                    // has its own path in `sta_sim` (`combat::pd`), under this profile only.
                    // Roots changes the laser's code (shot delay obeyed; `pd_debt_timer`).
                    pd_energy: true,
                    pd_debt_timer: roots,
                    turrets: true,
                    extra_resources: true,
                    officer_capacity: true,
                    multi_yard_builds: true,
                    construction_rigs: true,
                    weapon_shot_timing: true,
                    start_fire_hold: true,
                    // SIM-39: the hook retains the stock casualty code.
                    crew_loss_on_hit: true,
                    // Use the stock A2 fallback for these conflicts in the FO4
                    // profile until independent FO4 measurements are available.
                    attack_buffer_roots: roots,
                    attack_opportunity_fire: roots,
                    attack_combat_speed: !roots,
                    builder_hold_fire: !roots,
                    target_score: true,
                    idle_assist: true,
                    assist_high_autonomy_only: roots,
                    assist_on_ally_fire: !roots,
                    // SIM-46: Roots' transport attack (WORKPLAN row; not measured).
                    transport_attack_by_weld: roots,
                    // Stock A2 engine rules that both FO 4 engines leave unchanged (read from
                    // the executable and the hook, static: the routine is the stock one in
                    // both executables and the hook does not patch the rule): the target rows
                    // of `damageBase` (Roots adds a damage multiplier on top, not implemented),
                    // the target masks (the hook adds the `validTargets` gate before
                    // them), the beam's damage at the end of its life, the torpedo
                    // flight, the warp ramp and gate, routing round warp-suppression fields,
                    // the empty shield's hold and the engines-off coast. FO's own `unibeam`
                    // and `unitorpedo` classes keep the stock beam and missile routines too;
                    // STA64 flies `unitorpedo` by the torpedo flight and lands `unibeam` at
                    // the end of its life.
                    weapon_target_damage: true,
                    weapon_target_masks: true,
                    beam_damage_at_end: true,
                    ordnance_flight: true,
                    warp_shape: true,
                    warp_routing: true,
                    shield_zero_hold: true,
                    engines_off_drift: true,
                    // The hook patches the smooth controller's braking to a stop (read from
                    // the hook, static).
                    brake_accel: true,
                    // #1772 batch 4 rules measured on stock Armada II; both FO 4 engines keep the
                    // routines (read from the executables and the hook, static). The hook's
                    // Fleet Operations cloak with its weapons on keeps its cloak on attack.
                    fire_reach_radii: true,
                    special_order_approach: true,
                    attack_decloaks: true,
                    // The hit roll: the hook keeps the stock routine and the Roots executable
                    // rewrites it around `hitChanceMod` (read from the executable, static);
                    // `sta_sim::combat::hit_roll` has both. The dying phase: Roots' executable
                    // keeps the stock routine with its own lengths and a `southBuffer` test in the
                    // moving branch (read from the executable, static); `sta_sim::combat::dying`
                    // has both.
                    weapon_hit_roll: true,
                    // The crew reload factor: the stock routine scales the hook's own base
                    // delay (read from the executable and the hook, static).
                    crew_weapon_delay: true,
                    dying_phase: true,
                    ..off
                }
            }
            // FO 3.2.7 (CON-44, D5). Each bit from the 3.2.7 and Dominion War
            // installs, with its evidence grade:
            // - Engine rules measured on stock A2 (`turrets`, `weapon_shot_timing`,
            //   `start_fire_hold`, `crew_loss_on_hit`, and SIM-36's
            //   `attack_combat_speed`, `builder_hold_fire`, `target_score`,
            //   `idle_assist`, `assist_on_ally_fire`) keep the stock value: the
            //   engine the 3.x launcher loads (`Data/Armada2.ldl`) is the stock
            //   executable with small differences (read from the executable,
            //   static). `FleetOpsHook.dll` patches nothing on the casualty path
            //   (read from the executable, static); no Roots rule (`pd_energy`,
            //   `pd_debt_timer`, the Roots attack and assist bits) is assumed.
            // - `point_defense_cycles` on: the 3.2.7 PD weapons are FO's own
            //   `ordnancedefenseweapon` class (read from data); their timing is
            //   not measured on 3.2.7.
            // - `extra_resources` on: ODFs of both installs charge latinum, metal
            //   and biomatter slots in thousands of units, stock in tens (read
            //   from data). `multi_yard_builds` on: `buildyard` class ODFs and
            //   `builditem*` availability keys, which stock lacks (read from data).
            // - `officer_capacity`, `construction_rigs` stay at the stock value
            //   (off): the keys the data offers (`MP_OFFICER_LIMIT`, the
            //   `constructionrig` class) are stock A2's too, so they do not tell
            //   3.2.7 apart; not measured.
            // - `weapon_damage_controls`: no key of the 3.2.7 data names it; not
            //   measured, off. `pay_on_queue`: its ODF key is absent, off.
            // - Later engine rules measured on stock A2 keep their stock value too, for the
            //   same reason (read from the executable, static: the routines are
            //   byte-identical in the 3.x engine and the FO hook does not patch them):
            //   the hit roll, the target rows of `damageBase`, the target masks, the dying
            //   phase, the beam's damage at the end of its life, the torpedo flight, the
            //   warp ramp and gate, routing round warp-suppression fields, the empty
            //   shield's hold and the engines-off coast. FO's own `unibeam` and
            //   `unitorpedo` classes keep the stock beam and missile routines; STA64 flies
            //   `unitorpedo` by the torpedo flight and lands `unibeam` at the end of its life.
            // - `pd_energy`: the stock laser's routine is unchanged, and the hook's own
            //   ordnance-defence class is the one of FO 4 (read from the hooks, static).
            Profile::Fo3 => Features {
                turrets: true,
                point_defense_cycles: true,
                pd_energy: true,
                weapon_shot_timing: true,
                start_fire_hold: true,
                crew_loss_on_hit: true,
                extra_resources: true,
                multi_yard_builds: true,
                attack_combat_speed: true,
                builder_hold_fire: true,
                target_score: true,
                idle_assist: true,
                assist_on_ally_fire: true,
                weapon_hit_roll: true,
                weapon_target_damage: true,
                weapon_target_masks: true,
                crew_weapon_delay: true,
                dying_phase: true,
                beam_damage_at_end: true,
                ordnance_flight: true,
                warp_shape: true,
                warp_gates: true,
                warp_routing: true,
                shield_zero_hold: true,
                engines_off_drift: true,
                // The hook patches the smooth controller's braking to a stop (read from the
                // hook, static).
                brake_accel: true,
                // #1772 batch 4 rules measured on stock Armada II; the 3.x engine keeps the
                // routines (read from the executable and the hook, static).
                fire_reach_radii: true,
                special_order_approach: true,
                attack_decloaks: true,
                ..off
            },
            // Stock A2: toggled point defence, turrets and original shot timing.
            Profile::Sta2Classic => Features {
                shield_zero_hold: true,
                beam_damage_at_end: true,
                warp_gates: true,
                dying_phase: true,
                engines_off_drift: true,
                warp_shape: true,
                ordnance_flight: true,
                warp_routing: true,
                turrets: true,
                point_defense_cycles: true,
                pd_energy: true,
                weapon_shot_timing: true,
                start_fire_hold: true,
                crew_loss_on_hit: true,
                // SIM-36: stock A2's attack approach and construction ships.
                attack_combat_speed: true,
                builder_hold_fire: true,
                target_score: true,
                idle_assist: true,
                assist_on_ally_fire: true,
                weapon_hit_roll: true,
                weapon_target_damage: true,
                weapon_target_masks: true,
                crew_weapon_delay: true,
                // Measured on the stock Armada II bench (#1772 batch 4): weapon reach with both
                // radii, a special ordered out of reach closes in, an attack order decloaks.
                fire_reach_radii: true,
                special_order_approach: true,
                attack_decloaks: true,
                ..off
            },
            // A1: its own class labels, health model, officers and destruction sequence.
            // `warp_routing` is ignored on purpose: Armada I has no warp-suppression fields (no
            // such keys or code; read from the executable, static). The other stock A2 rules are
            // not compared with Armada I's executable yet, so they stay off (not compared yet);
            // its beams land at the end of their life and its coast is its own rule, both by
            // profile.
            // The crew reload factor is the same rule as stock Armada II's (read from the executable,
            // static). The empty-pool hold holds its single health pool (measured on the original).
            Profile::Sta1Classic => Features { officer_capacity: true, a1_compat: true, crew_loss_on_hit: true, dying_phase: true, ordnance_flight: true, crew_weapon_delay: true, shield_zero_hold: true, ..off },
        }
    }

    /// Choose once for the mounted bank. A shell or language change alone
    /// cannot enable the Armada I add-on lookup.
    pub fn sound_lookup(self) -> sta_assets::audio::SoundLookup {
        use sta_assets::audio::SoundLookup;
        if self == Self::Sta1Classic { SoundLookup::ArmadaOne } else { SoundLookup::Standard }
    }

    /// Detect the profile of a mounted install; see the module docs for the
    /// rule list. [`detect_with_source`](Profile::detect_with_source) also
    /// says which step and file decided.
    pub fn detect(vfs: &Vfs) -> Profile {
        Profile::detect_with_source(vfs).profile
    }

    /// [`detect`](Profile::detect) with the deciding step and file, the
    /// `packages.ini` version and the warnings.
    pub fn detect_with_source(vfs: &Vfs) -> Detection {
        let layers = vfs.layers();
        let mut warnings = Vec::new();

        let infos: Vec<_> = layers
            .iter()
            .map(|layer| {
                let (file, bytes) = read_layer_info(layer)?;
                let text = crate::strings::decode_text(&bytes);
                let asset_version = match sta_vfs::mods::Ini::parse(&text).asset_version() {
                    Some(Ok(version)) => Some(version),
                    Some(Err(raw)) => {
                        warnings.push(Warning::new(file.display().to_string(), format!("AssetVersion {raw:?} is not a whole number; ignored")));
                        None
                    }
                    None => None,
                };
                Some(LayerInfo { file, ini: Ini::parse(&text), asset_version })
            })
            .collect();

        // The host install's base Data folder, mounted or not (D6 decides
        // what is mounted; this only reads two files from it).
        let host_data = host_data_dir(vfs);
        let fleetops_version = host_data.and_then(read_fleetops_version);

        let mut note = None;
        let (profile, step, file, detail) = Profile::decide(layers, &infos, host_data, &mut warnings, &mut note);
        Detection { profile, step, file, detail, fleetops_version, warnings, note }
    }

    fn decide(
        layers: &[sta_vfs::Layer],
        infos: &[Option<LayerInfo>],
        host_data: Option<&Path>,
        warnings: &mut Vec<Warning>,
        note: &mut Option<String>,
    ) -> (Profile, DetectStep, Option<PathBuf>, String) {
        // Layer priority comes first, then the declaration priority within a layer.
        for (layer, info) in layers.iter().zip(infos) {
            let info = info.as_ref();
            let explicit = manifest_profile(&layer.root)
                .map(|p| (p, find_ci(&layer.root, "manifest.toml"), "manifest profile"))
                .or_else(|| {
                    let info = info?;
                    let p = info.ini.get("mod", "profile").and_then(Profile::from_name)?;
                    Some((p, Some(info.file.clone()), "[mod] Profile"))
                });
            let asset = info.and_then(|info| Some((info.asset_version?, &info.file)));

            if let Some((profile, file, key)) = explicit {
                if let Some((version, path)) = asset
                    && let Some(declared) = Profile::from_asset_version(version)
                    && declared != profile
                    // In a Roots install that number selects the Roots rules too.
                    && !(profile == Profile::Fo4 && HOSTED_BY_ROOTS.contains(&declared) && host_data.and_then(roots_host).is_some())
                {
                    warnings.push(Warning::new(
                        path.display().to_string(),
                        format!(
                            "AssetVersion {version} selects {}. The explicit profile selects {} and takes precedence",
                            declared.behaviour_name(),
                            profile.behaviour_name()
                        ),
                    ));
                }
                return (profile, DetectStep::Explicit, file, format!("{key} = {}", profile.name()));
            }
            if let Some((version, path)) = asset
                && let Some(profile) = Profile::from_asset_version(version)
            {
                if HOSTED_BY_ROOTS.contains(&profile)
                    && let Some(host) = host_data.and_then(roots_host)
                {
                    *note = Some(format!(
                        "AssetVersion {version} is lower than this Roots install's {host}. The mod runs with the Roots rules, as in the original; set AssetVersion={host}, or Profile= for other rules"
                    ));
                    return (Profile::Fo4, DetectStep::RootsHost, Some(path.clone()), format!("AssetVersion = {version}, host is Roots"));
                }
                return (profile, DetectStep::AssetVersion, Some(path.clone()), format!("AssetVersion = {version}"));
            }
        }
        // 2. Armada I layout.
        for l in layers {
            if !l.zfs.is_empty() || has_zfs_file(&l.root) {
                return (Profile::Sta1Classic, DetectStep::Zfs, Some(l.root.clone()), "a .zfs archive".into());
            }
        }
        // The host's base Data/info.ini, for its name or a Roots AssetVersion:
        // a fallback for a mod that states no AssetVersion.
        if infos.iter().flatten().all(|info| info.asset_version.is_none())
            && let Some(data) = host_data
            && let Some(p) = find_ci(data, "info.ini")
        {
            if let Some(ini) = read_info(data)
                && let Some(name) = ini.get("mod", "name").filter(|n| looks_like_fo(n))
            {
                return (Profile::Fo4, DetectStep::HostBaseInfo, Some(p), format!("host base [mod] Name = {name}"));
            }
            if host_explicit_profile(data).is_none_or(|profile| profile == Profile::Fo4)
                && let Some(version) = roots_host_version(data)
            {
                return (Profile::Fo4, DetectStep::HostBaseInfo, Some(p), format!("host base AssetVersion = {version}"));
            }
        }
        // `Data/packages.ini` `[FleetOps] Version=3.x`: the FO 3.x engine
        // (CON-44). The Roots host says 4.x and selects nothing here.
        if let Some(data) = host_data
            && let Some(v) = read_fleetops_version(data).filter(|v| fleetops_major(v) == Some(3))
            && let Some(p) = find_ci(data, "packages.ini")
        {
            return (Profile::Fo3, DetectStep::PackagesIni, Some(p), format!("[FleetOps] Version = {v}"));
        }
        if let Some((file, version)) = host_data.and_then(early_fo3_host) {
            return (Profile::Fo3, DetectStep::HostReleaseTitle, Some(file),
                format!("host release title {version} and Fleet Operations title in Data/Credits.txt"));
        }
        // Fleet Operations heuristics, then stock Armada II or Native.
        let mut has_data = false;
        for (l, info) in layers.iter().zip(infos) {
            if let Some(info) = info
                && let Some(name) = info.ini.get("mod", "name").filter(|name| looks_like_fo(name))
            {
                return (Profile::Fo4, DetectStep::Heuristic, Some(info.file.clone()), format!("[mod] Name = {name}"));
            }
            if l.name.eq_ignore_ascii_case("data") {
                has_data = true;
                if l.root.parent().is_some_and(|r| has_child(r, "mmm_loader.dll", false)) {
                    return (Profile::Fo4, DetectStep::Heuristic, l.root.parent().map(|r| r.join("mmm_loader.dll")), "mmm_loader.dll beside Data".into());
                }
                continue;
            }
            if has_child(&l.root, "odf", true) || has_child(&l.root, "odf.fpq", false) || has_child(&l.root, "armada2.exe", false) {
                has_data = true;
            }
            if looks_like_fo(&l.name) {
                return (Profile::Fo4, DetectStep::Heuristic, Some(l.root.clone()), format!("layer folder name {:?}", l.name));
            }
            if has_child(&l.root, "mmm_loader.dll", false) {
                return (Profile::Fo4, DetectStep::Heuristic, Some(l.root.join("mmm_loader.dll")), "mmm_loader.dll in the layer".into());
            }
        }
        if has_data {
            (Profile::Sta2Classic, DetectStep::Heuristic, None, "Armada II layout".into())
        } else {
            (Profile::Native, DetectStep::Heuristic, None, "nothing matched".into())
        }
    }
}

/// First `AssetVersion` in the Jan_B Engine Edits range.
pub const ROOTS_ASSET_VERSION: u32 = 50_000;

/// Which detection step decided; see the module docs for the order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectStep {
    /// A `Profile` in a `manifest.toml` or `info.ini`.
    Explicit,
    /// An Armada I `.zfs` archive.
    Zfs,
    /// A layer's own `AssetVersion`.
    AssetVersion,
    /// A layer's own `AssetVersion` of an older Fleet Operations range, in a Roots install.
    RootsHost,
    /// A fallback from the host install's base `Data/info.ini`: its name or a Roots `AssetVersion`.
    HostBaseInfo,
    /// `[FleetOps] Version=3.x` in the host `Data/packages.ini`.
    PackagesIni,
    /// Matching early Fleet Operations release and base credits titles.
    HostReleaseTitle,
    /// The existing layout, name and folder heuristics, and the fallbacks.
    Heuristic,
}

/// What [`Profile::detect_with_source`] found and how.
#[derive(Debug, Clone, PartialEq)]
pub struct Detection {
    pub profile: Profile,
    pub step: DetectStep,
    /// The file (or archive/folder) that decided; `None` for a fallback.
    pub file: Option<PathBuf>,
    /// What was read there, e.g. `AssetVersion = 50000`.
    pub detail: String,
    /// `[FleetOps] Version=` of the host `Data/packages.ini` (3.2.7 on the
    /// FO 3.x and Dominion War installs); a 3.x value selects `Fo3`.
    pub fleetops_version: Option<String>,
    /// Load warnings for malformed versions or conflicting declarations.
    pub warnings: Vec<Warning>,
    /// A hint for the modder, for the start-up log only (not a load warning).
    pub note: Option<String>,
}

impl std::fmt::Display for Detection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({:?}: {}", self.profile.behaviour_name(), self.step, self.detail)?;
        if let Some(p) = &self.file {
            write!(f, "; {}", p.display())?;
        }
        if let Some(v) = &self.fleetops_version {
            write!(f, "; packages.ini [FleetOps] Version={v}")?;
        }
        write!(f, ")")
    }
}

/// `[FleetOps] Version=` of `<data>/packages.ini`, if it reads and looks like
/// a version (starts with a digit).
fn read_fleetops_version(data: &Path) -> Option<String> {
    let ini = read_ini_named(data, "packages.ini")?;
    ini.get("fleetops", "version").filter(|v| v.starts_with(|c: char| c.is_ascii_digit())).map(str::to_owned)
}

/// The early retail releases have neither host INI. Read only the headers:
/// later references to a game in release notes and acknowledgements are common.
fn early_fo3_host(data: &Path) -> Option<(PathBuf, String)> {
    use std::io::Read;
    fn header(path: &Path) -> Option<String> {
        if !path.is_file() {
            return None;
        }
        let mut bytes = Vec::new();
        std::fs::File::open(path).ok()?.take(1024).read_to_end(&mut bytes).ok()?;
        Some(crate::strings::decode_text(&bytes))
    }

    let root = data.parent()?;
    if find_ci(data, "packages.ini").is_some() || find_ci(data, "info.ini").is_some()
        || host_explicit_profile(data).is_some() || has_child(root, "mmm_loader.dll", false)
    {
        return None;
    }
    let file = find_ci(root, "FOreadme.txt")?;
    let readme = header(&file)?;
    let title = readme.trim_start_matches('\u{feff}').lines().map(str::trim)
        .find(|line| !line.is_empty() && !line.bytes().all(|b| b == b'_'))?;
    let version = title.strip_prefix("Fleet Operations Version ")?.split_once(" - ")?.0;
    let mut numbers = version.split('.');
    if numbers.next() != Some("3") || !matches!(numbers.next(), Some("0" | "1"))
        || numbers.next().is_some_and(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
        || numbers.next().is_some()
    {
        return None;
    }
    let credits = header(&find_ci(data, "Credits.txt")?)?;
    let game = credits.trim_start_matches('\u{feff}').lines().map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('@'))?;
    game.eq_ignore_ascii_case("Fleet Operations").then(|| (file, version.to_owned()))
}

/// The major number of a `[FleetOps] Version=` text (`3.2.7` gives 3).
fn fleetops_major(v: &str) -> Option<u32> {
    v.split('.').next()?.trim().parse().ok()
}

fn find_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir).ok()?.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name)).map(|e| e.path())
}

/// A file `<folder>/<name>` of the original game's own folder, the one that holds the mounted `Data`; any
/// letter case. The engine opens its data there too, but STA64 mounts only `Data` and the mods, so this is for
/// single files the engine itself asks for by name. `None` for a flat install (its folder is the mount).
pub fn game_folder_file(vfs: &Vfs, folder: &str, name: &str) -> Option<PathBuf> {
    let game = host_data_dir(vfs)?.parent()?;
    find_ci(&find_ci(game, folder)?, name).filter(|p| p.is_file())
}

fn host_data_dir(vfs: &Vfs) -> Option<&Path> {
    if vfs.is_flat_install() {
        return None;
    }
    vfs.layers().iter().find_map(|layer| {
        if layer.name.eq_ignore_ascii_case("data") {
            return Some(layer.root.as_path());
        }
        let mods = layer.root.parent().filter(|m| m.file_name().is_some_and(|name| name.eq_ignore_ascii_case("mods")))?;
        mods.parent().filter(|data| data.file_name().is_some_and(|name| name.eq_ignore_ascii_case("data")))
    })
}

/// The `AssetVersion` of a Roots host: the number its base `Data/info.ini` states, else, when a mod
/// replaced that file, the first Roots number if `Data/packages.ini` gives Fleet Operations' major
/// version as 4 (the other Fleet Operations engines say 3; read from data). The name is not used: the
/// matcher also fits other Fleet Operations installs. A base that names another profile is not Roots.
fn roots_host(data: &Path) -> Option<u32> {
    if host_explicit_profile(data).is_some_and(|profile| profile != Profile::Fo4) {
        return None;
    }
    roots_host_version(data)
        .or_else(|| (fleetops_major(&read_fleetops_version(data)?) == Some(4)).then_some(ROOTS_ASSET_VERSION))
}

/// The `AssetVersion` of the host's base `Data/info.ini`, if it is in the Roots range.
fn roots_host_version(data: &Path) -> Option<u32> {
    let text = crate::strings::decode_text(&std::fs::read(find_ci(data, "info.ini")?).ok()?);
    let version = sta_vfs::mods::Ini::parse(&text).asset_version()?.ok()?;
    (Profile::from_asset_version(version) == Some(Profile::Fo4)).then_some(version)
}

/// The profile the host's base `Data` names itself, as on any layer.
fn host_explicit_profile(data: &Path) -> Option<Profile> {
    manifest_profile(data).or_else(|| read_info(data)?.get("mod", "profile").and_then(Profile::from_name))
}

/// The `profile` of a layer's `manifest.toml`.
fn manifest_profile(root: &Path) -> Option<Profile> {
    let manifest = sta_vfs::manifest::Manifest::parse(&sta_vfs::manifest::manifest_text(root)?).ok()?;
    manifest.profile.as_deref().and_then(Profile::from_name)
}

/// Use the loose metadata first, then the first mounted root `.sta` with
/// `info.ini`, following the mod chain's metadata lookup.
fn read_layer_info(layer: &sta_vfs::Layer) -> Option<(PathBuf, Vec<u8>)> {
    if let Some(file) = find_ci(&layer.root, "info.ini")
        && let Ok(bytes) = std::fs::read(&file)
    {
        return Some((file, bytes));
    }
    let (file, archive, entry) = layer.sta.iter()
        .find_map(|(file, archive)| archive.find("info.ini").map(|entry| (file, archive, entry)))?;
    Some((file.clone(), archive.read(entry).ok()?))
}

/// A built-in A2FO module follows the most specific active list and all
/// required/rejected entries. An installed core supplies legacy load-all mode.
/// Selection expresses policy only. It does not prove that a native consumer
/// is present or that any code ran. The inventory uses this same decision.
pub fn a2fo_module_selected(vfs: &Vfs, name: &str) -> bool {
    let mut active = None;
    let (mut required, mut rejected) = (false, false);
    let unmounted_data = host_data_dir(vfs).filter(|&data| !vfs.layers().iter().any(|layer| layer.root == data));
    let base_info = unmounted_data.and_then(|data| std::fs::read(find_ci(data, "info.ini")?).ok());
    let layer_infos = vfs.layers().iter().rev().filter_map(|layer| read_layer_info(layer).map(|(_, bytes)| bytes));
    for bytes in base_info.into_iter().chain(layer_infos) {
        let ini = sta_vfs::mods::Ini::parse(&crate::strings::decode_text(&bytes));
        if !ini.sections().any(|name| name == "modules") {
            continue;
        }
        required |= ini.requires_module(name);
        rejected |= ini.names_module("reject", name);
        active = Some(ini.names_module("active", name));
    }
    // A2FOExtensions discovers unmanaged plugins at the host, never in
    // Data/Mods/<mod>. A standalone mount can still have a host Data folder.
    !rejected && (required || active.unwrap_or_else(|| {
        let Some(root) = host_data_dir(vfs).or_else(|| vfs.layers().last().map(|l| l.root.as_path())) else {
            return false;
        };
        find_ci(root, "A2FOExtensions.dll").is_some_and(|file| file.is_file())
            || find_ci(root, "modules").and_then(|dir| find_ci(&dir, &format!("{name}.dll"))).is_some_and(|file| file.is_file())
    }))
}

/// MultiYardBuild is an explicit mod opt-in, separate from multi-slot production.
pub(crate) fn yard_routing(vfs: &Vfs) -> bool {
    if !a2fo_module_selected(vfs, "A2FOMultiYardBuild") {
        return false;
    }
    let mut enabled = false;
    for layer in vfs.layers().iter().rev() {
        let Some((_, bytes)) = read_layer_info(layer) else { continue };
        let info = sta_vfs::mods::Ini::parse(&crate::strings::decode_text(&bytes));
        if let Some(value) = info.get("mod", "MultiYardBuild") {
            match value.trim() {
                "1" => enabled = true,
                "0" => enabled = false,
                _ => return false,
            }
        }
    }
    enabled
}

fn a2fo_control_number(vfs: &Vfs, module: &str, section: &str, setting: &str) -> Option<f32> {
    if !Profile::detect(vfs).is_armada2() || !a2fo_module_selected(vfs, module) {
        return None;
    }
    let root = host_data_dir(vfs).or_else(|| vfs.layers().last().map(|layer| layer.root.as_path()))?;
    let path = find_ci(root, &format!("{module}.ini"))?;
    let bytes = std::fs::read(path).ok()?;
    let ini = sta_vfs::mods::Ini::parse(&crate::strings::decode_text(&bytes));
    if ini.get(section, "Enabled")?.trim() != "1" {
        return None;
    }
    let value = ini.get(section, setting)?;
    if value.len() >= 63 {
        return None;
    }
    value.trim().parse::<f32>().ok()
}

/// Optional global view-distance floor from the A2FO extension's host INI.
pub fn a2fo_view_distance(vfs: &Vfs) -> Option<f32> {
    let distance = a2fo_control_number(vfs, "A2FOViewDistance", "ViewDistance", "MinimumDistance")?;
    (distance > 0.0 && distance <= 1_000_000.0).then_some(distance)
}

/// Global right-drag multiplier from the selected A2FO camera module.
pub fn a2fo_camera_pan(vfs: &Vfs) -> Option<f32> {
    let speed = a2fo_control_number(vfs, "A2FOCameraControls", "CameraControls", "PanSpeed")?;
    (0.25..=10.0).contains(&speed).then_some(speed)
}

/// Mount an install as [`Vfs::mount_install`] does, then add the layers the
/// detected profile's engine mounts on top of the install's own: in the Roots
/// profile ([`Profile::Fo4`]) each mod's copy in the settings folder
/// ([`Vfs::mount_roots_app_copies`]; hook, static; ADR 0004 D2, D6). Returns the
/// mount and the profile detected before the copies were added.
pub fn mount_install(root: &Path, active_mod: Option<&str>) -> Result<(Vfs, Profile), sta_vfs::VfsError> {
    let mut vfs = Vfs::mount_install(root, active_mod)?;
    let profile = Profile::detect(&vfs);
    if profile == Profile::Fo4 {
        vfs.mount_roots_app_copies()?;
    }
    vfs.set_picture_search(picture_search(profile));
    Ok((vfs, profile))
}

/// How the profile's engine chooses between files of one picture name. The Fleet Operations hooks and Roots ask
/// for the DDS in every layer before the TGA (read from the hooks, static; measured in Roots and Fleet
/// Operations 4). The Armada games read one format from one folder, so nothing in them ranks formats: STA64's
/// rule stands there, as for its own mods.
pub fn picture_search(profile: Profile) -> sta_vfs::PictureSearch {
    match profile {
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => sta_vfs::PictureSearch::DdsBeforeTga,
        Profile::Native | Profile::Sta2Classic | Profile::Sta1Classic => sta_vfs::PictureSearch::NearestLayer,
    }
}

fn looks_like_fo(s: &str) -> bool {
    let k = s.to_ascii_lowercase();
    k.contains("fleet op") || k.contains("fleetop") || k.contains("fo4") || k.contains("fo 4")
}

fn has_child(dir: &Path, name: &str, is_dir: bool) -> bool {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name) && e.path().is_dir() == is_dir)
}

fn has_zfs_file(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("zfs")))
}

/// A parsed `info.ini`: lower-cased `(section, key) -> value`.
struct Ini(BTreeMap<(String, String), String>);

impl Ini {
    fn parse(text: &str) -> Ini {
        let mut m = BTreeMap::new();
        let mut section = String::new();
        for line in text.lines() {
            let line = line.trim().trim_start_matches('\u{feff}');
            if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = s.trim().to_ascii_lowercase();
            } else if let Some((k, v)) = line.split_once('=') {
                let v = v.split([';', '#']).next().unwrap_or("").trim().trim_matches('"').trim();
                m.insert((section.clone(), k.trim().to_ascii_lowercase()), v.to_owned());
            }
        }
        Ini(m)
    }

    fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.0.get(&(section.to_owned(), key.to_owned())).map(String::as_str)
    }
}

/// Whether the mount is an Armada I compatibility mod: a layer's `info.ini` requires the
/// `A1Compat` module (ADR 0006, 2026-11-17 amendment). The profile does not change; the race
/// menu follows Armada I's policy and the interface defaults to Armada I's.
pub fn a1_compat(vfs: &Vfs) -> bool {
    vfs.layers().iter().filter_map(|l| {
        let (_, bytes) = read_layer_info(l)?;
        Some(sta_vfs::mods::Ini::parse(&crate::strings::decode_text(&bytes)))
    }).any(|ini| ini.requires_module("A1Compat"))
}

fn read_info(root: &Path) -> Option<Ini> {
    read_ini_named(root, "info.ini")
}

fn read_ini_named(root: &Path, name: &str) -> Option<Ini> {
    Some(Ini::parse(&crate::strings::decode_text(&std::fs::read(find_ci(root, name)?).ok()?)))
}

/// Switch names, in `Features` declaration order.
pub const FEATURE_NAMES: [&str; 53] = [
    "weapon_damage_controls",
    "point_defense_cycles",
    "fire_arcs",
    "directional_shields",
    "energy_systems",
    "turrets",
    "team_change_weapons",
    "extra_resources",
    "officer_capacity",
    "multi_yard_builds",
    "construction_rigs",
    "upgrade_pods",
    "hybrid_yards",
    "breeders",
    "collective_xp",
    "squadrons",
    "station_rotation",
    "wreckage",
    "craft_identity",
    "cheats",
    "a1_compat",
    "pay_on_queue",
    "pd_energy",
    "pd_debt_timer",
    "weapon_shot_timing",
    "start_fire_hold",
    "crew_loss_on_hit",
    "attack_buffer_roots",
    "attack_combat_speed",
    "attack_opportunity_fire",
    "builder_hold_fire",
    "target_score",
    "idle_assist",
    "assist_high_autonomy_only",
    "assist_on_ally_fire",
    "weapon_hit_roll",
    "weapon_target_damage",
    "weapon_target_masks",
    "transport_attack_by_weld",
    "weapon_cloak_fire",
    "crew_weapon_delay",
    "shield_zero_hold",
    "beam_damage_at_end",
    "warp_gates",
    "dying_phase",
    "engines_off_drift",
    "warp_shape",
    "ordnance_flight",
    "warp_routing",
    "brake_accel",
    "fire_reach_radii",
    "special_order_approach",
    "attack_decloaks",
];

impl Features {
    fn slot(&mut self, name: &str) -> Option<&mut bool> {
        Some(match name {
            "weapon_damage_controls" => &mut self.weapon_damage_controls,
            "point_defense_cycles" => &mut self.point_defense_cycles,
            "fire_arcs" => &mut self.fire_arcs,
            "directional_shields" => &mut self.directional_shields,
            "energy_systems" => &mut self.energy_systems,
            "turrets" => &mut self.turrets,
            "team_change_weapons" => &mut self.team_change_weapons,
            "extra_resources" => &mut self.extra_resources,
            "officer_capacity" => &mut self.officer_capacity,
            "multi_yard_builds" => &mut self.multi_yard_builds,
            "construction_rigs" => &mut self.construction_rigs,
            "upgrade_pods" => &mut self.upgrade_pods,
            "hybrid_yards" => &mut self.hybrid_yards,
            "breeders" => &mut self.breeders,
            "collective_xp" => &mut self.collective_xp,
            "squadrons" => &mut self.squadrons,
            "station_rotation" => &mut self.station_rotation,
            "wreckage" => &mut self.wreckage,
            "craft_identity" => &mut self.craft_identity,
            "cheats" => &mut self.cheats,
            "a1_compat" => &mut self.a1_compat,
            "pay_on_queue" => &mut self.pay_on_queue,
            "pd_energy" => &mut self.pd_energy,
            "pd_debt_timer" => &mut self.pd_debt_timer,
            "weapon_shot_timing" => &mut self.weapon_shot_timing,
            "start_fire_hold" => &mut self.start_fire_hold,
            "crew_loss_on_hit" => &mut self.crew_loss_on_hit,
            "attack_buffer_roots" => &mut self.attack_buffer_roots,
            "attack_combat_speed" => &mut self.attack_combat_speed,
            "attack_opportunity_fire" => &mut self.attack_opportunity_fire,
            "builder_hold_fire" => &mut self.builder_hold_fire,
            "target_score" => &mut self.target_score,
            "idle_assist" => &mut self.idle_assist,
            "assist_high_autonomy_only" => &mut self.assist_high_autonomy_only,
            "assist_on_ally_fire" => &mut self.assist_on_ally_fire,
            "weapon_hit_roll" => &mut self.weapon_hit_roll,
            "weapon_target_damage" => &mut self.weapon_target_damage,
            "weapon_target_masks" => &mut self.weapon_target_masks,
            "transport_attack_by_weld" => &mut self.transport_attack_by_weld,
            "weapon_cloak_fire" => &mut self.weapon_cloak_fire,
            "crew_weapon_delay" => &mut self.crew_weapon_delay,
            "shield_zero_hold" => &mut self.shield_zero_hold,
            "beam_damage_at_end" => &mut self.beam_damage_at_end,
            "warp_gates" => &mut self.warp_gates,
            "dying_phase" => &mut self.dying_phase,
            "engines_off_drift" => &mut self.engines_off_drift,
            "warp_shape" => &mut self.warp_shape,
            "ordnance_flight" => &mut self.ordnance_flight,
            "warp_routing" => &mut self.warp_routing,
            "brake_accel" => &mut self.brake_accel,
            "fire_reach_radii" => &mut self.fire_reach_radii,
            "special_order_approach" => &mut self.special_order_approach,
            "attack_decloaks" => &mut self.attack_decloaks,
            _ => return None,
        })
    }

    /// Set a switch by its [`FEATURE_NAMES`] name; false if unknown.
    pub fn set(&mut self, name: &str, on: bool) -> bool {
        match self.slot(&name.to_ascii_lowercase()) {
            Some(s) => {
                *s = on;
                true
            }
            None => false,
        }
    }

    /// Read a switch by name.
    pub fn get(&self, name: &str) -> Option<bool> {
        let i = FEATURE_NAMES.iter().position(|n| n.eq_ignore_ascii_case(name))?;
        Some(self.bits()[i])
    }
}

/// One source of feature overrides: switch name -> forced value. Unknown
/// names are kept out and listed in [`Overrides::unknown`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overrides {
    set: BTreeMap<&'static str, bool>,
    /// Names that matched no switch (for a warning).
    pub unknown: Vec<String>,
}

/// The ODF key prefix: `Feature_point_defense_cycles = 0`.
pub const ODF_KEY_PREFIX: &str = "feature_";

impl Overrides {
    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
    }

    /// Force `name` on or off. Returns false (and records it) if unknown.
    pub fn insert(&mut self, name: &str, on: bool) -> bool {
        match FEATURE_NAMES.iter().find(|n| n.eq_ignore_ascii_case(name)) {
            Some(n) => {
                self.set.insert(n, on);
                true
            }
            None => {
                self.unknown.push(name.to_owned());
                false
            }
        }
    }

    /// The forced value for `name`, if any.
    pub fn get(&self, name: &str) -> Option<bool> {
        self.set.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| *v)
    }

    /// Per-ODF overrides from raw `(key, value)` pairs: keys named
    /// `Feature_<switch>` with a value of `1`/`true`/`yes`/`on` or
    /// `0`/`false`/`no`/`off`. Other keys are ignored.
    pub fn from_odf_keys<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Overrides {
        let mut o = Overrides::default();
        for (k, v) in pairs {
            let k = k.to_ascii_lowercase();
            if let (Some(name), Some(on)) = (k.strip_prefix(ODF_KEY_PREFIX), parse_bool(v)) {
                o.insert(name, on);
            }
        }
        o
    }

    /// Overrides from the `[Features]` section of one `info.ini` text.
    pub fn from_info_ini(text: &str) -> Overrides {
        let mut o = Overrides::default();
        o.add_ini(&Ini::parse(text));
        o
    }

    /// Mod-level overrides of a mounted chain: every layer's `[Features]`,
    /// child mod over parent (layers are top-most first).
    pub fn from_vfs(vfs: &Vfs) -> Overrides {
        let mut out = Overrides::default();
        for l in vfs.layers().iter().rev() {
            if let Some((_, bytes)) = read_layer_info(l) {
                out.add_ini(&Ini::parse(&crate::strings::decode_text(&bytes)));
            }
        }
        out
    }

    fn add_ini(&mut self, ini: &Ini) {
        for ((section, key), v) in &ini.0 {
            if section == "features"
                && let Some(on) = parse_bool(v)
            {
                self.insert(key, on);
            }
        }
    }
}

pub(crate) fn parse_bool(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// The profile's defaults with `sources` applied in order; later sources win.
/// Pass `[mod, odf]` for a per-def result: defaults < mod < ODF.
pub fn resolve_features(profile: Profile, sources: &[&Overrides]) -> Features {
    let mut f = profile.features();
    for o in sources {
        for (name, on) in &o.set {
            f.set(name, *on);
        }
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct Tmp(PathBuf);
    impl Tmp {
        fn new() -> Tmp {
            static N: AtomicU32 = AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!("sta64-profile-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
        fn file(&self, rel: &str, body: &str) -> &Tmp {
            let p = self.0.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, body).unwrap();
            self
        }
        /// A real (one-file) Armada I archive at `rel`.
        fn zfs(&self, rel: &str) -> &Tmp {
            let f = sta_vfs::zfs::ZfsFile { name: "a.odf".into(), data: b"x".to_vec(), time: 0 };
            let bytes = sta_vfs::zfs::write(&[f], 0x9466_279b).unwrap();
            let p = self.0.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, bytes).unwrap();
            self
        }
        fn detect(&self, active: Option<&str>) -> Profile {
            Profile::detect(&Vfs::mount_install(&self.0, active).unwrap())
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The profile decides which of two files of one name a mount shows: the Fleet Operations family asks every
    /// layer for the DDS before the TGA, Armada II takes the nearest layer.
    #[test]
    fn the_mount_asks_for_pictures_as_the_profiles_engine_does() {
        let shown = |version: u32| {
            let game = Tmp::new();
            game.file("Data/Textures/hull.dds", "x").file("Data/Mods/M/Textures/hull.tga", "x");
            game.file("Data/Mods/M/info.ini", &format!("[Mod]\nAssetVersion={version}\n"));
            let (vfs, profile) = mount_install(&game.0, Some("M")).unwrap();
            (profile, sta_assets::find_texture(&vfs, "hull").unwrap().0)
        };
        assert_eq!(shown(40000), (Profile::FleetOps4, "textures/hull.dds".to_owned()));
        assert_eq!(shown(30207), (Profile::Fo3, "textures/hull.dds".to_owned()));
        assert_eq!(shown(20101), (Profile::Sta2Classic, "textures/hull.tga".to_owned()));
        assert_eq!(shown(60000), (Profile::Native, "textures/hull.tga".to_owned()));
        assert_eq!(picture_search(Profile::Fo4), sta_vfs::PictureSearch::DdsBeforeTga);
        assert_eq!(picture_search(Profile::Sta1Classic), sta_vfs::PictureSearch::NearestLayer);
    }

    fn on(f: &Features) -> Vec<&'static str> {
        FEATURE_NAMES.iter().copied().filter(|n| f.get(n) == Some(true)).collect()
    }

    #[test]
    fn scalar_interception_uses_the_inherited_module_policy_and_content_digest() {
        let data = Tmp::new();
        data.file("Data/info.ini", "[modules]\nactive0=\"A2FOPointDefenseCycles.dll\"\n")
            .file("Data/Mods/patrol/odf/laser.odf", "classLabel = \"pointdefenselaser\"\n")
            .file("Data/Mods/patrol/odf/screen.odf", "classLabel = \"ordnancedefenseweapon\"\nshotDelay = 0\n")
            .file("Data/Mods/patrol/odf/pulse.odf", "#include \"laser.odf\"\nshotDelay = 1\nshotDelay0 = 0.1\nshotDelay1 = 0.2\n");
        let load = |profile, policy: &str| {
            data.file("Data/Mods/patrol/info.ini", &format!("[mod]\nAssetVersion=40000\n{policy}\n"));
            let vfs = Vfs::mount_install(&data.0, Some("patrol")).unwrap();
            let (index, _) = crate::OdfIndex::build(&vfs);
            crate::ContentDb::load_as(&vfs, profile, &index).unwrap().0
        };
        let cycle = |db: &crate::ContentDb, name| {
            db.weapon(db.key(name).unwrap()).unwrap().cannon_cycle.as_ref().map(|d| d.delays.clone())
        };
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let selected = load(profile, "");
            let stock = load(profile, "[modules]\nreject0=A2FOPointDefenseCycles");
            assert_eq!(cycle(&selected, "laser"), Some(vec![30]), "{profile:?}");
            assert_eq!(cycle(&selected, "screen"), Some(vec![0]));
            assert_eq!(cycle(&selected, "pulse"), Some(vec![3, 6]));
            assert_eq!(cycle(&stock, "laser"), None);
            assert_ne!(selected.digest().sha256(), stock.digest().sha256(), "{profile:?}");
        }
        for profile in [Profile::Sta1Classic, Profile::Native] {
            assert_eq!(cycle(&load(profile, ""), "laser"), None);
        }
    }

    #[test]
    fn mounted_sector_flags_agree_with_numeric_modes_and_respect_overrides() {
        let data = Tmp::new();
        let load = |mode: &str, extra: &str, config: &str| {
            data.file("Data/Mods/quad/info.ini", &format!(
                "[mod]\nAssetVersion=40000\n{config}\n"
            )).file("Data/Mods/quad/odf/ship.odf", &format!(
                "classLabel = \"craft\"\nmaxShields = 40\ndirectionalShields = {mode}\n{extra}\n"
            ));
            let vfs = Vfs::mount_install(&data.0, Some("quad")).unwrap();
            let (index, _) = crate::OdfIndex::build(&vfs);
            let (db, warnings) = crate::ContentDb::load_as(&vfs, Profile::Fo4, &index).unwrap();
            let ship = db.unit(db.key("ship").unwrap()).unwrap();
            (ship.shield_facings.is_some(), db.digest().sha256(), warnings.iter().any(|w| w.message.contains("directionalShields")))
        };
        let enabled = load("1", "", "");
        let disabled = load("0", "", "");
        assert!(enabled.0 && !disabled.0);
        assert_ne!(enabled.1, disabled.1);
        for mode in ["1.0f", "TRUE", "Yes", "\"On\""] {
            assert_eq!(load(mode, "", ""), enabled, "{mode}");
            assert_eq!(load(mode, "", "[modules]\nactive0=A2FODirectionalShields"), enabled);
            assert!(!load(mode, "Feature_directional_shields = 0", "").0);
            assert!(!load(mode, "", "[Features]\ndirectional_shields = off").0);
        }
        for mode in ["FALSE", "no", "\"Off\""] {
            assert_eq!(load(mode, "", ""), disabled, "{mode}");
            assert!(!load(mode, "Feature_directional_shields = 1", "").2);
        }
        for invalid in ["invalid", "2.5", "6", "-1"] {
            let (active, _, warned) = load(invalid, "Feature_directional_shields = 1", "");
            assert!(!active && warned, "{invalid}");
        }
        let mut digests = std::collections::BTreeSet::from([disabled.1, enabled.1]);
        for mode in ["2", "3", "4", "5"] {
            let (active, digest, warned) = load(mode, "", "");
            assert!(active && !warned && digests.insert(digest), "{mode}");
            assert_eq!(load(&format!("{mode}.0f"), "", "").1, digest);
            assert_eq!(load(mode, "", "[modules]\nactive0=A2FODirectionalShields").1, digest);
            assert!(!load(mode, "Feature_directional_shields = 0", "").0);
            assert!(!load(mode, "", "[Features]\ndirectional_shields = off").0);
        }
    }

    #[test]
    fn names_cover_every_bit() {
        let mut f = Features::default();
        for n in FEATURE_NAMES {
            assert!(f.set(n, true), "{n}");
        }
        assert!(f.bits().iter().all(|b| *b));
        assert!(!f.set("nope", true));
    }

    #[test]
    fn yard_routing_requires_both_the_module_and_a_valid_mod_flag() {
        let data = Tmp::new();
        let selected = || yard_routing(&Vfs::mount_install(&data.0, Some("Child")).unwrap());
        data.file("Data/info.ini", "[mod]\nName=Example\n");
        data.file("Data/Mods/Parent/info.ini", "[mod]\nMultiYardBuild=1\n");
        let child = |flag: &str, module: &str| {
            data.file("Data/Mods/Child/info.ini", &format!("[mod]\nParentMod=Parent\n{flag}\n[modules]\n{module}\n"));
        };
        let active = "active7=A2FOMultiYardBuild.dll";
        child("", "");
        assert!(!selected());
        child("", active);
        assert!(selected());
        for flag in ["0", "2", "yes", "1tail"] {
            child(&format!("MultiYardBuild={flag}"), active);
            assert!(!selected());
        }
        child("multiyardbuild=1", "reject0=A2FOMultiYardBuild\nrequired1=A2FOMultiYardBuild");
        assert!(!selected());
        data.file("Data/Mods/Parent/info.ini", "[mod]\nName=Parent\n");
        child("", active);
        assert!(!selected());
    }

    #[test]
    fn module_names_are_matched_across_layers_without_a_plugin() {
        let data = Tmp::new();
        data.file("Data/info.ini", "[mod]\nName=Roots\n");
        data.file("Data/Mods/Parent/info.ini", "[mod]\n[modules]\nrequired20='A1Compat.DLL'\nactive2=A2FOStationRotation\n");
        let mount = |rows: &str| {
            data.file("Data/Mods/Child/info.ini", &format!("[mod]\nParentMod=Parent\nAssetVersion=50000\n[modules]\n{rows}\n"));
            Vfs::mount_install(&data.0, Some("Child")).unwrap()
        };
        let child = mount("active12='A2FOBuildTooltips.dll'");
        assert!(a1_compat(&child));
        assert_eq!(Profile::detect(&child), Profile::Fo4);
        assert!(a2fo_module_selected(&child, "A2FOBuildTooltips"));
        assert!(!a2fo_module_selected(&child, "A2FOStationRotation"));
        assert!(a2fo_module_selected(&child, "A1Compat"));
        let denied = mount("active0=A2FOBuildTooltips\nreject42='a2fobuildtooltips.DLL'");
        assert!(!a2fo_module_selected(&denied, "A2FOBuildTooltips"));
    }

    #[test]
    fn game_folder_files_lie_beside_data() {
        let game = Tmp::new();
        game.file("Data/sod/other.sod", "");
        game.file("Data/Mods/Alone/info.ini", "[mod]\nstandalone=1\n");
        let find = |name| game_folder_file(&Vfs::mount_install(&game.0, name).unwrap(), "sod", "sky.sod");
        assert_eq!(find(None), None);
        game.file("SOD/Sky.SOD", "");
        let file = game.0.join("SOD/Sky.SOD");
        assert_eq!(find(None), Some(file.clone()));
        assert_eq!(find(Some("Alone")), Some(file), "a standalone mod runs in the same game");
    }

    #[test]
    fn module_presence_fallback_belongs_to_the_host() {
        let data = Tmp::new();
        data.file("Data/Mods/Child/info.ini", "[mod]\nName=Child\n");
        data.file("Data/Mods/Child/modules/A2FOBuildTooltips.dll", "");
        let enabled = || a2fo_module_selected(&Vfs::mount_install(&data.0, Some("Child")).unwrap(), "A2FOBuildTooltips");
        assert!(!enabled());
        data.file("Data/Modules/A2FOBuildTooltips.DLL", "");
        assert!(enabled());
    }

    #[test]
    fn normal_weapon_tech_reads_the_effective_module_policy() {
        let data = Tmp::new();
        data.file("Data/info.ini", "[mod]\nName=Roots\n");
        let selected = |name| a2fo_module_selected(&Vfs::mount_install(&data.0, name).unwrap(), "A2FONormalWeaponTech");
        assert!(!selected(None));
        data.file("Data/A2FOExtensions.dll", "");
        assert!(selected(None));
        data.file("Data/Mods/Standalone/info.ini", "[mod]\nstandalone=1\n");
        assert!(selected(Some("Standalone")));
        data.file("Data/Mods/Parent/info.ini", "[mod]\n[modules]\nACTIVE3=\"a2fonormalweapontech.dll\"\n");
        data.file("Data/Mods/Child/info.ini", "[mod]\nParentMod=Parent\n[modules]\n");
        assert!(selected(Some("Parent")));
        assert!(!selected(Some("Child")));
        let child = Vfs::mount_install(&data.0, Some("Child")).unwrap();
        assert!(!a2fo_module_selected(&child, "A2FOBuildTooltips"));
        data.file("Data/Mods/Child/info.ini", "[mod]\nParentMod=Parent\n[modules]\nactive0=A2FOBuildTooltips.dll\n");
        let child = Vfs::mount_install(&data.0, Some("Child")).unwrap();
        assert!(a2fo_module_selected(&child, "A2FOBuildTooltips"));
        data.file("Data/Mods/Parent/info.ini", "[mod]\n[modules]\nrequired0=A2FONormalWeaponTech\n");
        assert!(selected(Some("Child")));
        data.file("Data/Mods/Child/info.ini", "[mod]\nParentMod=Parent\n[modules]\nreject1=A2FONormalWeaponTech\n");
        assert!(!selected(Some("Child")));
    }

    #[test]
    fn the_groups_of_games() {
        let groups = |p: Profile| {
            [p.is_armada2(), p.has_fo_hook(), p.is_fleet_ops4_family(), p.is_stock_armada(), p.is_original_game()]
        };
        assert_eq!(
            Profile::ALL.map(|p| (p, groups(p))),
            [
                (Profile::Native, [false, false, false, false, false]),
                (Profile::Fo4, [true, true, true, false, true]),
                (Profile::FleetOps4, [true, true, true, false, true]),
                (Profile::Fo3, [true, true, false, false, true]),
                (Profile::Sta2Classic, [true, false, false, true, true]),
                (Profile::Sta1Classic, [false, false, false, true, true]),
            ]
        );
    }

    #[test]
    fn camera_pan_reads_the_global_config_and_honours_module_policy() {
        let data = Tmp::new();
        data.file("Data/info.ini", "[mod]\nAssetVersion=20101\n[modules]\nactive0=A2FOCameraControls\n");
        let configured = || a2fo_camera_pan(&Vfs::mount_install(&data.0, None).unwrap());
        assert_eq!(configured(), None);
        for value in ["0.249", "10.01", "NaN", "inf", "2.5 pixels"] {
            data.file("Data/A2FOCameraControls.ini", &format!("[CameraControls]\nEnabled=1\nPanSpeed={value}\n"));
            assert_eq!(configured(), None, "{value}");
        }
        data.file("Data/A2FOCameraControls.ini", "[CameraControls]\nEnabled=0\nPanSpeed=2.5\n");
        assert_eq!(configured(), None);
        data.file("Data/A2FOCameraControls.ini", "[CameraControls]\nEnabled=1\nPanSpeed=2.5\n");
        assert_eq!(configured(), Some(2.5));
        data.file("Data/info.ini", "[mod]\nAssetVersion=20101\n[modules]\nreject1=A2FOCameraControls\n");
        assert_eq!(configured(), None);
    }

    #[test]
    fn muzzle_flashes_require_an_armada_ii_profile_and_an_active_module() {
        let data = Tmp::new();
        let load = |profile| {
            let vfs = Vfs::mount_install(&data.0, None).unwrap();
            crate::ContentDb::load_as(&vfs, profile, &crate::OdfIndex::default()).unwrap().0
        };
        data.file("Data/info.ini", "[modules]\nactive0=A2FOMuzzleFlashes.dll\n");
        for profile in [Profile::Sta1Classic, Profile::Native] {
            assert!(!load(profile).rules().a2fo_muzzle_flashes());
        }
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert!(load(profile).rules().a2fo_muzzle_flashes());
        }
        let enabled = load(Profile::Fo4);
        data.file("Data/info.ini", "[modules]\nactive0=A2FOMuzzleFlashes\nreject1=A2FOMuzzleFlashes\n");
        let disabled = load(Profile::Fo4);
        assert!(!disabled.rules().a2fo_muzzle_flashes());
        assert_eq!(enabled.hash(), disabled.hash());
    }

    #[test]
    fn view_distance_reads_the_host_config_and_respects_module_selection() {
        let data = Tmp::new();
        data.file("Data/info.ini", "[mod]\nAssetVersion=20101\n[modules]\nactive0=A2FOViewDistance\n");
        data.file("Data/Mods/Child/info.ini", "[mod]\nstandalone=1\nAssetVersion=20101\n");
        data.file("Data/Mods/Child/A2FOViewDistance.ini", "[ViewDistance]\nEnabled=1\nMinimumDistance=5000\n");
        let configured = |name| a2fo_view_distance(&Vfs::mount_install(&data.0, name).unwrap());
        assert_eq!(configured(None), None);
        assert_eq!(configured(Some("Child")), None);
        for value in ["0", "-1", "NaN", "inf", "1000001", "10000 metres"] {
            data.file("Data/a2foviewdistance.INI", &format!("[ViewDistance]\nEnabled=1\nMinimumDistance={value}\n"));
            assert_eq!(configured(None), None, "{value}");
        }
        data.file("Data/a2foviewdistance.INI", "[VIEWDISTANCE]\nenabled=0\nMinimumDistance=12500.5\n");
        assert_eq!(configured(None), None);
        data.file("Data/a2foviewdistance.INI", "[VIEWDISTANCE]\nenabled=1\nMinimumDistance=12500.5\n");
        assert_eq!(configured(None), Some(12500.5));
        assert_eq!(configured(Some("Child")), Some(12500.5));
        data.file("Data/Mods/Child/info.ini", "[mod]\nstandalone=1\nAssetVersion=20101\n[modules]\nreject0=A2FOViewDistance\n");
        assert_eq!(configured(Some("Child")), None);
    }

    #[test]
    fn name_round_trip() {
        for p in Profile::ALL {
            assert_eq!(Profile::from_name(p.name()), Some(p));
        }
        assert_eq!(Profile::from_name("STA2 Classic"), Some(Profile::Sta2Classic));
        assert_eq!(Profile::from_name("sta1-classic"), Some(Profile::Sta1Classic));
        assert_eq!(Profile::from_name("bogus"), None);
    }

    #[test]
    fn defaults_table_native() {
        let f = Profile::Native.features();
        assert_eq!(on(&f).len(), 21);
        // Left off: it would re-pin every golden digest.
        assert!(!f.crew_loss_on_hit);
        assert!(!f.a1_compat && f.pay_on_queue && f.cheats);
    }

    #[test]
    fn defaults_table_fo4() {
        assert_eq!(
            on(&Profile::Fo4.features()),
            [
                "weapon_damage_controls",
                "point_defense_cycles",
                "turrets",
                "extra_resources",
                "officer_capacity",
                "multi_yard_builds",
                "construction_rigs",
                "pd_energy",
                "pd_debt_timer",
                "weapon_shot_timing",
                "start_fire_hold",
                "crew_loss_on_hit",
                "attack_buffer_roots",
                "attack_opportunity_fire",
                "target_score",
                "idle_assist",
                "assist_high_autonomy_only",
                "weapon_hit_roll",
                "weapon_target_damage",
                "weapon_target_masks",
                "transport_attack_by_weld",
                "crew_weapon_delay",
                "shield_zero_hold",
                "beam_damage_at_end",
                "warp_gates",
                "dying_phase",
                "engines_off_drift",
                "warp_shape",
                "ordnance_flight",
                "warp_routing",
                "brake_accel",
                "fire_reach_radii",
                "special_order_approach",
                "attack_decloaks"
            ]
        );
        let roots = Profile::Fo4.features();
        assert!(!roots.pay_on_queue);
        // Roots' executable rewrites the hit roll and the death timer (their variants are in the sim);
        // no original asks `cloakEnable` for regular fire.
        assert!(roots.weapon_hit_roll && roots.dying_phase && !roots.weapon_cloak_fire);
        let clean = Profile::FleetOps4.features();
        assert!(clean.pd_energy && !clean.pd_debt_timer);
        // FO 4 off Roots runs the stock executable under the hook: the stock hit roll and dying
        // phase hold; the cloak test is the hook's.
        assert!(clean.weapon_hit_roll && clean.dying_phase && !clean.weapon_cloak_fire);
    }

    #[test]
    fn defaults_table_fo3() {
        assert_eq!(
            on(&Profile::Fo3.features()),
            [
                "point_defense_cycles",
                "turrets",
                "extra_resources",
                "multi_yard_builds",
                "pd_energy",
                "weapon_shot_timing",
                "start_fire_hold",
                "crew_loss_on_hit",
                "attack_combat_speed",
                "builder_hold_fire",
                "target_score",
                "idle_assist",
                "assist_on_ally_fire",
                "weapon_hit_roll",
                "weapon_target_damage",
                "weapon_target_masks",
                "crew_weapon_delay",
                "shield_zero_hold",
                "beam_damage_at_end",
                "warp_gates",
                "dying_phase",
                "engines_off_drift",
                "warp_shape",
                "ordnance_flight",
                "warp_routing",
                "brake_accel",
                "fire_reach_radii",
                "special_order_approach",
                "attack_decloaks"
            ]
        );
        let f = Profile::Fo3.features();
        assert!(!f.weapon_cloak_fire, "no original asks `cloakEnable` for regular fire");
        assert!(!f.weapon_damage_controls && !f.pd_debt_timer && !f.pay_on_queue, "no Roots rule is assumed for 3.2.7");
        assert_eq!(Profile::from_name("FO 3.2.7"), None, "only the listed names parse");
        assert_eq!([Profile::from_name("fo3"), Profile::from_name("FO327"), Profile::from_name("fleetops-3")], [Some(Profile::Fo3); 3]);
    }

    #[test]
    fn defaults_table_sta2_classic() {
        assert_eq!(on(&Profile::Sta2Classic.features()), [
            "point_defense_cycles",
            "turrets",
            "pd_energy",
            "weapon_shot_timing",
            "start_fire_hold",
            "crew_loss_on_hit",
            "attack_combat_speed",
            "builder_hold_fire",
            "target_score",
            "idle_assist",
            "assist_on_ally_fire",
            "weapon_hit_roll",
            "weapon_target_damage",
            "weapon_target_masks",
            "crew_weapon_delay",
            "shield_zero_hold",
            "beam_damage_at_end",
            "warp_gates",
            "dying_phase",
            "engines_off_drift",
            "warp_shape",
            "ordnance_flight",
            "warp_routing",
            "fire_reach_radii",
            "special_order_approach",
            "attack_decloaks"
        ]);
    }

    #[test]
    fn defaults_table_sta1_classic() {
        assert_eq!(on(&Profile::Sta1Classic.features()), ["officer_capacity", "a1_compat", "crew_loss_on_hit", "crew_weapon_delay", "shield_zero_hold", "dying_phase", "ordnance_flight"]);
    }

    #[test]
    fn override_precedence() {
        // FO4: point_defense_cycles on by default.
        let mut modov = Overrides::default();
        modov.insert("point_defense_cycles", false);
        modov.insert("fire_arcs", true);
        let mut odf = Overrides::from_odf_keys([("Feature_Fire_Arcs", "0"), ("Name", "x"), ("feature_wreckage", "yes")]);
        assert_eq!(odf.get("fire_arcs"), Some(false));

        let base = resolve_features(Profile::Fo4, &[]);
        assert!(base.point_defense_cycles && !base.fire_arcs);
        let m = resolve_features(Profile::Fo4, &[&modov]);
        assert!(!m.point_defense_cycles && m.fire_arcs);
        let d = resolve_features(Profile::Fo4, &[&modov, &odf]);
        assert!(!d.point_defense_cycles && !d.fire_arcs && d.wreckage, "ODF beats mod beats default");
        assert!(!odf.insert("bogus", true));
        assert_eq!(odf.unknown, ["bogus"]);
    }

    #[test]
    fn info_ini_features_section() {
        let o = Overrides::from_info_ini("[Mod]\nName=X\n[Features]\nTurrets = 0 ; no\nwreckage=true\nbad=maybe\n");
        assert_eq!(o.get("turrets"), Some(false));
        assert_eq!(o.get("wreckage"), Some(true));
        assert!(o.get("bad").is_none() && o.unknown.is_empty());
    }

    #[test]
    fn child_mod_overrides_parent() {
        let t = Tmp::new();
        t.file("Data/Mods/Parent/info.ini", "[Mod]\nName=Parent\n[Features]\nwreckage=1\nturrets=1\n")
            .file("Data/Mods/Child/info.ini", "[Mod]\nParentMod=Parent\n[Features]\nwreckage=0\n");
        let vfs = Vfs::mount_install(&t.0, Some("Child")).unwrap();
        let o = Overrides::from_vfs(&vfs);
        assert_eq!((o.get("wreckage"), o.get("turrets")), (Some(false), Some(true)));
    }

    #[test]
    fn detects_stock_a2() {
        let t = Tmp::new();
        t.file("Data/odf/a.odf", "");
        assert_eq!(t.detect(None), Profile::Sta2Classic);
    }

    #[test]
    fn detects_a2_mod_with_no_signature() {
        let t = Tmp::new();
        t.file("Data/Mods/Plain/info.ini", "[Mod]\nName=Plain Mod\n");
        assert_eq!(t.detect(Some("Plain")), Profile::Sta2Classic);
    }

    #[test]
    fn detects_a1_layout() {
        let t = Tmp::new();
        t.zfs("Data/assets.zfs");
        assert_eq!(t.detect(None), Profile::Sta1Classic);
    }

    /// FO and A2 `Data` folders carry an `addon/` directory too.
    #[test]
    fn an_addon_folder_alone_is_not_armada_one() {
        let t = Tmp::new();
        t.file("Data/addon/ship.odf", "");
        assert_eq!(t.detect(None), Profile::Sta2Classic);
    }

    /// A plain game folder (stock A2 as GOG installs it) has no `Data`.
    #[test]
    fn detects_a_plain_a2_folder() {
        let t = Tmp::new();
        t.file("odf/a.odf", "");
        let mut vfs = Vfs::default();
        vfs.push_dir("root".into(), t.0.clone()).unwrap();
        assert_eq!(Profile::detect(&vfs), Profile::Sta2Classic);
    }

    #[test]
    fn direct_cd_mount_uses_stock_profile_even_inside_roots_mods() {
        let t = Tmp::new();
        t.file("Data/info.ini", "[Mod]\nName=Fleet Operations Roots\nAssetVersion=50000\n")
            .file("Data/Mods/CD/odf/ship.odf", "")
            .file("Data/Mods/CD/bzn/test.bzn", "")
            .file("Data/Mods/CD/game_cfg.h", "")
            .file("Data/Mods/CD/misc/gui_glob16x12.cfg", "");
        let flat = Vfs::mount_install(&t.0.join("Data/Mods/CD"), None).unwrap();
        assert_eq!(Profile::detect(&flat), Profile::Sta2Classic);
        assert_eq!(t.detect(Some("CD")), Profile::Fo4);
    }

    #[test]
    fn detects_fo4_chain() {
        let t = Tmp::new();
        t.file("Data/Mods/FleetOps/info.ini", "[Mod]\nName=Fleet Operations 4.0\n")
            .file("Data/Mods/Addon/info.ini", "[Mod]\nName=Some Addon\nParentMod=FleetOps\n");
        assert_eq!(t.detect(Some("Addon")), Profile::Fo4);
        // Same chain, by info.ini name only.
        let t = Tmp::new();
        t.file("Data/Mods/xyz/info.ini", "[Mod]\nName=Fleet Operations\n");
        assert_eq!(t.detect(Some("xyz")), Profile::Fo4);
    }

    #[test]
    fn detects_fo4_by_loader() {
        let t = Tmp::new();
        t.file("Data/odf/a.odf", "").file("mmm_loader.dll", "");
        assert_eq!(t.detect(None), Profile::Fo4);
    }

    #[test]
    fn explicit_profile_wins() {
        let t = Tmp::new();
        t.zfs("Data/assets.zfs").file("Data/Mods/M/info.ini", "[Mod]\nName=Fleet Ops\nProfile=STA2 Classic\n");
        assert_eq!(t.detect(Some("M")), Profile::Sta2Classic);
    }

    #[test]
    fn empty_vfs_is_native() {
        assert_eq!(Profile::detect(&Vfs::default()), Profile::Native);
    }

    /// Install-gated: `STA64_TEST_INSTALL` (+ `STA64_TEST_MOD`); optionally
    /// `STA64_TEST_EXPECT` names the profile it must detect. Not run here.
    #[test]
    fn detects_on_real_install() {
        let Ok(root) = std::env::var("STA64_TEST_INSTALL") else { return };
        let m = std::env::var("STA64_TEST_MOD").ok();
        let vfs = Vfs::mount_install(Path::new(&root), m.as_deref()).unwrap();
        let p = Profile::detect(&vfs);
        eprintln!("detected {} for {root} mod {m:?}", p.name());
        assert_ne!(p, Profile::Native, "an install is never native");
        if let Some(e) = std::env::var("STA64_TEST_EXPECT").ok().and_then(|e| Profile::from_name(&e)) {
            assert_eq!(p, e);
        }
    }

    /// #2049: every game slows a reload at yellow and red crew status (read from the executables
    /// and hooks, static); Native keeps its reloads.
    #[test]
    fn every_game_slows_reloads_by_crew_status() {
        for p in Profile::ALL {
            assert_eq!(p.features().crew_weapon_delay, p != Profile::Native, "{p:?}");
        }
    }
}
