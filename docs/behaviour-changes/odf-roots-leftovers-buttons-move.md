# PR #2303: ODF: Roots leftovers for special buttons, hotkeys, avoidance and beneficial specials

Evidence grade for every row: read from the executable, static (stock Armada II;
the Roots engine and the Fleet Operations hooks leave these routines unchanged).
Native and Armada I are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `toggle`, an active toggled special that needs a target ordered at a target in reach | A2, FO 3.x, FO 4, Roots | refused; the special kept running on its first target | switched off (a beam at once, STA64 does not drop it while the shot timer runs; a hologram projection is cleared at once); the order counts as fired and marks no invalid target | the engine's switch-off and new shot cancel out in one weapon update |
| `toggle`, the same, target out of reach | A2, FO 3.x, FO 4, Roots | refused | switched off at the order; the craft closes in and switches it on at the new target | as above, the new shot lands on arrival |
| `beneficial`, commanded special: regular weapons' target | A2, FO 3.x, FO 4, Roots | the special's visible, non-beneficial target even behind a planet | a planet across the line from the craft to it refuses it; the craft picks as an idle craft does | the engine's target rule runs the attack approach's planet test |
