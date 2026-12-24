# Button face colours: engine defaults and the recharge fill (PR #2407)

## Needs your check

- [?] `[FO4 Roots]` Bench (#1772): the recharge fill on a special weapon's button with one craft selected: the half-colour face, the sweep from the top centre towards the left, and that a recharging special stays enabled (read from the Roots hook, static; Evolution the same patch, inferred).
- [?] `[A2 FO]` Bench (#1772): a shared button ODF that leaves a face colour out shows the engine's grey for that state (read from the executables, static).

## Follow-ups

- [ ] `[FO4 Roots]` The fill's reload for the hooks' own cannon class reads a delay kept on the weapon itself (not decoded); STA64 uses the class's `shotDelay` (INTERIM). Cloaking devices and other specials whose wait STA64 keeps outside the special wait rows show a full face while waiting.
- [ ] `[FO4 Roots]` FO4 and Roots: draw the hooks' flash blend on flashing special buttons and the requirement icon in the button's corner.
- [ ] `[A2 FO]` Point-defence buttons are still locked when no craft is ready (`model.rs`), as are specials of a craft in stasis or under a cease-fire (`a2_special_takes_order`); the engine asks research and the copy flag only.
- [ ] `[FO4 Roots]` A weapon's shot timer starts at a random share of its `shotDelay` when the craft is built (read from the executable, static), so the original shows a new craft's special part-filled; STA64 shows it full until its first use.
- [ ] `[A2 FO]` A face colour part outside 0..1: the engine passes it on as written; how its renderer turns it into a vertex colour is not read. STA64 clamps the product per channel.
- [ ] `[A2 FO]` The border colours (`colorBorderNormal`, `colorBorderMouseOver`, `colorBorderDisabled`) also have engine greys for a key left out, read the same way; STA64's border rule does not use them yet.
- [ ] `[A2 FO]` The comm bar, comm display, message display, drop-player box and replay panel take the same face colours; STA64 has none of these dialogs yet (its chat target buttons sit on the command grid and already take them).
