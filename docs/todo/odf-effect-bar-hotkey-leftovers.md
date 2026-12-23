# Effect bar and command hotkey leftovers

- [x] Input map mouse position and speed channels: no key of a chord, a line naming one adds no condition (executable, static; done in the Roots small batch PR). The double-click channels stay never down (INTERIM), see `docs/todo/odf-roots-small-batch.md`.
- [?] Effect bar blink clock: whether the display's tick uses game time or real time, and whether it pauses with the game, is not traced.
- [?] Effect bar tooltip: whether the original's box shows the joined text from the first delay, and the exact line break it adds (a carriage-return pair after the separator), is not traced; STA64 shows the title first, the joined text from the verbose delay.
- [?] A mod that binds a command label to a bare button line (`+ mouse LeftBtn`) fires on every left click, also one that selects or orders; the shipped command list binds no such label, and the original tests the button the same way, but whether it consumes the click is not traced.
