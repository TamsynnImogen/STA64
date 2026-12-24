# PR #2680: An attack ends when its target loses its crew, unless a computer owns the attacker

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| An attack under way, ordered by the player or a script or picked by the ship itself, when its target loses its crew | Sta2Classic, Fo3, FleetOps4, Fo4 | It went on for every seat | A human's ship stops; a computer player's or a mission's computer side goes on. The AI-team flag a script sets on the seat decides. An order given on a derelict still fires, and a craft that only shoots from where it stands, without an attack, takes a living enemy instead, on every seat, as before | The engine keeps the target only while its target test accepts it, and that test refuses a derelict unless the attacker's seat is a computer's. Measured in Roots, both kinds of seat; the other three read from the executable, static |
| The same for a unit on search and destroy, or of the race that shoots derelicts | Sta2Classic, Fo3, FleetOps4, Fo4 | It went on | It goes on | The same test exempts both (read from the executable, static) |
