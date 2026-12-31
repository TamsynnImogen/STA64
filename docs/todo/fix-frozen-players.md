# The host can drop a player the game waits for (#2590)

## Needs your check

- [?] Two clients over a relay, one frozen (stop its process, do not close it): after 3 seconds both others read "Waiting for <name> (n s)"; after 10 seconds the host has a "Drop <name>" button under the words and the other player reads that the host can stop waiting. Leave the button alone and the wait goes on; press it and the match plays on without that player.
- [?] The frozen client, once it runs again, is back at the multiplayer screen and reads that it was removed.
- [?] With the host frozen, the others read after 10 seconds that the game cannot go on without the host and that F10 leaves.
- [?] The drop buttons sit under the yellow words at the top of the map and take the click; nothing of the HUD is covered at 4:3 and 16:9.
- [?] A joiner reads "Waiting for the host." in the lobby until the host's table is there, in grey, not "No maps found." or a map it lacks.

## Follow-ups

- [ ] The waiting box is STA64's own panel in every game. Lay it out from each game's GUI cfg (the two "drop player box" lines in `compat-cfg-keys.md`), with Armada I's seconds text.
- [ ] The wait before the host may drop (`NetOptions::drop_after`, 10 seconds) is STA64's own. In the originals it is the transport's and longer with the slow-connection setting (read from the executable, static; the values are not measured).
- [ ] A peer that was repaired from the host's state past the turn of a drop never reads `RouterEvent::SeatDropped`, so its panel does not list the seat under "Dropped out". The router's seed knows the closed seats; read them after a repair.
- [ ] `DesyncStage::Stopped` after `RepairOverdue` is never seen any more (the match ends at once); a repair that arrives later than `repair_wait` can no longer save the match. Raise `repair_wait` rather than play on if that turns out too short for big snapshots.
- [ ] The host's match ends 60 seconds after a desync that nobody repairs. The test of it uses a host that refuses every repair; a diverged peer that never asks (a frozen one) is not covered by a test.
- [ ] Rejoining from the client is still not wired (`later.md`, "A player who lost the connection cannot rejoin"), and a joiner's resync offer still compares the snapshot format only (`chore-dev-format-force-and-test-free-fingerprint.md`); neither was touched here. The load percentage box (`compat-cfg-keys.md`) needs each peer's load progress on the wire and was left too.
