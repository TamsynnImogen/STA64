# PR #0: An ordered attack pattern can be switched off again

Evidence grade: read from the executables, static (the command routine of stock Armada II, the same in Roots). Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| ordering the attack pattern a ship already has | Sta2Classic, Fo3, FleetOps4, Fo4, Native | nothing changed: once a pattern was ordered, the ship could only swap it for another | the ship drops the pattern and attacks without one, each selected ship by itself; a computer's Roots ship goes back to the pattern of its class's buffer slots. Not yet for a Fleet Operations fighter, whose cloverleaf is set again while it has a carrier | the command clears a pattern that is set already (Native follows the family) |
| ordering any pattern during a fly-by | Sta2Classic, Fo3, FleetOps4, Fo4 | the current run went on | the next fly-by run starts from where the ship is | the command resets the run |
| taking up a formation | Sta2Classic, Fo3, FleetOps4, Fo4, Native | the ordered pattern stayed | the ordered pattern is dropped (except by the order for no formation, STA64's own exception; fighters with a carrier as above) | the formation command clears it (Native follows the family) |
