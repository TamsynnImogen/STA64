# A builder begins at the distance its game sets (PR #<number>)

## Follow-ups

- [ ] The place beside the site, from which the distance counts: the Armada II family takes the larger of half the diagonal of the product's box and the product's class radius, plus the builder's bounding radius and a set gap (read from the executable, static); STA64 takes the footprint and three quarters of the two radii (`production::stand_ring`). Where the originals' place is farther out, STA64's rig still flies on a little; check on a large station, together with the footprint tests of `stand_ring`.
- [ ] Armada I: at what distance a construction ship begins its station is not read (`BuildReach` in `production/rules.rs`, interim: the old rule).
