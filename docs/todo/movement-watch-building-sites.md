# A builder that cannot get to its site gives the station up (PR #2863)

## Follow-ups

- [ ] Builder out of reach of its site: end the order as soon as the planner says that only standing solids close the way and the builder is as near as it can get, instead of after the watch's minute. A place that ships or a moving field close for now does not count.
- [ ] Computer player: grid points next to a site a builder had to give up may be just as far out of reach. Let them sit out of the search with it (`station_sites.rs`).
