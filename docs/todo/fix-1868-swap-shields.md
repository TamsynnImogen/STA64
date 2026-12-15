# Weapon swaps and promotions keep the shield fraction of the upgraded maximum (#1868)

## Needs your check

- [?] Roots bench: a damaged unit of an owner holding a shield-capacity upgrade keeps its shield fraction across a loadout swap (and a rank promotion).

## Follow-ups

- [ ] The new unit's maximum includes the team's upgrades in the original only by inference; the bench line above settles it.
- [x] Other upgrade stats a swap could lose (engines are re-applied from the memo and are not carried as current values): none found; hull has no capacity upgrade. (accepted: No other upgrade stats found lost on swap)
- [ ] Subsystem damage on a weapon swap or rank promotion (Fo3, FleetOps4, Fo4): carry each subsystem over as the same fraction of the new unit's maximum (current over maximum), as the hook does for hull and shields; today a swap repairs every subsystem. Sta2Classic and Sta1Classic have no swap in the originals (STA64 extension, same order). (build-ready: FO 3.x, FO 4, Roots: subsystems copied as current/max of the new unit (hook, static). A2, A1: no swap (executable, static))
- [x] The carry-over in `scaled` (replacement.rs) truncates twice (fixed-point division, then product), so a swap of a damaged unit loses at most about 2 × max × 2^-32 shield points: about 5e-6 for a maximum near 10^4, under 1e-3 over 200 swaps. Negligible against regeneration; round to nearest (or keep the value when both maxima are equal) if it ever matters. Predates this PR. (accepted: Negligible rounding loss in shield carry-over)
- [ ] Weapon swaps in Sta2Classic and Sta1Classic: neither stock Armada II nor Armada I has a weapon swap or rank promotion (no replacement class or key in either executable), so there is no original order to follow. Keep STA64's swap there as a documented extension that uses the Fleet Operations hook's order (upgraded maximum first, then the fraction). (build-ready: A2, A1: no swap or promotion exists (executable, static). FO 3.x, FO 4, Roots: hook order as STA64 implements (hook, static))
