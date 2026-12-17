# PR #2179: Roots keys: special-weapon buttons placed as in the original

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `buttonSlot` zero or negative | Sta2Classic, Fo3, FleetOps4, Fo4 | special weapons other than replace weapons with slot 0 or a negative slot other than -1 had a palette button | no special-weapon button for a slot of zero or below | the engine lists only weapons with a slot above zero |
| `buttonSlot` absent | Sta2Classic, Fo3, FleetOps4, Fo4 | button sorted after every numbered special | slot 1 (base weapon template), placed like an explicit 1 | the reader inherits the parent class value, 1 at the root |
| special button order and count | Sta2Classic, Fo3, FleetOps4, Fo4 | every special shown, ordered by raw `buttonSlot` | seven-place list: the named place if free, else the highest free place, else no button; shown in place order | the engine's special-weapon list holds seven entries with that fallback |
| engagement range | Fo4 | every unit-attacking weapon counted | a weapon after the first whose `buttonSlot` holds the fixed range-skip value is left out | Roots skips it when picking the range weapon |
