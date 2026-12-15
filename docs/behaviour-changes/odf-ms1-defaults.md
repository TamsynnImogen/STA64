# PR #2042: Weapon and unit defaults follow each game when keys are absent

Evidence grade for every row: read from the executables and hooks, static. Fleet Operations
3.x, 4 and Roots are derived where their engines run the stock routine unchanged and no hook
reads the key; the build yard and Roots selection rows are read from the hooks.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `fireArc` absent on a `restrictFireArc` weapon | A2, FO3, FO4, Roots | no arc: fires all round | the weapon reader's own fixed default half-arc | the reader has a literal default, not the parent class's value |
| `fireArc` zero, negative or not a number | A2, FO3, FO4, Roots | no arc: fires all round | an arc no target passes: never fires | the arc test is a strict `angle < fireArc`; a word reads as zero |
| `drainRate` absent on a shield-inversion ordnance | all | drains nothing | drains at the class reader's default rate | the reader has a literal default |
| `impulseSpeed` absent with a positive `combatSpeed` | A2, FO3, FO4, Roots | static unit | the craft root class's speed; the unit moves | the physics reader defaults to the root value |
| `tooCloseToTurn`, `pathLeadDistance` absent | A2, FO3, FO4, Roots | STA64's own defaults | the craft root class's values | the physics reader defaults to the root values |
| `pathLeadDistance` negative | A2, FO3, FO4, Roots | zero | its size | the engine keeps the square |
| build yard `decommissionFacility`, `repairFacility` absent | FO3, FO4, Roots | off | on, as a shipyard | the hooks build the yard class on the shipyard class |
| build yard `pushBuildItem#`, `alliedRepairUpgrade` | FO3, FO4, Roots | ignored | read and applied as on a shipyard | same |
| producer with a `buildHardpoint` | Roots | a station: refused by Shift-click into ships, logged as a station; box needed a build list too | selects like a ship (box and Shift-click), logged as a repair ship | the patched engine forces its ship class; the Roots hook's selection asks the class |
| `numberOfRaces` absent | FO3, FO4, Roots | implicit list of every `race#` | no races | the engines run the stock loader |
| start lists (`standardUnits#`, `minimalUnits#`) | FO3, FO4, Roots | every index above zero | slots 1 to 9 | the engines run the stock reader; no hook reads the lists |
| `upgradeLevel` with a fraction or trailing text | A2, FO3, FO4, Roots | pod ignored | its whole-number prefix | the engines read it with `atoi` |
| node income keys, `miningMultiplier`, `weaponIndexForShips` under the Armada I compatibility feature | A2 family with that feature | read | ignored | Armada I reads none of them |
| string keys without a quote pair | A1, A2, FO3, FO4, Roots | the raw text | ignored (the key keeps its default), with a warning; text outside the quotes is dropped; Armada I goes on to the next matching line | the engines' string getter copies only between the first two quotes |
| number keys that are not plain numbers | A1, A2, FO3, FO4, Roots | a word or junk: the key's default; a quoted number: the number | the leading number (`40abc` is 40); a word or a quoted number is 0, with a warning | the engines read numbers with `atof` / `%g` |
| flag keys | A2, FO3, FO4, Roots; A1 | `yes`/`no` accepted, other words and numbers above 1 ignored | `true`/`false`, else the whole-number prefix (non-zero is on; a word is off); Armada I the number only | the engines' flag getter |
| self-destruct shockwave `rate` or `radiusFactor` that is not a number | A1, A2, FO3, FO4, Roots | the engine default | 0: no blast | consequence of the number rule |
| shockwave `color` with fewer than three numbers | A1, A2, FO3, FO4, Roots | ignored (grey) | the numbers read, the missing ones 0 | the engines scan three numbers into a black colour |
