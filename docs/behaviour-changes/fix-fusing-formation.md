# PR #3056: Ships of a fusing weapon gather, close in and become one

Evidence grade: read from the executable, static; the Fleet Operations hooks and Roots change none of it. Not measured in a running game. Armada I has no fusing weapon; Native follows the same rule.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A fusing weapon without `saucerFormation` | Sta2Classic, Fo3, FleetOps4, Fo4, Native | The ships in reach became one at once | They gather at the corners of a cube `initialDistance` wide, close in to `finalDistance` at a fixed speed, then the ship is built | The original's fusing fleet |
| A fusing weapon with `saucerFormation` | the same | The halves flew at each other and joined on contact; the weapon worked only with two classes of one ship each | The same gathering with one place ahead and above and one behind and below, for any rows | The key picks the formation only |
| Who takes part | the same | The ship pressed and the nearest others | The selected ships, in as many groups as they make; the button is off while they are too few. An order that names one ship, as computer players and scripts give it, still takes the nearest others | The groups are made from the selection |
| `disbandTime` | the same | Not read | The fusion is called off when the ships have not gathered by then | |
| Another order to one of the ships | the same | The halves drifted on and nothing happened until the time was over | Called off for all ships at once | |
| `fusingMetalCost` | the same | Paid only by a weapon without `saucerFormation` | Paid by every fusing weapon at the start, given back when it is called off | |
| Hull, shields, crew and systems of the fused ship | the same | Full without `saucerFormation`; with it the average of both shares | Crews added up; the rest at the share the ships had together, by points | |
| Alert and autonomy of the fused ship | the same | Those of the ship pressed | Those most of its ships had; a ship that can separate takes them from its first part | |
| `eventFire`, `eventCancel` | Sta2Classic, Fo3, FleetOps4, Fo4 | Silent | The leader's captain says the first at the start; the computer the second when it is called off | |
| `fireSound` of a fusing weapon | the same | At the press, at one ship | As the ships close in, at each | |
