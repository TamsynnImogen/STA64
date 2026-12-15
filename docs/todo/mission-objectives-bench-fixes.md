# Mission end timing and minimap marks follow each game (#2045; #2028)

## Needs your check

- [?] Minimap ring of `MinimapMessage` (Armada II) and `UI:addMinimapMark` (Roots Lua): a thin white (or the mark's colour) unfilled ring at the named point that shrinks once and restarts when the script calls again, nothing in the 3D view, no text. No headless frame was taken (not enough free disk for a frame build); compare with the original in a mission that uses it (#2028).
- [?] Admiral's Log entries of `RemoveFromAdLog` / `AddToAdLog`: how the log shows a ship taken out or put back is not established (the original's log pane did not draw on the bench); the calls stay retained requests with no effect. Bench item for #1772.
- [?] `MessageDisplay_Set_Text_From_File` (Armada II): the message panel's look and its pause are not established; the call stays a retained request with no effect. Bench item for #1772.
- [?] `Starfield_Load_New_Background_Geometry` (Armada II): what it changes on screen is not established; the call stays a retained request with no effect. Bench item for #1772.
- [?] `UI:addMessage` (Roots Lua): the text's font, placement and fade are not established; it stays an unbound name. Bench item for #1772.
- [?] Armada I `SucceedMission` / `FailMission` end timing is read from the executable only (the Armada I bench has no scene harness yet): confirm a later time delays the end screen on the original (#1772).

## Follow-ups

- [ ] Roots minimap marks (bench): draw a mark with a colour channel above 1 and one below 0 and compare the ring's colour with a 0..1 mark. (settled: The mark's colour reaches the minimap renderer as given, with no clamp on the way (the loader copies it, the mark stores it, the ring draw passes it on); read from the executable, static)
- [ ] `MinimapMessage` object form: accept any map object the view has (planets and other map objects included, dying ones too), not only units. (fix: The object form checks only that the handle names a map object (any object on the map, not only units; a dying one too) and draws the ring at its position; read from the executable, static)
- [ ] Armada I `GridVisible` is still not consumed by the client (counted unhandled); the Armada I call is not measured (#2028).
- [x] An end record keeps one time base: an Armada I end that a pause straddles is compared with the clock as of the last view, so a pause that starts on the tick the end falls due shifts it by at most that tick (#2028). (accepted: At most one tick shift when a pause straddles an end)
