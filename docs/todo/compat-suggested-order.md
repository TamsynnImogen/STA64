# Backward compatibility gaps (Armada I, Armada II, Fleet Operations): Suggested order

1. `[A1]` prefix lookup per profile (decided); class defaults audit.
2. `[A1 A2]` weapon and ordnance base keys (`hitChance`, to-hit modifiers, target masks, `ignoreShield`): every weapon in all three games.
3. `[FO]` high-volume keys: `extraWeaponHardpoints`, `explosionHit`, `explosionShieldHit`, cannon cycle keys `[plan SIM-48]`, experience `[plan SIM-42]`, replace-weapon remainder `[plan SIM-43]`, ordnance effects.
4. `[A1 A2]` map-object effects (nebula, wormhole, black hole).
5. Special weapon classes by data weight.
6. `[A2]` saved games (decided), stations, trade, recycling `[plan SIM-45]`, Admiral's Log; hotkeys; AIP.
