# PR #3029: Whole models move by each game's events

Evidence grade: read from the executables, static (Armada I and Armada II; the Fleet Operations games and Roots run Armada II's routines here). STA64's own profile, the model viewer and effects are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Which tracks an event moves | all but Native | STA64 sorted a model's tracks: a shot or a build played only the ones that end away from where they start, the repeating ones rested | Every track of the model | The originals set one way of playing for the whole model |
| `animateOwner`: a shot | Sta2Classic, Fo3, FleetOps4, Fo4 | Forward, then back; a shot during a play did nothing | Forward, holding the last key; each shot starts anew | As the weapon's update does |
| A construction ship at work | all but Native | Opened from the pose it had, shut likewise | Forward from the first key when it starts, back from the last once its last worker is home | Each event starts the play anew |
| `repairAnimation`: a craft docks at a yard | Sta2Classic, Fo3, FleetOps4, Fo4 | Opened and shut from the pose it had | Forward from the first key, back from the last | As above |
| A craft docks at a yard | Sta1Classic | Nothing moved | As above, at every shipyard and starbase | Armada I asks no key |
| A freighter leaves a station | Sta1Classic | The station went back to its first key | It plays forward once and holds the last key | Armada I's own rule |
| A freighter docks at a starbase | Sta1Classic | The starbase looped | Nothing: only mining stations take freighters there | Armada I has the dock on mining stations alone |
| A `dockingHardpoint` on a unit that takes no freighters | all but Native | Looped while something was docked | Moves as its class does | No game asks the key for this |
| `buildAnimation` on a shipyard | Sta1Classic | A change moved on from the pose it had | Each change starts from its own end: back when a build starts, forward when one ends | As the engine's trigger does |
| `buildAnimation` on a starbase | Sta1Classic | Ignored | As on a shipyard | Its class is built on the shipyard's |
| `buildAnimation` and a dock at the same yard | Sta2Classic, Fo3, FleetOps4, Fo4 | The dock never moved it | A craft docking or leaving starts the yard's play anew, and an idle yard ends open | The yard asks at every update |
| `animation = 1` | Sta2Classic, Fo3, FleetOps4, Fo4 | Played once when the unit was finished | Runs on the match's clock, so a unit finished later than one period into the match stands on its last key at once | The engine sets no start time here |
| `animation = 2` and other values | all but Native | Repeating tracks looped, also in a pause | Every track loops: on the match's clock, in Armada I from the unit's creation; it stands in a pause | As the engine's clock |
| `animation = 2` at a yard whose docks move it, or at a station freighters dock at | Sta2Classic, Fo3, FleetOps4, Fo4 | It looped on | It loops until its first dock and never again after it: a yard plays forward once and holds while the craft is docked, then plays back and stays on the first key (with `buildAnimation` it ends open); a station loops on while the freighter is docked and then rests on the first key | No routine sets the loop again after a dock: this is what the original does, not a fault |
| `animation` on a sensor station | Sta1Classic | 2 looped | Any value that is not off plays once and holds | The class sets it after reading the key |
| A model under construction, in a yard or at a site | all but Native | By the class's key; at rest without it | On the last key (in the first moments of a match it runs there) | The construction effect is made so |
| A placement ghost | all but Native | By the class's key | Rests | The ghost's animation is switched off |
| A unit that comes back into sight | all but Native | Its motion started anew | It has gone on meanwhile | Presentation: the originals never drop it |
