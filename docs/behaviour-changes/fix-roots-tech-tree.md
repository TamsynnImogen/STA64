# PR #0: What the tech tree does not offer has no button, and built objects start their instant replacements

Evidence grade: read from the executable (stock Armada II) and the Fleet Operations hooks, static. That an unlisted item has no button, and one waiting for a requirement a locked button, is also measured, in two missions of Roots.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| XML tech tree: a build item that is not listed, or has `buildPossible` off | all that load an XML tree | a greyed button that could never unlock | no button; the later items move up | the engine gives such a slot no button; only an item that can still unlock is greyed |
| `replacementInstantPlayer`, `replacementInstantAI`, `replacementInstantDerelict` | Fo3, FleetOps4, Fo4 | ran only on objects a map, the start or a script placed, or another replacement made; never on what a yard, a construction ship or a research station built, so research that hands on a shared upgrade never unlocked the next level | run on every finished object, a welded station's from the end of its weld | the engine makes an object's weapons with the object, whatever made it |
| `autoExpireTime`, `lifeTimer` | where these keys act | not started on a built object | started as on a placed one | same rule |
