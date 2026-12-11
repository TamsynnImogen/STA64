# PR #1720: Borg bore range and missile detonator follow each game's rule

Evidence grade for every row: read from the executable, static (Armada I,
stock Armada II, the Fleet Operations engines); the absent-key default of
`attackRange` is inferred.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| bore beam length | all | the beam ran while the target stayed within the weapon's range | the beam is destroyed when longer than the ordnance's `attackRange` (absent: zero) | every engine's bore hit checks it |
| attack order with `missileDetonator` | Sta2Classic, Fo3, FleetOps4, Fo4 | a craft whose only weapon was the detonator refused attack orders and got no attack cursor; an armed one closed to its regular weapons' range | the order is taken, the cursor is offered, the craft closes to the detonator's range and fires it; the attack ends after it fires (interim) | the engines turn the attack into the commanded special-weapon task |
