# Fleet Operations profiles: torpedo flight and projectile shield contact

## Follow-ups

- [x] The `myotron` and `missile` ordnance classes run the same stock missile routine (flight and shield contact) in every Armada II game, but are not in `TORPEDO_CLASSES`; first check whether STA64 fires them as flown shots at all (`myotron` is an Armada II special effect there), then add them in a small package of their own. (done: `missile` flies the torpedo flight in the Armada II family; `myotron` is fired as a special shot and moves to `docs/todo/odf-myotron-missile.md`)
- [?] FO 3.x, FO 4 and Roots: a `unitorpedo` shot follows the stock flight (its life, the climb at launch) and detonates on the shield ellipsoid in the original as in STA64 (bench, install content).
