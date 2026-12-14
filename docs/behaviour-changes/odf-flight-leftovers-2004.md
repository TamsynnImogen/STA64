# PR #2009: Mine array and asteroid-orbit keys follow each game (sweep M2 leftovers)

Evidence grade for every row: read from the executable, static (stock Armada II; the Fleet
Operations engines and Roots carry the same routines; Armada I's asteroid routine is the same by
its warning text).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `orbitingSpeed` | all | moved nothing | the strength of the spring forces between an asteroid field's rocks and twice their starting speed | the field's force routine |
| asteroid rock layout | all | rocks spread on a disc of the field radius, at most 15 % of it above or below | the engine's layout: a box flattened by half in height, centred on the field, inside the field radius less the largest rock | the field's set-up routine |
| `rotationSpeed` on an asteroid field | all | each rock turned about one random axis at the value in rad/s; no key: no turn | each rock turns about its own three axes at 0.4 to 0.9, 0.2 to 0.7 and 0.7 to 1.2 times the value; no key: 0.2 | the field's set-up and step routines |
| `repelIfWithin` | all | not read | times `fieldRadius`: the spacing at which two rocks neither push nor pull | the field's force routine |
| `minearray` craft | A2, FO | stood still | chases the first enemy craft or station within `detectRange` of its edge, blows up on it with its `selfDestruct` explosion over `destructRadius`, and otherwise flies home | the mine array's process and motion routines |
| save during a latinum freighter's blast | A2, FO | the save did not load (its blast has no weapon) | loads | snapshot check |
