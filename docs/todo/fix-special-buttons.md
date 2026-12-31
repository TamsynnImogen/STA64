# Special-weapon buttons and weapon pictures follow the originals

## Follow-ups

- [ ] `[A2 FO Roots]` An aimed special that Armada II shares with Armada I (a repair team, a stasis weapon) cannot be picked while it recharges or is short of energy, because the sim takes no order for it then; its button is greyed, or in Fleet Operations 4 and Roots drawn enabled with the recharge fill but without effect. The original takes the order and the ship closes in: it fires if the weapon is ready in reach, else the order is used up without a shot, as in STA64 for the other aimed specials (read from the executables, static). Let the sim take the order first, then drop the exception in `special_usable` (`ui/hud/commands/specials.rs`; `sta_sim` `specials/a2.rs`, `take_unready_a2_special`).
- [ ] `[A2 FO Roots]` The original counts every selected craft when it lights a command button (alerts, attack modes, autonomy, priority repair), also those the command is not for; STA64 counts only the craft that take it (`ui/hud/stock/orders.rs`, `Kind::active`) (read from the executable, static).
