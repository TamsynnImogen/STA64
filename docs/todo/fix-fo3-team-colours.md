# Fleet Operations 3: team colours off by default, with the Team Colors option (PR #2940)

## Needs your check

- [?] Fleet Operations 3, Options → Graphics → Team Colors: unticked by default, ships and stations show no team colour, the minimap and selection marks keep theirs; ticking the box colours the models at once.
- [?] Fleet Operations 3, the original with untouched settings: a skirmish frame showing hulls without team colours, to confirm what is read from the executable, static.

## Follow-ups

- [ ] Fleet Operations 3 looks for the `_ntc` texture as `.tga` only (read from the executable, static); STA64 takes a `.dds` there too. Decide whether to accept it (then a row in docs/DIFFERENCES.md) or to follow the original.
