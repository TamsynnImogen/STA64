# Dock line under a station

- [ ] Trade ships queue at a dock on code of their own (`economy/trade.rs`): give them the same rule for a place that another station covers, with a test.
- [ ] `has_reached_station` in `avoid.rs` (repair yards, recycling) still measures with the turning circle's reach only: a craft whose `tooCloseToTurn` is larger may stop short of a long station and wait for ever. Take the distance `stopped_at_station_over` takes, with a test.
