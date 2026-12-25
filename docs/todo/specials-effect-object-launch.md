# Weapons launch ordnance with an effect of its own (specials/effect-object-launch)

## Needs your check

- [?] Roots: the wave that pauses, chants or recharges around a ship, and a dismantler whose invisible object makes another at a wreck or moon, now work.

## Follow-ups

- [ ] `[FO3 FO4 Roots]` Whether a `cannonimp` asks its hit roll for such ordnance is not read; STA64 does not ask it. An area launcher asks none (read from the executable, static).
- [ ] `[A2 FO3 FO4 Roots]` A pause shot at a point (an area cannon with nobody in reach) holds from that point at once; the way of the original's shot to its point was not read.
- [ ] `[A2 FO3 FO4 Roots]` The ammunition stores of a craft a temporal weapon holds refill on (`Ammunition::reload`). Whether the plugin that adds the stores does so was not read.
- [ ] `[A2 FO3 FO4 Roots]` The half second a hologram runs on after it is switched off runs on for a craft a temporal weapon holds (`Projection::lapses`), and so does the time of an open gate. Whether they are part of the held craft's own update was not read.
