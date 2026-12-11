# PR #1725: planets, asteroids and wormhole keys follow each game's rule

Evidence grade for every row: read from the executable, static (Armada I, stock
Armada II, both Fleet Operations hook builds, Roots).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| starfield ODF entries | A2 family, Native | every integer key of the starfield ODF (not ending in `.scale`) drew that many stars with the key as sprite | only `bstar.<n>`, `mstar.<n>` and `cstar.<n>` with `<n>` below the `ART_CFG.h` limit per layer are entries; other keys draw nothing | the engine looks up exactly those keys and no others |
| starfield source | A1 | the map's starfield ODF, read as above | no ODF; each layer's count comes from `ART_CFG.h` and draws its one representation | Armada I reads no starfield ODF |
| `orbitingSpeed` | all | the whole asteroid field turned at the value read as degrees per second | no field turn (interim: the force model it drives is not implemented) | the original uses it as the strength of the forces between rocks, not as a spin |
| `minAsteroids` / `maxAsteroids` defaults | all | a field without the keys made STA64's own smaller range of rocks | the engine's own defaults (named constants); a maximum below the minimum gives the minimum | the engine's class defaults |
| `criticalHitPercent` | all | read into the unit's typed stats (nothing used it) | not read | no effect in any game (Armada I's value cancels out; the A2 family never reads it) |
| `GetTranswarpExitWormhole` | A1 | answered for any sensor array holding a generated wormhole | only for a sensor array whose class has `isTranswarpGate` | the engine checks the flag first |

Added (not changes): `expireOnClose` on a wormhole class (A2 family) makes its gates
expire after closing, as the mission call already did; `GetNearestTranswarpGate` and
`GetTranswarpExitWormhole` on the `A2` mission table.
