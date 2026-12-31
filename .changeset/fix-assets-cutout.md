---
"sta64": patch
---

Holes and grids in models show again: a part whose texture material is `default` is cut out where its texture has an alpha channel (a 32-bit TGA or an uncompressed DDS with alpha), as in the original games. `wormhole` parts are lit and blended by their alpha, `translucent` parts are half see-through, and texture material names the original engine does not know are drawn solid. Modders: if the alpha channel of a hull texture holds other data, name the texture material `opaque` or save the texture without alpha.
