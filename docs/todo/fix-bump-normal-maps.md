# Relief on hulls: DDS bump textures are normal maps, lit from the right side (#2629)

Related: #2217.

## Needs your check

- [?] A mod hull with a `_Bump` DDS in Stock: panel lines and lettering have a bright edge on the side facing the light, as in the original, and the edges follow when the ship turns.
- [?] The Refit look on a SOD hull with relief: raised details look raised.
- [?] An M3D hull with a normal map (Refit look): the relief changed sides. Left and right are certain; up and down assume green towards +v (Direct3D), which no file or game at hand confirms. If raised details are lit from below, green runs up the picture in these files.

## Follow-ups

- [ ] A bump-mapped group whose lighting material is model 0 is still drawn unlit in Stock, so it shows no relief; the original's bump path lights it (read from the executable, static). Goes with the relief on every hull that has a bump map.
- [ ] Stock draws relief only when a mod declares a bump suffix; the original draws it for every SOD bump slot.
- [ ] The Fleet Operations and Roots hooks sharpen the diffuse texture of bump-mapped hulls with a level-of-detail bias (read from the executable, static); STA64 sets none.
- [ ] DDS normal maps in BC5 (ATI2) are not decoded, and DXT5nm (red kept in alpha) is read channel by channel without unswizzling; both are common exports of normal map tools.
- [ ] The level files of a normal map (a DDS's own levels, a TGA's numbered files) are dropped and generated from the largest level; the original uses them.
- [ ] The relief on hulls is still weaker than in a picture of the original (Roots, one mod hull; by eye and by a fit of the texture, light and map unknown). Cause not established; candidates: the specular plugin's highlight through the normal map, the sharpening of the diffuse texture, a different light. Compare the same hull, map and heading with each of them on and off.
- [ ] The GPU test `graphics_options_render_without_a_window` (skipped in CI) expects six switches on the graphics options page, but the page has seven: update the count, and name the switches instead of counting them.
