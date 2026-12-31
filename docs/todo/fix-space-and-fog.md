# Space, planets, fog and moons follow the originals (fix/space-and-fog)

## Needs your check

- [?] A dilithium moon mined to about half and to nothing (Armada II family): it shrinks to three quarters and to half its size, and its glow shell darkens with it (read from the executable, static; neither is measured).
- [?] Suns, wrecks and background planets of the `background_obj` class are missing until their place was in sight and dim when it is out of sight again (Armada II family; read from the executable, static). The amount of dimming is a planet's, interim.

## Follow-ups

- [ ] [A1] Not read: whether a mined moon shrinks and its glow shell darkens (STA64 keeps both whole), and whether a `background_obj` is hidden until seen (STA64 always draws it).
- [ ] [A1] Map grid: that game's key only shows or hides the grid, where STA64 steps through a third mode with height bars; the line colour, and whether it reads the two grid entries of `RTS_CFG.h`, are not established (interim: as stock Armada II).
- [ ] [A1] Starfield: a detail-row size or distance entry the file lacks still comes from STA64's own stand-ins; that game's answer for a missing entry is not read.
- [ ] Map grid: a script's or the player's change of the grid is not kept in a save; whether the originals keep it is not established.
