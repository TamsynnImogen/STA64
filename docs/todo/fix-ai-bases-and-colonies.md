# Computer players found bases and colonies

## Needs your check

- [?] A long skirmish against a hard computer player of the Armada II family on a map with several planets and resource fields: its stations spread over its bases, a mining station goes up at a new field, colony ships leave for free planets, and construction ships do not pile up on the way. Compare the places with the original.
- [?] On a large map a computer player's construction ship sent to a base far away flies there and builds its station, and does not turn round for another site on the way.

## Follow-ups

- [ ] Armada II family: in the original every row of a build list asks for its number on top of the earlier rows of the same unit (read from the executable, static). STA64 does so for stations and freighters; for other ships, and for the row the resource plan works on, only the first row of a unit counts (`list_limits` in `sta_ai` `skirmish/mod.rs`), and its `m_buildMAX` stands in for the number, where the original only caps with it what the row ever orders.
- [ ] Armada II family: `m_buildMAX` caps how many a row has ever ordered, losses included; after that the row is skipped and asks for nothing (read from the executable, static). STA64 keeps no such count per row, so a lost station is built again without end.
- [ ] Armada II family: a row with a negative `m_techLevel` is skipped, and asks for nothing, once the team's tech level is above that number (read from the executable, static). STA64 does not read the key, so such rows go on asking for stations.
- [ ] Armada II family: the height the original gives a station of a computer player is not taken over; STA64 uses that of the object its base was founded at.
- [ ] Armada I: whether its computer player founds bases or sends colony ships is not read; it builds round its start.
- [ ] A computer player's construction ship that cannot fly (engines out, no crew left, held by a script or a special weapon) still counts as its builder. It keeps the station it was sent for as long as it has that goal, the stuck-order watch does not watch a craft that cannot fly, and no other builder is given that station (`forget_rig_jobs` and the idle builders of `economy` in `sta_ai` `skirmish/mod.rs`). Before, it got the order anew every 90 seconds, which held up one station of the list just the same. What the originals' computer player does with such a builder is not read.
- [ ] A construction ship's station order counts as open while the ship has any goal, also one it flies to for another reason (the way home for repairs after the simulation dropped the station), and is forgotten at once when the planner stops the ship short of its site for a moment after more than 90 seconds on the way (`forget_rig_jobs`). Asking the view whether the simulation still holds the builder's station (its producer row) would be exact.
