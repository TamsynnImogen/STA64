# A ship held at a station (fix/freighter-held-at-station)

- [ ] Tick time: whether a ship that touches stations has a way out looks for narrow ways outside the per-tick budget (`wedged` in `sta_sim` `nav/mod.rs`). The answer is kept while the solids stand still; beside a moving station it is worked out again every tick. Measure the longest tick with several ships of different sizes in such holes beside an orbiting station; if it shows, put the look behind the budget and keep the last answer while it waits.
