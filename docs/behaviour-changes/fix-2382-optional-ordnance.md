# PR #2384: Bench: allow optional ranged object affector ordnance

Evidence grade: read from data, original playback not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Strict scene check of `ordName` for `rangedobjectaffector` | Armada II, FO 3, FO 4, Roots | A missing optional shot prevented scene creation | Preserve the reference warning and allow the area affector | The class needs no ordnance file (guide p. 255). |
