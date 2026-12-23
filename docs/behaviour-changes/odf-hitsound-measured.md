# PR #2537: hitSound plays on every hit, beside the impact explosion's sound

Evidence grade: measured (bench, 2026-12-23) on stock Armada II and Roots; FO 3.x and FO4 Evolution inferred (INTERIM, not measured); Armada I unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `hitSound` on ordinary ordnance | stock Armada II, FO 3.x, FO4 Evolution, Roots | Played only for a fixed list of special ordnance classes; other classes played the impact explosion's sound or the generic hit sound (Fleet Operations phasers and photon torpedoes: their `hitSound` only when the impact explosion was silent) | Every ordnance's `hitSound` plays on its hit, any class, shields or hull; a beam's at its hit, when the beam ends | Measured: every class tested plays it, shields up and down |
| Impact explosion sound beside `hitSound` | FO 3.x, FO4 Evolution, Roots | One cue per hit: the class-list `hitSound` or the impact explosion's `explSound`, the other dropped | Both play at the same moment when both exist; neither falls back to or suppresses the other | Measured on Roots: two cues heard together on hull hits |
| Beam hit with no `hitSound` whose hull explosion has a sound | FO 3.x, FO4 Evolution, Roots (stock Armada II builds no impact explosion) | Generic hit sound at the hit for classes other than phaser (plus the explosion's sound when drawn) | No sound at the hit; the explosion's sound when its draw builds it, as phasers already did | Follows from dropping the class rule; not measured |
