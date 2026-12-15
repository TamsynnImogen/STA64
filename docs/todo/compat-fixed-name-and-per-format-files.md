# Backward compatibility gaps (Armada I, Armada II, Fleet Operations): Fixed-name and per-format files

ODF:
- [ ] `[A1 A2]` `light.odf`, `component.odf`, `techlvl.odf` not named.
- [ ] `[A2]` `editmenu.odf` (map-editor menus: `menuTitle`, `menuName<n>`, `item<n>`, `forceToNeutral`) not named.
- [ ] `[FO]` `loadscreen.odf` (load bar and tips) not named.
- [ ] Check depth of the named ones: `[A1 A2]` `teamcolor.odf`, `button.odf`, the 3D sound configuration, `races.odf`; `[A2]` `allcommands.odf`; `[FO]` `odf/system/stars_*.odf`.

CFG:
- [ ] `[A1]` `cca.cfg`, `collision.cfg`, `logfile.cfg` not named (`woncfg.cfg` is the retired online service: out of scope).
- [ ] `[A2]` `gui_cardassian.cfg`, `gui_species8472.cfg` not named (`gamespy.cfg`: out of scope).
- [ ] `[FO]` per-aspect sets `gui_<race>{4x3,5x4,16x10,16x9}.cfg` for Borg, Dominion, Federation, Klingon and Romulan (only `gui_16x9.cfg` and `gui_federation16x9.cfg` are named), `gui_4x3.cfg`, `gui_5x4.cfg`, `gui_16x10.cfg`, `gui_defaultrace.cfg`, `gui_interface_misc.cfg`, `gui_observer*.cfg`, `gui_mapedit*.cfg`.
- [ ] `[A2]` cfg keys built at run time: HUD button sounds (stock Armada II): take the click and rollover sounds from the local player's race ODF `clickSound` / `rolloverSound` (default `<race name>_click.wav` / `<race name>_rollover.wav`) instead of the config header's button sample, which only the sound settings dialog plays. Still open: the Fleet Operations and Roots hooks' rule for these sounds. (fix: These are not config-header keys. `background_<n>`, `tabBmp_<n>`, `tabBmpH_<n>` and `playerButtonRect<n>` are Admiral's Log layout keys, and STA64 already reads them. `<name>_click.wav` and `<name>_rollover.wav` are the defaults of the race ODF keys `clickSound` and `rolloverSound` (built from the race's `name`). At game start the in-game button sounds are taken from the local player's race (a random race counts as the first stock race). The header's button sample is used only by the sound settings dialog; read from the executable, static)
- [ ] `[A1 A2]` value kinds: rectangle, sprite name, colour, cursor, point pair. Check `gui_cfg.rs` has a typed reader for each.

SPR (syntax is covered: every directive, material, track kind, interpolation, row flag and emitter parameter in the three installs has a name in source):
- [x] `[A1 A2 FO]` an unknown emitter type silently becomes `spray`; warn instead. (done: a2fmt/src/spr.rs:744)
- [ ] `[A1]` `@tmaterial=wormhole`, `[A1 A2]` `alphathreshold`: named; check they are drawn, not only parsed.
- [ ] Sprite files not named: `[A1 A2]` `gui_map.spr`; `[A2]` `gui_cardassian.spr`, `gui_species8472.spr`; `[A2 FO]` `gui_credits.spr`; `[FO]` `gui_dominion.spr`, `systembackgrounds.spr`, `systemimages.spr`, `miniimages.spr`, `fleetops_comp.spr`; `[A1 A2 FO]` `tex_anim.spr`, `tex_anim_gui.spr` (normally `@include`d).
- [ ] Font sets: `[A2]` the font file name is built from a name and a size; only `fontfinal4_10/13/16` are named. Unnamed: `[A2 FO]` `fontfinal4_12/15/19/20/24`; `[FO]` `fontfinal4_9/14/17/18/18_large/18_small/30/31/38/48`, `fontsmall_5/6/8/10`.
- [ ] Not compared at all: animation timing, cursor `@origin` hot spots, `@snap_to_pixel` and `@chromakey` drawing, emitter physics.

AIP:
- [ ] `docs/data/aip.md` marks 3 of the 77 variables stock files set as read: mark as read the names `compat-aip-names.md` lists for Armada I and Armada II, each with the games that read it, and the rest as not read. (build-ready: No per-game rule needed beyond the read lists already established (executable, static); docs-only change)
- [ ] `[A1]` `UNIT_CONSTRUCTION_PROGRAM` rows and the `aipdef.h` constants (`NUMBER_TO_HAVE`, `NUMBER_TO_BUILD`, `RATIO_TO_BUILD`, `RATIO_TO_HAVE`; placement `CENTER_OF_BASE`, `PERIMETER`, `OUTSIDE_OF_BASE`, `NEAR_ENEMY_BASE`, `NEAR_ENEMY_TROOPS`) have no reader.
- [ ] Build-list row widths in stock data are 5, 4, 3 and 2 fields; check each maps to the right fields.
- [x] `[A1]` Skirmish startup loads `newdefault.aip` followed by `<race>_build_list.aip`, in the build posture set by the constructor.
- [ ] `[A1]` Implement runtime posture changes to `<race>_offensive_list.aip` and `<race>_defensive_list.aip`. Trace the fallback files `default_offensive.aip`, `default_defensive.aip` and `default.aip`; `[A2]` `default.aip`, `newdefault.aip` and `_endgame_list.aip`.
- [ ] `[A1 A2]` `strategic_ai_config.txt` not named.
- [ ] `[A1]` The AIP loader reads `min_attack_force`, `max_attack_force`, `min_defense_force` and `min_resource_force`. Implement the native task assignment, including moon defence for `min_resource_force`. Trace other stock keys and their consumers, including `MAX_EVAL_*`, `MAX_EXEC_ATTACK_BASE`, `MAX_EXEC_ESCORT`, `MAX_EXEC_EXPLORE`, `MAX_EXEC_RESOURCE`, `max_perimeter_force`, `min_perimeter_force`, `patrol_one_in_n`, `recompute_strategy_period`, `threat_proximity_modifier`, and `[A2]` `MAX_SCOUTING`, `recycle_units`.

TT (line forms are covered: `<odf> 0`, `<odf> N <prereq>...`, `-1`, `-2`, `#include`, names without `.odf`):
- [?] Text techtree groups (bench): on Fleet Operations 4, check mounted text-tree overrides and the original's withholding order for repeated positive groups; then decide whether to extend the rule to the other Fleet Operations profiles. (settled: The item asks for verification on the running game before the rule is extended. A static answer does not tick it; read from the executable, static)
- [ ] `[A2]` tech flags (`gTech...`) parse as withheld items; check that finishing the research makes the flag available. Not verified either way.
- [ ] `[A2]` game-option techtrees not named: `earlytech.tt`, `nosci.tt`, `nospweap.tt`, `nosuper.tt`, `demotech.tt`. `[FO]` `devtech.tt`.
- [ ] `[A2]` mission techtrees `a2_<race>02..10.tt`: load each once.

XML (Fleet Operations techtree):
- [?] Fleet Operations 4 rules digest changed when repeated XML groups were preserved. Historical format 74–76 fixtures refuse the corrected rules. Fresh saves and replays match their own rules, and a malformed map include keeps the default tree. Retest a historical played match with its matching build and content when a fixture becomes available (#1688).
- [ ] `[FO]` not in `techtree.rs`: `customEval` with requirement `ID`, `numSatisfied`, `countConstructions` (default true) on `cap` and `capacityList`, `contextODF` on `capList`, the `<enemy>` condition, `<parentInclude/>`. Stock FO 4 data uses none of them; mods can.
- [ ] `[FO]` rules to verify: Drop a requirement `<obj>` whose ODF names no class instead of keeping it as an unmet condition. Give the Roots profile the Fleet Operations boolean rule as well. (fix: The hook confirms all six rules. Element names and capacity-list names compare without case; the root element must be exactly `techtree`. Booleans go through the runtime's text-to-boolean conversion: a number (non-zero is true) or `true`/`false` in any case, anything else the default. An ODF name that resolves to no class skips the `<object>`, the capacity-list `<obj>` and the requirement `<obj>` alike; a skipped requirement `<obj>` is simply not added to its group. `include` of the file's own name reads the next mod level down, and `parentInclude` does too. A capacity list sums negative weights first, then adds the positive ones in file order and fails as soon as the total passes `maxCapValue`. List names are searched newest definition first. Roots runs the same reader. STA64 differs in two places: a requirement `<obj>` naming no class stays as an unmet condition and blocks the build, and the Roots profile does not get the Fleet Operations boolean rule; read from the executable, static)
- [ ] Ignore `race` on `<object>` in the Roots profile as well, by giving the tech tree reader the Fleet Operations rule for both Fleet Operations 4 and Roots. (fix: The Fleet Operations tech tree reader takes only `ODF` from `<object>`. `race` is read only on `<requirement>` and on the player-requirement element, so `race` on `<object>` does nothing in the game. Roots runs the same reader. The Fleet Operations 3 hook has no XML tech tree reader. STA64 ignores the attribute only in the Fleet Operations 4 profile, and still turns it into a race requirement in the Roots profile; read from the executable, static)
- [ ] `[FO]` `devtech.xml`, `freetech.xml` not named; `TECHTREE_DEFAULT_FILE` (header) unread.

Other text files opened by fixed name:
- [ ] `[A1]` `gamekey.map`; `[A1 A2]` `lang.ini`, `texture.dat`; `[A1]` `lang.txt` not named.
