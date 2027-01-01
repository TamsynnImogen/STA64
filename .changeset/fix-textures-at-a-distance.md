---
"sta64": patch
---

Fleet Operations and Roots: ships and stations whose `.dds` texture holds only its full size no longer flicker far away; the smaller sizes are made when the game loads. Smaller sizes stored in an uncompressed `.dds` are used instead of being made anew. A texture too large for the graphics card is shown smaller instead of stopping the game.
