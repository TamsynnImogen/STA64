# PR #2700: Hologram emitters on area missiles, and the automatic choice of area specials

Evidence grade: read from the executables, static, Roots included; the Fleet Operations hooks change none of these routines. Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `holoemitter` ordnance on an `areamissile` | A2, FO3, FO4, Roots | unknown: no button, order or automatic use | a special like the one on an `areacannon`: it searches around its own craft by `hitCondition` and `maxTargets`, and acts at once without flying | any launcher class fires the ordnance, which acts on its first update |
| whom a `holoemitter` disguises | A2, FO3, FO4, Roots | ships only, the caster's own too | ships and stations, none of the caster's own team, none of an `is_starbase` class | the ordnance's own test |
| orders of a unit a `holoemitter` disguises | A2, FO3, FO4, Roots | it goes on with them | it gets a stop order: attack, course and queued waypoints end; it takes new orders at once | the ordnance's own rule |
| units a `holoemitter` reaches but does not disguise | A2, FO3, FO4, Roots | count as hit, as if attacked | not hit | the ordnance registers a hit only with a disguise |
| automatic choice of a `holoemitter` special | A2, FO3, FO4, Roots | never cast | with at least three assessed enemies: a tenth of their summed `attackPower` plus a random part up to a half | the ordnance's own score |
| automatic choice of a `micro` special with `needTarget = 1`, or with `AItargetLocation = 1` at a place | A2, FO3, FO4, Roots | never cast | a quarter for each assessed enemy, at most 1, as already without a target | the ordnance has one score for all three |
| automatic choice of an `areacannon` or `areamissile` special with `needTarget = 0` | A2, FO3, FO4, Roots | scored wherever the enemies were, and paid with nobody in range | only while the nearest assessed enemy, surface to surface, is within `range`, unless `targetAlliedCraft = 1` | the weapon asks this before the ordnance's score |

"Automatic choice" is that of computer players' ships and stations, and of a human player's ships on medium or high special-weapon autonomy.
