# PR #2455: AI: computer special weapons and Roots dogfight patterns (planner 6)

Evidence grade for every row: read from the executable, static (stock Armada II;
the Fleet Operations 3.x and 4.0 hooks and Roots leave the special-weapon choice
alone; the Roots dogfight choice read from its engine).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| automatic special weapons | FO 3.x, FO 4.0, Roots | no ship or station chose a special weapon on its own | computer ships and stations choose and fire as in stock Armada II (team timer, difficulty timing, autonomy, `alwaysUseSpecialWeapons`); a human player's units with raised special-weapon autonomy fire on their own without the team timer, which under Roots is every new unit (its `RTS_CFG.h` default autonomy is high) | the hooks keep the stock routine |
| `AItargetLocation` | A2, FO 3.x, FO 4.0, Roots | read, no effect; point-target specials were never chosen by the computer | a point-target special with the key is scored without a unit target and cast at the mean position of the assessed enemies, once the nearest enemy is within `range` (unless `targetAlliedCraft`); scored only for the field-creating cannon so far | the engine's special-weapon choice |
| `northBuffer`, `westBuffer`, `eastBuffer` on ships | Roots | station placement only | a computer-controlled or neutral ship with no ordered pattern flies circle, cloverleaf or fly-by by the set slot, the later test winning | the Roots engine's dogfight routine |
