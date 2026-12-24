# First wait of a new ship's special weapon

## Follow-ups

- [ ] `[A2 FO]` A special weapon a craft gains later (technology assimilation, `extraWeapon`) starts ready in STA64; the original builds it as any weapon, so it should start on its first wait too (inferred from the weapon's constructor, static).
- [ ] `[FO4 Roots]` A cannon with numbered delays and no `shotDelay`: STA64 takes the first numbered delay for the first wait; the hooks start every weapon from its class's `shotDelay`, whose engine default would then count (inferred from the hooks, static).
- [ ] `[FO4 Roots]` A replacement weapon's button (`replaceweapon`) shows no recharge fill in STA64 while the weapon waits, neither the first wait nor after a use: the view carries the waits of the other specials only. The hooks fill every special weapon's button alike (read from the Roots hook, static).
