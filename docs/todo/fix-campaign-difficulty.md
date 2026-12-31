# Todo: fix/campaign-difficulty

- [ ] Armada I: a medium or hard computer team also pays the crew and officer cost of a build times its handicap, truncated (read from the executable, static). STA64 scales the time and the resources only: `can_pay`, `pay` and `refund` in `crates/sta_sim/src/production/mod.rs`, `afford.rs` and `officers.rs` read the unscaled numbers.
- [ ] The original's single-player settings dialog (#2604): which menu opens it, its layout, and its slider for the computer players' build time in the games that have one. STA64 has the level on the Game options page, its own choice of place, and no build-time choice for campaign missions. Missing reading: the menu that opens the dialog in each game, and where Armada I keeps the setting.
- [ ] Armada II family: the game setup's damage modifier, a factor on all damage, is not offered as a match option. A mission leaves it at one (read from the executable, static).
- [ ] Armada II family: on the hard levels a craft with a certain weapon starts with two values of its own-initiative behaviour changed (read from the executable, static). What the two values do is not read, so STA64 does nothing.
- [?] A special weapon that takes hull points directly (`crates/sta_sim/src/specials/a2/drain.rs`) is not scaled by the campaign level; whether the original passes it through the scaled damage routine is not read.
- [?] Look at the new level choice on the Game options page of each game (Armada I, Armada II, Fleet Operations, Roots): it must not cover the page's picture or other controls, and its open list must fit.
