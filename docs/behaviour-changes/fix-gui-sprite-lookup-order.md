# PR #1713: GUI sprite lookup order, global art first as in the original

Evidence grade: read from the executable, static (stock Armada II and both Fleet Operations hook builds;
Armada I not compared, its order is unchanged).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| GUI sprite lookup order | Sta2Classic, Fo3, FleetOps4, Fo4, Native | the race's `interfaceSprites` table first, the global GUI sprite file second | global file first, race table second, first definition wins | the original loads the global file first and returns the first definition of a name; visible: race-specific opener and icon art in Fleet Operations and Roots installs is replaced by the global art unless a mod sets the new key |
| `interfaceSpritesOverrideGlobal` (new race ODF key, STA64 extension) | all | n/a | `1` puts that race's table first again; default 0 | the original engines do not read it, so a mod that sets it still runs on them |
| GUI sprite lookup order | Sta1Classic | race table first | unchanged (not compared yet) | not measured |
