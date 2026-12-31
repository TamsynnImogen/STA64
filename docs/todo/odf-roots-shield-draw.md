# Roots: shieldScale on every shield draw

## Follow-ups

- [x] `shieldScale` (Roots), simulation: a shot meets the shield on the ellipsoid with its radii times the key, and Fleet Operations projectiles meet the stock ellipsoid at all (`shield_hit_shape`, `unitorpedo` in the torpedo flight): done in the projectile shield contact package (branch `odf/fo-shield-contact`); the `myotron` and `missile` classes moved to docs/todo/odf-fo-shield-contact.md.
- [ ] FO 3.x: the hook doubles the caps; whether its own patch of the shield draw doubles the shields-down bands and special bubbles too is not measured, so they stay undoubled there. Roots and FO 4 now draw all three on one shell.
