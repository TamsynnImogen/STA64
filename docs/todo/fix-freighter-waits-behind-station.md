# Freighters go round a station to the waiting circle (PR #2999)

## Follow-ups

- [ ] A station so large that the way round it leads a waiting freighter farther out than the margin (`WAIT_LEAVE` in `sta_sim` `economy/mod.rs`) can still make it turn back and forth beside the station. Not seen in a match. Next: if one shows it, keep the freighter on the circle for as long as it is going round a solid, with a test.
- [ ] A freighter with a large `tooCloseToTurn` at a small moon can get a point of the waiting circle that lies beyond the distance at which it takes to the circle. Then the margin does not apply to it. Next: compare that point with the distance times `WAIT_LEAVE` in `Phase::ToNode`, with a test.
