# Mission end timing and minimap marks follow each game (#2045; #2028)

## Needs your check

- [?] Admiral's Log entries of `RemoveFromAdLog` / `AddToAdLog`: the log now drops and re-opens the ship's entries (read from the executable, static); how the original's pane looks afterwards is not seen (its log pane did not draw on the bench). Bench item for #2946.
- [?] Compare the font, placement and fade of Roots `UI:addMessage` text with the original. (#2946)
- [?] Armada I `SucceedMission` / `FailMission` end timing is read from the executable only (the Armada I bench has no scene harness yet): confirm a later time delays the end screen on the original.

## Follow-ups

- [ ] Armada I `GridVisible` is still not consumed by the client (counted unhandled); the Armada I call is not measured.
- [x] An end record keeps one time base: an Armada I end that a pause straddles is compared with the clock as of the last view, so a pause that starts on the tick the end falls due shifts it by at most that tick (#2028). (accepted: At most one tick shift when a pause straddles an end)
