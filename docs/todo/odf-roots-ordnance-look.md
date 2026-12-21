# Ordnance look, light and sound keys per game (PR #2345)

## Needs your check

- [?] Model beams (#1772): in stock Armada II and Roots, fire a tractor beam, a holding beam and a hologram generator at a ship and compare with STA64's Stock look: the model's length and width, that it shows at full length at once, and the hologram generator's beam ending after its ordnance's `lifeSpan`.
- [?] Model beam life (#1772): a tractor or holding beam is drawn for the weapon's `duration` or until its toggle ends (a model beam ends at once when its target is gone); in stock Armada II and Roots, keep one on for longer than its ordnance's `lifeSpan` and toggle it off, and check the drawn beam lasts exactly as long as the original's.
- [?] Repulsion field shot (#1772): in stock Armada II with the highest graphics detail, the shot flies as a streak of its sprite and lights hulls near its head; compare length and width with STA64.

## Follow-ups

- [ ] Model beams (#2333): a `lengthScale` or `radiusScale` of zero or below takes the class default (INTERIM); the engine applies it unchecked (a negative length mirrors the model away from the target). Bench with a mod ODF (#1772), then follow it.
- [ ] Model beams (#2333): the tractor beam ends at the target's centre; the engine ends it on the target hardpoint its weapon picked.
- [x] Model beams (#2333): the Borg bore, the assimilation and resource extraction beams and the shield disruptor's beam are model beams in the engine too and keep the recipe drawing; stock Armada II and FO 3.x data use them. Done: the Armada II family draws them as model beams under the Stock look (odf/special-sprites).
- [ ] In-flight models (#2333): the micro drain shot (its model at unit scale from the firing point along a straight flight until `lifeSpan` or the hit) and the transwarp drive ordnance (its model at `initialDistance` ahead of the shooter, facing the destination, for `lifeSpan`; under the hooks the destination is the target object's place) are not drawn as their models.
- [x] Special-weapon sprites (#2334): the Stock look does not draw the sprite ribbons, streaks and billboards of the special-weapon ordnance classes (the ultritium beam, the energy-shield converter, shield inversion, the clairvoyant link, remodulation, the psychonic blast, the point-defence beam, the ion storm and nebula flux shots, the override shot); they keep the generic drawing. Done for the Armada II family (odf/special-sprites); leftovers in docs/todo/odf-special-sprites.md.
- [x] Transport glow (#2335): the Armada II family's bounding radius also counts the corners of the model's sprite nodes and the boxes of its cloud emitters, and the glow's centre is the object's place plus the unrotated sphere centre; STA64 counts mesh vertices only and centres on the drawn body. Done: `engine_model_sphere` counts mesh vertices, billboard and oriented sprite node corners, and cloud emitter boxes, and places the glow at the object's place plus the unrotated sphere centre (`odf/transport-sprite`).
