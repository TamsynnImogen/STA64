# PR #2658: The tactical view goes on with a replaced ship that keeps its name

Evidence grade: read from the three Fleet Operations hooks and the engine's name setter, static. How a kept name meets the name lists was measured in Roots and already matched. Synthetic regression tests.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| tactical view on a ship that is replaced with `replacementKeepName = 1`, or promoted | FO3, FO4, Roots, STA64's own | it stayed where the ship had been | it goes on with the first new ship | the hooks turn the camera after they set the name |
| a ship that drew a blank name with a letter and hands its name on | A2, FO3, FO4, Roots, STA64's own | the new ship had no name | it is called by the letter alone | the engine hands on the whole text |
| a ship made and replaced or promoted in the same tick | FO3, FO4, Roots, STA64's own | the new ship had no name | it has the name the old one draws | the engine draws the name as it makes the ship |
