# Map editor: pitch and roll (`fix/editor-pitch-roll`)

## Follow-ups

- [ ] Bench: one map with a tilted ship, station, moon, wormhole, planet and derelict in each game. Which of them keep the tilt in play? STA64 plays all of them level except planets, which are drawn from the map. That working ships level themselves in stock Armada II is inferred from a measurement of scripted turns; stations and the other games are not established.
- [ ] A planet that came with the map shows an edited pitch or roll only after the saved copy is opened again (`map/mod.rs` spawns its body from the file); planets placed in the session tilt at once.
- [ ] Copy and paste takes the class and the team only; heading, pitch and roll of the source are not copied.
