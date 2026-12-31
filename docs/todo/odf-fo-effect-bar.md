# The Fleet Operations effect bar (#1728)

- [?] Under Roots the positive icons take the colour the loaded sheet gives, the race of the local player; whether the original takes the local player's race or the selected object's, and whether the dark-grey off phase shows as measured, is a bench check (#2946).
- [?] Whether the original shows the bar for an enemy or allied selection when its single-unit routine is reached from the stock display (the hook's own routine has no team check, so STA64 shows it for any selection) is a bench check (#2946).
- [?] Weapons added by assimilation are not in the bar. The original skips extra weapons in its two own-weapon passes; whether an assimilation also leaves an effect entry that the bar lists is not traced.
- [ ] A unit's own weapons come from its class definition's weapon list; weapons a rank-up or refit adds at run time are not seen by the bar.
