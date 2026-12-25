# PR #2761: Effect objects launch chant, shield charge, pause, made objects and disruptors

Profiles: Sta2Classic, Fo3, FleetOps4, Fo4. Evidence grade of every row unless it says otherwise: read from the executables, static; not measured in a running game.

| key / rule | before (STA64) | after |
|---|---|---|
| A weapon of a `u_ball_obj` whose ordnance is a `deathchant`, `esconverter`, `temporal` or `utribeam` | It did nothing and did not pay | It chants at its target, charges its shields, holds the craft around it, or makes `objectName` there, and pays the ordnance's cost. In Roots its `special` launchers too |
| The same ordnance on a ship's regular weapon | A hit with the ordnance's damage | The effect, in the tick of the shot, and no damage |
| A weapon of a `u_ball_obj`, or a ship's regular one, with a `myotron` ordnance | An effect object's did nothing and did not pay; a ship's was a hit with the ordnance's damage | The shot flies, and its hit switches the target's weapons off for `specialValue` seconds |
| A ship's `special` `cannonimp` with a `utribeam` ordnance (Fo3, FleetOps4, Fo4) | STA64 did not know it: no button, no cast | It has its button, costs its `specialEnergyCost`, makes `objectName` at the clicked point, and the computer player casts it by `AItargetLocation` |
| Timed effects on a craft a temporal weapon holds (a chant, a disabled system, a granted weapon) | They ran on | They stand still for as long as the hold lasts |
| A held craft that is dying | It went on time | It goes that much later |
| A held mining station | It unloaded on | It unloads nobody meanwhile; a freighter on its way out flies on |

Armada I and Native are unchanged.
