# Special-weapon ordnance sprites (PR #2412)

## Needs your check

- [?] Special ribbons (#1772): in stock Armada II and Roots, fire the ultritium beam, the energy-shield converter, shield inversion, the psionic disruption, the clairvoyant link, shield remodulation and the accelerator cannon at a ship and compare with STA64's Stock look: the ribbon's width, how long it stands, where it ends, and the converter's and inversion's colour as the shields drop.
- [?] Special streaks and the override shot (#1772): in stock Armada II, fire the ion storm, the nebula flux and the computer override and compare the streak's length and width and the override sprite's size in flight.

## Follow-ups

- [ ] Psionic disruption light (#2334): the ordnance's `lightColor` light stays at the firing hardpoint while the special runs, after its ribbon is gone; STA64 drops it with the ribbon.
- [ ] Energy-shield converter and shield inversion (#2334): the engine keeps a shield hit at the beam's ends updated every tick (the converter at the target, inversion at both ends); STA64 draws only the caps the special's hits raise. Roots differs twice there: its shield collision for these ends goes through its `shieldScale` detour, and inversion's shield hit uses a shield-hit type of its own (review of #2412).
- [ ] Energy-shield converter end (#2334): stock Armada II, FO 3.x and FO 4 clip the converter's end on the target's shields under a condition of the target's own (not read further); Roots also skips the clip for an ordnance with `ignoreShield`. STA64 ends it as any beam: on the shields while they are up unless the ordnance ignores them (INTERIM).
- [ ] Clairvoyant link (#2334): the engine keeps a shield-style effect of its own on the target for the whole link; not drawn.
- [ ] Shield-fraction colour (#2334): for directional shields STA64 takes the pools' sum over their maximum; which fraction the engine reads under the Fleet Operations directional shields is not read (INTERIM).
- [ ] Toggled model beams (#2334): the class defaults of `radiusScale` and `lengthScale` for the Borg bore and the technology assimilation, resource extraction and shield disruptor beams were not read; the other model beams' stand in (INTERIM; every shipped ordnance sets `radiusScale`).
- [ ] Armada I (#2334): the drawing of these special-weapon classes in Armada I was not read; Armada I keeps the Remaster drawing for them.
