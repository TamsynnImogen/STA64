# Mods inside a Roots install run the Roots rules (#PRNUM)

## Needs your check
- [?] In a Roots install, launch a mod whose `info.ini` says `AssetVersion=40000`: the log's `Profile:` line says `RootsHost` and a `Note:` line follows; menus and HUD are laid out as in Roots.

## Follow-ups
- [ ] A `standalone` mod without `AssetVersion` in a Fleet Operations 4 install falls through to Fleet Operations 3 when the base name does not say Fleet Operations and `packages.ini` says 3.x: use the base's `AssetVersion` before its name (by reading, not run).
- [ ] A mod that declares 50000 in a Fleet Operations 3 or 4 install gets the Roots rules; the original runs it by the install's engine, after a warning (read from the hooks, static). Decide whether STA64 follows.
- [ ] Under the Roots profile a cannon does not alternate over the nodes of its slot, and the fire-arc preview draws only the slot's first node; both are on for Fleet Operations 4 only (`render/fx/stock_shots.rs`, `ui/hud/stock/fire_arc_preview.rs`). Mods that this change moves to Roots lose them until then (#1959).
