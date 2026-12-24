# Legacy file readers

Track runtime comparisons under #2355. The guide references below are PDF
pages in the Fleet Ops Modding Guide, A2FOExtensions edition. Use the
[AssetVersion registry](../asset-version-reservations.toml) and the
[extension cross-reference](../A2FO_GUIDE.md) alongside the per-key records.
A profile name is the result of detection. An extension is a capability
of the selected content, separate from the profile.

## Inspect one mount

```sh
tools/agent-cargo --incremental run --locked -p sta_content --example legacy_formats -- "/path/to/install" "Child"
tools/agent-cargo --incremental test --locked -p sta_content --example legacy_formats
```

Omit the final mod name for a base install. Compare the same data mounted
directly and as a child. Each visible path counts once after overrides and
whiteouts. Layered paths have more than one visible source. Inspected paths
went through the indicated single-file reader. Nonempty means that reader
returned at least one record. An include-only file can validly return zero.
The probe never executes scripts or loads a legacy extension.

These are counts of data, with no judgement of validity. Individual files
can have warnings. The diagnostic does not apply included declarations,
test every schema, run an order or draw a frame. Use the normal mounted
loader and check the consumers below before changing a support grade.

## Local census of sixteen formats

Run the example build first. The Python front end uses only the standard
library (Python 3.11 or newer) and calls the built reader directly. Point
`--reader` at the binary when using a custom target directory or Windows.
Use a separate private directory for each snapshot. The database, probe
cache, names, diagnostic messages and reports can contain user information
and game identifiers. Keep all of them outside the repository and game
directories. Never publish them as CI artifacts. Treat CSV cells as text
when importing untrusted content.

```sh
tools/agent-cargo --incremental build --locked -p sta_content --example legacy_formats
python3 tools/test_legacy_inventory.py
python3 tools/data_inventory.py census --install "/path/to/install" --mod Child --out "$HOME/census/child"
python3 tools/data_inventory.py census --discover "/path/to/games" --out "$HOME/census/all" --resume
python3 tools/data_inventory.py census --manifest "$HOME/roster.json" --format .ODF --format h --profile sta2classic --out "$HOME/census/subset"
python3 tools/data_inventory.py census --out "$HOME/census/all" --report-only --list unknown
python3 tools/data_inventory.py census --out "$HOME/census/all" --report-only --list unconsumed
python3 tools/data_inventory.py census --out "$HOME/census/all" --report-only --list unresolved
python3 tools/data_inventory.py census --out "$HOME/census/all" --report-only --list missing
python3 tools/data_inventory.py census --out "$HOME/census/all" --report-only --list incorrect
python3 tools/data_inventory.py census --out "$HOME/census/all" --report-only --list diagnostics
python3 tools/data_inventory.py census --out "$HOME/census/all" --report-only --compare-profiles
```

Repeat the same scan at another commit after rebuilding the example.
Use a different output directory and pass `--compare-commits "$HOME/census/all"`.
For matching routes and filters, `changes.csv` compares counts and
`feature_changes.csv` identifies added, removed and regraded rules, including
occurrence changes. Hold the game content, evidence and environment fixed
for an engine comparison. The run
records the checked-out revision and reader fingerprint. Use clean builds
when attributing a change to a commit. `--cache` can share one probe database
between scans. SHA-256, extraction context and reader version determine reuse.
The scan still walks and hashes physical files, and resolves each mount anew.
`--resume` commits after each route. Repeat the command after interruption
only if the installations, environment and checkout have stayed unchanged.
An interrupted pass leaves the previous published database in place.

Discovery finds candidate hosts and their mod folders. A curated manifest
allows detached content, renamed copies, alternate routes and explicit
labels. Use a JSON array of objects with unique `name`, absolute `root`,
optional `mod`, `group` and `note` properties. Set `group` to `physical` for
an unattached folder or archive. A failed mount has its own error and no
visible paths. Filter by detected `sta1classic`, `sta2classic`, `fo3`,
`fleetops4`, `fo4` or `native`. The key tables call the last two legacy
profiles FO4 and Roots respectively. Do not select a game by directory name.
Module policy can select a capability even when a particular field has no
consumer. Host candidates are hashed without running them.

### Reading a report

`report.md`, `summary.json` and the per-route pages under `sites/` come
from `inventory.sqlite`. Physical counts include recursively discovered
files and supported FPQ, ZFS and STA members. A mod's physical root is
its own directory. A full host's physical count includes the mods below
it. Overall counts deduplicate physical path and archive index, including
mounted sources outside the primary roots. Use `container`, `mask`,
`problem` and `file.error` to check incomplete reads and whiteouts. The
per-document limit is 128 MiB. Archive frames go directly to the reader.
No member path is used as an extraction destination.

The `mount` table stores the path rank, layer, physical file and ODF
version rank. VFS-visible files are counted per route. A visible ODF can
lose the stem lookup to another path. The `effective` view applies that
second choice and handles the separate audio events fallback. Lower
versions remain available to self-includes. A file in a library can remain
unused. Content in a shadowed document can still supply an inherited value.
Check the domain reader for final include, language, profile and class rules.

`features.csv` summarises feature/profile pairs. `usage.csv` separates their
installations. Inspect exact spellings, observed subscript tuples, value
shapes, occurrences and locations in `observation` and `source`. The
`indices.csv` rows contain observed index tuples. `ranges.csv` gives the observed
minimum, maximum and number of distinct indices at each position.
Valid limits require separate evidence. Lines are one-based.
Map objects use one-based ordinals, binary tags the first byte offset and
count, PE fields byte offsets and document-wide facts zero. `document.details`
holds map metadata and binary tag counts and sizes. A parsed tag establishes
framing only. `reference` includes target names and identifiers. `link_count`
separates exact paths, candidates and unassessed references. Look at
`unresolved` in context. A candidate may be excluded by class or include
order. A missing target may be optional or intentional. Filtering document
formats can omit symbol definitions.

The three coverage columns have separate baselines. Reader coverage counts
selected documents returning a native record count, including zero. Warnings,
empty results and failures remain inspectable. Runtime coverage counts
applied key grades and reviewed native equivalents. Verification requires
an explicit original comparison, a named consumer and test evidence.
The latter two denominators count distinct feature/profile pairs, including
unreviewed and ignored entries. A zero with many unknowns measures a lack
of credited evidence. It cannot establish an absent implementation.
Use `--list` with `--report-only` to filter an existing snapshot by format
or profile without rescanning.

### Evidence inputs

The canonical per-game ODF and configuration records and A2FO field
matrix remain the sources for existing grades and leads. The optional
`--guide-text` input takes a private text extraction with page breaks.
Repeat `--evidence` for the previous seven-format coverage CSV, per-game
guide index, page crosswalk or a private CSV of reviewed rules. Supply all
inputs together to refresh the join. The latter uses exact `ext`, `schema`,
`kind`, `family`, `profile` and `status` from the inventory. Add `original`,
`runtime`, `tests`, `issue`, `type`, `effect`, `defaults`, `units`, `limits`,
`dependencies` and `guide_index` where established. Update an existing
canonical record at source. Unknown columns and empty evidence cannot
supply verification. Prior family grades, literal matches in Rust, page
matches and extension field names are leads only. Check the implementation,
measured behaviour and test body before assigning a grade. No binary
is loaded as a plugin and the census never evaluates content scripts.
The `Settings.prf` envelope probe retains field names and encoded lengths.
It does not decode setup state, copy preference values or import saved settings.

## Reader and runtime matrix

Paths start at the named crate's src directory. These are family-level
checks, all partial. Use the existing [ODF and header grades](README.md)
for each individual key. Keep a separate record of which original profile
was measured. Do not infer runtime support from a materialised field.

| Family and guide pages | Record counted | Where to follow the value | Acceptance and remaining checks |
|---|---|---|---|
| [ODF](odf_classes.md) 13–45, 149–367, 494–608 | Assignment in sta_odf::parse | sta_odf::resolve_layered into sta_content/odf.rs, unit.rs and weapon.rs | Load inherited numbered keys and check the actual product, weapon, cost and replay. Check profile differences under #2049–#2055 and #2276. |
| [CFG](cfg.md) 62–66, 79–82 | Own GUI value in gui_*.cfg only | sta_content/gui_cfg.rs into sta64 UI presentation and radar | Own keys precede included keys. Check rectangles in authored canvas pixels, cursor and sprite names after resize. Other CFG families need separate readers. See gui_cfg_install and #2224. |
| H 75–82, 107–148 | Single-line definition or scalar assignment in sta_content/layered.rs | sta_assets/cfg_h.rs for typed configuration, sta_content/strings.rs for localised text, aip.rs for AIP definitions | A header including itself can inherit a lower layer. Check quote boundaries, later values, symbols, consumers and language precedence. The strings reader counts key/value pairs. Scalar scanning does not expand arrays. See #2099 and #2226. |
| SPR 59–66 | Sprite in a2fmt/spr.rs | sta_assets/spr_anim.rs into sta64/render/sprites.rs and GUI paths | Follow includes and reference dimensions through UV selection. Compare animated frames, blend and team colour in a rendered scene. Emitters, nodes and animations are separate from sprite counts. See #2216 and #2218. |
| [AIP](aip.md) 92–106 | Scalar variable or list in sta_content/aip.rs | instant_action_plans into sta_ai/skirmish/params.rs and the skirmish planner | Exercise AIPDEF.h, inherited defaults and named ODF targets. Check the accepted order, resources and replay. Check A1 build lists separately from A2 instant action lists. See aip_install and #2327. For Classic with no build rows, #2337 tests an unlocked miner through station deployment, save/load and delivery (MiningStation, p. 203). This verifies the native fallback only. |
| [TT](techtree.md) 83–85 | Distinct entry in sta_content/techtree.rs | TechTree::from_vfs through availability_for_builder and allows_ai_build | Positive counts name prerequisites. Zero, -1 and -2 have distinct availability or dependency semantics. Check A1 addon priority after #2336 and trailing comments under #2356. |
| [XML](techtree.md) 85–91 | Distinct tree entry under techtree/ | sta_content/techtree.rs into build_options and simulation capacity checks | Check parentInclude, mixed includes, alternative groups, signed capValue (default 1), countConstructions (default true) and translated labels. Test techtree_load and fleet_caps. Tooltip fields are parsed but the Stock failure message is generic (#2357). |
| DAT | Audio events in the event bank | sta_assets/audio.rs Events into audio selection | Trace table, faction, priority and timing. Other binary and installer data have separate diagnostics. |
| MAP | Label table entries | sta_content/strings.rs LabelMap, mission labels | Check input bindings separately. A linker map is outside the gameplay table. |
| INI 494–498 | Section entries | sta_vfs/mods.rs, mod chain and sta_content/profile.rs | Check inherited and rejected modules, standalone termination and map filtering. Distinguish launchers and third-party settings. |
| SET | Mission lists, sentinels or unknown settings bytes | sta_mission/campaign.rs CampaignBook | Check grouping per shell, progression and persistence. The isolated content probe has no campaign reader. |
| FRM | Slots in a formation | sta_content/formation.rs, movement orders and spacing | Check radius, rotation, priority, formation membership and collision in motion. |
| BZN | Map objects and record layout | sta_bzn into maps, editor, mission host and simulation | Compare placements, starts, owners, scripts and round-trips. Unknown record semantics and preservation need separate checks. |
| DSL | Container metadata | [Local converters](../MISSION_CONVERSION.md) and mission host | Check decoded actions, diagnostics, and AI versus mission use under #2436. |
| DSR | Opaque or identified container | No assumed consumer | Identify the exact document, version and original open before assigning a role. Check the separate DRL companion where present. |
| Lua | Lexical calls and functions | sta_mission bindings and mission host | Check registration, script scope, callbacks, sandbox, saves and replay. A lexical name may be local. |

### Menu and loading music from RTS_CFG.h (#2377)

Guide p. 113 gives separate filenames for the shell and loading screen.
On FO3, FO4 and Roots, `sta_content::layered::cfg_h` resolves the mounted
header. `sta64/game/flow.rs` plays `cfgSOUND_SHELL_MUSIC` (FO3 loops it, FO4
and Roots follow it with every race's music, shuffled) and temporarily
uses `cfgSOUND_LOADING_MUSIC` while loading. The music director restarts
after a successful mount change even when both layers use the same name.
The flow tests exercise the menu, loading, match and return with a test
mixer. Stock Armada loops one sound its executable names; Native plays the
first playable race's track. Both keys remain partial: the lists of FO4
and Roots are measured, the other rules and the defaults are read from the
executables, static. An absent key uses the
hooks' default file name, an empty one names no file; with no loading track
the menu playlist continues. A valid silent clip can win a mounted lookup.

## Discrepancies to retain in testing

Page 85 describes a single effective repeated text entry. The per-game
reader retains positive alternatives under Fleet Operations 4. Preserve the
specific rule until comparative evidence warrants a change. Page 91 allows
XML to include text trees. Exercise both formats together and check which
mount supplies every prerequisite. A strict XML validator can also reject
duplicate attributes accepted by a legacy reader. Record the affected
schema and resolved value before changing precedence.

Only technology XML has a reader in this census. A file outside that
directory needs independent identification. Similarly, an AIP identifier
can come from its own header. A successful general header scan does not
show that the AIP reader substituted the value.

### Impact audio (#2376)

Ordnance (pp. 276, 279) and Explosion (p. 326) cross from inherited ODFs
to the sound bank. `sta_content/src/weapon.rs` retains the source assignment.
`sta64/src/audio/sfx.rs` chooses the immediate cues (the ordnance's
`hitSound` and the impact explosion's `explSound`, both where both apply)
and defers drawn beam explosion audio. `sta64/src/audio/mod.rs` resolves variants on the active
mount. With debug logging, compare the requested name with the winning
asset layer. The synthetic mixer tests cover shields, hull, special weapons
and fallback across profiles. For a read-only decode check set
`STA64_IMPACT_ROOT`, `STA64_IMPACT_MOD` and `STA64_IMPACT_LAUNCHERS`
(comma-separated launcher stems with ordinary authored hit cues) and run
`tools/agent-cargo test -p sta64 --lib installed_ordnance_cues -- --ignored --nocapture`.
A bench measurement on stock Armada II and Roots (2026-12-23) settled
timing and the collision of two authored cues: both play, a beam's hit
sound when the beam ends. The guide's 16-character explosion filename limit also
needs reconciliation with the current 15-byte field before changing it.
