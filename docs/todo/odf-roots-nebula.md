# Roots keys: nebula lifetime and reach (odf/roots-nebula)

## Follow-ups

- [ ] Armada II family: ground that a nebula blocks for stations stays blocked after the nebula has gone, until a removed station that overlaps it clears it (read from the executable, static). STA64 frees it at once (`production/site.rs`): the rule needs a station grid that remembers what was written to it in which order, in the sim, the view and the computer player's site search alike.
