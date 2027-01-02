# PR #3062: Repulsion and flux waves, clearing nebulae and specials at planets follow the originals

Evidence grade for every row: read from the executables, static. Nothing was run in the original games.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| repulsion wave: who is hit (`explosionRadius`, `waveArc`) | all originals | every craft in the arc within the weapon's range, at once, when it fires | an arc grows from the caster to `explosionRadius` times `radiusFactor`; each craft and station it has reached is hit on every tick until it ends, own ones too | the wave is an explosion with an arc |
| repulsion wave: damage | all originals | none | the explosion's `damageBase` per second; without one above 0.1 the wave does nothing | same routine |
| repulsion wave: push (`repulsionForce`, `disableTime`) | all originals | constant speed until the engines return, `disableTime` after the cast | the speed is set anew on each hit, then wears off as for any craft without engines; the engines return `disableTime` after the last hit | same routine |
| repulsion wave: its caster | all originals | stays | is destroyed, unless it cannot die | the firing routine ends with it |
| repulsion wave: edge of the arc | A1 | half of `waveArc` | the last ray of the arc's rays, as in Armada II | the same table |
| repulsion wave: attacker | A1 | the caster counts as the attacker | nobody does | the explosion gets no team |
| repulsion field (`rfield`): push | all originals | constant speed until the engines return | the speed wears off as for any craft without engines | it sets the speed once, like the wave |
| flux wave: hold | A2, FO3, FO4, Roots | weapons and engines held anew on every tick | a craft with running engines is caught once for `duration`, and again when they return | the wave passes over a craft without engines |
| flux wave: `spinRate` | A2, FO3, FO4, Roots | not read | the caught craft tumbles at a random share of it about each axis until its engines return | same routine |
| flux wave: end | A2, FO3, FO4, Roots | runs its full time | ends at once at an enemy station, or at any enemy it would catch once its caster is gone | same routine |
| nebula `clearEffects` | all originals | not read | ends special-weapon effects on craft inside, and cancels the nebula's own holds and `hideContents` | nebula effect routine |
| `healthBeamRatio` | FO4, Roots | not read | an enemy beams onto a unit only at or below this hull share; 1.0 is no limit | read from the hooks |
| special ordered at an enemy planet | A2, FO3, FO4, Roots | needs the weapon's `targetEnemyPlanets` | needs the craft's `canAttackPlanets` and not `targetEnemyCraft = 0` | the key belongs to the automatic choice |
| `omegaType` | all originals | only 1 counts | any value but zero counts | the engines read a flag |
| an order given to a craft while it leaves the yard that repaired it | all | lost: the craft went to the yard's rally point, or stopped | carried out once the craft is clear of the yard | what the yard's own rule for new orders intended |
