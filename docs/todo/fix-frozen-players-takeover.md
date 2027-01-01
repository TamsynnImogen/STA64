# The computer plays on for a player who left a network game (#2590)

## Needs your check

- [?] Three clients over a relay; close one. After the rejoin wait the others read that the player dropped out and that the computer plays on for them, and that player's ships start to mine, build and attack like a computer seat's.
- [?] The same with a frozen client the host drops by the button: the computer plays on from the moment of the drop.
- [?] The yellow line at the top says "Dropped out: <name>. The computer plays on for them." on every peer.
- [?] A guest that goes out of step after a drop and is repaired plays on in step, and the dropped player's ships keep being played by the computer.
- [?] A guest leaves through the menu: the others read that the player left and that the computer plays on, at once. In a match of two the host does not win by the other leaving: it plays on against the computer.

## Follow-ups

- [ ] First build: `golden_encoding_is_pinned` in `crates/sta_net/src/proto.rs` fails on the `GOLDEN` constant, which changes with the protocol number (124); copy the left side as its comment says.
- [ ] INTERIM: a seat the computer takes over gets no build-time or build-cost handicap, because the sim keeps the handicap rows but not the match options they are resolved from. Keep the options (or the three levels' factors) in the sim if the takeover should play at a lobby level.
- [ ] The takeover is always the ordinary skirmish computer at the medium level (`net_match::TAKEOVER_AI`). A lobby setting for it, or the level of the match's other computer seats, is open (NET.md, question 5).
- [ ] A dropped player cannot come back to the seat: the router keeps it closed and the computer keeps it. Handing a seat back to a rejoining player needs a second command and the rejoin wiring (`later.md`).
- [ ] The unused vote message (`Message::DropVote`) is still on the wire. Message tags never move (`existing_tags_are_unmoved_and_new_ones_appended`), so retire it in place: refuse it in `validate` and take it out of the sample list, as `Action::SetSpeed` was.
- [ ] The score screen and the Admiral's Log list a taken-over seat as its player, without saying that the computer finished the match.
- [ ] Armada I and Native take over the same way. Whether a computer seat made mid-match meets every Armada I rule that is fixed at the start (alert defaults) is not checked.
- [ ] A referee-run room was not tried with a takeover; the referee reads the same records, so nothing differs by reading.
- [ ] A host that is itself repaired from a referee's state past the turn of a drop never reads `RouterEvent::SeatDropped`, so it starts no computer for that seat and its forces stand still. Start it from the router's seed after a repair (the same gap as the "Dropped out" line in `fix-frozen-players.md`).
- [ ] A seat that loses its last unit between the host's decision and the turn of the drop is refused the takeover by the sim (a seat that lost takes no command), but the panel says that the computer plays on and the host runs a computer for it whose commands are refused. Read the seat's state when the drop takes effect.
- [ ] How the skirmish computer copes with a seat it did not build is not measured beyond the `sta_ai` test on the two-base map: a seat without a base or builder, a seat in the middle of an attack, a seat in a mission with scripted sides. Play each once.
