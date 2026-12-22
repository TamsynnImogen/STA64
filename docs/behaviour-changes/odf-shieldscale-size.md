# PR #2490: ODF: shieldScale sizes a craft's selection bubble

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `shieldScale` on a craft's selection bubble (Armada II look) | Fo4 (Roots) | the bubble ignored the key | the bubble is the key times larger, after the shield radii's minimum; a non-zero key only, craft only | the engine's selection effect divides its mesh radius by the key |
