# PR #0: A ship that tows goes round nebulae that would end the tow

Evidence grade: that such a nebula ends the tow: read from the executable, static, and measured on stock Armada II.
The route is STA64's own rule; the original goes round by the nebula's `pathing_cost`, towing or not (measured on stock Armada II).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| route of a ship that holds something in a tractor beam, and a nebula with `disableWeapons = 1` | Sta2Classic, Fo3, FleetOps4, Fo4 | straight through; the nebula ended the tow | round it, with the safety margin, unless the destination is inside or there is no way round; its group with it | a captured flag was lost on the ordinary way home |
| route of a cloaked ship, and a nebula with `disableCloak = 1` | all | passed close enough that the nebula's outermost map cells could still decloak it; went round one that hangs out of reach above or below, too | keeps clear of every cell it acts on; ignores one out of reach | same code as for the tow; one touch ends what the ship keeps |
