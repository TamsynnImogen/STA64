# PR #0000: Shots end on the shield; misses fly past

Read from the executables and hooks, static, in stock Armada II, Fleet Operations 3 and 4 and Roots. Stock look only,
except the last row. Armada I is not read and stays as it was in every row.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| where a pulse, bolt or torpedo drawn along the straight line ends | A2, FO3, FO4, Roots | at its hull node, also with the shields up | where its course to that node meets the raised shield; the node with the shields down, with `ignoreShield`, or fired from inside the shield | the flying ordnance tests the shield ellipsoid on its way and lands the hit there |
| place and facing of a shot's shield explosion | A2, FO3, FO4, Roots | at the hit event's place, facing from the shooter to it | where the drawn shot ended, facing along its course | the explosion is made at the ordnance, along its heading |
| shield hit of a pulse or bolt | A2, FO3, FO4, Roots | only when the shield absorbed something | on raised shields whatever was absorbed, as for torpedoes; none with `ignoreShield` | the flying classes ask only whether shields are left |
| a shot that missed its hit roll | A2, FO3, FO4, Roots, Native | drawn into its target, no hit | aimed one radius beside the target across the line of fire, flying on for its `lifeSpan` (else its range); a beam drawn to its range from its hardpoint for `BEAM_MISS_LIFETIME`, or for the engine's own short time without the entry. A2, FO3, FO4, Roots: only from a weapon whose own class is `cannon` or `launcher` (the hooks: `cannonimp` too); a miss of any other weapon class draws no shot | the ordnance of a miss is made without a target, at a point beside it, by the cannon and launcher classes alone |
| a beam or shot whose target is replaced | all | ended with the old unit | follows the unit that took its place | the simulation already hands the shot over |
| size of the shields-down bands and special shield bubbles | FO3 | as modelled | doubled, like the shield hits | the hook doubles every shield drawing |
| `shieldScale` in the drawing | Roots | its own copy of the rule | the simulation's rule (`UnitDef::shield_contact_scale`): one size for where shots meet the shield and where it is drawn | one rule in two places |
| brightness of a shockwave ring | A2, FO3, FO4, Roots | stored colour | stored colour doubled, as the shield hits | the ring is built with the same unlit material as the shield hit; measured above one in Armada II, the other engines keep the routines. Armada I and Native: not measured, unchanged |
| `SimEvent::ShotMissed` | all | not sent | sent after the `Fired` of a shot that missed its hit roll, a special weapon's automatic shot too; changes no rule and uses no random number | the client cannot tell a miss from a shot still in flight |
