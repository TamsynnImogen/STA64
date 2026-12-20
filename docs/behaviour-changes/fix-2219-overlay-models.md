# PR #2261: Render: reveal Fleet Operations overlay models when construction completes

Evidence grade: Not measured on the original. Existing profile rules and a synthetic construction regression.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `overlaySod` on buildings | Fo3, FleetOps4, Fo4 | missing after construction | hidden during construction and visible on completion | the model pass runs once |
