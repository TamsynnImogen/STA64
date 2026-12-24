# Shield hits: brightness, start of the animation, hull-only torpedoes (PR #2622)

## Needs your check

- [?] Roots, Stock look, shields up: shield hits are clearly brighter than before, each ripple starts small at the hit, and a torpedo whose damage goes only to the hull flashes the shield too. Compare with the original side by side (#1621).
- [?] #1772 bench scene, Fleet Operations hooks: one ship fires a `unitorpedo` with `damageMode` 1 (once with damage, once with none) and then a `unipulse` with the same keys at a target with full shields. Does each draw a shield hit, and does the hull also spark? Also a pair fired together, one torpedo with damage and one invisible without: does the shield flash twice, as STA64 draws it?
- [?] #1772 bench scene, Armada I and Roots: a shield hit over black, to measure the doubling there (measured in Armada II only). Armada I keeps the dimmer linear product until then.

## Follow-ups

- [ ] Hits the shield absorbs nothing of, other than hull-only torpedoes: the hooks' pulse and other ordnance classes, and targets that are invincible, phased, in stasis or shield-held, draw no shield hit in STA64; the original's rule per class is not established.
- [ ] Additive layers over each other (two shield hits on one spot, the front and back of one seen from the side) and over a bright background are blended in linear light; the original adds the stored colour numbers, clamped at full (measured), so overlaps are dimmer in STA64. Exact for one layer over black only (with the additive item of #1078).
- [ ] Fleet Operations hooks: the shields-down model's and the special bubbles' texture animation also starts when the effect is made (read from the hooks, static); STA64 runs them on the game clock, as all drawings share one material.
- [ ] A shield hit model that is missing: what the original draws is not established (STA64: the default hit). A part whose texture is missing is drawn in its vertex colour by Armada II (measured); STA64 leaves it out.
