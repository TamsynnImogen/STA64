# Roots keys: beneficial hits and toggle-off voice

## Follow-ups

- [ ] Toggle-off voice: only the point defence toggle has a view state, so the other toggles (auras, boosts, regeneration, a channelled beam) still say the attack line when switched off; expose the active specials in the view and set `SpecialVoice::deactivate` from it.
- [ ] Planet-attack alert and the shooter-side enemy-engaged line are not played by STA64 at all; add them (stock: every hit, any shooter; Fleet Operations and Roots: skipped for a beneficial weapon). Stock plays the hit alert for any shooter, STA64 only for another player's hit (bench question 3 in the measurement).
- [ ] The Fleet Operations hooks take the stock-like hit branch only when the hitting weapon's class has a non-zero first name byte, else they do not set the unit's time-last-attacked; bench question, not followed.
- [ ] Combat-situation cache for the flee and repair-combat lines (#2112): later PR.
