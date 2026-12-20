# PR #2339: Combat: route damage and recharge across authored shield sectors

Evidence grade: read the A2FODirectionalShields mode and recharge rules, tested with self-authored ODFs and simulated hits. No matched original-engine run.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| directionalShields 2–5 | A2 family and Native | no authored sector routing | tri-forward, tri-rear, fore/aft and port/starboard layouts with automatic shares on active faces | match the unit's resolved policy |
| hit source and shieldRate | authored modes 1–5 | projectile position, rate applied independently per damaged pool | use live attacker for ordinary hits, split one recharge budget between damaged unheld faces | keep overflow local and avoid multiplying the recharge rate |
