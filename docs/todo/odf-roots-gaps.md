# Roots repulsion field, cloak default, aura auto-off and boarding flight (#2399, part of #2387)

## Needs your check

- [?] Roots aura auto-off (#2387): in Roots, switch on an aura weapon whose `hitChanceMod` has the auto-off value with no fight nearby: it should switch itself off within about one `timeBetween`; with an allied craft in scanner range under fire it stays on. Bench (#1772): the moment it switches off against the original.
- [?] Roots holding beam (#2387): in Roots, the target's crew should drop a short moment after each boarding pulse, not on the pulse. Bench (#1772): the delay against the original.

## Follow-ups

- [ ] `timeBetween` (Roots): every Roots affector's pulse timer runs at twice its rate through a short window before it runs out (read from the executable, static), so Roots pulses a little more often than every `timeBetween`; the wave ring in crates/sta64 (render/stock/wave_lights.rs) still pulses every interval. Render-side; tracked on #2387.
- [ ] `transportSprite` (Roots, #2335): the engine's radius for the transport glow also counts the corners of the hull model's sprite nodes and the boxes of its cloud emitters, and its centre is the object's place plus the sphere centre unrotated; STA64 takes the mesh vertices only (INTERIM), and Roots has hull models with such nodes outside the mesh's sphere (read from data). Render-side work in crates/sta64 (the model bounds the glow reads), left out of this PR while `main` CI is red for sta64 changes; tracked on #2387 and #2335.
- [ ] Roots repair ship crew refill (#2387, check): Roots' repair routine refills the target's crew to its maximum when the repair-ship call finds nothing else to repair (read from the executable, static). When that call happens with nothing to repair (the last update of a repair, or a target picked for its crew) is not traced; STA64's repair ships never touch crew. Trace the call order first, then implement for Fo4.
- [ ] Roots aura auto-off: the original also skips an allied craft that has turned on every side and asks a further friend test whose meaning is not identified; STA64 counts every confirmed ally's live craft. Tracked on #2387.
- [?] Repulsion field from a hook cannon (#2399 review, check): FO 4 data fires repulsion field ordnance from `launcher` and `cannonimp` specials as well, so `fleetops4` play changes with this PR. The ordnance's hit has no launcher-class test (read from the executable, static); that the hook cannon builds its ordnance through the engine's ordnance class, and whether a cannon's repulsion shot should fly to its target as the launcher's does (STA64 resolves `cannon` and `cannonimp` at once), is not traced. Trace the hook cannon's fire, then keep or change. Tracked on #2387.
