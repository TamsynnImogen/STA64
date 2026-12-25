# PR #2803: Special weapons ask the hit roll in the Armada II family

Profiles: Sta2Classic, Fo3, FleetOps4, Fo4. Evidence grade of the rule: read from the executables, static; not measured in a running game.

| key / rule | before (STA64) | after |
|---|---|---|
| `hitChance`, `toHit*Modifier`, `*ToHitModifier`, `hitChanceMod` on a special fired at an object by a `cannon`, `launcher` or (Fo3, FleetOps4, Fo4) `cannonimp` | The special always hit | It asks the same hit roll as an ordinary weapon, for a player's order, a script's and the computer's |
| `percentReduction`: the target stands under its own side's sensor scrambler | No effect on specials | Lowers their chance to hit |
| **Specials that help**: a shield remodulation, a repair team, a ship copier or a chant given to an own craft | Always worked | Can miss as well: the roll does not ask whose craft it is. An own sensor scrambler over the target makes it likelier |
| A special that misses | n/a | Energy, ammunition and reload are spent, the shot is heard and seen flying past the target, and nothing takes hold. The misses of a repair team and a ship copier are not seen |
| A black hole aimed at a target (`centerEffectOnTarget`) whose shot misses | Always opened on the target | Opens at the shooter, which blows up as it opens whether it hits or misses |
| Ordnance that acts at once (`temporal`, `deathchant`, ...) from one of the same launchers, fired at an object | Always acted | Asks the roll too; a `cannonimp` at a stored point asks none |
| Match random numbers | A special drew none for its hit | One per roll, in Fo4 only for a chance below 1; on a miss some more, for the direction it passes in |

A cast at a point or without a target, toggled weapons, area launchers, mine layers and the special classes with an update of their own ask no roll, as before. A target that is no craft or station, one with its engines offline and a derelict are always hit. Armada I and Native are unchanged.
