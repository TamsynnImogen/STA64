# Button face colours: engine defaults and the recharge fill (PR #2407)

## Needs your check

- [?] `[FO4 Roots]` Bench (#2946): the recharge fill on a special weapon's button with one craft selected: the half-colour face, the sweep from the top centre towards the left, and that a recharging special stays enabled (read from the Roots hook, static; Evolution the same patch, inferred).

## Follow-ups

- [ ] `[FO4 Roots]` The fill's reload for the hooks' own cannon class reads a delay kept on the weapon itself (not decoded); STA64 uses the class's `shotDelay` (INTERIM). Cloaking devices and other specials whose wait STA64 keeps outside the special wait rows show a full face while waiting.
- [ ] `[FO4 Roots]` FO4 and Roots: draw the hooks' flash blend on flashing special buttons and the requirement icon in the button's corner.
- [ ] `[A2 FO]` Point-defence buttons are still locked when no craft is ready (`model/grid.rs`), as are specials of a craft in stasis (the original refuses to select one, executable, static); the engine asks research and the copy flag only. Under a cease-fire the buttons are no longer locked (`specials/press-clears-orders`).
- [ ] `[A2 FO]` The border colours (`colorBorderNormal`, `colorBorderMouseOver`, `colorBorderDisabled`) also have engine greys for a key left out, read the same way; STA64's border rule does not use them yet.
- [ ] `[A2 FO]` The comm bar, comm display, message display, drop-player box and replay panel take the same face colours; STA64 has none of these dialogs yet (its chat target buttons sit on the command grid and already take them).
