# PR #0000: Replace and promotion carry weapon timers to equivalent weapons, as in the original

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `preserveStatus` gate | Fo3, FleetOps4, Fo4 | The new weapon's flag decided whether a replacement or rank-up carried a weapon's state | The old weapon's flag decides; the new weapon's flag is not read (hooks, static) | Matches the Fleet Operations hooks |
| `preserveStatus` matching | Fo3, FleetOps4, Fo4 | Same weapon ODF only, each old hardpoint used once | Same weapon class, `buttonSlot` and ordnance (or both none); ranged object affectors by `affectorType`; one old weapon reaches every equivalent, the last old one wins (hooks and executable, static) | Matches the hooks' equivalence test and loop |
| Cannon delay cycle on replacement | Fo3, FleetOps4, Fo4 | The cannon's place in its delay cycle and its target list were carried | Only the shot timer (and the delay it counts) is carried; the new cannon starts its cycle at the first delay (hooks, static) | The hooks copy no cycle index or target list |
| Replacement weapon state | Fo3, FleetOps4, Fo4 | Not carried: the new ship's replacement weapon started ready with no children | Shot timer and live children carried, up to the smaller `concurrentChilds` (hooks, static) | Matches the hooks' replacement weapon copy |
| `Entity:replace` weapon state | Fo3, FleetOps4, Fo4 | Not carried | Carried by the same rule as a rank-up (hooks, static) | The hook runs the same copy for scripted replacement |
