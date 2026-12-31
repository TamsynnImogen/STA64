# PR #0: The player is told when a ship cannot go on, and by the right name

Evidence grade: read from the executable, static (stranded players, Evolve over Research, the other word for
biomatter); STA64's own (the notice for a ship that cannot go on, the end of an ordered attack, caption sizes).

The notice and chat overlays are hidden during a match since #1200. The notices below are raised and logged, but a
player does not see them in a match until that changes.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A ship that cannot get to its goal | all | its order ended, or it stopped at the nearest point, without a word | a notice, once per order: "... cannot reach its goal"; several ships at once share one. A move that ends close to its goal says nothing, nor does an attack the ship began itself | the player should know why a ship stands still (STA64's own; the originals not measured) |
| An attack a player ordered on a target the ship cannot get at, or that flees as fast as the ship | Armada II family | went on for good | ends after a minute without headway, with the notice. A target out of sight is waited for, and a computer player's attack goes on as before | an attack without a target already ended so (STA64's own; not measured for an ordered target) |
| Formation follower held by steering | all | the blocked order was reported every tick | once per order | the slot moves every tick, which was taken for a new order |
| A player left with derelicts alone while others fight | Armada II family | no notice until the player was out for good | "eliminated" at once, and "back in the match" when a ship is crewed again | as the original (read from the executable, static) |
| "Player eliminated" in a mission | all | shown when a side of the mission lost everything | not shown | the mission's script tells the player what counts |
| A unit that is captured, lost or handed over by a script | all | no notice: the system was written for it but its registration was lost in a merge | "... captured", "... lost to another player" | as meant when it was added |
| Unit names in notices | all | the class's caption as written | the name a script or the map gave the ship, else the class's caption in the installed language | the same name as in the rest of the HUD |
| `research` and `evolve` in one class | all, STA64's own HUD | Research button | Evolve button | the original writes Evolve last (read from the executable, static); its stock HUD look already did so |
| Biomatter's name for a race with `planetCrewAccumulationModifier = 0` | Fo4 (Roots), STA64's own HUD | the ordinary name | the race's other name, from the string table | as in the stock HUD look |
| Captions of the button grid at small UI scales | all, STA64's own HUD | drawn no smaller than the mod's smallest font, over the edge of the box | drawn at the size of the box's layout | they overflowed |
| Capture the flag: the flag of a player with derelicts alone | Sta2Classic | still listed | not listed | that flag is gone |
