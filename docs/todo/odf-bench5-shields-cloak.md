# Bench batch 5: shields, cloak, nebula, point defence and collisionRadius (#1772, #883, #1739, #1775, #1765)

## Follow-ups

- [ ] Armada I cloak and health pool (#1739): STA64 holds the pool at zero from the engage to the end of the decloak; the bench measured the full cloak and its end only (immediate cloak). Measure the engage and the decloak halves.
- [ ] Shields under the stock cloak in the Armada II family (#1739): stock Armada II drops them from the engage and returns them in one step a short fixed wait plus `shieldDelay` after the decloak (measured); Fleet Operations and Roots run the same routine (derived), Roots only with a nonzero `unsafeCloakDistance`. STA64 keeps stock-device shields up in every Armada II family profile.
- [ ] Roots point defence under a cloak (#1739): STA64 lets it fire only while fully cloaked; the engage and decloak halves, and a script's weapons switch-off during such a cloak, are not measured.
- [ ] Armada I selection radius (#1765): where Armada I takes it from is not traced (`collisionRadius` is out either way).
