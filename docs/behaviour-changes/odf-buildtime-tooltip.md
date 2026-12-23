# PR #2522: buildTime: Roots tooltip modes, exact start-location kinds and the scaled reveal

Evidence grade for every row: read from the executables, static (stock Armada II and the
Roots engine), except where the row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| build tooltip officer entry with `cfgBUILDTIME_TOOLTIP` = 2 (the shipped Roots header) | Roots | the officer cost as written | the officer cost times the game-setup build-time modifier, truncated, for every class; still listed only above zero | the Roots tooltip routines multiply it so |
| build tooltip with `cfgBUILDTIME_TOOLTIP` = 1 | Roots | nothing added | a build-time entry: the item's build time for the user's team, scaled where the class takes the modifier, truncated; short form for any time but zero, verbose form from a fixed threshold up (its place in the cost line is STA64's reading) | the Roots tooltip routines add it |
| start-location kind | A2, FO3, FO4, Roots | matched in any case, blanks trimmed | matched exactly as the map writes it | the engines compare the strings exactly; shipped maps write them in the matching case (read from data), so only mods are affected |
| face-limit reveal of a station or yard hull | A1, A2, FO3, FO4, Roots | over the definition's build time | over the build's own duration once the weld or yard row names it (the setup modifier and a computer team's factors apply) | the reveal follows the producer's build; that no other time drives it is inferred |
