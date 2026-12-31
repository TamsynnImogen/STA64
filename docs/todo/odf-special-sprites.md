# Special-weapon ordnance sprites (PR #2412)

## Needs your check

- [?] Special ribbons (#2946): in stock Armada II and Roots, fire the ultritium beam, the energy-shield converter, shield inversion, the psionic disruption, the clairvoyant link, shield remodulation and the accelerator cannon at a ship and compare with STA64's Stock look: the ribbon's width, how long it stands, where it ends, and the converter's and inversion's colour as the shields drop.

## Follow-ups

- [ ] Psionic disruption light (#2334): the ordnance's `lightColor` light stays at the firing hardpoint while the special runs, after its ribbon is gone; STA64 drops it with the ribbon.
- [ ] Energy-shield converter and shield inversion (#2334): the engine keeps a shield hit at the beam's ends updated every tick (the converter at the target, inversion at both ends); STA64 draws only the caps the special's hits raise. Roots differs twice there: its shield collision for these ends goes through its `shieldScale` detour, and inversion's shield hit uses a shield-hit type of its own (review of #2412).
- [ ] Energy-shield converter (#2334), Armada II family: the beam ends on the shield ellipsoid while the target's shields are below their maximum, at zero too; at full shields it runs to the hardpoint. Roots also leaves the ellipsoid out for an ordnance with `ignoreShield` (read from the executable, static). STA64 ends it on the shields whenever they are up.
- [ ] Clairvoyant link (#2334): the engine keeps a shield-style effect of its own on the target for the whole link; not drawn.
