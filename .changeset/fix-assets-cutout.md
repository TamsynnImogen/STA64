---
"sta64": minor
---

Holes and grids in models show again: a part whose texture material is `default` is cut out at half alpha when its texture's file has an alpha channel (a 32-bit TGA, a 16-bit TGA with alpha bits, an uncompressed DDS with an alpha mask or a PNG with alpha), as in the original games. `wormhole` parts are lit and blended by their alpha in every look and so are dimmer than before, `translucent` parts are half see-through (less where their texture's alpha is lower), and texture material names the original engine does not know are drawn solid. Modders: if the alpha channel of a hull texture holds other data, name the texture material `opaque` or save the texture without alpha.
