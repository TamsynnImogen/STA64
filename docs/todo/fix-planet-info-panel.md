# Only shipyards and starbases use the builder info panel

## Follow-ups

- [ ] [A2 FO Roots] The info panel of a planet without a colony shows the sensor and shield generator values; the original shows no system values there (measured in Roots), and for a colonised planet only those two (read from the executable, static; the exact condition is not settled).
- [ ] [FO Roots] The info panel of a station leaves out the race emblem (`infoSingleRaceIconDisplayArea`); the original draws it in Roots for a trading station, a research station and a construction ship (measured). STA64 draws it there for construction ships only.
- [ ] [A2 FO Roots] The population line of a planet gives the current and the largest number in STA64; the original writes a word for the size of the colony with the number behind it, and for a planet nobody can settle a word of its own (measured in Roots). Find the string keys and the steps between the words, then use the game's texts.
- [ ] [A2 FO Roots] An object on the single display that builds (a research station) still shows its queue in the slots of the builder display; in Armada II they lie across its name. The original lists the queue on the builder display only and draws a progress meter on the single one (read from the executable, static).
