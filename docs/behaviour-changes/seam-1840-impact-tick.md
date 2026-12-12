# PR #1855: Choose Fleet Operations impact art using the hit tick

Evidence grade: static hook rule (#1802) and synthetic delayed-frame regression (#1840). Intra-tick timing remains interim.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `explosionHit`, `explosionShieldHit` | Fleet Operations | A later tick in one frame could change an earlier impact. | Sample the struck facing at each tick boundary and match it by client message ID. | A later shield collapse or recharge cannot retroactively change that hit. |
