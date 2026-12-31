# Computer players found bases and colonies

## Needs your check

- [?] A long skirmish against a hard computer player of the Armada II family on a map with several planets and resource fields: its stations spread over its bases, a mining station goes up at a new field, colony ships leave for free planets, and construction ships do not pile up on the way. Compare the places with the original.

## Follow-ups

- [ ] Armada II family: in the original every row of a build list asks for its number on top of the earlier rows of the same unit (read from the executable, static). STA64 does so for stations; for ships, and for the row the resource plan works on, only the first row of a unit counts (`list_limits` in `sta_ai` `skirmish/mod.rs`).
- [ ] Armada II family: the height the original gives a station of a computer player is not taken over; STA64 uses that of the object its base was founded at.
- [ ] Armada I: whether its computer player founds bases or sends colony ships is not read; it builds round its start.
