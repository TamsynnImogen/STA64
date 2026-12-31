# Space, planets, fog and moons follow the originals (fix/space-and-fog)

## Needs your check

- [?] A dilithium moon mined to about half and to nothing (Armada II family): it shrinks to three quarters and to half its size, and its glow shell darkens with it (read from the executable, static; neither is measured).

## Follow-ups

- [ ] [A1] Not read: whether a mined moon shrinks and its glow shell darkens (STA64 keeps both whole).
- [ ] [A1] Map grid: that game's key only shows or hides the grid, where STA64 steps through a third mode with height bars; the line colour, and whether it reads the two grid entries of `RTS_CFG.h`, are not established (interim: as stock Armada II).
- [ ] [A1] Starfield: a detail-row size or distance entry the file lacks still comes from STA64's own stand-ins; that game's answer for a missing entry is not read.
- [ ] A mined moon is only drawn smaller: its click radius, its collision radius and the place miners dock at stay those of the whole moon, so a moon mined to nothing has a gap round it. Whether the originals shrink these with the drawn size is not read. The shell of a moon out of sight keeps its share's darkness and does not take the still copy's dimming on top.
- [ ] Map grid: a script's or the player's change of the grid is not kept in a save; whether the originals keep it is not established.
