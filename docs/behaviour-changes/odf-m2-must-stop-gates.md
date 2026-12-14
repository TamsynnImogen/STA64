# PR #1987: keys a game ignores no longer act in that profile (sweep M2 must-stops)

Evidence grade for every row: read from the executable and the Fleet Operations hooks, static (Roots derived from the
Evolution reading where noted). Every row is dormant on stock data and reaches only a mod that sets the key.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `tooCloseForWarp`, `headingCloseEnoughForWarp` | Sta2Classic, Fo3, FleetOps4, Fo4 | read from the unit's physics file; a plain move past the distance warped | ignored: a plain move never warps on these keys | no engine or hook of the Armada II family has a reader; Armada I and Native keep them |
| `replaceweapon` class and its `replacement*` keys | Sta1Classic, Sta2Classic | the class built a replacement rule and made the weapon a special | no replacement rule | the class exists only in the Fleet Operations hooks; those profiles and Native keep it |
| `mobile` in a command's `source`, `sourceNot` or `dest` | Sta2Classic, Fo3, FleetOps4, Fo4 | kept as a flag, read from the unit ODF key or from whether the unit can move | dropped like any name the engine does not know | the flag word has no such bit and no ODF key of that name is read; Native keeps it |
| race `miningRateModifier` | Sta1Classic | multiplied orbital station income | ignored | Armada I has no reader |
| `SpeedModifier` of the chant | Sta2Classic, Fo3, FleetOps4, Fo4 (Roots derived) | raised the impulse of every chanting craft | raises only a hover-controlled craft's; others keep their speed | the chant's only reader is the hover control; Native applies it to every craft. The speed boost's `speedModifier` is unchanged: its class sets the impulse under every control class |
