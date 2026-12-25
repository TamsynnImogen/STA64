# Station construction visuals

Status: implemented (`crates/sta64_render/src/render/{construction,construction_gpu,build_visuals,fx/bees}.rs`; the movement lock is in `sta_sim`). The text keeps its original contract and validation structure; evidence sections are reduced to STA64's own rules, and stock-game numbers and names are not recorded here.

**Since the face-limit reveal (#1960):** without `constructionChunks` every game profile reveals an unfinished model
by face limit, as the originals do: nothing for a fixed delay, then the first n faces in the engine's draw order, n
growing with the build time; the first bee weld no longer gates it, and the build sparks run along each newly revealed
face's edges (`render/construction.rs`). The chunk reveal described below is what a unit gets when it sets
`constructionChunks`, and the Native profile's default.

## Contract (before implementation)

The initial RND-11 candidate changed presentation only. Following live feedback,
the shared simulation also holds constructors stationary while welding and
refuses new movement/build orders until completion or explicit Stop. Stop
cancels the unfinished station using the existing non-refundable active-weld
payment rule. Approach movement and pending-deploy refunds remain available.
`UnitView.progress`, construction duration and save/wire layouts are unchanged;
the lock derives from existing weld records. An unfinished station reveals opaque geometry in discrete spatial
chunks. It does not fade its entire hull in. Cloaking still uses its existing
independent opacity path.

The same geometry plan supplies the next unrevealed chunk's triangle-edge weld
targets, transformed through the actual model hierarchy. Beam endpoints, weld
flares and spark origins use those targets. Target selection must not use a
sphere around the station. Finished instances retain their original meshes and
materials; partial instance indices never modify a shared cached mesh.

Only models attached while under construction allocate reveal data. Index
updates occur on chunk transitions, not every frame. Completion restores the
original shared mesh and releases private partial meshes. The part cache keeps
one reusable CPU-readable full mesh per construction model/material variant;
that shared source remains cached after completion, whereas per-instance
partial buffers and edge plans are released. Normal model spawning continues
using GPU-only meshes. Missing or destroyed stations/builders and cancelled
jobs must release their effects.

`constructionChunks` is an optional STA64 presentation key in the **station's
resolved ODF**, default 24, valid 1..256. It determines a deterministic spatial
partition, not native-authored build sections: no such section metadata is
currently exposed by STA64's model parsers. All original triangles are restored
at completion, preserving winding, materials, attributes and model transforms.

The **constructor's resolved ODF** provides `numberOfWorkerBees`, `workerBeeName`,
`workerBeeHardpoints`, `weldingBeamSprite`, `weldingBeamWidth`,
`timeUntilTakeoff`, `timeWelding` and `timeUntilClosure`. Explicit zero timings
and widths are respected. An absent hardpoint list falls back to the builder
origin; an authored name that cannot be found also emits a diagnostic. Named
nodes use their animated model transforms. No original
ODF or sprite file is modified. The existing procedural Refit effects remain a
fallback when the named sprite is unavailable.

Bees wait at home, leave after the takeoff delay, move between actual pending
chunk edges, dwell for `timeWelding`, and return home at completion/cancellation.
Welding is disabled during travel and return. Closure delay begins after return;
production-end model animation should wait for the returning bees. Visual
timings use `AnimClock`, including pause/replay behavior, not wall time.
`STA64_workerBeeStandOff` in the constructor ODF sets minimum outward hover
clearance (default 15 world units; explicit zero is allowed). Geometry stays
hidden until the first completed weld interval, then visual progress is rebased
over the remaining simulation progress so logical completion is not delayed.

## Native evidence and limits

A mod's constructor ODFs author the bee count, hardpoint names, beam sprite
and the three timing values; STA64 documents fallbacks where a key is absent
and a mod may override each. The beam sprite and timings an original engine
uses as class defaults are not established by the data an install carries, so
nothing here claims them.

Construction bees in the originals show home/exit, travel, timed welding,
return and closure states (read from the executable, static; the findings stay
outside the repository). The A2FOExtensions animation module defers the
production-end animation until every bee has returned; this does not extend
logical station construction time. These are static source findings, not
native runtime acceptance or proof of identical behaviour across the games.

No original game executable was run. The movement lock was requested by the
user; the inspected binaries have not established original movement admission
or cancellation refund behaviour, bee hover distance or weld movement rules.
Historical patched-host notes are not clean evidence.

The building effect selects a mesh triangle corner through an ordinal and
transforms its position; this does not establish the boundary policy above.
The effect uses the mounted mod's sprite table and its authored beam and spark
animation textures; it does not replace them.

## Verification gates

CPU tests: empty/partial/full geometry, next-chunk edge membership, transformed
targets, independent instances and cleanup; ODF overrides/zero values,
hardpoint transforms, waiting/travel/welding/return phases, paused/replayed
animation and simultaneous constructors. Existing cloak and Sabre rendering
checks must continue passing. Build an optimized desktop candidate for a manual
station build with a Classic mod, including cancellation and a second build.
No Android APK or device support is established by these presentation changes.

## Mod overrides

Keep the worker-bee fields in the constructor's ODF (or its inherited
constructor base file). For example, with illustrative values:

```odf
numberOfWorkerBees = 2
workerBeeHardpoints = "bee_a" "bee_b"
weldingBeamSprite = "<beam sprite in the mod's sprite table>"
weldingBeamWidth = 1.0
timeUntilTakeoff = 2.0
timeWelding = 0.5
timeUntilClosure = 2.0
```

Keep `workerBeeName` set to the mod's existing bee model. Put the optional
`constructionChunks = 24` on the **station** being built. These are ordinary
resolved ODF values: inherited values can be replaced in a child ODF or a mod
layer without changing the original installation.

## Headless checks

The regular client library suite includes geometry, motion and animation tests.
The optional real-asset render check requires an installed model and a working
graphics adapter, but creates no window and sends no desktop input:

```sh
STA64_GPU_TESTS=1 STA64_CONSTRUCTION_TESTS=1 \
STA64_TEST_ROOTS_INSTALL="<install root>" STA64_TEST_ROOTS_MOD="<active mod>" \
STA64_TEST_MODEL=<station model name> STA64_GPU_OUT="<new output directory>" \
cargo test -p sta64_render --lib --jobs 2 \
  installed_station_reveals_opaque_chunks_offscreen -- --nocapture --test-threads=1
```

It advances one instance from zero to half progress after GPU extraction,
then completes it with the hull depth prepass enabled. It checks that zero
shows no hull, compares the partial hull with the full silhouette, and compares
the completed instance with an untouched original mesh. It does not by itself
verify worker movement or complete in-game construction acceptance. Existing
Sabre rendering checks remain separate.

## Validation (2026-11-11)

### Live feedback follow-up

The first live candidate was rejected: bees hovered too close to the hull for
the beam to be visible, and chunks appeared before welding had taken effect.
The default stand-off is 15 world units, outward from the station centre;
`STA64_workerBeeStandOff` on the constructor ODF overrides it. This minimum
beam clearance is STA64 presentation policy, not a recovered native default.

For constructors with active bees, geometry stays at zero until a bee completes
its first `timeWelding` interval, then visual progress is rebased over the
remaining simulation progress. This prevents an initial jump while keeping
logical completion at the existing simulation tick. Constructors without bees
retain progress-based chunk reveal. Completion always restores the full model,
including exceptionally short jobs that finish before bee arrival.

The constructor stops and refuses movement once station welding starts. The
approach to a chosen construction site is still mobile; Stop/cancellation and
completion release the lock. It uses the existing active weld record rather
than save/wire state, is enforced in shared simulation (queued orders and
already-running movement included), and is visible through the existing
`BUILDING` view flag, so Move/Mine/Build controls are unavailable while Stop
remains. Skirmish AI uses that flag to choose idle constructors and avoids
issuing replacement builds to a welding rig. Collision separation treats a
welding constructor as fixed; old waypoints and residual velocity are cleared.
Explicit Stop removes its unfinished child without refunding the active weld,
and Stop on an unfinished station cancels that site and releases its
constructor too. This is an intentional gameplay change; engines running
different gameplay versions should not be mixed although the wire layout is
unchanged.

### Evidence

- Client tests cover the geometry partition/edge/restore checks, ODF hardpoints
  and zero overrides, waiting/travel/welding/return phases, late geometry,
  parallel constructor binding, bay closure and consecutive jobs. Lock tests
  cover all content profiles, direct/queued moves, replacement builds, mixed
  groups, residual velocity, explicit Stop on either constructor or site,
  destruction and snapshot continuation. Existing completion ticks are
  unchanged.
- The real-asset GPU check shows no hull at zero progress, a partial hull at
  half and a completed silhouette that matches the untouched reference exactly,
  with and without the depth prepass; the cloak/prepass regression stays
  unchanged. Android compilation is not an APK or device test.
- The user inspected an optimized build and confirmed the three requested
  fixes: visible beams, later chunk reveal and a fixed constructor under
  normal and queued movement. FPS was not reported; broader native visual
  parity and Android runtime remain unverified.
- Chunk order is the STA64 spatial policy, not recovered native section
  ordering. The 24-bee presentation cap remains; it does not alter simulation
  unit limits.
