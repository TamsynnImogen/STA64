# attackPower targets scanned in 3D and held out of reach (PR #2448)

## Needs your check

- [?] Idle craft holding fire, every Armada II profile: STA64 keeps an idle craft where it is while its best-scoring target sits in its scan radius but out of weapon reach. Bench check: does the original's idle craft turn toward or close on that target (its idle manoeuvring within the hold leash), or stay put? Bench checklist #1772.
- [?] Roots, attack order with the ordered target out of reach: STA64 fires at the best-scoring other enemy in the scan radius, the ordered target left out. If the engine's pick there can be the ordered target itself, a better-scoring ordered target out of reach would hold that fire instead. Static read of the Roots fire path, or a bench check.
