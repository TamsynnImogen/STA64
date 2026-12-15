# Special-weapon waves and the omega ring (#1989 part 2)

## Needs your check

- [?] Special-weapon waves (#1989): in stock Armada II and a Fleet Operations profile, fire an area-effect cannon with `waveEffect`, switch on a ranged object affector, land a nebula flux and fire a repulsion wave: each should show its shockwave ring at the ship (or where the flux lands) growing to its radius. Bench (#1772): the ring sizes and the affector's pulse beat against the original.
- [?] Repulsion wave arc (#1989): Bench (#1772): the arc's rays should spread evenly over `waveArc` about the fire direction, with a band joining the last ray back to the first, as the shockwave mesh joins its rays.
- [?] Omega ring (#1989): Bench (#1772): an omega-class station's destruction in stock Armada II: four small rings with bands up and down, dimming to a third when the fade starts.

## Follow-ups

- [ ] `explosionRadius`: the original's repulsion wave pushes craft as its arc passes them, out to `explosionRadius` times the arc's `radiusFactor`, inside the arc (read from the executable, static); STA64's sim pushes every craft in the cone within the weapon's range at once. Needs a sim change and a replay format bump.
- [ ] Area-effect cannon wave in Armada I: the radius Armada I builds the wave with is not traced; STA64 uses the weapon's range.
- [ ] Repulsion arc: the step of the arc's ray table is not decoded; STA64 spreads the rays evenly over `waveArc`.
- [x] Nebula flux wave: built only when the shooter is drawn; the point where it lands may be in sight when the shooter is not. (accepted: nebula flux wave built only when shooter drawn; edge case)
- [x] `initialScale`, `visualFactor` (black hole creator, flux wave): the reach starts at `Radius` times `initialScale` and the `shotGeometry` model is drawn at `visualFactor` times the scale, from a scale of 0.01 on (not about 1.5 as first noted; read from the executable, static) (#1989 part 3).
- [x] `centerEffectOnTarget` (black hole creator, the Armada II family): opens on the target with the key set, unless the target is a planet (the check is the planet test, read from the executable, static); Armada I always opens at the shooter (#1989 part 3).
- [x] `spinRate` (flux wave, the Armada II family): not a model spin. Each enemy craft the wave catches gets a random spin of up to `spinRate` on each axis (read from the executable, static). STA64 draws no pitch or roll from the view; needs a sim field. (dup of odf-fx-leftovers-1989-blackhole.md:11)
- [x] `rumbleArea`, `rumbleDuration`, `rumbleStrength`, `createObject`, `rootNode` (Fleet Operations rumble explosion): not done. The camera shake scrolls the camera each frame by a random amount up to `rumbleStrength`, scaled by the frame time, the distance share inside `rumbleArea` and 1 − (t / `rumbleDuration`)² (the non-synced random stream); `createObject` builds an object at the explosion (sim state); `rootNode` places it at the target's root instead of the hit node. (dup of odf-fx-leftovers-1989-blackhole.md:17)
