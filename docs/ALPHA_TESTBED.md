# Closed alpha testbed mod

The December 2026 desktop alpha ships with a test mod: a standalone,
`Profile=native` mod that runs with no game install, carries only assets we may
distribute, and gives testers one map per group of systems so a report points
at one area. Release target: **24 December 2026** (closed alpha, invited
testers only). Packages TOOL-20..25 in [WORKPLAN.md](WORKPLAN.md).

## Optional hybrid research station (#2284)

Copy `tools/testbed/fixtures/hybrid/STA64Testbed_Hybrid` beside the
extracted `STA64Testbed`. Mount the child as Armada II. Build the
Terran Relay Laboratory, order a Signal Relay, cancel and retry.
Only one relay should attach at `pod01`. Save while it is pending and
check the completed research after loading. The child inherits the
parent technology tree and adds one prerequisite. The automated test
`hybrid_host_retains_research_admission_and_restores_a_pending_pod`
also substitutes a sparse explicit list, checks rejected declarations
and compares the resumed simulation with uninterrupted play.

This child adds smooth flight and positive combat speeds to the
inherited physics files. Armada II requires them for the testbed's
constructors to move. Set `STA64_TEST_HYBRID_INSTALL` to the folder
containing `Data/Mods` and run the `sta_sim` test `research_pods` to
check actual movement and pod completion with the assembled child.

## Optional AI plan encoding scenario (#2361)

Copy `tools/testbed/fixtures/plans/STA64Testbed_Plans` alongside
`STA64Testbed` and mount the child as Armada II (AssetVersion 20000).
The first line of the Terran plan includes a header that sets
`checkTechnologyAvailable` to 1 and requests two scouts via the build
list. Both files deliberately start with a UTF-8 byte order mark.
Compare the resolved list and AI orders to a copy saved without those
marks. A list entry is a request. Construction also needs an available
producer, technology and resources.

The guide describes AI files and lists on pp. 92–96. Encoding follows
STA64's existing legacy text convention. The guide does not establish
original engine support for signatures. The `sta_content` integration
test `aip_text` also moves the header to a lower layer and checks the
technology gate before and after acquiring the required relay. The A1
case loads a legacy-encoded default plan alongside the UTF-8 files.

## Movement in legacy testbed children (#2365)

Copy the entire child folder, including `odf/common`. Plans (20000),
Campaigns, Pages, Cocoon and ScalarPD (40000) run under Armada II family
rules. Their six small physics overrides inherit the original hull settings
from the Native testbed and supply smooth control and a positive combat
speed for each size. Each child stays independently installable with its
usual parents. Changing the stock reader or the Native base would mask
the difference the test is meant to catch.

To test a complete install, set `STA64_TEST_FLIGHT_INSTALL` to the
folder containing `Data/Mods` with those five children and their parents.
Run the `sta_sim` integration test `fixture_flight`. It moves a Terran
constructor, restores an in-flight snapshot and checks both simulations
after 120 ticks. Without an install it uses synthetic parent definitions
and the same five child layers.

## Optional wreckage scenario (#2289)

Copy `tools/testbed/fixtures/wreckage/STA64Testbed_Wreckage` next to the
base and Fleet mods in an extracted testbed. Run the accompanying
`wreckage.ini` scene with that child selected. The fragile scout should
leave an unarmed neutral hull in its place. To compare ordinary destruction,
set `wreckageChance = 0` in the loose child's `tb_fragile.odf`. This
fixture reuses the parent models and leaves the signed bundle unchanged.

## Optional shield sectors (#2281)

Copy `tools/testbed/fixtures/sectors/STA64Testbed_Sectors` beside the
base and Defence mods, then run the child with `sectors.ini`. The five
stationary targets use the same inherited hull and total capacity. In
numeric order the active pools should be four of 60, three of 80 with
aft inactive, three of 80 with forward inactive, two of 120 fore and aft,
then two of 120 port and starboard. Change the attacker's X or Z to test
a different sector. Read the per-side values in the simulation view.

## Shape

```
STA64Testbed.sta                 base mod: standalone=1, Profile=native
                                 units, weapons, tech tree, effects, sounds,
                                 every test map, scenario Lua, credits
STA64Testbed_Combat.sta          child mods: ParentMod=STA64Testbed and a
STA64Testbed_Defence.sta         [Features] section that sets every native switch
STA64Testbed_Behaviour.sta       (on for the group, off otherwise), plus the
STA64Testbed_Economy.sta         group's maps in front of the list
STA64Testbed_Production.sta
STA64Testbed_Fleet.sta
STA64Testbed_Sandbox.sta         every switch on except a1_compat
```

Why child mods and not per-map switches: switches resolve when the content
database loads (`resolve_features`: profile < mod `[Features]` < per-ODF
`Feature_*` keys), before a map is chosen. A child mod per group uses that
machinery unchanged, needs no engine or digest change (D10), and the selected
group is part of the mod set that replays and captures already record.

One mod per `.sta` ([STA_ARCHIVE.md](STA_ARCHIVE.md)), so testers get a zip of
eight mod folders, each `Data/Mods/<Mod>/<Mod>.sta` plus that mod's `info.ini`
(the `ParentMod` chain is read from loose `info.ini` files, and D3 keeps
`info.ini` as the tiny ini a mod carries anyway), signed with the project key,
for an empty folder (no install needed: D6 mounts nothing under a standalone
mod).

## Switch groups

`cheats` is on in every group (sandbox commands, [CHEATS.md](CHEATS.md));
`a1_compat` is off in every group.

| Group | Switches |
|---|---|
| Combat | `weapon_damage_controls`, `fire_arcs`, `turrets`, `team_change_weapons`, `weapon_shot_timing`, `start_fire_hold`, `weapon_hit_roll`, `weapon_target_damage`, `weapon_target_masks`, `weapon_cloak_fire`, `crew_weapon_delay`, `beam_damage_at_end`, `dying_phase`, `ordnance_flight`, `fire_reach_radii` |
| Defence | `directional_shields`, `point_defense_cycles`, `pd_energy`, `pd_debt_timer`, `energy_systems`, `shield_zero_hold`, `crew_loss_on_hit` |
| Behaviour | `attack_buffer_roots`, `attack_combat_speed`, `attack_opportunity_fire`, `builder_hold_fire`, `target_score`, `idle_assist`, `assist_high_autonomy_only`, `assist_on_ally_fire`, `transport_attack_by_weld`, `warp_gates`, `engines_off_drift`, `warp_shape`, `warp_routing`, `brake_accel`, `special_order_approach`, `attack_decloaks` |
| Economy | `extra_resources`, `officer_capacity`, `pay_on_queue` |
| Production | `multi_yard_builds`, `construction_rigs`, `upgrade_pods`, `hybrid_yards`, `station_rotation` |
| Fleet | `breeders`, `collective_xp`, `squadrons`, `wreckage`, `craft_identity` |
| Sandbox | all of the above |

`tools/testbed/gen_children.py` generates the `[Features]` sections. Its check
verifies that each switch in `FEATURE_NAMES` belongs to a group or has a fixed
setting across the Testbed.

Each mission briefing lists its group's switches and their implementation
status. [NATIVE_FEATURES.md](NATIVE_FEATURES.md) records the wider engine scope
and original-game parity. Some engine features need compatible ships, weapons
or maps to exercise them.

## Assets: distributable only

Nothing from Armada, Armada II, Fleet Operations or Legacy (ADR 0003). Every
file in the mod has a row in `CREDITS.md` inside the archive (path, source,
author, licence). Sources, in order of preference:

| Source | Use | Licence | Obligation |
|---|---|---|---|
| Earth Conflict HD (Immy's own 2008 mod, rebuilt <6k tris, 1K PBR, SOD with hardpoints) | Faction 1 "Terran Union": 16 hulls built (yards and trade station still to build; stand-ins until then) | Immy's own | none |
| Star Ruler 2 Farum shipset + shared stations, a moon and asteroids (Blind Mind Studios) | Faction 2 "Halcyon Accord": 14 ships, 9 stations | CC-BY-NC 2.0 | credit in-game and in CREDITS.md; non-commercial (a free closed alpha is fine) |
| Kenney / other CC0 packs | weapon, shield, explosion sprites; UI and weapon sounds | CC0 | none (credited anyway) |
| Made for the mod (procedural sprites, synthesised SFX, fixture GLBs) | gaps | CC0 (ours) | none |

Atolm's Hellions stay out of the alpha until the written permission is in the
repository's records.

Every unit needs a SOD as well as its render model: the simulation takes
collision radius, hardpoints, build and dock points from the SOD, never from a
glTF/GLB (D10). Earth Conflict ships its own SODs; the testbed's SR2 importer
writes one per GLB (same geometry, generated hardpoints).

The mod's source (assets are binaries of tens of MB) lives in its own
repository, `STA64-Testbed`, not in the engine repository; the engine repository
keeps this plan, the generator and the smoke test. Every mod key the engine does
not read is reported by `check-pack` (D7) and must be zero before release.

## Tools

| Where | Tool | Does |
|---|---|---|
| STA64 `tools/testbed/build.sh` | build | copies each mod, compiles `maps-src/*.json5` to BZN, runs the load check, packs, signs (`STA64_TESTBED_KEY`), verifies, re-checks the packed bundle from an empty root |
| STA64 `tools/testbed/gen_children.py` | switch groups | writes the group child mods from the table above; `--check` fails on an ungrouped switch; `--on <Group>` lists a group's switches (the build compares) |
| STA64 `sta_content` example `testbed_map` | maps | JSON5 spec → Armada II binary BZN, read back to verify |
| STA64 `sta_content` example `testbed_check` | load check | profile, switches, strict checks on loose and packed mods, including warnings, missing models, button art or sounds, playable races and start loadouts. The Native Testbed check also decodes both impact and both alert cues from the mounted layers. Check audible playback separately |
| testbed `tools/gen_odfs.py` | content | races, 23 roles × 2 factions, weapons, physics, tech tree |
| testbed `tools/gen_maps.py` | maps | one map spec per group plus Empty and Sandbox |
| testbed `tools/import_sr2.py`, `tools/import_ec.sh` | assets | models + SODs + CREDITS rows |

Run `tools/testbed/play_scenarios.sh <testbed repo> [extracted bundle root]`
after staging. Each of the six scripted missions must win under its group
and Sandbox. Free play must stay active through tick 18,000. A failed start,
script or plan error, unsupported call, blocked ending or missing result
fails the check. The driver continues through all thirteen runs to show
which selections need attention. Running the example without `--expect`
still emits the normal timeline for investigation.

## Schedule

| By | Package | Result |
|---|---|---|
| 28 Nov | TOOL-20 | Skeleton mod mounts standalone; empty map starts; licence ledger; build → signed `.sta` |
| 5 Dec | TOOL-21, TOOL-22 | Two factions buildable and fighting; effects and sounds; tech tree |
| 12 Dec | TOOL-23, TOOL-24 | Seven child mods, one map per group plus Sandbox; scenario Lua with briefings and set-ups |
| 19 Dec | TOOL-25 | Release candidate: zip, tester README, bug-report flow (TOOL-14 capture), headless smoke over every map |
| 20–23 Dec | — | Buffer, fixes from a dry run |
| 24 Dec | — | Closed alpha out |

### Numbered interception (#2294)

Copy `tools/testbed/fixtures/interception/STA64Testbed_Interception` beside
the generated base and Defence mods. Mount the new child with the scene
`tools/testbed/fixtures/interception/interception.ini`. It inherits the PD
laser, uses automatic point defence without the energy toggle, and fires
four incoming torpedoes at a single defending mount. Look for a three-tick
first interval, then six ticks until the salvo ends. A second salvo after
one second of ready idle time should start the short interval again.
Remove the numbered lines and reset fields for the plain-delay control.

For the scalar comparison, install `STA64Testbed_ScalarPD` from the same
directory beside the numbered child. Mount Scalar Interception with the
same scene. It uses the Fleet Operations 4 profile and turns energy control back on.
Without an order the laser stays off. At the start issue
`special target tb_pd_cycle`. Watch for three ticks between shots in both
salvos. For the stock control change `active0` to `reject0` in this loose
child's info.ini, reload and repeat. Several interceptions can now occur
on the same tick. Restore the original fixture afterwards. This is a
stationary test with engines off. Mounting the Native testbed as Fleet
Operations also reports missing combatSpeed on inherited ships. Use the
Native parent for movement tests.

### Optional launcher comparison (#2280)

The [magazine fixture](../tools/testbed/fixtures/ammunition) is a loose
child of STA64Testbed_Defence. Copy its STA64Testbed_Magazines directory
beside the base and Defence mods in an extracted testbed. Run the
`magazines.ini` scene with that child selected. The frigate has one
single-store launcher and a second that inherits its cost and adds a
quantum round. Neither parent is edited.

On Native, check the two amounts at spawn (5 and 2), after the first
volley (3 and 1) and after 200 ticks (both empty). The beams still fire.
Run `sta_sim` test `launcher_debits` to compare the A2-family rule where
a launcher with two positive costs has no debit. The optional child is
for local testing and does not change the signed bundle.

### Evolver shells (#2282)

Copy `tools/testbed/fixtures/cocoon/STA64Testbed_Cocoon` alongside a generated
`STA64Testbed` under a private test install's `Data/Mods`. This child selects
the Fleet Operations 4 profile for the rendering check. It reuses the testbed Titan as
the custom shell and the Destroyer as the product. The job views are frozen
so the test can switch builders without advancing the simulation.

Set `STA64_GPU_TESTS=1`, `STA64_COCOON_TESTBED` to the install root and
optionally `STA64_GPU_OUT` to a capture directory. Run
`tools/agent-cargo test --locked -p sta64_render --lib mounted_cocoons_change`.
First run without a stock shell. Then copy the generated
`STA64Testbed/sod/tb_h_frigate.sod` to the child's `sod/8472_cocoon.sod`
(create the directory first) and repeat. The inherited shell must remain
distinct. Missing and empty settings should match each other, with no
geometry on the first run and the Frigate on the second. Cancellation
must clear the preview in both runs.

### Producer Pages (#2284)

Place `tools/testbed/fixtures/submenus/STA64Testbed_Pages` beside
`STA64Testbed` and mount the child with its sibling `pages.ini`.
This fixture explicitly selects the Fleet Operations 4 profile. The left yard has
two sparse children and one ordinary item. The right yard inherits
that list and tries to reuse the page's name in another slot. Expect a
duplicate-parent warning. The effective products on each side are scout,
destroyer and miner, in that order. Neither the label nor the extra cruiser
is orderable. This scenario checks the resolved roster, independent of
nested HUD navigation.

### Text technology overrides (#2356)

Place `tools/testbed/fixtures/technology/STA64Testbed_TextTree` beside
the extracted STA64Testbed. Use the child with the default text tree.
Check ordinary inherited ships first. The Titan requires both the second
yard and research. Inspect the builder menu with each prerequisite
separately and then with both. Remove only the trailing hash comments
and the whole comment line in the loose child and compare a fresh mount.
Availability and the content digest should agree.
