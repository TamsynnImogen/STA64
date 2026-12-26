# PR #2857: A craft that turns into its station is not sent away from it

STA64's own reading of "idle"; how the original's craft leaves the idle routine when it starts to turn is not read.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A computer player's craft of class `evolver` while it turns into what it builds | Sta2Classic, Fo3, FleetOps4, Fo4 | It counted as idle. Too damaged to stay out, or of a class without a shield system, it was sent home for repair, and the order threw the build away; the computer ordered it again without end | It is at work: no order home | A craft without shields never finished a station |
| Any player's craft of class `evolver`, while it turns, taking up a fight near it of its own accord (Armada I's alert rule: computer players only) | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | It counted as idle and took an attack order. A computer player's craft then counted as attacking and was sent home once it was hit, which threw the build away | It takes none | It is at work |
| Such a craft at green alert when it or a friend nearby is hit | Sta1Classic | One that turns into a ship could fly off while its build ran on | It stays | As above |
