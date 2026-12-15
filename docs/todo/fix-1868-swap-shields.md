# Weapon swaps and promotions keep the shield fraction of the upgraded maximum (#1868)

## Needs your check

- [?] Roots bench: a damaged unit of an owner holding a shield-capacity upgrade keeps its shield fraction across a loadout swap (and a rank promotion).

## Follow-ups

- [ ] The new unit's maximum includes the team's upgrades in the original only by inference; the bench line above settles it.
- [x] Other upgrade stats a swap could lose (engines are re-applied from the memo and are not carried as current values): none found; hull has no capacity upgrade. (accepted: No other upgrade stats found lost on swap)
- [ ] Subsystem damage is not carried over on a weapon swap or rank promotion: the hook copies subsystems as current/max of the new unit too (read from the hook, static), so today a swap repairs every subsystem. Predates this PR.
- [x] The carry-over in `scaled` (replacement.rs) truncates twice (fixed-point division, then product), so a swap of a damaged unit loses at most about 2 × max × 2^-32 shield points: about 5e-6 for a maximum near 10^4, under 1e-3 over 200 swaps. Negligible against regeneration; round to nearest (or keep the value when both maxima are equal) if it ever matters. Predates this PR. (accepted: Negligible rounding loss in shield carry-over)
- [ ] Weapon swaps in Sta2Classic and Sta1Classic: the originals have no swap or promotion at all; document STA64's swap in these profiles as an extension that follows the Fleet Operations hook's order (upgraded maximum first, then the fraction), or treat a `replaceweapon` there as the original treats an unknown weapon class. (fix: Neither stock Armada II nor Armada I has a weapon swap or rank promotion: their executables know no replacement weapon class or replacement key, so there is no stock routine whose transfer order could apply. STA64 still runs a mod's `replaceweapon` in these profiles with the Fleet Operations hook's order; read from the executable, static)
