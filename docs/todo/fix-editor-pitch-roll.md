# Map editor: pitch and roll (`fix/editor-pitch-roll`)

## Needs your check

- [?] In the map editor, set only the pitch of a station, a moon and a ship, then only the roll. Each stands tilted at once, still shows the numbers when the inspector is opened again, and is tilted after saving a copy and opening it.

## Follow-ups

- [ ] Bench: one map with a tilted ship, station, moon, wormhole, planet and derelict in each game. Which of them keep the tilt in play? STA64 plays all of them level except planets, which are drawn from the map. That working ships level themselves in stock Armada II is inferred from a measurement of scripted turns; stations and the other games are not established.
- [ ] A planet that came with the map shows an edited pitch or roll only after the saved copy is opened again (`map/mod.rs` spawns its body from the file); planets placed in the session tilt at once.
- [ ] The inspector reads the angles back from the map's matrix, so a pitch beyond 90 degrees comes back as other numbers for the same orientation.
- [ ] Copy and paste takes the class and the team only; heading, pitch and roll of the source are not copied.
- [ ] At a pitch of exactly 90 degrees the heading is lost when the map is opened again: the front has no horizontal part, so the loader falls back to a fixed heading (`unit_xz` in `crates/sta_content/src/map.rs`). The matrix in the map stays right.
