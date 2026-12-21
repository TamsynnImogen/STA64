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

## Reader and runtime matrix

Paths start at the named crate's src directory. These are family-level
checks, all partial. Use the existing [ODF and header grades](README.md)
for each individual key. Keep a separate record of which original profile
was measured. Do not infer runtime support from a materialised field.

| Family and guide pages | Record counted | Where to follow the value | Acceptance and remaining checks |
|---|---|---|---|
| [ODF](odf_classes.md) 13–45, 149–367, 494–608 | Assignment in sta_odf::parse | sta_odf::resolve_layered into sta_content/odf.rs, unit.rs and weapon.rs | Load inherited numbered keys and check the actual product, weapon, cost and replay. Check profile differences under #2049–#2055 and #2276. |
| [CFG](cfg.md) 62–66, 79–82 | Own GUI value in gui_*.cfg only | sta_content/gui_cfg.rs into sta64 UI presentation and radar | Own keys precede included keys. Check rectangles in authored canvas pixels, cursor and sprite names after resize. Other CFG families need separate readers. See gui_cfg_install and #2224. |
| H 75–82, 107–148 | Single-line definition or scalar assignment in sta_content/layered.rs | sta_assets/cfg_h.rs for typed configuration, sta_content/strings.rs for localised text, aip.rs for AIP definitions | A header including itself can inherit a lower layer. Check quote boundaries, later values, symbols, consumers and language precedence. This scanner does not count arrays or all string table rows. See #2099 and #2226. |
| SPR 59–66 | Sprite in a2fmt/spr.rs | sta_assets/spr_anim.rs into sta64/render/sprites.rs and GUI paths | Follow includes and reference dimensions through UV selection. Compare animated frames, blend and team colour in a rendered scene. Emitters, nodes and animations are separate from sprite counts. See #2216 and #2218. |
| [AIP](aip.md) 92–106 | Scalar variable or list in sta_content/aip.rs | instant_action_plans into sta_ai/skirmish/params.rs and the skirmish planner | Exercise AIPDEF.h, inherited defaults and named ODF targets. Check the accepted order, resources and replay. Check A1 build lists separately from A2 instant action lists. See aip_install and #2327. For Classic with no build rows, #2337 tests an unlocked miner through station deployment, save/load and delivery (MiningStation, p. 203). This verifies the native fallback only. |
| [TT](techtree.md) 83–85 | Distinct entry in sta_content/techtree.rs | TechTree::from_vfs through availability_for_builder and allows_ai_build | Positive counts name prerequisites. Zero, -1 and -2 have distinct availability or dependency semantics. Check A1 addon priority after #2336 and trailing comments under #2356. |
| [XML](techtree.md) 85–91 | Distinct tree entry under techtree/ | sta_content/techtree.rs into build_options and simulation capacity checks | Check parentInclude, mixed includes, alternative groups, signed capValue (default 1), countConstructions (default true) and translated labels. Test techtree_load and fleet_caps. Tooltip fields are parsed but the Stock failure message is generic (#2357). |

### Menu and loading music from RTS_CFG.h (#2377)

Guide p. 113 gives separate filenames for the shell and loading screen.
On FO3, FO4 and Roots, `sta_content::layered::cfg_h` resolves the mounted
header. `sta64/game/flow.rs` selects `cfgSOUND_SHELL_MUSIC` and temporarily
uses `cfgSOUND_LOADING_MUSIC` while loading. The music director restarts
after a successful mount change even when both layers use the same name.
The flow tests exercise the menu, loading, match and return with a test
mixer. Stock Armada and Native retain their existing selection.
Both keys remain partial. With absent or empty values STA64 retains the
race fallback for the shell and continues the menu playlist during loading.
Compare the guide's implicit filenames and original playback before changing
those fallbacks. A valid silent clip can win a mounted lookup.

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
`sta64/src/audio/sfx.rs` chooses the immediate cue and defers drawn beam
explosion audio. `sta64/src/audio/mod.rs` resolves variants on the active
mount. With debug logging, compare the requested name with the winning
asset layer. The synthetic mixer tests cover shields, hull, special weapons
and fallback across profiles. For a read-only decode check set
`STA64_IMPACT_ROOT`, `STA64_IMPACT_MOD` and `STA64_IMPACT_LAUNCHERS`
(comma-separated launcher stems with ordinary authored hit cues) and run
`tools/agent-cargo test -p sta64 --lib installed_ordnance_cues -- --ignored --nocapture`.
Original-engine timing and the collision of two authored cues still require
audible comparison. The guide's 16-character explosion filename limit also
needs reconciliation with the current 15-byte field before changing it.
