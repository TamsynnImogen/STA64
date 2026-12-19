# PR #2210: ODF: combat voices and nebula warnings per game

Evidence grade for every row: read from the executable, static (stock Armada II, the
Fleet Operations engine copies and hooks, the Roots engine). Presentation only: nothing
here reaches the simulation or its digest.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| combat situation (`eventMoveFleeCombat`, `eventRepairCombat`, select variants) | FO3, FO4, Roots | only a unit with a weapon that attacks units assessed one | every unit with any weapon, special weapons included | the engine gives every craft with a weapon its weapon carrier, which assesses |
| combat situation reassessment on a death | FO3, FO4, Roots | at once when any unit it counted died | at once when one of the units it tracks died (lowest-shield and most-shield friend; best, nearest and most-shielded enemy in the circle); otherwise at the next interval | the engine's assessment refreshes on its tracked slots only |
| builder card race icon | A2, FO3, FO4, Roots | always drawn | left out while the builder's queue holds as many items as the card has queue slots; Roots keeps it for a class with `percentNebulaWarn` exactly 0 | the builder display draws it only below that queue size; the Roots engine exempts that class value |
