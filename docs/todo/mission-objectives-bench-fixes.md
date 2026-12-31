# Mission end timing and minimap marks follow each game (#2045; #2028)

## Needs your check

- [?] Admiral's Log entries of `RemoveFromAdLog` / `AddToAdLog`: how the log shows a ship taken out or put back is not established (the original's log pane did not draw on the bench); the calls stay retained requests with no effect. Bench item for #2946.
- [ ] Armada II family: `MessageDisplay_Set_Text_From_File(name)` loads the text file; its first line is the title, the rest the body. A text that is not empty shows a panel with the objectives panel's art, areas, fonts and `objectivesOkay` button. A single-player game is paused until the button hides it (read from the executable, static). In STA64 the call has no effect.
- [?] Compare the font, placement and fade of Roots `UI:addMessage` text with the original. (#2946)
- [?] Armada I `SucceedMission` / `FailMission` end timing is read from the executable only (the Armada I bench has no scene harness yet): confirm a later time delays the end screen on the original.

## Follow-ups

- [ ] `MinimapMessage` object form: accept any map object the view has (planets and other map objects included, dying ones too), not only units. (fix: The object form checks only that the handle names a map object (any object on the map, not only units; a dying one too) and draws the ring at its position; read from the executable, static)
- [ ] Armada I `GridVisible` is still not consumed by the client (counted unhandled); the Armada I call is not measured.
- [x] An end record keeps one time base: an Armada I end that a pause straddles is compared with the clock as of the last view, so a pause that starts on the tick the end falls due shifts it by at most that tick (#2028). (accepted: At most one tick shift when a pause straddles an end)
