# Native feature parity

Fleet Operations is Armada II plus layers of runtime patches. STA64 builds
those layers in as native systems. Each row is a behaviour to reproduce
natively. It is not a hook to port.

Sources:
- **FOH**: Fleet Operations 4 `FleetOpsHook.dll`. Reference analysis:
  `~/FleetOpsHook-Reimplementation`.
- **A2X**: A2FOExtensions. Source: `~/A2FOHookExtensions`, `core/builtin_*.cpp`.
- **Refit**: Armada II Refit (cedrichaase/armada2-refit, MIT). Assessment:
  `~/armada2-refit-assessment/REPORT.md`.

Status: `todo` / `wip` / `done` / `partial`. Checked against the code on
2026-12-06. `partial` means the code implements part of the row or the rule
switch exists in `crates/sta_content/src/features.rs` but nothing reads it
(a switch that no code reads is called "switch only"). Rows give the code
path; rows without one are not implemented. Profile shows which rule sets enable the
feature by default. ODF/JSON5 keys switch features per unit, so they are not
hard-coded.

## Platform and loading

| Feature | Source | STA64 system | Profile | Status |
|---|---|---|---|---|
| Mod chain (`info.ini` `[Mod]`, ParentMod, standalone) | FOH | `sta_vfs` (`mod_chain`, `Vfs::mount_install`) | all | done |
| 28 virtual directories, AppData/install/FPQ precedence | FOH | `sta_vfs` | all | partial: install, mod and user-data layers mount in order; the full list of virtual directories is not reproduced |
| FPQ v2 archives (raw + LZO, 3 filename hashes) | FOH | `sta_fpq` | all | done |
| Recursive ODF folders | A2X `odf_variants`, `info_ini` | `sta_vfs` ODF index (`sta_content/src/index.rs`) | all | done |
| ODF variants | A2X `odf_variants` | content DB (`sta_content/src/odf.rs`, per-unit and per-weapon feature overrides) | all | partial |
| Large memory and object limits | FOH (RAM patches) | native 64-bit, no fixed pools | all | by design |
| Widescreen, any resolution, HUD scaling | Refit `HUD`/`UI`/`Menus`, STA2WidescreenPatch | Bevy UI, resolution-independent (`sta64/src/ui`) | all | partial |
| Startup modules, startup policy | A2X `startup_modules`, `startup_policy` | plugin registry (`sta64/src/plugins.rs`) + profile config | all | partial |
| Log mailer, radar diagnostics | A2X | `tracing` + `sta64/src/diagnostics.rs` | dev | partial |

## Rendering

| Feature | Source | STA64 system | Status |
|---|---|---|---|
| SOD loading, node hierarchy, animation timing | stock, Refit `a2fmt` | `a2fmt` + `sta64/src/render/model_scene` → Bevy | done |
| Team colours, race-specific texture variants, animated texture frames | A2X `texture_variants`, `rgb_textures`, Refit | `sta64/src/render/textures`, `render/appearance` | partial |
| DOT3 bump maps | A2X `amd_dot3_compat` | PBR normal maps (`sta_assets/src/model/pbr.rs`, `render/textures/pbr.rs`) | partial |
| Texture variants and legacy texture paths | A2X `texture_variants`, A1 legacy textures | `sta64/src/render/textures` | partial |
| Ownership-aware faction hull textures and faction-named model subtrees | A2X `texture_variants` | RND-33 `render::appearance` ([contract](HULL_CUSTOMIZATION.md)); live owning-seat metadata | wip: runtime verified; RND-35 adds mission unit/seat race overrides; native visual acceptance pending; existing Borg policy separate |
| Authored subsystem destruction and reconstruction visuals | A2X `texture_variants` | RND-33; actual subsystem HP, no new combat damage/repair law | wip: runtime verified; native visual acceptance pending |
| Surface-projected damage decals, selected-name registry images and optional registry lettering | A2X `nebula_renderer` keys; projection redesign requested by Tammy | RND-33 `render::decals`; authored hardpoint volumes, shared identity row | wip: runtime verified; native visual acceptance pending |
| Nebula renderer | A2X `nebula_renderer` | `sta64/src/render/nebula.rs`, `nebula.wesl` | done |
| Muzzle flashes, animated hardpoints | A2X | `render/fx/stock_flares.rs`, `stock_shots.rs`, `render/anim.rs` | partial |
| Shell display | A2X `shell_display` | `render/fx/shield.rs`, `stock_shield_hits.rs`, `persistent_shields.rs` | done |
| Stock shield-impact tint | Armada II and Fleet Ops 4 engine, mounted `RTS_CFG.h` | `stock_shield_hits.rs` | Partial. Stock A2 cap tint and beam refresh. FO4 and Roots use the header tint switch and the authored normal and critical cap models. Windowed comparison pending. |
| View distance | A2X `view_distance` | `render/lod_switch.rs`, `render/quality.rs` | partial |
| Sprite/emitter interpretation | Refit `render3d` | `sta_assets/src/spr_anim.rs`, `render/sprites`, `render/particles.rs` | partial |
| Selection, fog of war rendering | Refit `render3d` | `render/fog.rs`, `fog_gpu.rs`, `input/select.rs` | done |
| Modern post FX (opt-in) | Refit `postfx` | `render/post.rs` | partial |

## UI and controls

| Feature | Source | STA64 system | Status |
|---|---|---|---|
| **Front end = Refit's 3D menu scene**: a live map behind every menu (main view, per-campaign views with camera blends, Klingon group decloaking on its view, warp departure into the loading screen) | Refit `render3d/src/menu`, `menus/map.ini`, `ui/src/menus` | Bevy menu scene + UI panels over it; scene recipe in data (`sta64/src/frontend/scene`) | partial |
| Refit screen layouts (main, single player, campaign/mission select, game setup, lobby, settings, saves, admiral's log, tech tree) and LCARS glass panel style | Refit `ui/src/menus/screens`, `ui/STYLE.md` | Bevy UI, per-race themes (`sta64/src/frontend/screens`, `ui/theme`) | partial |
| Interactive pre-match deployment: rendered starting fleet, map preview, faction and settings, objectives and tips, progress, and manual entry at tick zero | STA64 | [Pre-match deployment](DEPLOYMENT.md) using the existing SOL director, loading state, and simulation gate | implemented for offline frontend launches |
| cfg/spr-driven HUD, three info-panel heights | FO, Refit `ui` | data-driven UI (`sta_content/src/gui_cfg.rs`, `sta64/src/ui/hud`) | partial |
| Build tooltips | A2X `build_tooltips` | UI (`sta64/src/ui`) | partial |
| Command grid layout | Refit `grid` | `sta_content/src/button_slots.rs`, `ui/hud/commands.rs` | partial |
| Camera controls | A2X `camera_controls`, Refit `qol` | RTS camera (`input/camera_tactical.rs`) | done |
| Selection groups, command generation QoL | Refit `QOL` | input layer (`sta64/src/input`) | done |
| Pay-on-queue rule | Refit `QOLRules` | `Features::pay_on_queue`, read by `sta_ai` and the production code | done |
| Edit menu, mission selector, Instant Action settings | A2X | `sta64/src/frontend`, `sta64/src/editor` | partial |
| Refit menus and yards UI | A2X `refit_menus`, `refit_yards` | `sta_sim/src/ship_upgrades.rs`, `ui/hud/module_yard.rs` | partial |
| Language packs (`Dynamic_Localized_Strings.h`, `label.map`) | FO | `sta_content/src/strings.rs`, `sta64/src/ui/i18n.rs` | partial |
| Video (BIK intro/cutscenes) | A2X `video` | in-process Bink decoder (`sta_media`, `sta64/src/media`); no FFmpeg | done |

## Simulation

| Feature | Source | STA64 system | Status |
|---|---|---|---|
| Weapons, damage controls, normal weapon tech | FOH, A2X `weapon_damage_controls`, `normal_weapon_tech` | `Features::weapon_damage_controls` (switch only); weapons, damage and shields in `sta_sim/src/combat` run regardless of it | partial |
| Point-defence cycles (numbered firing cycles) | FOH, A2X `point_defense_cycles` | `sta_sim/src/combat/pd.rs` | done |
| Fire arcs | A2X `fire_arcs` | `sta_sim/src/combat/weapons.rs` gates legacy hardpoint arcs using the weapon override, then the firing unit's resolved setting. Enabled custom arcs take precedence, and turret traverse limits still apply. | implemented, verified with synthetic firing tests |
| Directional shields (fore/aft, port/starboard) | A2X `directional_shields`, `always_shields` | `sta_content/src/unit.rs` resolves authored quad capacities. `sta_sim/src/world.rs` and `combat/damage.rs` apply per-facing damage and recharge. `STA64_shieldsAsArmour` disables passive recharge and uses hull impacts. | done |
| Energy systems | A2X `energy_systems` | `Features::energy_systems` (switch only); point-defence energy is the separate `pd_energy` rule | partial |
| Turrets, linked hull turrets | A2X `turrets` | Indexed hull-mounted weapons in `sta_content/src/odf.rs`, deterministic traverse in `sta_sim/src/combat/weapons.rs` and glTF pivot posing in `sta64/src/render/turrets.rs`. Mounts share the hull damage state. | Traverse and firing are implemented. In an authored two-mount glTF fixture, both simulated projectiles still launched at the hull centre. |
| Team-change weapons | A2X | `sta_sim/src/ownership.rs` (`team_change_weapons`) | done |
| Resources (data-driven, including races' extra resources) | FO, A2X `resources` | `sta_content/src/resources.rs`, `sta_sim/src/economy`; `extra_resources` is read in `sta_content/src/db.rs` | partial. Mining beams and unload poses resume from saved phases. |
| Officer capacity per profile | FO, A1 | `Features::officer_capacity` (switch only); crew accounting in `sta_sim/src/attrs.rs`, `recrew.rs` | partial |
| Multi-yard builds, build queues | A2X `multi_yard_build`, feature pack queue | `Features::multi_yard_builds` (switch only); `sta_sim/src/production` | partial |
| Construction rig: deploy → weld → reveal | FO | `Features::construction_rigs` (switch only) | partial |
| Upgrade pods (to level 4), cocoon upgrade class | A2X feature pack | `sta_sim/src/ship_upgrades.rs`; `Features::upgrade_pods` is switch only | partial |
| Hybrid research station / yard | A2X hybrid build/runtime | `Features::hybrid_yards` (switch only) | partial |
| Breeders, swarm system, infestation | A2X | `Features::breeders` (switch only) | todo |
| Collective XP | A2X `collective_xp` | `Features::collective_xp` (switch only); ranks in `sta_sim/src/ranks.rs` | partial |
| Squadrons | A2X `squadrons` | `Features::squadrons` (switch only) | todo |
| Station rotation | A2X `station_rotation` | `Features::station_rotation` (switch only) | todo |
| Wreckage | A2X `wreckage` | `Features::wreckage` (switch only) | todo |
| Craft identity | A2X `craft_identity` | `Features::craft_identity` (switch only) | todo |
| Cheats | A2X `cheats` | `sta64/src/cheats`, `sta_mission/src/cheat.rs`; not gated by `Features::cheats` | done |
| A1 compatibility (classlabels, health model, fallbacks) | A2X `a1_compat`, `a1_fallbacks` | `Features::a1_compat`, read widely in `sta_sim`, `sta64` and `sta_content` | partial |
| Repeat build | Roots producer and Fleet Ops 4 admission | `sta_sim::production` | Partial. Roots and FO4 deferred-payment producers rotate completed items when zero-ratio missile reflection is active. Repeats recheck tech and capacity at start. Prepaid producers need original runtime evidence. |
| Onboard subsystem recovery | Armada I craft updates and `*RepairTime` | `sta_sim::combat::a1_recovery` | Partial. Armada I uses whole-point repair and crew modifiers. Damage-disabled systems stay off until full. Special modifiers and yard acceleration remain open. |

## Content and scripting

| Feature | Source | STA64 system | Status |
|---|---|---|---|
| FO Lua mission scripting (MMM, `mmm_loader.dll`) | FO, A2X `missions` | integrated MMM Lua runtime (`sta_mission`), see [MISSIONS.md](MISSIONS.md) | partial |
| Stock DLL missions (`*R.drl` / `*S.dsl`) | stock | not loadable natively; Lua conversion or silent fallback | design |
| SOL maps | A2X `sol_maps` | map loader (`sta_content/src/map.rs`) | partial |
| BZN maps | stock | `sta_bzn` | partial: A2 text/binary, known A1 binary bodies and selected-MDF/precise-path starts; graphical/gameplay acceptance pending ([scope](A1_BZN_SUPPORT.md)) |
| M3D (Star Trek: Legacy) models; child-mod M3D overrides parent SOD | A2X `m3d` (`modules/A2FOM3D`) | `sta_assets::m3d` → shared model, no SOD conversion | done |
| Scene command vocabulary, event marks | Refit `Scene.asi` | `sta_testkit`, `sta_bench` scenarios | partial |

## Multiplayer

| Feature | Source | STA64 system | Status |
|---|---|---|---|
| Internet play without DirectPlay | Refit `Online` | native lockstep (`sta_net`) | partial |

Not a goal: wire compatibility with stock Armada II or FO multiplayer.

## Ammunition rules

`maxPhotonTorpedoes`, `maxQuantumTorpedoes` and `maxShuttleCraft` enable independent stores. The corresponding `*Rate` values are units per second. `*RechargeMode` selects no recharge (`0`), automatic recharge (`1`) or nearby resupply (`2`). The craft starts full. Each committed projectile must cover every positive `*Cost` declared by its weapon. When a volley runs out of any required pool, the remaining projectiles wait until a later firing cycle.

Shipyards and repair ships supply their own team within 200 units by default. `torpedoResupply`, `torpedoResupplyRange` and `canResupplySelf` override that policy. `resupplyValidTargets` accepts case-insensitive `type:` and `odf:` rules, `!` exclusions and `*`. Exact ODF rules take precedence over type rules, then the default. An empty explicit filter denies other craft. A `resupplyweapon` can mark any eligible external craft whose stores its provider is replenishing. Its own filter narrows the provider's filter.

Snapshot format 79 preserves depleted stores and active resupply markers. Older recognized snapshots with matching content start their stores full. The content digest includes gameplay-relevant store, provider and arc settings. The stock HUD reads optional store text positions, labels, tooltips, atlas crops and colours from mounted content.
