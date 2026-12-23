# Roots: yard rally copy, nebula types 6 and 4, effect-bar blink and tooltip (PR #2523)

## Checks

- [?] `nebulaType = 6` (Armada II family): the object search rounds its reach out to whole cells of a range grid whose cell size is not read, so a nebula centre slightly farther out may still be tested; STA64 uses the plain reach. Bench question (#1772).
- [?] `nebulaType = 6`: the original's radius is the nebula object's model bounding sphere; STA64 takes the model's footprint radius when one is read, else `effectRadius` (interim). Which geometry a nebula's instance carries is a bench question (#1772).
- [?] Effect bar blink (FO3, FO4, Roots): whether the icons keep blinking while the game is paused is not read (whether rounds run during a pause); STA64 holds the phase, as the sim does not step. Bench question (#1772).
- [?] Effect bar tooltip (FO3, FO4, Roots): the hooks put a line-feed carriage-return pair after the separator; whether the box draws one break or a blank line is not read. STA64 draws one break. Bench question (#1772).

## Follow-ups

- [ ] Effect bar blink: the engine's per-icon timers start when the display builds them, so their phase origin is the display's creation, not tick zero; STA64 counts from tick zero. Visible only as a shifted phase; align if the display's creation time is ever tracked.
- [ ] `nebulaType = 6`: the object search also tests height when the call's 3D flag is set; STA64 tests X and Z only. Read which callers set the flag.
- [ ] Effect bar blink tests (sta64 `ui/hud/stock/effect_bar.rs`): the test `the_blink_alternates_every_four_tenths_of_a_game_second`, its doc comment and the assertion message in `the_blink_holds_while_the_tick_does_not_advance` spell out the engine's flash interval; rename to `the_blink_alternates_every_half_period_of_game_time` and word both without the value (the interval stays only in the `BLINK_HALF_TICKS` constant and its grade comment), then update the PR body's test list.
- [ ] Effect bar blink: whether the hook's accumulator flips on reaching or on passing the interval (float sums of a tenth may land a round later) is not read; STA64 flips on the exact tick count.
- [ ] `nebulaType = 6`: a nebula class whose model is render-only takes the placeholder collision radius, not `effectRadius`, as its reach; check that this placeholder never stands in for an unread model here.
