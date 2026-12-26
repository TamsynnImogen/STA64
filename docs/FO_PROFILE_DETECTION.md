# Behaviour profiles and Fleet Operations detection

Status: implemented in `crates/sta_content/src/profile.rs` (CON-31, CON-43,
CON-44, the AssetVersion ranges of ADR 0006's 2026-12-03 amendment and the
Roots host rule of its 2026-12-24 amendment). The
sections after "Behaviour profiles" are the history of the decision and are
kept as written; the top section is current.

## Behaviour profiles

STA64 uses `AssetVersion` in the `[Mod]` section of `info.ini` to choose
default rules when engine behaviours differ.

| AssetVersion | Behaviour profile | Explicit profile key |
| --- | --- | --- |
| 10000–19999 | Star Trek Armada I | `sta1classic` |
| 20000–29999 | Star Trek Armada II | `sta2classic` |
| 30000–39999 | Fleet Operations 3 | `fo3` |
| 40000–49999 | Fleet Operations 4 | `fleetops4` |
| 50000–59999 | Jan_B Engine Edits (Roots) | `janb` |
| 60000 and above | STA64 | `native` |

For example, `AssetVersion=30205` selects Fleet Operations 3. The packaged
Fleet Ops 4.0 mod for Roots declares `50000` and therefore selects Jan_B
Engine Edits. Existing explicit `Profile=fo4` and `Profile=fo` declarations
also select Jan_B, as they did before the split.

### Mods inside a Roots install

The original engine never picks rules by `AssetVersion`: the engine of the
install sets them, and the number only decides whether a start-up warning is
shown (read from the hooks, static). A mod under a Roots install whose deciding
declaration is an `AssetVersion` from 30000 to 49999 therefore gets the Roots
rules:

| Declared by the mod | Roots install | Any other install |
| --- | --- | --- |
| `Profile=` or a manifest `profile` | that profile | that profile |
| 10000–29999 | by the table above | by the table above |
| 30000–49999 | Jan_B Engine Edits | by the table above |
| 50000–59999 | Jan_B Engine Edits | Jan_B Engine Edits |
| 60000 and above | STA64 | STA64 |

The host is Roots when the install's base `Data/info.ini` declares it by an
`AssetVersion` from 50000 to 59999, or, when a mod replaced that file, when
`Data/packages.ini` gives a major version of 4; another `Profile` in the base
wins over both. The files are read whether or not `Data` is mounted
(`standalone`). A mod that declares nothing follows the base's number too. Its name alone is not enough:
the name matcher also fits other Fleet Operations installs. A mod folder opened
as an install of its own has no host and follows the table above.

The `Profile:` line in the log then reads `RootsHost: AssetVersion = 40000, host
is Roots`, and a `Note:` line tells the modder that the number is lower than the
install's. An explicit Roots `Profile` beside such a number does not warn there.
There is no load warning and no message on screen.

The [AssetVersion registry](asset-version-reservations.toml) records reserved
targets for the historical Fleet Operations releases and the GOG editions of
Armada I and II. Install metadata can declare these targets in `info.ini`.

Profile declarations are checked from the active mod down through its mounted
parents and base game. Within one layer, `manifest.toml`'s `profile` comes
first, then `[Mod] Profile`, then `[Mod] AssetVersion`. A loose `info.ini`
takes priority over one packaged in a root `.sta`. If an explicit profile
and an assigned AssetVersion range disagree within that layer, the explicit
profile wins with a load warning. Missing and unassigned values let detection
continue. Malformed numbers warn and are skipped. When no layer declares a
profile, STA64 falls back to the Armada I archive signature and the existing
host and layout heuristics.

Mods can enable implemented features under any profile with `[Features]`
in `info.ini` or `Feature_<name>` keys in an ODF. Per-ODF settings override mod
settings. For example, an Armada I mod can set `point_defense_cycles=1` under
`[Features]` and `Feature_directional_shields=1` for an individual ship.

Fleet Operations 4 shares the established Fleet Operations defaults. Its
attack approach, opportunity fire, construction-ship fire and ally assistance
use the existing Armada II rules pending comparison with an independent
Fleet Operations 4 runtime. The Jan_B profile selects the current Roots
rules for those conflicts, including its separate repair and selection rules.

The remaining sections record the history of detection before the range
scheme. The precedence above follows the [ADR 0006 amendments](adr/0006-fo-profile-detection-order.md#amendment-2026-12-03-behaviour-profile-ranges)
of 2026-12-03 and [2026-12-24](adr/0006-fo-profile-detection-order.md#amendment-2026-12-24-mods-inside-a-roots-install).

## Pre-implementation contract (CON-31)

A read-only load of the user's Roots content selected Sta2Classic although
`Data/info.ini` declares `[mod] Name=Fleet Operations: Roots`. The existing
FO-name matcher recognizes that value. The detection loop skips the check
when the layer is named Data, selecting A2 defaults instead. This is a
shared-content profile-selection bug; no original game was executed.

Move only the existing authored `[Mod] Name` FO check so it applies to every
VFS layer, including Data. Continue using the existing ASCII-insensitive
`looks_like_fo` matcher. Keep folder-name hints limited to non-Data layers,
and retain existing loader, A2-layout and empty-Native fallbacks. Do not inspect
executable versions, directory paths or AssetVersion to invent a second
identification policy. (Amended 2026-11-12: `AssetVersion` is now read, see
[ADR 0006](adr/0006-fo-profile-detection-order.md); `[modules]` lists are not read at all.)

The precedence remains:

1. The first valid explicit `[Mod] Profile` in layer priority order wins over
   all heuristics, including an FO Name in a different layer.
2. Without an explicit profile, the existing A1 ZFS signature wins before FO
   hints, even if a layer also names Fleet Operations.
3. The existing FO authored-name matcher applies to all layers. Existing
   non-Data folder and loader hints retain their behaviour.
4. Existing A2 layout and Native fallback rules remain unchanged.

An otherwise plain child mod inherits its FO base's identity. A child or
base needing different semantics can supply an explicit Profile; a name
alone does not turn off a parent/base FO hint. The existing override belongs
in the applicable `info.ini`, for example:

```ini
[Mod]
Profile = Fo4
```

`Profile = Native`, `Sta2Classic` and `Sta1Classic` remain valid alternatives
through the existing parser. Do not rewrite installations or add this key
automatically. The fix makes existing authored metadata effective.

## Scope and observable effect

Only the detection-loop check placement and corresponding module docs change
in `sta_content/src/profile.rs`. Add dedicated `tests/base_profile.rs`, this
document and the CON-31 WORKPLAN row. No change to the name matcher, profile
defaults, feature readers, VFS mounts, original data, numeric parsers, class
roles, dependencies, Bevy or simulation implementation is needed.

`ContentDb::load` should now select Fo4 automatically for the demonstrated
base instead of requiring a forced profile. Existing profile defaults and
resource naming follow that selection; existing `[Features]` and per-ODF
`Feature_...` overrides keep their precedence, including explicit zero.
Choosing Fo4 does not interpret old module activation lists or establish
complete Roots/A2FO functionality. Missing content and other loader warnings
must remain visible.

The corrected profile can change content hashes and gameplay defaults for
previously misidentified installs. This is intentional; do not claim old
wrong-profile save/replay compatibility or alter frozen fixtures to mask it.
Native fake identities, explicit-profile installs and correctly identified
A1/A2/FO content must retain their existing paths. No new wire/save tag or
format version is introduced.

## Verification gates

Use synthetic fixtures for FO names on Data, names on ordinary mod layers,
plain child inheritance, stock/unknown/empty Data, matching case and section
handling, valid explicit profiles at different layers, A1 ZFS precedence,
and existing loader/folder fallbacks. Exercise `ContentDb::load` to verify
automatic profile/features and explicit feature/ODF zero overrides, rather
than testing only the enum returned by `detect`.

Reproduce the installed Roots before/after detection and compare the final
automatic content with an explicitly forced Fo4 load of the same unchanged
VFS. Keep the observed content warnings visible; do not attribute old
warnings to this condition move or claim full content validity. Preserve
input metadata hashes, record the selected source and distinguish this Rust
loader proof from native runtime, visuals, hooks or complete mod acceptance.

Run scoped and shared consumer tests, genuine Native continuation/fake-hash
controls, strict scoped Clippy, workspace all-target compilation, Android
ARM64 client-library checks and an unchanged offline lock refresh. Request
the existing full four-OS CI because profile selection affects effective
content rules. An Android library check alone does not build or run an APK.
The December 2026 desktop alpha remains the priority; desktop and Android
use this same shared loader.

A single append-only TODO check is also permitted under WORKPLAN's shared-file
rule: after merge, use the normal Roots launch and confirm the existing startup
content line reports Fo4, then check skirmish loading and resource labels. No
existing user check is ticked and no client source changes.

## Implemented correction and validation

The existing authored-name check now runs before the Data-layer skip. Seven
focused tests passed, covering base/mod names, inheritance, explicit profiles,
A1 archive precedence, old hints/fallbacks and actual `ContentDb::load` feature
resolution with mod/ODF zero overrides. No matcher or default table changed.

After integration onto main, the six shared consumer suites passed, including
genuine original v8 continuation and the existing Native fake identity. Some
install-gated tests return early without configured inputs; the total is not
complete installed-content acceptance. Strict six-crate all-target Clippy,
workspace all-target compilation, the Android ARM64 client-library check
using NDK 29/API 26, scoped formatting/diff and an unchanged zero-package
offline lock refresh passed. Independent read-only source/test review found
no concrete defect.

A preserved pre-fix executable of our own Rust content probe reproduced
Sta2Classic detection for Roots. On that baseline, the corrected automatic
load matched both forced-Fo4 loads.

Newly merged content/confinement metadata intentionally changes content
identity. The final updated-main check therefore uses its own forced-Fo4
reference: automatic and forced loading both select Fo4 and produce the same
hash, feature bits and warning records. The old and new baseline hashes are
not asserted equal. Warnings remain visible; no complete-mod-validity claim is made.
A1 and stock A2 controls still select Sta1Classic and Sta2Classic.

The selected Roots `info.ini` and ODF archive hashes are unchanged across
the check. This preservation claim does not cover every model or texture.
Private probe sources, logs, baseline executable identity and comparison
receipts stay outside the repository. No original executable was run, no
installation was modified, and no APK or device/visual acceptance is claimed
for this source. The appended TODO item remains the user's manual check.

## Amended 2026-11-12 (Cedric; approved by Tammy)

**Status: approved, in force.** Proposed in #443 and approved by Tammy's merge
the same day; implemented by CON-43. The CON-31 text above stays as written
for its history; where it differs, this section wins. Evidence notes
are kept outside the repository.

The decision (the five-step detection order, the reasons and the consequences) is
recorded in [ADR 0006](adr/0006-fo-profile-detection-order.md). Step numbers below are
those of that ADR.

### Implementation notes (CON-43, 2026-11-12)

- `Profile::detect_with_source` returns a `Detection`: the profile, the step
  (`Explicit`, `Zfs`, `AssetVersion`, `HostBaseInfo`, `Heuristic`), the file
  that decided, what was read there, the `packages.ini` version and the
  warnings. `Profile::detect` is its `.profile`. `ContentDb::load` puts the
  warnings first in its warning list.
- Step 2 reads the `AssetVersion` of the top-most layer that states one,
  `Data` included (the Roots base `Data/info.ini` says 50000). A child mod
  without one inherits its mod parent's. A value below 50000 does not select
  the lineage, and it also skips step 3: a mod that states an older value
  (designed for FO 3.x) is not a Roots mod even under a Roots host, though
  the existing name heuristics still apply to mounted layers.
- Step 3 runs only when no layer states an `AssetVersion`. It finds the host
  `Data` as the mounted `Data` layer or, for a mod folder under `Data/Mods`,
  that mod's grandparent (which must be named `Data`). It reads `info.ini` and
  `packages.ini` there and nothing else; D6 mounting is not touched.
- Step 4 reads `[FleetOps] Version=` of the host `Data/packages.ini` (3.2.7 on
  the FO 3.x and Dominion War installs; the Roots install's own file says
  4.0.0), records it in `Detection`, and a major number of 3 selects
  `Profile::Fo3` (CON-44, D5, `DetectStep::PackagesIni`). It runs after the
  `AssetVersion` and host-`info.ini` steps and before the name heuristics, so
  a Roots mod under any host and an explicit `Profile=` still win. Other
  majors select nothing. FO 3.2.7 and Dominion War had detected as
  `Sta2Classic` until CON-44; their content digest changes (the profile name
  is part of it) and no other install's does.
- The `Fo3` feature row is decided bit by bit from the 3.2.7 and Dominion War
  data in the comment above `Profile::Fo3` in `profile.rs`, each bit with its
  evidence grade (read from data / read from the executable, static / not
  measured). No Roots rule (`pd_energy`, `pd_debt_timer`) and no damage-control
  rule is assumed for 3.2.7: the 3.x `FleetOpsHook.dll` is not analysed.
- The warning: when the detected profile is the Roots lineage (for instance an
  add-on over a Roots `Data`), every layer
  whose `AssetVersion` is below 50000 gets one ("older than the Roots
  lineage this mod loads under"). A malformed value (not a whole number
  in `0..=4294967295`) is ignored with a warning, whatever step decided.
- `Fo4` keeps its name; the rename question above is still open.

### Tests an implementation must add

Install-gated tests (skip cleanly without the install), using the Roots install:

- Base Roots, `Mods/Fleet Ops 4.0`, `Mods/STA2 Classic Mod` and
  `Mods/STA2 Classic Mod Enhanced Gameplay` each detect as the Roots lineage
  (today `Fo4`).
- Stock Armada II detects as `Sta2Classic`; Armada I as `Sta1Classic`.

Synthetic tests:

- A mod with `AssetVersion=30205` does not detect as Roots; `50000` does;
  `49999` does not.
- A mod with no `AssetVersion` under a host whose base `Data/info.ini` names
  Fleet Operations detects as Roots, with the base not mounted.
- An explicit `Profile=` (manifest or `info.ini`) still wins over every step.
- A `.zfs` archive still wins over the new steps.
- A `packages.ini` with `[FleetOps] Version=3.2.7` selects `Fo3` (CON-44), any
  other major selects nothing, and a missing or unparsable file is ignored.
- An older-than-lineage `AssetVersion` produces a warning and no failure.
- Detection results are unchanged for the existing `tests/base_profile.rs`
  cases.

The implementation is the WORKPLAN package CON-43 (now unblocked). ADR 0004 D4 (lineage order) and D5 would
need a follow-up wording change by the normal route; this PR does not touch it.
