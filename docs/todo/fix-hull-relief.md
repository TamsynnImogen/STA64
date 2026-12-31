# Bump-mapped hulls show their relief, hull textures are sharper in Fleet Operations and Roots (PR #2959)

## Needs your check

- [?] A match in Armada II, Fleet Operations or Roots: bump-mapped ships and stations show their panels in relief, are black away from every light, and show no team colour on the bump-mapped parts. Compare with the original with its bump option on.
- [?] Fleet Operations and Roots: hull textures are crisper than before, also from far away. Look for shimmer on moving ships.
- [?] The original sharpens textures only while a bump-mapped mesh is in view, and then all of them (planets and effects too). STA64 always sharpens, and hulls only, so that a hull does not change with what else is on screen. If that is to stay, it needs a row in DIFFERENCES.md.

## Follow-ups

- [ ] Additive and blended groups of a bump-mapped mesh are lit by the relief rule and keep their blend; what the original's bump routine does with them is not measured.
- [ ] A model 0 group with relief takes point lights (nebulae, shots) like a model 2 group; how the original's bump routine takes them, for any model, is not read.
- [ ] A last-seen copy of a bump-mapped hull keeps its relief and takes the ghost material's diffuse colour; whether the original draws copies through its bump routine is not read.
- [ ] The original games have an option that turns bump maps off (ambient light, team colour, cut-out and the usual sharpness come back). STA64 has none outside the model viewer.
