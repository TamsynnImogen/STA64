# ODF key verdicts per game: weapons and ordnance

Verdicts from the static re-audit (executables and hooks, read statically) written into the key files. Where STA64 differs from the measurement the key is `partial`; no code changed.

## Follow-ups

- [ ] `fusingMetalCost`: the Armada I executable has no such key; check that the stock-special parser does not charge it in the Armada I profile (dormant, no Armada I data). Listed under #1763.
- [ ] `assimilatable`, `maxCiviliansKilled`, `maxCrewMembersKilled`, `multiReqClass#`, `multiReqMin#`, `multiReqMax#`, `isInfinite`, `trickleAmount`, `trickleMiningRateFraction`, `miningmultiplier`: no string in the Armada I executable, so marked ignored there; check that no Armada I code path reads them (not checked; dormant, no Armada I data).
- [ ] `switchToAttack`: Armada I reads the key but its rule was not traced; left unverified for that profile.
- [ ] `percentage`, `selfDestruct`, `beneficial`, `crewAffectsWeaponDelay` in Armada I: reader found, consumer or status fields not traced; the grade covers the reader only.
- [ ] `multiReqClass#`, `multiReqMin#`, `multiReqMax#`: the consumer of the rows was not traced in any engine; the rule for rows beyond the second is unknown.
- [ ] `assimilatable`: consumer not re-traced in this pass.
- [ ] `hitChance`, `stopToHitModifier`, `toHitStopModifier`: Armada I and Roots hit-roll variants not implemented (combat, #883).
- [ ] `range`: 3D distance plus both bounding radii in the Armada II family, squared distance in Armada I; STA64 flat centre distance (combat, #883; check the approach distance).
- [ ] `restrictFireArc`: Armada I fixed wedge not implemented; Roots rear-arc key unidentified (bench question).
- [ ] `weapon#`: stop at the first missing index (content, no claim). `weaponHardpoints#`: keep the whole list in every profile and pick the nearest usable node per shot (sim part #883).
- [x] `crewAffectsWeaponDelay`: switch `crew_weapon_delay` is off in every profile; the key is on by default in every game (combat, #883).
- [x] `targetAlliedBuildings`, `targetAlliedCraft`, `targetEnemyBuildings`, `targetEnemyCraft`: Armada I applies the masks (attack cursor, AI special choice); STA64 keeps them off in Sta1Classic until the Armada I auto-fire target pick is traced. Traced (#2049): regular, automatic and ordered fire never read them; the special-weapon part is in `odf-combat-crew-reload-keys.md`.
- [ ] `beneficial`: AI approach for a commanded special and the attack-voice default not applied (AI lane #916 for the first).
- [ ] `selfDestruct`: render falls back to the plain fireball when the key is absent; the original's root default is the stock self-destruct entry (render).
- [x] `miningmultiplier`, `trickleAmount`, `trickleMiningRateFraction`: absent defaults, non-planet nodes and banking as metal differ (dormant in shipped data, economy). (accepted: Dormant in shipped data)
- [ ] `fusingMetalCost`: no refund when a fusing fleet is disbanded early, since STA64 fuses at once.
- [ ] `shotDelay`, `range`, `rangeScan`, `maxCiviliansKilled`, `maxCrewMembersKilled` (marked `yes`, differences dormant in shipped data): the engine's absent defaults are positive root values (and `lifeSpan` absent never expires), STA64 reads absent as zero; align the absent defaults in the content parser (content, no claim).
