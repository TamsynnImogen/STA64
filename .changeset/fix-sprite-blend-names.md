---
"sta64": patch
---

Running lights, engine glows, sparks and other sprites and particles named `additive` in the sprite tables now show their full colour, as in the originals, whatever the alpha channel of their picture holds, so many of them are brighter. Particles with an alpha blend are blended instead of cut out, and `translucent` sprites are drawn at a fixed half.
