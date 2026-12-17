# PR #2164: Mine orders: the follow-up attack counts specials as weapons, as in the original

Evidence grade: read from the executable, static (stock Armada II family).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| follow-up attack without a target after a special (`switchToAttack` on) | A2 family (A2, FO) only; Armada I and Native unchanged | taken only by a craft with the COMBAT class bit and a regular weapon | taken by any craft with the COMBAT class bit that has a weapon list, specials included | the engine's new-command check has no regular-weapon test |
