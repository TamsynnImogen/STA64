# PR #2916: Require combat permission for player-ordered attack patterns

Evidence grade: read from the executable, static (#2571). The content regression reproduced the missing-key case.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Missing inherited `combat` | Armada II, Fleet Operations 3.x, Fleet Operations 4 and Roots | An armed craft could accept a pattern order despite lacking combat permission. | Pattern orders require the effective flag to be enabled. | The original command capability uses the same bit as attack-order admission. |
