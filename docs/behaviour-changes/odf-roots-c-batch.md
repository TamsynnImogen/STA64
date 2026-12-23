# PR #2523: Roots yard rally copy, nebula types 6 and 4, effect-bar blink and tooltip

Evidence grade: read from the executable, static (Roots and stock Armada II); the effect bar rows also read from the hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `transferStats` rally copy | Roots | any unit that can hold a rally passed its rally on (craft with a build list, trading and research stations, rigs) | only from a `shipyard` or `starbase` class to a `shipyard` or `starbase` class | the engine marks only the classes it builds on its shipyard class as yards |
| `nebulaType = 6` placement block | A2, FO3, FO4, Roots | a square of `effectRadius` around the nebula blocked station sites | a site is blocked only when the nebula's centre lies within its radius of the station box and within the object search's short reach | the object test compares the nebula's position with the box grown by its bounding radius, among objects found near the box |
| `nebulaType = 4` refuge choice | A2, FO3, FO4, Roots | always the first listed refuge | the first listed, unless a later one lies strictly within one unit of the scout (the last such) | the search keeps its hit flag as the distance bound |
| effect bar blink clock | FO3, FO4, Roots | real time | game time (sim ticks): faster at a higher game speed, held while the sim does not step | the hook steps the icons once per game round |
| effect bar tooltip | FO3, FO4, Roots | the title at the short delay | nothing at the short delay; title, or title, separator and verbose text, at the verbose delay | the icons set no short text |
