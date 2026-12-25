# ADR 0018: Separate client policy from Bevy delivery

- **Status:** proposed
- **Date:** 2026-12-21
- **Deciders:** project maintainers through PR review. Replacing the active backend requires a separate decision amending ADR 0001.
- **Relates to:** [0001](0001-engine-choice.md), [0002](0002-deterministic-simulation.md), [0016](0016-split-the-sta64-crate.md), [0017](0017-simulation-state-and-profile-rules.md), WORKPLAN S8–S10, #2392

## Context

STA64 already has a headless engine for game rules. The client assembles Bevy
systems and sometimes puts reusable decisions inside them. For example,
audio and footage both imported a visibility filter from the renderer.
Moving that decision once permits independent testing and keeps all three
consumers on the same fog and cloak rules.

ADR 0016 describes the cycles and a potential compilation-unit split.
This decision concerns which *types* can cross the client boundary. It can
be applied inside the existing crate regardless of the K8 build experiment.
It changes neither the crate layout nor simulation state ownership.

### Dependency inventory

At the Phase 0 baseline, the 21 workspace members have two direct entry
points. The game depends on Bevy 0.20.1 with 2D, 3D, UI, DDS, PNG and JPEG.
Android adds native activity support. The dev feature requests dynamic
linking and perf-trace enables tracing and debug. The optional sta_tools
shell enables Bevy and bevy_egui 0.43.1. The default CLI has neither.
Kira uses CPAL independently of Bevy audio.

Cargo.lock includes 72 Bevy-named packages across configurations. The
Linux x86-64 default game tree (normal and build edges) contains 66 including
the facade. The other six are bevy_android, bevy_audio, bevy_dev_tools,
bevy_dylib, bevy_egui and bevy_feathers. Cargo metadata can resolve more
packages than a particular build activates. For the exact transitive
inventory and the paths to each package, run from the workspace root

```sh
python3 tools/test_engine_policy.py
python3 tools/test_engine_deps.py
tools/agent-cargo tree --locked -p sta64 -e normal,build
tools/agent-cargo tree --locked -p sta_tools --features shell -e normal,build
tools/agent-cargo metadata --locked --format-version 1 --filter-platform x86_64-unknown-linux-gnu | python3 tools/engine_deps.py --list
```

Repeat metadata with the deployment target and with
`--features sta_tools/shell`. Run the default check too, to cover the
headless tools. The checker follows resolved package IDs, including build
and test dependencies, and reports a path from each offending member.
Device-specific features need their own build. To locate source-level
exposure, run `rg -l 'bevy::' crates/{sta64,sta64_shared,sta64_render,sta64_ui,sta_tools}/src` and inspect
prelude imports alongside derives, queries, shader imports and schedules.

### Current and transitional dependencies

Arrows denote dependencies. Shared request types have no device ownership.

```mermaid
flowchart TD
    host["sta64 host · lib, app, plugins"] --> adapters["Bevy schedules and adapters"]
    host --> link["sim_link · commands, views and messages"]
    adapters --> link
    adapters --> policy["engine · actions, pace, lifecycle, audio, presentation"]
    link --> policy
    adapters --> bevy["Bevy ECS, window, UI and renderer"]
    adapters --> mixer["Mixer · Kira or NullAudio"]
    bevy --> gpu["wgpu"]
    link --> sim["sta_sim · WorldSource"]
    policy --> sim
    peers["sta_net, sta_mission, sta_ai, sta_bench"] --> sim
    sim --> content["sta_content and sta_core"]
    content --> formats["legacy readers and sta_vfs"]
    shell["optional sta_tools shell"] --> bevy
```

| Owner | Current integration and dependency rule |
|---|---|
| Core and simulation | sta_core owns EntityId, ContentKey, Tick and fixed-point values. sta_sim owns commands, views, events and digests. An ID is scoped to its world or content database. Never serialise a Bevy Entity or Handle in their place. |
| Runtime and scheduling | lib, app and plugins own modes, AppState and plugin installation. Update orders Bench → Input → SimLink → Interpolate → Render → Ui → Audio. Keep the single step authority in the link. Clock owns AnimClock, Time inputs and animation debt. engine::pace owns profile speed conversion. |
| ECS bridge | sim_link owns SimEntity, SimEntities, Selection, CommandQueue and the two shared views. Queries, Commands, local change detection, Res and ResMut remain host-side. SimMsg, OrderIssued and SelectionChanged are delivery mechanisms. Preserve their order and lifetime. |
| Assets and legacy compatibility | sta_vfs, sta_content, sta_assets, sta_odf, sta_bzn, sta_surface and sta_media own lookup, profile rules, formats and decoding. shared::mounted::Mounted exposes the mount as a resource. Leave AssetServer, Assets, Handle, caches and uploads at the client edge. Invalidate by mount before reusing an identity. |
| Rendering and animation | render/units, map and render/fx own Transform, Mesh, materials, scene nodes, GPU buffers and shader bindings. Share engine::presentation filtering with audio and footage. Animation samples the existing clock. Keep map-space coordinates until conversion. Keep shader checks from ARCHITECTURE.md. |
| Audio | engine::audio carries map-space playback, bus and script requests. sim_link implements Message and registers each queue once. audio owns readers, resolver, event gates, duration reports, Mixer and device lifecycle. |
| Input, platform and UI | engine::actions owns persisted names. shared/keys maps ButtonInput and KeyCode. platform maps AppLifecycle to engine::lifecycle and clears pending input. Frontend, editor and UI own window picking, GUI capture, Node, HudFeed and sprite painting. |
| Networking and tools | sta_net and controllers keep lockstep and protocol outside Bevy. Client game systems drive the connection. Sim-only runs without App. Windowless bench uses MinimalPlugins, and offscreen frames additionally need GPU resources. |

LocalPlayer, settings, CineractiveState and the camera markers live in
sta64_shared since the crate split (ADR 0016). SelectRadius stays in
render/units, and game flow also touches UnitModels. Keep those on the
adapter side until a specific consumer can be moved with its tests.

## Decision

**B1.** Keep the active Bevy backend. Put client decisions with multiple
consumers in `crates/sta64_shared/src/engine/` when they can run with plain Rust,
sta_content and sta_sim. Keep physical device APIs, ECS traits and host
resources in adapters. Re-export existing names at S8 and S9. Pass the
existing payloads directly. No extra queue, per-entity dispatch, snapshot
copy or parallel ID registry.

**B2.** For a future native Rust host, retain domain crates, tick authority
and content resolution. A platform loop would provide elapsed time and
actions to the frame driver. Consumers would read the same immutable views
and submit visible work to a wgpu renderer with backend-owned upload and
resource lifetimes. Standalone ECS or other Bevy crates can remain where
useful. Choose each implementation only after its comparison passes.

**B3. Migration checklist.** Review ownership and measure each change independently.

- [ ] Phase 0 · #2392. Compile the shared policy without Bevy. Verify existing paths and client behaviour.
- [ ] #2393. Separate frame budgeting and compare pause, lockstep and command latency.
- [ ] #2394. Replay device and focus transitions through named actions. Preserve GUI capture.
- [ ] #2395. Compare request order and mixer calls with NullAudio, then installed playback.
- [ ] #2396. Check asset identity, hot reload, eviction and mod switches before changing uploads.
- [ ] #2397. Compare one visible-unit submission and animation with the current renderer.
- [ ] #2398. Verify a selection panel and its interactions across existing layouts.
- [ ] Review the evidence with maintainers before changing a backend, schedule or crate boundary.

## Alternatives considered

A wholesale rewrite would combine timing, rendering and compatibility risks.
A trait per ECS operation would expose the same scheduling assumptions and
increase the cost of queries. Existing value types and concrete adapters
are enough for these consumers.

## Consequences

One implementation serves each rule. The compiler still links Bevy into
the game. The dependency check guards packages, while the standalone Rust
test guards the private module. Preserving type paths through re-exports
does not guarantee identical diagnostic type names. Keep those out of
persistent identifiers.

For each step compare the same toolchain, features, profile, mount, map,
seed, camera and resolution. Record both commits. Run workspace all-target
checks, Clippy and client tests, including lifecycle, input, audio, fog,
replay and lockstep. Compare sim-only and headless digests at equal ticks.
Check installation reports for Armada I, II, FO3, FO4 and Roots, plus a
layered mod. Compare fixed-tick frames and exercise real input and audio.
Measure executable bytes, process peak RSS, load time, CPU time, GPU pass
time and VRAM separately over repeated warm runs. Investigate divergent
digests, newly visible objects, output changes or repeatable slowdowns
before continuing. Keep raw captures and measurements outside the repo.
Each extraction can be reverted independently in reverse order.

## Open questions

Which host and rendering costs justify replacing a Bevy subsystem?
Which target hardware and release-build thresholds should gate that decision?
The first comparison can establish feasibility only.
