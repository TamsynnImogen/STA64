# Relief on hulls: DDS bump textures are normal maps, lit from the right side

Related: #2217.

## Needs your check

- [?] A mod hull with a `_Bump` DDS in Stock: panel lines and lettering have a bright edge on the side facing the light, as in the original, and the edges follow when the ship turns.
- [?] A bump-mapped M3D hull and the Refit look: the relief changed sides there too; raised details look raised.

## Follow-ups

- [ ] A bump-mapped group whose lighting material is model 0 is still drawn unlit in Stock, so it shows no relief; the original's bump path lights it (read from the executable, static). Goes with the general hull light sum.
- [ ] Stock draws relief only when a mod declares a bump suffix; the original draws it for every SOD bump slot.
- [ ] The Fleet Operations and Roots hooks sharpen the diffuse texture of bump-mapped hulls with a level-of-detail bias (read from the executable, static); STA64 sets none.
- [ ] The level files of a normal map (a DDS's own levels, a TGA's numbered files) are dropped and generated from the largest level; the original uses them.
