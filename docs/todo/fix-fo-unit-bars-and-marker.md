# Unit bars, marker and group number in the Fleet Operations games (#2782)

## Needs your check

- [?] Fleet Operations 3.x: hover a unit, then select it. STA64 shows the race's bracket on the hovered unit only and nothing but the bars on a selected one, as Fleet Operations 4 and Roots do (inferred: the game's data holds the same marker models; not measured). The bars there are read from the executable (static), not measured either.
- [?] Fleet Operations 3.x, 4 and Roots: select a ship and a station that are in control groups: each shows its group number at the top right, and hovering alone shows none (read from the executable, static; not measured).
- [?] Fleet Operations 3.x, 4 and Roots: hover a moon and an asteroid field, and in 3.x a background planet. STA64 shows the bracket there and no bars. That they have no bars is read from the executable (static); whether the bracket shows is not measured.

## Follow-ups

- [ ] Fleet Operations 4 and Roots: planets show no bars and no marker (measured in Roots with a planet class of our own). The code has one case in which a planet does show a shield bar (read from the executable, static); which planets meet it is not established. STA64 draws none.
- [ ] Fleet Operations 3.x, 4 and Roots: the group number's place, colour and backing are Armada II's (the three games call the same routine; static). Not compared in a frame.
