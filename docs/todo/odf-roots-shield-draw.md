# Roots: shieldScale on every shield draw

## Follow-ups

- [x] `shieldScale` (Roots), simulation: a shot meets the shield on the ellipsoid with its radii times the key, and Fleet Operations projectiles meet the stock ellipsoid at all (`shield_hit_shape`, `unitorpedo` in the torpedo flight): done in the projectile shield contact package (branch `odf/fo-shield-contact`); the `myotron` and `missile` classes moved to docs/todo/odf-fo-shield-contact.md.
- [ ] FO 3.x: the hook doubles the caps; whether its own patch of the shield draw doubles the shields-down bands and special bubbles too is not measured, so they stay undoubled there. Roots and FO 4 now draw all three on one shell.
- [ ] The shields-down bands and special bubbles are fitted to `impacts::shield_axes` (interim, SIM-32), the caps to the same axes; whether the interim ellipsoid itself matches the original's is a separate question (SIM-32).
- [?] #1772 Roots: a cap, a shields-down drawing and a special bubble on a large craft with `shieldScale` are drawn larger than on the same hull without it (headless frame check, install content).
- [?] Special bubbles now take the drawn scale in every profile (same draw as the caps); confirm on a small craft drawn larger in the strategic view (headless frame, install content).
