# A2FOExtensions compatibility baseline

[Feature matrix](A2FO_COMPATIBILITY.csv) · [Field index](A2FO_FIELDS.csv) · [Tracker #2276](https://github.com/TamsynnImogen/STA64/issues/2276)

The most immediate risks are mod selection, missing costs, unsupported shield layouts and
the difference between a build descriptor and a real ship. A parsed key, a feature flag
and a matching string in source are insufficient evidence of gameplay support.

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

### KA2 Anniversary Edition 1.6

The [1.6 release listing](https://www.moddb.com/downloads/klingon-academy-ii-anniversary-edition-v16)
changes ODF organisation and plugin dependencies. Earlier Fleet Operations 3.0
play reports cannot establish the dependencies of this version. The exact 1.6 package has now been mounted on
Linux. Its standalone profile is Fleet Operations 4 (AssetVersion 40000).
Use [#2277](https://github.com/TamsynnImogen/STA64/issues/2277) for the paired
playtest and [#2278](https://github.com/TamsynnImogen/STA64/issues/2278) for
the feature interactions. The following targets supersede the earlier
activation assumptions. They do not change the historical baseline counts.

| Feature family | Native acceptance requirement | Follow-up |
|---|---|---|
| A2FOCraftIdentity | Select an owned ship, verify names, registry, counter visibility, resupply and facing colours | #1782, #2223, PR #2312 |
| A2FODirectionalShields | Match the authored capacities after map load, spawn, production and restore. Damage only the facing exposed to the attacker | #2281, PR #2307 |
| A2FOEnergySystems | Compare single and mixed stores, inherited debit, reload and replenishment | #2280, PR #2301 |
| A2FOFireArcs | Check volumes, target acquisition, rejection and previews at either side of an arc boundary | #1778 |
| A2FOMissionSelector | Use the mod's map and text overrides. Retain script readiness checks and progression | #2296, PR #2308 |
| A2FOSwarmSystem | Check ambient traffic and hardpoint visits on a moving host. It must never create gameplay entities | #2290, PR #2311 |

Use the same map, faction and opening orders on the reference engine. Record
reproducible differences separately from verification requests. Do not infer
Jan_B's ODF key, accepted values or shield-layer commands from similar names.

### Evidence after the baseline

The integration checkout combined the five code PRs below. These results
describe its Linux tests while the PRs await review. They leave the pinned
CSV classifications unchanged. All five changes need further verification.

| Rows | Candidate implementation | Evidence and remaining scope |
|---|---|---|
| 31–33 | #2301, `sta_content` launcher costs | Six profile controls. The close-range AE shooter spent five of fifty rounds in 600 ticks. Check resupply, AI and debit timing. |
| 36 | #2307, `sta_content` policy and `sta_sim` entity creation | 613 quad definitions after inheritance. A live target lost aft capacity independently. Five warnings about zero or inconsistent totals need reference comparison. No new sector modes. |
| 39 | #2312, `sta64/src/ui/hud/stock/shield_ring.rs` | The Federation GUI and art with synthetic readings produced rotated, centred 25% and 50% fills on a Vulkan target. Check interactive positioning, counters and other races. |
| 23 | #2311, `sta64/src/render/units/swarm.rs` | The AE trading station and a zero-count control differed at ticks 1, 50 and 175 as the craft moved. Check moving hosts, cloak and route timing. |
| 77–78 | #2308, `sta_mission` and campaign UI | 37 selector entries resolved, all classified as legacy. No mission was played. Script support remains separate. |

The unmodified mod descriptor and a disposable control without extension
declarations or DLLs produced matching combat observations, 1,200 tick
digests and all 37 campaign records. The station frames and isolated
shield graphic also matched. The direct mod folder and its live Roots
mount agreed on content, combat ticks and the station frames. This does
not cover all gameplay interactions or establish reference engine parity.

### Classic installation checks

See [#2306](https://github.com/TamsynnImogen/STA64/issues/2306). Compare a
clean direct install with a standalone Roots layer using the matching
classic AssetVersion range. Compare a merged mod copy with an overlay over
that same classic parent. For duplicate ODF stems compare the winning
definitions as well as the profile. A standalone copy can preserve flat
lookup where an overlay's precedence would select a different file.

The ten compared pairs were both GOG games, Future Tense, Millennium
Project 2.0.3, Borg Incursion 2, its 3.01 patch and Counterstrike, and
three Vital Responses variants (base, 1.1 and beta). Each used 10000 for
Armada I or 20000 for Armada II. All ten pairs matched the content digest,
300 tick digests, the discovered legacy catalogue and the 800 × 450 Vulkan
frame at tick 25. Vital Responses required standalone merged Roots copies
to reproduce the flat weapon lookup. These are two-scout smoke tests.
Long play, Windows, audio and multiplayer remain open.
