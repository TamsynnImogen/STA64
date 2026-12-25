# A2FOExtensions compatibility baseline

[Feature matrix](A2FO_COMPATIBILITY.csv) · [Field index](A2FO_FIELDS.csv) · [Tracker #2276](https://github.com/TamsynnImogen/STA64/issues/2276) · [Guide comparison](A2FO_GUIDE.md)

The most immediate risks are mod selection, missing costs, unsupported shield layouts and
the difference between a build descriptor and a real ship. A parsed key, a feature flag
and a matching string in source are insufficient evidence of gameplay support.

## Stock shield segment presentation (#2223)

For the authored templates from #2339, the stock single-unit HUD uses
`dstc` and `dsts` for three sectors, `dsh` for fore/aft and `dshs` for
port/starboard. A missing sector has no track. A depleted sector retains
its track. This does not affect combat routing or visibility. Existing
quad remaps and the ammunition panel are separate controls. The module
remains partial pending installed sprite, numeric fallback and timing checks.

Run `ui::hud::stock::shield_ring::gpu::mounted_sector_masks_are_mirrored_on_the_correct_axes`
with `STA64_GPU_TESTS=1` and optionally set `STA64_GPU_OUT` to a directory
for the four synthetic panels. The fixture tests the HUD independently
of simulation loading and requires no game install.

## Field Yards after the baseline

Row 69 (#2295), A2FOSquadrons, is partial. The guide's Configuration boundary
(p. 564) and the extension's FOtestPodSelection scenario describe a research
root with selectable shipyard children. An effective `selectPodsTogether = 1`
enables clicks from either end and whole-group Shift toggles. The flag is off
by default. The simulator attaches yards independently of this input option.
Each child consumes a usable `podHardpoints` socket and retains its queue.
The live relation survives snapshots without a new save field.

FO3, FO4, Roots and Native have automated coverage in
`sta_sim/tests/research_pods.rs` and `sta_content/src/unit.rs`.
See `sta_ai/src/skirmish/tests.rs` for socket admission and
`sta64_ui/src/input/select.rs` for same-owner filtering and atomic limits.
Stock A1/A2 keep their existing behaviour. Compare a real Field Yard and the
[synthetic scenario](ALPHA_TESTBED.md#field-yards-2295) before grading parity.
Squadron membership, repair and costs are separate (#2283).

## Capture variants after the baseline

Row 16 (#2291) is partially implemented. The mounted A2-family database
indexes real base and variant pairs, independent of the texture resolver.
`sta_sim/tests/owner_variants.rs` covers initial map classes, a child override,
inherited suffixes, explicit opt-out, damaged craft recapture, matching
restored peers and recorded playback. Definitions without matching units
leave the capture on its canonical base.

This uses the existing guarded handover and vessel replacement. The source
owner's orders are cancelled. A timed controller does not acquire a new
class. Unfinished construction, neutral placement, arbitrary scripted
spawns, race edits without a transfer and production completion are outside
this pass. Check real boarding with upgrades, attached stations, active
disables, fleet limits, AI, cargo, cloak and visual state before upgrading
the result.

## Scope and counts

This snapshot compares [A2FOExtensions 7eaa2c7](https://github.com/TamsynnImogen/A2FOExtensions/tree/7eaa2c76d3a7cd287a8f36940ad62c273cfabb76)
with [STA64 cf6c30dc9](https://github.com/TamsynnImogen/STA64/tree/cf6c30dc9). Issue links in the
matrix refer to STA64. Counts describe that source pair, before subsequent fixes.
Each row is a separately checkable behaviour or host facility, with one vote per row.
The denominator for gameplay and presentation is 82 of 89 rows. Seven host-only
facilities are excluded. No percentages describe how much of a particular mod works.

| Classification | Rows | Share of applicable rows |
|---|---:|---:|
| Fully implemented and verified | 0 | 0% |
| Implemented but requires manual verification | 12 | 14.6% |
| Partially implemented | 39 | 47.6% |
| Implemented incorrectly | 3 | 3.7% |
| Missing | 21 | 25.6% |
| Superseded by an equivalent native implementation | 7 | 8.5% |
| Not applicable to STA64 | 7 | excluded |

There are 19 candidate implementations or native equivalents (23.2%) and 63
partial, missing or incorrect rows (76.8%). Equivalence is architectural and
still needs mod acceptance. The baseline gives no row full verification credit.
Test names identify related coverage at the pinned revision. For missing
features the named STA64 path is the closest integration point. For example,
a test of ordinary interception cannot verify a custom firing cycle.

## Shield sectors after the baseline (#2281)

The authored capacity template now distinguishes quad, both three-sector
layouts and both hemisphere layouts. Combat routes hits in target-local
coordinates. Automatic strengths share the remainder, and damaged active
pools share one recharge budget. The existing quad HUD needs separate
layout work under #2223. Check interactions with special weapons and
AI facing choices before grading the suite verified.

## Since the baseline

| Rows | Status and evidence | Still to verify |
|---|---|---|
| 1, 6 (declarations only) · #2279 | Indexed DLL stems, quoting and host fallback implemented. See `required_modules_use_numbered_keys_and_dll_stems`, `module_names_are_matched_across_layers_without_a_plugin` and `module_presence_fallback_belongs_to_the_host`. | Partial overall. Check conflicts, conversion defaults, marker-only installations and real parent chains. A1Compat identifies a conversion without changing AssetVersion. |

### Evolver geometry after the baseline (#2282)

Row 62 now uses the inherited `cocoon` on the producing Evolver. The
renderer loads the mounted default on missing geometry and conceals the
embryo only after geometry attaches. This is a presentation change.
The testbed exercises inherited, missing, empty and repeated shells and
cancellation. Compare a live evolution through completion before grading
the row verified. KA2 AE use remains unconfirmed.

## Reading the evidence

* The source tree contains 2,965 tracked files. The inventory covers all 48 module
  directories plus shared refit code, core dispatch, renderer, media, SDK and tools.
  It includes the source snapshot after the releases tagged plugin (2.0), 3.0,
  4.0 and 5.0. The tags are historical checkpoints, not interchangeable releases.
  A local preview or unpublished edit is outside this baseline.
* The field index records 451 module and identifier pairs from source literals.
  It includes class labels, field fragments, related GUI identifiers and format
  patterns. Its final column is a search aid across Rust files outside dedicated
  test paths. Inline tests can still match. A missing literal may be composed at
  runtime. The feature matrix also records families assembled from prefixes,
  indices, configuration and documentation. Neither inventory proves that all
  dynamically assembled names or host variants have been found.
* Source evidence includes module adapters, Rust policies, the public command
  reference, module guides, example mod configurations, the source tests and
  open limitations in BUG_LIST.md. For instance, the current shield selector
  implements modes 4 and 5 despite older documentation reserving them.
  Original station panels, AMD bump lighting and experimental squad persistence
  need independent controls. An upstream limitation alone is not an STA64 bug.
* **L** denotes extension-enabled Armada II or Fleet Operations host data
  (primarily the supported Roots builds). It does not imply that every host
  build supports every module. **A** denotes Armada I conversions on that host,
  distinct from standalone Armada I. **H** covers platform or development
  mechanisms. The baseline describes existing module checks.
  The release target is native support driven by content and profile capabilities.
  Do not require a module list, a legacy DLL or a host patch. Check Stock A2, FO3, independent FleetOps4,
  Roots, standalone A1 and Native controls separately under ADRs 0004 and 0006.
  Do not infer a host from a mod's title. A module reference never executes code.
* The 556 test files and 560 example-mod files in the extension tree include
  fixtures, support files, and repeated snapshots. They are not counts of tests
  run. No binaries, source fragments, stock assets or game frames are needed here.

### Numbered point defence after the baseline (#2294)

Row 45 now has a native path for both point defence classes. A numbered
policy advances on a committed shot, keeps its own per-mount index and
resets after the configured ready interval. With A2FOPointDefenseCycles
selected by legacy content, a plain shotDelay is a repeating one-entry
policy (guide pp. 543–544). Without that selection, plain weapons keep
their stock profile behaviour. Compare disabled time, zero-delay saturation, reload
modifiers and misses with the original before grading it verified.
The synthetic Defence child exercises repeated attacks.

## Launcher verification after #2301

Row 32 (#2280) is implemented and awaits manual verification. The
`launcher_debits` simulation test checks inherited cost, actual shots,
visible stores, restoration after the first shot and replay on A2, FO3,
FleetOps4, Roots and Native. A second positive cost leaves both stores
unchanged on the four legacy hosts and spends both on Native. The
`launcher_costs` content test also covers the standalone A1 parsing control.
Provider timing and real HUD behaviour remain separate checks.

## Outstanding acceptance work

| Area | Issues and required observations |
|---|---|
| Loading and economy | #2279 selection, #2292 independent balances, #2051 configuration and gates, #1800 resolved digest |
| Weapons and movement | #2280 ammunition, #2281 sectors, #2294 point defence, #1778 slots and mounts, #1779 transfers, #2222 attack pattern, #2273 flight |
| Production | #2282 cocoon, #2283 squads, #2284 hybrid, #2285 refit, #2286 breeder, #1681 repeat |
| World state | #2287 infestation, #2288 shared XP, #2289 wreckage, #2291 capture variants |
| Presentation | #2290 swarms, #2293 event clips, #2295 attached yards, #2223 counters and facings, #2215–#2219 models and materials, #2224 GUI, #2231 displays |
| Campaigns and audio | #2296 menu catalogue, #2297 video and audio streams, #1791 explosion audio |
| Real content | #2277 KA2 Anniversary Edition 1.6, #2278 actual module manifest and combinations |

For each enabled case, exercise the disabled control, parent override and a
conflicting sibling definition. Follow the same object through load, production
or firing, AI choices, observed state, UI, effects and sound where applicable.
At a nontrivial intermediate state compare an uninterrupted run with a save
restored into the same content digest, a replay and a second peer. Check Linux
and Windows with the same inputs. Prefer synthetic fixtures and hold real
install comparisons locally. Record skipped tests and unknown profiles.

### AI and research capacity (#2338)

The classic Future Tense Borg opening exposed an AI order loop after
the technology tree became available (#2336). The skirmish planner
checks attached and queued ordinary research pods on each owned lab.
An unlocked item can remain legal at another lab. This check is separate
from attached yard selection (#2295) and does not establish parity for
system upgrade chains or reserved socket assignments.

### Producer submenus after the baseline

Row 61 (#2284) is partial. On A2-family shipyards and starbases,
`buildItemXRefitY` contributes real child products in numeric order to
the resolved build list. Normal admission, technology and cost checks
then use those classes. Missing children cannot turn the presentation
parent into a product or leave an unrestricted queue. See
`sta_sim/tests/producer_pages.rs` for inherited definitions, direct
commands, stock, snapshot and replay. This publishes a flat list.
The guide (Live build submenus, p. 549) rejects ambiguous pages and
allows at most 57 real targets. A2FOHybridBuild at 7eaa2c7 keeps the first
valid page for a shared parent class and ignores a later page. STA64
warns on duplicate parents. It excludes missing targets from the count,
rejects all submenu children on overflow and preserves ordinary siblings.
[Producer Pages](ALPHA_TESTBED.md#producer-pages-2284) covers inheritance.
Nested UI navigation, research pods, AI verification and row 60's
four-method hybrid producer remain open.

### KA2 Anniversary Edition 1.6

The [1.6 release listing](https://www.moddb.com/downloads/klingon-academy-ii-anniversary-edition-v16)
changes ODF organisation and plugin dependencies. Earlier Fleet Operations 3.0
play reports cannot establish the dependencies of this version. The exact 1.6 package has now been mounted on
Linux. It declares AssetVersion 40000: inside a Roots install it runs the Roots
rules, opened on its own the Fleet Operations 4 ones (ADR 0006, amendment 2026-12-24).
Use [#2277](https://github.com/TamsynnImogen/STA64/issues/2277) for the paired
playtest and [#2278](https://github.com/TamsynnImogen/STA64/issues/2278) for
the feature interactions. The following targets supersede the earlier
activation assumptions. They do not change the historical baseline counts.

| Feature family | Native acceptance requirement | Follow-up |
|---|---|---|
| A2FOCraftIdentity | Select an owned ship, verify names, registry, counter visibility, resupply and facing colours | #1782, #2223 |
| A2FODirectionalShields | Match the authored capacities after map load, spawn, production and restore. Damage only the facing exposed to the attacker | #2281, PR #2307 |
| A2FOEnergySystems | Compare single and mixed stores, inherited debit, reload and replenishment | #2280, PR #2301 |
| A2FOFireArcs | Check volumes, target acquisition, rejection and previews at either side of an arc boundary | #1778 |
| A2FOMissionSelector | Use map and text overrides. Load custom-only INI trees independently of mshell.set (guide pp. 592–593). Verify artwork, locks and launch separately | #2296, PR #2308 |
| A2FOSwarmSystem | Check ambient traffic and hardpoint visits on a moving host. It must never create gameplay entities | #2290 |

Use the same map, faction and opening orders on the reference engine. Record
reproducible differences separately from verification requests. Do not infer
Jan_B's ODF key, accepted values or shield-layer commands from similar names.

### Destruction replacements after the baseline

Row 50 (#2289) is partially implemented. See `sta_sim/tests/wreckage.rs`
for probability limits, inherited targets, cycle rejection, simultaneous
losses, neutral pose, snapshot and replay. The destruction path skips plain
removal, decommission and unfinished vessels. Intermediate probabilities
use a deterministic STA64 draw per loss. The legacy seed sequence, visual
comparison and original-engine eligibility still need testing.

### Classic installation checks

See [#2306](https://github.com/TamsynnImogen/STA64/issues/2306). Compare a
clean direct install with a standalone Roots layer using the matching
classic AssetVersion range. Compare a merged mod copy with an overlay over
that same classic parent. For duplicate ODF stems compare the winning
definitions as well as the profile. A standalone copy can preserve flat
lookup where an overlay's precedence would select a different file.

### Installed skirmish replay checks (#2306, #2277, #2278)

The Linux check uses `sta_bench` test
`an_installed_skirmish_capture_replays_to_the_same_digest` with
`STA64_TEST_INSTALL` and optionally `STA64_TEST_MOD`. Run with
`--nocapture` and exclude any SKIP. The selected VFS name is required
for A1's companion MDF. Check that both seats have units and reload the
capture from its recorded install. The human and idle seats run 300 ticks.

The GOG games, Future Tense, Millennium Project 2.0.3, Borg Incursion 2
(including 3.01 and Counterstrike) and Vital Responses (base, 1.1 and
1.2 beta) gave matching direct and Roots content digests within each
pair. Each of these 20 runs replayed to its own final digest. This checks
mounting, opening fleets and deterministic playback. It leaves AI,
visual fidelity, warnings and original-game comparison open.

The local Fleet Ops 4.0Z package declares 50000 (Roots). A separate
40000 control selected FleetOps4 and changed the digest. Keep these
observations separate. KA2 AE 1.6 declares 40000. Its 37 legacy campaign
entries remained unstarted in the readiness probe.

### Armada I technology search (#2327, #2306)

The classic Future Tense AI opening exposed a tree lookup outside the
extension feature counts. Search the active Armada I layer's loose
`addon/*.tt` before its stock tree. Apply the same ordering for includes
and source diagnostics. A2FOExtensions declarations do not control this
standalone Armada I behaviour. Exercise both direct mounting and a Roots
child declaring AssetVersion 10000 on a multiplayer map such as `2blue`.
