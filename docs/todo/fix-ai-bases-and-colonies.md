# Computer players found bases and colonies

## Needs your check

- [?] A long skirmish against a hard computer player of the Armada II family on a map with several planets and resource fields: its stations spread over its bases, a mining station goes up at a new field, colony ships leave for free planets, and construction ships do not pile up on the way. Compare the places with the original.

## Follow-ups

- [ ] Armada II family: once every base was dropped as unsafe, an ordinary station founds no new one, so the computer player builds stations again only after a starbase, mining or trading station founded a base (as the engine's code reads; `skirmish/base_sites.rs`). Watch in long matches whether a side stops building for good.
- [ ] Armada II family: the height the original gives a station of a computer player is not taken over; STA64 uses that of the object its base was founded at.
- [ ] Armada I: whether its computer player founds bases or sends colony ships is not read; it builds round its start.
