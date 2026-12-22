# The Fleet Operations effect bar (#1728)

- [?] Under Roots the positive icons take the colour the loaded sheet gives, the race of the local player; whether the original takes the local player's race or the selected object's, and whether the dark-grey off phase shows as measured, is a bench check (#1772).
- [?] Whether the original shows the bar for an enemy or allied selection when its single-unit routine is reached from the stock display (the hook's own routine has no team check, so STA64 shows it for any selection) is a bench check (#1772).
- [x] The blink: the original keeps a timer per icon widget, but ticks all ten with the same frame time on every update of the display, so the phases never differ; STA64's one clock is the same behaviour (read from the hook, static). Open points: docs/todo/odf-effect-bar-hotkey-leftovers.md.
- [x] The tooltip joins the title, the string table's tooltip separator and the verbose text in one box from the verbose delay. Open points: docs/todo/odf-effect-bar-hotkey-leftovers.md.
- [?] Weapons added by assimilation are not in the bar. The original skips extra weapons in its two own-weapon passes; whether an assimilation also leaves an effect entry that the bar lists is not traced.
- [ ] A unit's own weapons come from its class definition's weapon list; weapons a rank-up or refit adds at run time are not seen by the bar.
- [?] Frame check not done: headless install-content frames render the 3D scene without the HUD and no Fleet Operations or Roots install was available to this session, so the bar's look (icon size, row position, tints, blink) has been checked by tests only, not on a rendered frame; do it with a hook-profile install (#1772).
- [?] Order of a unit's effects within one pass: STA64 follows the cast order of the effect list; whether the original's list adds new effects at the front or the back is not traced (review of #2491).
