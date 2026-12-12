# PR #1822: Transport glow in the Armada II family, ghost team colour factor, race track lists per game

Evidence grade for every row: read from the executable, static (stock Armada II; the Fleet Operations 3.x and 4.0
engines carry the same routines; the `track#` rows also from the Fleet Operations hooks, static). Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `transportSprite`, transport glow | Sta2Classic, Fo3, FleetOps4, Fo4 (Stock look) | no effect on a transporting unit | the carrier's race's sprite glows on carrier and target for as long as the transport runs (the default sprite when the race names none), sized and placed as Armada I's glow; a script's glow request shows the object's own race's sprite | every Armada II-family engine draws it from the carrier's race on both ends |
| `ghostTeamColorFactor` | Sta2Classic, Fo3, FleetOps4, Fo4 | read, never applied | an out-of-sight copy's team groups are drawn with the team colour times the factor (0 when the key is absent); today only neutral planet copies exist | the engine scales the team colour of every copy it draws |
| `track#` | Sta2Classic, Fo3 | played when the race names no music file | never read | no reader in the engine or the hook |
| `track#` | FleetOps4, Fo4 | played only when the race names no music file | played after the mode's music file (alone when none is named) | the hook appends the tracks after the race's music file |
| `track#` numbering | Sta1Classic, FleetOps4, Fo4, Native | every index read, gaps skipped | read from `track0` up to the first missing index; empty entries still skipped | the readers stop at the first missing key |
