# PR #2777: Shields-down effect starts and ends by the original's rules

Evidence grade: read from the Armada II executable and the Fleet Operations hooks, static; the hooks leave these rules alone. Not measured on the original.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| shields-down effect, a craft whose shields are empty in the first view (a loaded save, a map's stored craft) | Armada II, FO3, FO4, Roots | no effect until the shields had been up again and were emptied by a hit | the effect is there from the start until the shields recharge: in a save for the rest of the wait after the last hit, for a map's craft only briefly if its shields recharge | read from the executable, static |
| the same, a craft created with empty shields | content that gives a class empty starting shields (Native keys) with `shield_zero_hold` | no effect | the effect is there from its creation until the shields recharge | read from the executable, static |
| the same, a hit that does damage to a craft whose shields are already empty while no effect runs | Armada II, FO3, FO4, Roots | no effect | the hit starts it, whatever the weapon. Not when a special weapon switched the shields off, since they keep their charge. STA64's own choice for now: not on an authored directional sector | read from the executable, static |
| the same, the craft becomes derelict | Armada II, FO3, FO4, Roots | the effect ran on | it ends, and starts again when the craft has a crew and its shields are still empty | read from the executable, static |
| the same, shields emptied by a hit while the craft is cloaked | Armada II, FO3, FO4, Roots | hidden, and shown when the craft decloaked | none starts; the next hit on the decloaked craft starts it | read from the executable, static |
