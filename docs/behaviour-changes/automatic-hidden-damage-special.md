# PR #2911: automatic casting of hidden damage specials

Evidence grade: Fleet Operations button placement read from the hooks, static. Automatic selection covered by a synthetic simulation test.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `buttonSlot` on a plain-damage special | FO 3.x, FO4 Evolution, Roots | A ship could cast the special automatically from a zero or negative slot | The computer skips the placeholder when assessing targets | A nonpositive slot gives the special no button place |
