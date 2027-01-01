---
"sta64": patch
---

Fleet Operations and Roots: a `.dds` texture that holds only its full size gets its smaller sizes when the game loads, so its fine detail no longer flickers far away; in Roots that is seen on planets' atmospheres and some effects. Smaller sizes stored in an uncompressed `.dds` are used instead of being made anew. A texture too large for the graphics card is shown smaller instead of stopping the game.
