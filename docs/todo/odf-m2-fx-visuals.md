# Effect keys from sweep slice M2 follow each game

Build sparks (`weldingRadius`, `weldingSpeed`, `weldingSpriteName`), the Fleet Operations shields-down model (`shieldDown`) and the Roots shield draw scale (`shieldScale`). The other effect keys of the slice are listed on #1989.

## Follow-ups

- [?] Build sparks: which edges of a newly revealed face the original takes is not traced; STA64 sparks every frontier edge of each revealed chunk at once (bench question on #1772).
- [?] `shieldScale` (Roots): applied to the shields-down model as to the shield hit, and to every craft (the object flag the draw tests is not decoded) (bench question on #1772).
- [x] Build sparks: the per-spark animation speed (`weldingAnimSpeed`) is not applied; the shared sprite flipbook runs at the table's rate (#1989).
- [x] `shieldScale` (Roots): the ordnance hit volume (sim), the selection ring and the placement buffer that shares its slot are not applied (#1989). (moved: the static reading and the follow-ups are in docs/todo/odf-roots-loss-shield.md, #2205; STA64 models no vertical placement buffer in any profile)
- [ ] Effect keys of slice M2 not drawn yet: `lightColor`, rumble explosion, wave explosions, omega ring, black hole and flux wave scale, commando fall, `ShieldAdd` / `ShieldSub` / `shieldGeometryName`, `segment*`, `buildAnimation`, `animateBees`, `repelIfWithin` (#1989).
