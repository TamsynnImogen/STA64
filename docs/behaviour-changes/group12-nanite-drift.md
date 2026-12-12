# PR #1805: Nanite hits make the HUD panels drift (Armada II family)

Evidence grade: read from the Armada II executable, static; the Fleet Operations hooks and the Roots
engine leave the routines unchanged, so the rule holds in every Armada II-family profile. The step
(once per simulation tick, whole pixels of the HUD's layout space, no time scaling, none while paused)
is measured on the original (#1772).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| nanite scramble on the hit player's HUD | Sta2Classic, Fo3, FleetOps4, Fo4 (and Native under the stock look) | the command palette's buttons traded cells every two seconds | the HUD's panels (cfg panels, command palette, minimap) drift by whole layout pixels per simulation tick, bounce off the window edges and each other, and glide back to their places in the last `startReturnTime` seconds; buttons keep working | the original moves every movable HUD panel and never reorders buttons |
| `movementSpeed`, `minTime`, `maxTime`, `startReturnTime` | Sta2Classic, Fo3, FleetOps4, Fo4 | not read | read from the nanite ordnance (class defaults when absent) and drive the drift | the original's nanite class reads them |
| nanite scramble | Sta1Classic | buttons trade places | unchanged | Armada I's consumer of the keys is not traced yet |
