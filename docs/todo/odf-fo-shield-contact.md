# Fleet Operations profiles: torpedo flight and projectile shield contact

## Follow-ups

- [x] The `myotron` and `missile` ordnance classes run the same stock missile routine (flight and shield contact) in every Armada II game, but are not in `TORPEDO_CLASSES`; first check whether STA64 fires them as flown shots at all (`myotron` is an Armada II special effect there), then add them in a small package of their own. (done: `missile` flies the torpedo flight in the Armada II family; `myotron` is fired as a special shot and moves to `docs/todo/odf-myotron-missile.md`)
- [?] FO 3.x, FO 4 and Roots: a `unitorpedo` shot follows the stock flight (its life, the climb at launch) and detonates on the shield ellipsoid in the original as in STA64 (bench, install content).
- [ ] The Roots `shieldScale` rule (positive and finite, else absent) is written twice: `UnitDef::shield_contact_scale` for the simulation and `render::fx::stock_shield_hits::shield_collision_scale` for the drawing; let the drawing call the content method the next time a PR touches that render file.
- [ ] Roots `shieldScale`: a positive value below the fixed-point resolution becomes a zero scale in `UnitDef::shield_contact_scale`, so the contact ellipsoid has zero radii and shots never meet it, while the drawing (`shield_collision_scale`, f32) draws a tiny shield; clamp or treat as absent in both when the two rules are merged.
