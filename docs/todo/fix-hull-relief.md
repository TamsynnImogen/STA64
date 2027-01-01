# Bump-mapped hulls show their relief, hull textures are sharper in Fleet Operations and Roots (PR #2959)

## Needs your check

- [?] A match in Armada II, Fleet Operations or Roots: bump-mapped ships and stations show their panels in relief, are black away from every light, and show no team colour on the solid bump-mapped parts, in Fleet Operations and Roots also with Team Colors on. Compare with the original with its bump option on.
- [?] Fleet Operations and Roots: hull textures are crisper than before, also from far away. Look for shimmer on moving ships.
- [?] Model viewer and main menu scene: the sides of a ship away from the lights are dark grey, not black. The amount of that even light is a choice of STA64; tell us if it should be more or less.

## Follow-ups

- [ ] While a bump-mapped ship cloaks or decloaks, or is stretched by its warp jump, the original draws it like an ordinary hull, with ambient light and team colour (read from the executables, static). STA64 keeps the relief light.
- [ ] The light of a nebula or a shot falls on a bump-mapped mesh from one direction and at one strength, worked out from the mesh's centre (read from the executables, static). STA64 works both out for every pixel, as on other hulls. Keep it with a row in DIFFERENCES.md, or follow the original.
- [ ] The original games have an option that turns bump maps off (ambient light, team colour, cut-out and the usual sharpness come back). STA64 has none outside the model viewer.
