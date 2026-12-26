# PR #2857: A craft that turns into its station is not sent away from it

STA64's own reading of "idle"; how the original's craft leaves the idle routine when it starts to turn is not read.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A computer player's craft of class `evolver` while it turns into what it builds | Sta2Classic, Fo3, FleetOps4, Fo4 | It counted as idle. Too damaged to stay out, or of a class without a shield system, it was sent home for repair, and the order threw the build away; the computer ordered it again without end | It is at work: no order home | A craft without shields never finished a station |
| The same craft joining a fight near it of its own accord | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | It counted as idle and could leave its build | It stays | As above |
