# Special-weapon buttons and weapon pictures follow the originals

## Follow-ups

- [ ] `[A2 FO Roots]` An aimed special that Armada II shares with Armada I (a repair team, a stasis weapon) can now be picked while it recharges, as in the original, but the order does nothing then. The original closes in and spends the order in reach, as STA64 does for the other aimed specials (`sta_sim` `specials/a2.rs`, `take_unready_a2_special`).
- [ ] `[A2 FO Roots]` The original counts every selected craft when it lights a command button (alerts, attack modes, autonomy, priority repair), also those the command is not for; STA64 counts only the craft that take it (`ui/hud/stock/orders.rs`, `Kind::active`) (read from the executable, static).
