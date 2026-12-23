# Fleet Operations profiles: torpedo flight and projectile shield contact

## Follow-ups

- [ ] The `myotron` and `missile` ordnance classes run the same stock missile routine (flight and shield contact) in every Armada II game, but are not in `TORPEDO_CLASSES`; first check whether STA64 fires them as flown shots at all (`myotron` is an Armada II special effect there), then add them in a small package of their own.
- [?] #1772 Roots: a torpedo against a craft with `shieldScale` above 1 detonates off the hull, on the larger shield (headless frame check, install content).
- [?] FO 3.x, FO 4 and Roots: a `unitorpedo` shot follows the stock flight (its life, the climb at launch) and detonates on the shield ellipsoid in the original as in STA64 (bench, install content).
- [ ] The Roots `shieldScale` rule (positive and finite, else absent) is written twice: `UnitDef::shield_contact_scale` for the simulation and `render::fx::stock_shield_hits::shield_collision_scale` for the drawing; let the drawing call the content method the next time a PR touches that render file.
