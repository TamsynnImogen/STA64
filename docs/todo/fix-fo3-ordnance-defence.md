# Fleet Operations 3.x runs its point defence on energy (PR #2958)

## Needs your check

- [?] Fleet Operations 3.x: the point defence of a ship or base has a button now and starts switched off. Switched on, it shoots down whole volleys and uses special energy. Computer players leave an `OrdnanceDefenseWeapon` off, as in Fleet Operations 4. The rule is read from the hook, not measured there.

## Follow-ups

- [ ] Low: Fleet Operations 3.x keeps the list of missed shots when the energy runs out and forgets it only when an order switches the ordnance defence off (read from the hook, static). STA64 forgets it in both cases, as Fleet Operations 4 does. It shows only when the weapon is switched on again while a shot it missed still flies.
