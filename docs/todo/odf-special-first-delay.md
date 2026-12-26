# First wait of a new ship's special weapon

## Follow-ups

- [ ] `[A2 FO]` A special weapon a craft gains later (technology assimilation, `extraWeapon`) starts ready in STA64; the original builds it as any weapon, so it should start on its first wait too (inferred from the weapon's constructor, static). Done for a granted weapon that fires at targets (specials/granted-weapons); open for a granted or taken special.
- [ ] `[FO4 Roots]` A replacement weapon's button (`replaceweapon`) shows no recharge fill in STA64 while the weapon waits, neither the first wait nor after a use: the view carries the waits of the other specials only. The hooks fill every special weapon's button alike (read from the Roots hook, static).
- [ ] `[A2 FO3]` The button of a special Armada II shares with Armada I (a reflector, mines, a repair team) is greyed out while the weapon waits, now also on a new ship; the original keeps it enabled as long as the weapon is researched (read from the executable, static; `ui/hud/model/{grid,press}.rs` ask `a1_special_ready`).
