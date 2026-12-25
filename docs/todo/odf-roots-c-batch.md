# Roots: yard rally copy, nebula types 6 and 4, effect-bar blink and tooltip (PR #2523)

## Checks

- [?] Effect bar blink (FO3, FO4, Roots): whether the icons keep blinking while the game is paused is not read (whether rounds run during a pause); STA64 holds the phase, as the sim does not step. Bench question (#1772).
- [?] Effect bar tooltip (FO3, FO4, Roots): the hooks put a line-feed carriage-return pair after the separator; whether the box draws one break or a blank line is not read. STA64 draws one break. Bench question (#1772).

## Follow-ups

- [ ] `nebulaType = 6`: the object search also tests height when the call's 3D flag is set; STA64 tests X and Z only. Read which callers set the flag.
- [x] Effect bar blink tests (sta64 `ui/hud/stock/effect_bar.rs`): the test `the_blink_alternates_every_four_tenths_of_a_game_second`, its doc comment and the assertion message in `the_blink_holds_while_the_tick_does_not_advance` spell out the engine's flash interval; rename to `the_blink_alternates_every_half_period_of_game_time` and word both without the value (the interval stays only in the `BLINK_HALF_TICKS` constant and its grade comment), then update the PR body's test list.
- [ ] Effect bar blink: whether the hook's accumulator flips on reaching or on passing the interval (float sums of a tenth may land a round later) is not read; STA64 flips on the exact tick count.
- [ ] `nebulaType = 6`: a nebula class whose model is render-only takes the placeholder collision radius, not `effectRadius`, as its reach; check that this placeholder never stands in for an unread model here.
