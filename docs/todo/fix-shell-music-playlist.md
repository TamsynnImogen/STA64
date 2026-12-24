# Menu music: every race's tracks after the shell track (#2627)

## Needs your check

- [?] Roots and a Fleet Operations 4 mod: stay in the menu for several tracks, play a match and come back, then launch a mod from the menu. The shell track comes first each time, then other races' music in a new order.
- [?] Fleet Operations 3.x, Armada II and Armada I: one menu track, looped, not a race's music.

## Follow-ups

- [ ] Measure the menu playlist in the original (order, wrap, both files of a race after a match, a race naming a file that exists only with another extension) and correct the rule where it differs. Until then those points are inferred.
- [ ] The originals fade the menu music out when a match loads; STA64 cuts it. Measure the length first.
- [ ] Armada I plays its menu sound outside its music player, so its music volume probably does not reach it (inferred). STA64 plays it at the music volume.
- [ ] Each music track is decoded in one go on the main thread when it starts, which can drop frames in the menu and in a match. Decode it in the background.
