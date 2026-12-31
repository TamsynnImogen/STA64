# The host can drop a player the game waits for (#2590)

## Needs your check

- [?] Two clients over a relay, one frozen (stop its process, do not close it): after 3 seconds both others read "Waiting for <name> (n s)"; after 10 seconds the host has a "Drop <name>" button under the words and the other player reads that the host can stop waiting. Leave the button alone and the wait goes on; press it and the match plays on without that player.
- [?] The frozen client, once it runs again, is back at the multiplayer screen and reads that it was removed.
- [?] With the host frozen, the others read after 10 seconds that the game cannot go on without the host and that F10 leaves.
- [?] The drop buttons sit under the yellow words at the top of the map and take the click; nothing of the HUD is covered at 4:3 and 16:9.
- [?] A joiner reads "Waiting for the host." in the lobby until the host's table is there, in grey, not "No maps found." or a map it lacks.
- [?] A guest leaves through the menu (F10): the others read "<name> left the game" and play on at once, with no "lost the connection" line and no wait.
- [?] A match with a slow machine among three: while the host waits for a player who is still loading the map at the start, the box and after 10 seconds the button come too. Decide whether the button should wait for the first turn every seat has run.

## Follow-ups

- [ ] The waiting box is STA64's own panel in every game. Lay it out from each game's GUI cfg (the two "drop player box" lines in `compat-cfg-keys.md`), with Armada I's seconds text.
- [ ] The wait before the host may drop (`NetOptions::drop_after`, 10 seconds) is STA64's own. In the originals it is the transport's and longer with the slow-connection setting (read from the executable, static; the values are not measured).
- [ ] A peer that was repaired from the host's state past the turn of a drop never reads `RouterEvent::SeatDropped`, so its panel does not list the seat under "Dropped out". The router's seed knows the closed seats; read them after a repair.
- [ ] The peer's cue that a repair is overdue (`ResyncEvent::RepairOverdue`) is given once per match (`overdue_noted` in `sta_net::resync` is never cleared). A second desync in one match whose host does not answer stays stopped on the waiting peers. Clear the flag when the stop ends, with a test in `sta_net`.
- [ ] The host's match ends 60 seconds after a desync that nobody repairs. The test of it uses a host that refuses every repair; a diverged peer that never asks (a frozen one) is not covered by a test. A seat that is rejoining at that moment does not hold the end back either (`Peer::repair_in_progress` counts repairs only).
- [ ] The other peers do not check a drop the host sends (docs/NET.md section 8): a changed host can drop a healthy seat. A peer could refuse a drop for a seat whose departure marker it has not read; that needs the marker inside the router.
- [ ] A seat the relay holds for a rejoin can be taken by any connection that names it; frames it sends before the host's drop record reach the peers as that seat's. The host kicks it, but a turn may run with them first (then a desync, repaired from the host). Close the seat at the relay when the host stops waiting.
- [ ] The host that drops every other player because its own line is the slow one is not warned. Say so in the box when every other seat is waited for at once.
- [ ] Rejoining from the client is still not wired (`later.md`, "A player who lost the connection cannot rejoin"), and a joiner's resync offer still compares the snapshot format only (`chore-dev-format-force-and-test-free-fingerprint.md`); neither was touched here. The load percentage box (`compat-cfg-keys.md`) needs each peer's load progress on the wire and was left too.
