# Roots: shieldScale on every shield draw

## Follow-ups

- [x] `shieldScale` (Roots), simulation: a shot meets the shield on the ellipsoid with its radii times the key, and Fleet Operations projectiles meet the stock ellipsoid at all (`shield_hit_shape`, `unitorpedo` in the torpedo flight): done in the projectile shield contact package (branch `odf/fo-shield-contact`); the `myotron` and `missile` classes moved to docs/todo/odf-fo-shield-contact.md.
- [ ] FO 3.x: the hook doubles the drawn size of every shield effect, the shields-down bands and the special bubbles too, not only the caps (read from the hook, static). STA64 doubles only the caps there; Roots and FO 4 draw all three on one shell.
