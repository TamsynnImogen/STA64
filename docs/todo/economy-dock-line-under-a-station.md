# Dock line under a station

- [ ] Trade ships queue at a dock on code of their own (`economy/trade.rs`): give them the same rule for a place that another station covers, with a test.
- [ ] `has_reached_station` in `avoid.rs` (repair yards, recycling) still measures with the turning circle's reach only: a craft whose `tooCloseToTurn` is larger may stop short of a long station and wait for ever. Take the distance `stopped_at_station_over` takes, with a test.
- [ ] Armada I: a craft whose `turnRadius` is more than half its `tooCloseToTurn` (mod data only) stops farther out than `arrival_reach` in `production/mod.rs` says, beside solids and in an open dock line. Let the reach know the flight model's own stop radius.
- [ ] A freighter that a second station stops before it comes near the one over its place has not arrived. Two stations side by side are tested at one distance, from three directions; if it shows in play, let a station over the point beside the first one count too.
