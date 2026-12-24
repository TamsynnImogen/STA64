---
"sta64": patch
---

Bump maps on hulls look as in the original: a `_Bump` DDS is now read as a finished normal map (a TGA is still a height map), and raised details are lit from the side the light is on. Greyscale DDS pictures are no longer black. In the Stock look a bump-mapped hull no longer takes ambient light.
