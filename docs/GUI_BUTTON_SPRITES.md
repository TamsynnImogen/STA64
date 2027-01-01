# Native GUI button sprites (UI-27)

Status: implemented (`crates/sta64_render/src/render/gui_sprites.rs`); the stock HUD (UI-18) now builds on it, see [STOCK_HUD_CFG.md](STOCK_HUD_CFG.md).

This is the bounded artwork foundation for UI-18, not the stock HUD layout or
UI-profile switch. Existing grid cells, capabilities, orders, tooltips and
keyboard shortcuts stay authoritative. December 2026 desktop alpha work and
the shared Android/desktop gameplay implementation are unchanged.

## Contract

The local player's resolved race ODF selects `interfaceSprites`, independently
of `interfaceConfiguration`. Captured or selected units do not change the skin.
Load that SPR table and its includes through the existing mounted VFS. The
selected table is searched first and the shared global GUI table second: the
originals read the global table first and the race's table after it into one
list and find the newest definition, so the race's definition of a name wins
(measured in Armada II, Roots, Armada I and Fleet Operations 4; version 3 runs
Armada II's code here). Of several candidate names the first that either table has is
taken. One exception, measured: the icons of Armada I's three resource
readouts take the global table's definition first. The race ODF key
`interfaceSpritesOverrideGlobal` of earlier STA64 versions is accepted and has
no effect. Never
scan other factions' tables or derive a filename from the race/config name.
An absent table or sprite leaves the global fallback available; an unavailable
image leaves a readable text button. A mount/skin change invalidates cached art.

Button artwork uses the existing SPR parser's per-sprite reference dimensions
and actual texture dimensions for crop coordinates. Textures are loaded lazily
for used buttons. Existing disabled admission, poor-stock warnings and clicks
remain in the shared widget/command systems. Native files inspected have one
image per core command, so widget states tint that image rather than inventing
hover/pressed asset names.

Command buttons resolve a fixed set of command sprite IDs (build, move, attack,
stop, rally, cancel, back, mine, research, evolve; the list is in code, with an
install-gated test). Build items try a `b_`-prefixed name from their resolved
`basename`/model first, then the ODF stem. Build-list ordering does not change.
Formations keep their labels with a generic formation sprite: the data alone
does not establish a line/column/wedge mapping for numbered icons. Unverified
command IDs retain text. Missing artwork does not add capabilities.

## Evidence and scope

Read-only local checks of the Classic and FO4 installs showed that the race ODF
selects its interface CFG and sprite table, that the common command art sits in
the shared global table, and that FO4 uses larger command atlases whose faction
tables define their own build button. No proprietary asset is copied into the
repository.

This follows modding decisions D1/D3 (existing authored files, measured scope,
no game-data rewrite) and D2 (no original executable or hook loaded). It does
not change VFS mount policy or simulation content hashing.

## Validation

Verified locally on 2026-11-11: client tests cover selected table priority
across candidate names, includes, crop scaling, mount/skin and missing-art
fallback, disabled tint, local-seat metadata, basename aliases and command
behaviour. Installed CPU asset checks decoded every texture and resolved the
crop bounds for both installs; the faction table wins over the global one.
Strict Clippy, workspace compilation and Android ARM64 library compilation
passed (not an APK or device run). Native visual/input acceptance and FPS
measurement remain manual.

The install audit is opt-in and ships no game assets:

```sh
STA64_TEST_ROOTS_INSTALL=/path/to/install STA64_TEST_ROOTS_MOD='mod name' \
  cargo test -p sta64_render --lib render::gui_sprites::tests::installed_button_atlases --jobs 2 -- --nocapture
```

Optional `STA64_TEST_GUI_TABLES` and `STA64_TEST_GUI_BUTTONS` are comma-separated
table names and extra sprite IDs. The default tables are two factions' tables and
the default IDs cover build, move, attack, stop, rally, cancel, back, harvest
and generic formation. This proves asset decoding/cropping, not GPU appearance.

Logs and the pinned optimized candidate are kept outside source under
`STA64-artifacts/probes/gui-buttons/` and `STA64-artifacts/desktop/`; the
candidate receipt identifies its exact source and binary hash. Check command
and build artwork, tooltips, disabled/poor feedback, clicks and faction changes
in Classic and FO4. Formations retain distinct text labels; unknown special
art and missing/invalid assets retain the existing text fallback.
