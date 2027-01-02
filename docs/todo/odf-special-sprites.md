# Special-weapon ordnance sprites (PR #2412)

## Needs your check

- [?] Special ribbons (#2946): in stock Armada II and Roots, fire the ultritium beam, the energy-shield converter, shield inversion, the psionic disruption, the clairvoyant link, shield remodulation and the accelerator cannon at a ship and compare with STA64's Stock look: the ribbon's width, how long it stands, where it ends, and the converter's and inversion's colour as the shields drop.

## Follow-ups

- [x] Psionic disruption light (#2334): the ordnance's `lightColor` light stays at the firing hardpoint while the special runs, after its ribbon is gone; STA64 drops it with the ribbon. (done in special-lights)
- [x] Clairvoyant link (#2334): the engine keeps a shield-style effect of its own on the target for the whole link; not drawn. (drawn since the special-weapon bubbles: `render/fx/stock_bubbles.rs`)
