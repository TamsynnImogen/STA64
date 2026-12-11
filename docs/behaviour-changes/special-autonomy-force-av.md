# PR #1722: special-weapon autonomy default and forced fire effects follow FO's rule

Evidence grade: read from the executable, static (Armada I, stock Armada II,
the 3.x hook; the Evolution and Roots hooks read the key).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `initialShotDelayModifier` | Sta1Classic, Sta2Classic, Fo3 | scaled the first shot's delay | ignored; the first shot uses the profile's normal rule | only the Evolution and Roots hooks read the key; stock and 3.x data do not use it, so only mod data is affected |
