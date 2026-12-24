# PR #2653: mines of the Armada II family choose targets by one rule

Evidence grade: read from the executables and the hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| target of an anti-matter mine | FO3, FO4, Roots | every craft and station except mutual allies and the fully cloaked | enemies only: no neutral unit, no derelict, no ship in any cloak state | the mine's search tests all of these, and the hooks leave it alone |
| target of a gravity mine | FO3, FO4, Roots | a derelict too | no derelict | as above |
| relation of a mine's target | Sta2Classic, FO3, FO4, Roots | how the mine's owner counts the target (FO: anti-matter mines spared mutual allies only) | how the target counts the mine's owner | the search asks the unit, not the mine |
| `invalidAsTarget` units and mines | FO3, FO4, Roots | left out | taken like any other enemy | the mine's search has no test for the mark, and the hooks add none |
| units under a hologram and mines | Sta2Classic, FO3, FO4, Roots | judged by their real owner | one shown as the layer's team is spared; the layer's own unit shown as another team sets the mine off | the unit answers as the team it shows |
| units under psionic insanity and anti-matter mines | FO3, FO4, Roots | taken | spared, as the unit belongs to the neutral side meanwhile | the search asks the team it was moved to; the insanity itself is not asked |
| hit of a gravity mine on its target | FO3, FO4, Roots | tested the relation, the weapon's target keys and stasis again | no further test once the mine has its target | the original tests only when it chooses |
| `detectRadius` | FO3, FO4, Roots | flat distance to the target's centre | distance in space to the target's hull, as already in stock Armada II | as above |
| `canAttackStations` absent | FO3, FO4, Roots | a gravity mine took no station | it takes stations | the key's default is on |
| `canAttackStations = 0` | FO3, FO4, Roots (anti-matter mine) | ignored | leaves out units whose class sets `is_starbase` | the mine class reads the key |
| `canAttackStations = 0` | Sta2Classic; FO3, FO4, Roots (gravity mine) | left out every station | leaves out only units whose class sets `is_starbase` | the search tests that flag |

Armada I and Native are unchanged.
