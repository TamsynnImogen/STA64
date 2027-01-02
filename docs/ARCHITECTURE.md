# Architecture

Status: current. Workspace members are listed in the root `Cargo.toml`; `sta64` is the game client, on top of `sta64_ui`, the HUD, the menus' widgets and the input, `sta64_render`, what is drawn on the map, and `sta64_shared`, the state they share ([ADR 0016](adr/0016-split-the-sta64-crate.md)). The optional `sta_tools/shell` also uses Bevy.

## Engine choice

Recorded as [ADR 0001](adr/0001-engine-choice.md).

**Bevy** for the client. Its renderer (wgpu) covers Vulkan, DirectX 12 and
Metal from one codebase, which gives Linux, Windows, Apple Silicon and ARM64
without per-platform renderers. The ECS fits an RTS with thousands of
entities, and glTF/KTX2 loading is built in.

Bevy's API changes with every release, and its scheduling is not designed for
deterministic lockstep. Two rules keep that from becoming a problem:

1. **The simulation does not depend on Bevy.** `sta_sim` is plain Rust and
   only takes commands and returns state. Bevy reads that state to render and
   interpolate. A Bevy upgrade can never cause a desync, and the sim can run
   in a headless server, a replay verifier or a test.
2. **Formats and tools do not depend on Bevy.** `a2fmt`, `sta_vfs`, `sta_fpq`,
   `sta_odf`, `sta_assets` (SOD, M3D, glTF, textures, sprites), `sta_bzn`,
   `sta_surface` and `sta_media` are usable from command-line tools
   (`sta_tools`), the asset workbench, and other projects.

The game backend is confined to the `sta64*` crates. The optional tool shell has its own entry point.
[Proposed ADR 0018](adr/0018-client-engine-boundaries.md) maps the client adapters and the plain Rust policies in `crates/sta64_shared/src/engine/`.

### Bevy upgrade checklist

Work to do whenever the Bevy version in the workspace `Cargo.toml` changes:

- Re-diff `crates/sta64_render/src/render/sprites/sprite.wesl` against the new
  `bevy_pbr` `src/render/pbr.wesl` and carry the upstream changes into it,
  keeping only the additions its header lists (ADR 0009, S3). Update the
  version and line range in its header and in `sprite.NOTICE.md`, then run the
  sprite GPU test with `STA64_GPU_TESTS=1` on a hardware adapter: drift shows
  only there.
- Re-diff the `vertex` function of `crates/sta64_render/src/render/sprites/facing.wesl`
  against the new `bevy_pbr` `src/render/mesh.wesl` the same way (its header lists what
  it adds and leaves out), and run the facing GPU test (`sprites/facing_gpu.rs`).
- Re-check `crates/sta64_render/src/render/stored_blend.rs`: it replaces Bevy's
  `main_transparent_pass_3d` and sorts the items of the `Transparent3d` phase
  by their pipeline's target format. Compare that system and its place in
  `Core3d` with the new version, and run `stored_blend_gpu.rs` on a hardware
  adapter.
- Re-check the bindless path of the sprite material (ADR 0009, S2 as amended):
  `SpriteTint` binds a storage buffer as a bindless binding array, which Bevy's
  own documentation does not yet describe as supported. Check that the
  `#[bindless]` and `binding_array` attributes still mean the same, that
  `material_uses_bindless_resources` still decides the form, and that the
  sprite GPU test still prints `sprite material: bindless` on a desktop
  adapter and passes.

## Layers

```
          user-owned install (Data, Mods, FPQ)       STA64 Data (open formats)
                          \                             /
                           sta_vfs  (layered, case-insensitive)
                              |
        a2fmt / sta_fpq / sta_odf / sta_assets / sta_bzn / sta_surface /
        sta_media / json5 loaders
                              |
     sta_core (Fixed, Vec3, ids, ticks)   <- shared by everything below
                              |
              sta_content: content database (typed, validated, maps)
                              |
              sta_sim (fixed-point, lockstep)
              commands in, views + events + digest out
                /          |           |            \
           sta_ai     sta_mission   sta_net       sta_bench
          (players)   (Lua, as a   (lockstep     (scenes, scenarios,
                      controller)   relay)        in-process runner)
                \          |           |            /
                     sta64_shared (Bevy: shared client state, sim link)
                                 |
                     sta64_render (Bevy: what is drawn on the map)
                                 |
                     sta64_ui (Bevy: HUD, menus' widgets, input)
                                 |
                     sta64 client (Bevy)
                     menus / match / saves / audio
```

`sta_testkit` (shared test helpers), `sta_tools` (command-line tools) and
`sta_fontbake` (font baking) sit beside this picture. `sta_mission_convert`
(mission conversion on the player's machine) sits beside `sta_mission`.

Dependencies only point down this picture, enforced by `Cargo.toml`. The
format crates (`a2fmt`, `sta_fpq`, `sta_vfs`, `sta_odf`, `sta_bzn`,
`sta_assets`, `sta_surface`, `sta_media`) do not depend on `sta_core`; `sta_sim` never
depends on `sta_ai`, `sta_mission` or `sta_net`, which plug in through its
traits. The seams between these crates are specified in
[WORKPLAN.md](WORKPLAN.md), "Seams".

## Frontend menus

The stock frontend uses the installed shell's navigation column and
shell regions for the following screens. STA64's interface keeps
its own title, match setup and relay controls. Shell artwork is resolved
from the active install or mod. These references come from static inspection
of the original executables.

The SOL scene supplies the 3D background. Shell pictures draw between the
scene and the interactive widgets, with authored alpha where available.
Opaque legacy pictures are translucent. Buttons use the installed shell
images for their interaction states and keep the widget kit's labels and
input. Missing pictures or button images fall back to the scene and
widget kit.

## Pre-match deployment

Windowed offline launches use the existing `Loading` state and `SimLink`.
The deployment resource holds the tick loop before the link is created,
through map readiness, and through any arrival. Leaving `Loading` clears
input accumulated over the briefing and resets the animation clock's debt
before gameplay resumes. Neither the deployment director nor its random
visuals uses the simulation clock or random stream.

The Instant Action setup gives the selected seat and authored race start
mode to the same loadout resolver that sets up the match. A separate
render-layer scene reuses the menu SOL importer, camera and departure
director, and model/texture/part caches. Cosmetic ships have no simulation
IDs. Arrival lights and flashes attach to the authoritative starting
entities on the gameplay camera. Their positions come from the map's
starting grid.

A future native avatar chooser can resolve the seat's loadout before the
existing map-build request. The legacy Fleet Operations path defers the
fleet until its in-game replacement mechanics run. A future arrival hook
can consume the resulting entity IDs when the selection finishes. For
the presentation settings, mod mount paths and network barrier, see
[Pre-match deployment](DEPLOYMENT.md).

## Simulation rules

Recorded as [ADR 0002](adr/0002-deterministic-simulation.md).

- Fixed-point (`Fixed`, 32.32) for all sim state. No `f32`/`f64` in state.
- Fixed tick rate (`TICK_HZ`); the renderer interpolates between ticks.
- Entities live in id-ordered storage; no hash-order iteration.
- One seeded RNG per sim.
- Per-tick state digest for desync detection and replay verification.
- Player commands are the only input. Replays are the seed plus the command
  log.

## Content profiles

The mounted mod can select a [behaviour profile](FO_PROFILE_DETECTION.md#behaviour-profiles)
through `AssetVersion` in `info.ini`.

| Profile | Purpose |
|---|---|
| `STA64` native | Main showcase. New features and formats start here. |
| `fleetops4` | Fleet Operations 4 compatibility. |
| `fo3` | Fleet Operations 3 compatibility. |
| `janb` | Jan_B Engine Edits (Roots). |
| `STA2 Classic` | Stock Armada II behaviour. |
| `STA1 Classic` | Armada I behaviour (e.g. `wingman`→`craft`, shields-then-death health model, `addon/` ODF layout). |

Profiles set default rules. Mods can enable implemented features at the mod or
ODF level.

### Rules that differ between the games

Where the games differ inside one subject, a `rules.rs` beside the code says so
once ([ADR 0017](adr/0017-simulation-state-and-profile-rules.md)). The rest of the subject asks the rule, not the profile. Unit and mod keys
lie on top. `crates/sta_sim/src/repair/rules.rs` is the example to copy.
Subjects without such a file still test the profile where they need it.

How to write one:

1. List every place in the subject that asks for the game, and what each game
   gets there. The conversion changes no behaviour.
2. Split by question. A struct holds only values that are read together; each
   struct has its own `match` that names every game and has no `_`, so the
   compiler asks about a new one.
3. A lone difference that is used once stays where it is, as a full `match`.
4. Inherit only from a real relative: `..FLEET_OPS` for Roots, which is built on
   it. A game that is nobody's variant is written out in full, so that a new
   field makes someone choose for it.
5. Grade the evidence of each value where it is set, never for the whole file:
   weak evidence must not look strong.
6. Name fields and variants for what happens, so that the line that asks reads
   without the rules file. A plain yes or no is a bool, not an enum. An enum
   variant carries data only if every reader matches on the variant.
7. Compare where the rule is used. Write a method only where two callers share
   the decision or its test would otherwise need a whole match.
8. A key that a unit or a mod sets stays where it is read, on top of the rule.
9. Two places that disagree today get two fields next to each other, a test at
   each place and a line in `docs/todo/`. The fix is a change of its own.

## Formats

Every legacy format stays supported. New native content uses modern open
formats. Where each legacy format came from:

| Origin | Models | Textures |
|---|---|---|
| Armada II (stock) | SOD | TGA (RGB texture folder) |
| Fleet Operations | — | DDS |
| A2FOExtensions | M3D (Star Trek: Legacy) | — |
| STA64 native | glTF / GLB | KTX2 (PNG fallback) |

Every model format loads straight into one engine-side model type
(`sta_assets::model`). Nothing is converted to another format at load, so
M3D keeps the specular, glow and normal maps that SOD cannot express.

Lookup by bare name (as ODFs and SODs reference assets): a file in a
higher-priority mod layer wins. Within one layer the newest format
wins: KTX2 > DDS > TGA > PNG, and GLB > glTF > SOD > M3D. Textures of the
Fleet Operations and Roots profiles are asked for as their hooks ask first
(a loose DDS in `textures` of any layer, then a TGA there), so a mod shows
the file the original shows; see the handbook, Graphics > Textures. This matches
A2FOExtensions: an M3D in a child mod overrides a parent's SOD, but a SOD
beside an M3D in the same mod wins.

| Kind | Legacy (read) | Native (read/write) |
|---|---|---|
| Data/config | ODF, cfg, spr, techtree, `info.ini` | JSON5 |
| Models | SOD (1.4–1.93), M3D | glTF/GLB (SODX deferred) |
| Textures | TGA (incl. colour-mapped), DDS (DXT1/3/5, uncompressed), Borg `_b` variants, hand-authored `_1.._n` mip chains, height maps | KTX2 (PNG fallback) |
| Maps | BZN | JSON5 scene + glTF |
| Archives | FPQ v2 (raw/LZO) | plain folders |
| Audio | WAV, MP3 | OGG |
| Video | BIK (via FFmpeg) | WebM/AV1 |
| Scripts | FO Lua | Lua (same API, extended) |

`crates/a2fmt` is vendored from Armada II Refit (MIT, see its `VENDORED.md`)
and provides the SOD, TGA, sprite-table and ODF readers.

## Legal boundary

Recorded as [ADR 0003](adr/0003-clean-room-content-policy.md).

- No original game binaries, art, audio, data or decompiled code in this
  repository.
- Behaviour is documented from observation and from our own analysis notes,
  then reimplemented. Addresses and reverse-engineering notes stay in the
  analysis repositories, not here.
- Third-party code, such as MIT-licensed Armada II Refit code, may be reused
  with its licence notice kept.
