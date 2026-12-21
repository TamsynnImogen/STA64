# Button face colours: engine defaults and the recharge fill (PR #2407)

## Needs your check

- [?] `[FO4 Roots]` Bench (#1772): the recharge fill on a special weapon's button with one craft selected: the half-colour face, the sweep from the top centre towards the left, and that a recharging special stays enabled (read from the Roots hook, static; Evolution the same patch, inferred).
- [?] `[A2 FO]` Bench (#1772): a shared button ODF that leaves a face colour out shows the engine's grey for that state (read from the executables, static).

## Follow-ups

- [ ] `[FO4 Roots]` The fill's reload for the hooks' own cannon class reads a delay kept on the weapon itself (not decoded); STA64 uses the class's `shotDelay` (INTERIM). Cloaking devices and other specials whose wait STA64 keeps outside the special wait rows show a full face while waiting.
- [ ] `[FO4 Roots]` A press of a special that is only recharging: the original sends the order to every selected craft that carries the weapon (its giver test checks research, not special energy or reload; read from the executable, static), STA64 gives no order. What a craft then does with a special it cannot fire yet is not read. The flash blend the same hook routine applies to flashing buttons and the requirement icon it draws in a corner are not drawn.
- [ ] `[A2 FO]` Every Armada II family engine keeps a special's button enabled whatever the craft's special energy, reload, stasis, weapons hold or cloak: only research (and a copied ship, for weapons marked so) disables it (read from the executable, static; the Fleet Operations 4 and Roots hooks call the same test). STA64 locks it for each of those in stock Armada II and FO 3.x, and for all but the recharge in FO4 and Roots. Check per profile, then follow the engine's test.
- [ ] `[FO4 Roots]` The hooks' fill tests the engine's craft flag, which stations carry too (read from the Roots hook and the executable, static); STA64 fills only ship classes, so a selected station's special shows no fill.
- [ ] `[FO4 Roots]` A weapon's shot timer starts at a random share of its `shotDelay` when the craft is built (read from the executable, static), so the original shows a new craft's special part-filled; STA64 shows it full until its first use.
- [ ] `[A2 FO]` A face colour part outside 0..1: the engine passes it on as written; how its renderer turns it into a vertex colour is not read. STA64 clamps the product per channel.
- [ ] `[A2 FO]` The border colours (`colorBorderNormal`, `colorBorderMouseOver`, `colorBorderDisabled`) also have engine greys for a key left out, read the same way; STA64's border rule does not use them yet.
- [ ] `[A2 FO]` The comm bar, comm display, message display, drop-player box and replay panel take the same face colours; STA64 has none of these dialogs yet (its chat target buttons sit on the command grid and already take them).
