# Effect bar and command hotkey leftovers

- [x] Input map mouse position and speed channels: no key of a chord, a line naming one adds no condition (executable, static; done in the Roots small batch PR). The double-click channels stay never down (INTERIM), see `docs/todo/odf-roots-small-batch.md`.
- [x] Effect bar blink clock: game time, a tenth of a second per game round (hook and executable, static); done in the Roots yard rally PR. Whether it runs while the game is paused stays open in `docs/todo/odf-roots-c-batch.md`.
- [x] Effect bar tooltip: the icons set no short text, so nothing shows at the first delay; the joined text from the verbose delay (hook and executable, static); done in the Roots yard rally PR. The drawn line break stays open in `docs/todo/odf-roots-c-batch.md`.
- [?] A mod that binds a command label to a bare button line (`+ mouse LeftBtn`) fires on every left click, also one that selects or orders; the shipped command list binds no such label, and the original tests the button the same way, but whether it consumes the click is not traced.
