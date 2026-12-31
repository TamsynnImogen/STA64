# PR #0002: The drones weapon is drawn and does the original's damage

Evidence grade: read from the executable, static. The Fleet Operations engines and hooks and Roots leave the drone routines alone. Armada I has no drones weapon.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Drones: `damageBase` | A2, FO 3.x, FO 4, Roots | times `numDrones` | times a fixed factor per second, by the target's class; `numDrones` is only how many are drawn | the engine's timed damage effect |
| Drones: `damageVariance` | A2, FO 3.x, FO 4, Roots | not read | a fixed share of it is added, without a draw | as above |
| Drones: `damageThreshold`, `shieldCrewModifier`, `hullCrewModifier` | A2, FO 3.x, FO 4, Roots | not read | the crew rules of any hit; the hull is hit, never a system | as above |
| Drones: who did it | A2, FO 3.x, FO 4, Roots | the firing ship | nobody: no kill is credited, and the target does not answer the ship | as above |
| Drones sent at a target that has some already | A2, FO 3.x, FO 4, Roots | the time was prolonged | both run and hurt beside each other | each firing starts an effect of its own |
| Drones: `duration` | A2, FO 3.x, FO 4, Roots | absent: none; fractions counted | absent: the class's built-in value; whole seconds | read by the class with a non-zero default; a whole-number key |
| Drones: the picture | A2, FO 3.x, FO 4, Roots | nothing | `numDrones` models with welding beams (`workerBeeName`, `weldingBeamSprite`, `weldingBeamWidth`) | the class draws them as a rig's worker bees |
| Chain pulsar without `maxHits` | A1, A2, FO 3.x, FO 4, Roots | no jumps | the class's built-in number | a built-in non-zero default |
| Tech assimilation beam without `assimilationTime` | A2, FO 3.x, FO 4, Roots | at once | the class's built-in time | a built-in non-zero default |
| Self-destruct weapon without `timer` or `radius` | A2, FO 3.x, FO 4, Roots | at once; no radius | the class's built-in time and radius | built-in non-zero defaults |
