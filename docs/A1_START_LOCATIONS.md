# A1 start locations (CON-28)

Status: implemented (`crates/sta_bzn/src/a1/starts.rs`; selected-map use in `sta_content`). Open as stated at the end: configuration-backed fallbacks for maps without a companion.

Add pure format-side helpers to
`sta_bzn::a1`; content conversion and client integration follow separately.
The OpenSourced-Space-RTS audit exposed the A1 map gap, and the existing
A2FOExtensions MDF reader supplied an additional format lead. Check gameplay
placement against the original A1 executable rather than inverting preview pixels.

## Original behaviour followed

Evidence grade: read from the original A1 executable (static); the
instruction-level notes are kept outside the repository.

- The MDF reader reads `StartLocations`, accepting 2..8; a missing or
  out-of-range count falls back to eight. The MDF writer projects the first
  `Camera_i` point to a coarse preview grid. Those integer coordinates lose
  precision; the A2FO host adapter's inverse-projection policy is not an original A1
  world-position rule.
- A new game resolves a team's start through its exact `Camera_i` label and
  copies the first point's XYZ. Starting units can receive additional native
  placement offsets; this helper resolves the base point only, not that
  loadout algorithm.
- The label lookup compares complete labels case-sensitively and returns the
  first matching path in retained order. A missing path uses a native fallback
  with centre XZ and mean the config's combat floor and ceiling Y. These are
  configuration values, not the map's vertical bounds. Do not substitute the
  map Y midpoint or silently invent this fallback in the format crate.

Private instruction captures and source fingerprints remain outside the repo.
Not executed in the original game.

## API and supported subset

Add `mdf_start_count(&[u8]) -> Result<u8, StartError>` and
`player_start_positions(&MapData, u8) -> Result<Vec<[f32; 3]>, StartError>`.
No new dependencies, format fields, defaults, content hashes or serialization.

The count helper recognizes exactly `StartLocations = <unsigned decimal>`
with ASCII whitespace around the key/value, LF/CRLF/CR lines and an optional
final newline. It ignores unrelated lines, including preview `Start1` etc.
Require one complete canonical assignment, reject duplicate assignments,
invalid/overflowing decimal values and counts outside 2..8. Similar key prefixes
must not match. Unrelated bytes need no whole-file UTF-8 conversion.

This is deliberately a checked canonical subset, not a complete reproduction
of the native configuration reader's prefix matching, scanf handling, duplicate
policy, malformed input or default-eight fallback. Errors remain explicit.
It is not an MDF preview-coordinate validator or writer.

The position helper requires count 2..8, then resolves `Camera_1` through
`Camera_n` in numerical order. Use the first exact matching path and its first
point. Preserve all three finite coordinates, including Y, off-map positions,
fractional values and coincident starts. Do not quantize, mirror, clamp, sort
paths, deduplicate starts or skip an empty first duplicate to find a later one.
Missing, empty or nonfinite requested paths reject the whole result; never
return a misleading partial list. The source `MapData` remains unchanged.

Errors distinguish missing/duplicate/invalid/out-of-range count and
missing/empty/nonfinite camera slots. No neutral entry is fabricated. Returned
element `i` is the base point for native team `i + 1`, ready for a subsequent
content adapter to map to existing STA64 slot `i`.

## Integration boundary

Current `MapDef::convert_bzn_in` has no selected-file argument. The client
overwrites the converted map name only afterward, so the BZN's internal
`msn_filename` cannot safely name a renamed mod map's companion. A subsequent
small additive seam must carry the selected VFS basename/path through shared
conversion before loading MDF. Keep campaign discovery, loose/archive/mod
precedence and existing A2 starts intact. Do not change shared core types or
client callers as a shortcut in this package.

These helpers alone do not enable A1 skirmish, camera motion, path-following,
AOI behaviour, multiplayer protocol compatibility or full A1 gameplay.

## Validation plan

Synthetic tests cover the canonical count syntax and refusals, precise XYZ,
case-sensitive/first-match labels, empty/missing/nonfinite paths, identical and
off-map starts, count limits, deterministic ordering and no source mutation.
An explicitly ignored opt-in corpus test reads every installed A1 BZN and
its MDF companion, resolves each announced start and verifies a known precise
point independently of MDF grid values. Hash original inputs before
and after; never commit game data or private binary excerpts.

Run scoped BZN and relevant consumer tests, strict scoped Clippy, workspace
all-targets checking and an Android ARM64 library check where available. These
checks do not build an APK or establish device/gameplay acceptance. The
December 2026 desktop alpha stays the priority, with no new release dependency
or invented completion date.

## Implemented helpers and checks

`sta_bzn::a1::{mdf_start_count, player_start_positions}` implement the checked
subset above. A caller with independently selected BZN and MDF bytes can parse
the BZN, require its `a1` data, read the count, then resolve the precise points.
The helpers perform no companion lookup and change neither the parsed source
nor `Map.start_locs`. The subsequent [selected-map seam](SELECTED_MAP_CONVERSION.md)
connects them to content conversion and the client using explicit source identity.

The BZN suite passed with the installed corpus tests explicitly
enabled. Every original A1 map retains its objects; every MDF companion
has a matching BZN and resolves its starts. A checked first point matches its
independently inspected binary32 XYZ payload exactly. The A2 control set still
parses with no declared-count mismatches.

Independent review found a corpus-test gap that could leave an orphan MDF
unchecked; the explicit matching-stem assertion is now included. The six
dedicated tests passed again after that correction. Strict BZN Clippy and an
Android ARM64 BZN library check through cargo-ndk/NDK API 26 passed. The content
and mission library suites passed; their optional
install-gated cases are not proof of installed mission execution. The
original BZN/MDF SHA-256 values remained unchanged.

Workspace all-targets checking, formatting and diff checks passed. An offline
workspace lock refresh changed zero packages and left `Cargo.lock` unchanged.
No new APK or device/runtime claim is made for these helpers.

## Native reader and missing-path fallback (CON-42)

Evidence grade: read from the original A1 executable (static); not executed in
the original game, and the map-list enumeration that decides which maps are
offered was not traced.

- `native_mdf_start_count` follows the original reader, which never fails:
  an absent file, missing key, unparsable value or count outside 2..8 give
  eight. The key matches as a case-insensitive prefix on a line that also
  holds `=`; the first such line wins; the value is read as `= %d`
  (so `2x` is 2); an LF followed by a space or tab continues the line; the
  file ends at its first NUL. A failed `%d` leaves an uninitialised native
  field, modelled as eight. `#include` lines are not followed. A UTF-8 BOM, leading blanks or CR-only line
  endings keep the key from matching at line start and give eight (the strict
  reader accepted them); `%d` overflow is not measured.
- `player_start_positions_with_fallback`: a team with no `Camera_i` path starts
  at the map's centre XZ and the mean of the combat floor and
  ceiling (read from `RTS_CFG.h`; without both keys a missing
  path still rejects the result). A present but empty or non-finite path
  still rejects the result: native behaviour there is not measured.
- Content conversion uses the native count only. STA64's own choice (not a
  measured rule): seats are offered only for the leading run of teams that
  have a `Camera_i` path, with a warning when that is fewer than the count
  (fewer than two gives no starts). The native fallback point is not used for
  seats, because it would stack them on the map centre and what the original
  setup screen and spawn path do with such seats was not traced. The fallback
  helper stays available in `sta_bzn`. A map with no companion keeps no starts
  (not measured; native lists appear to enumerate `.mdf` files). All stock
  companions give the same starts as before. The done-when item for maps
  without a companion and for extra seats stays open: not measured.
- Leading blanks before the key: the native comparison is at line start, so
  ` StartLocations = 4` gives eight; this follows the static reading and was
  not run on the original.
