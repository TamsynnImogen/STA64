# Alert, invalid-target marks, threat peak, ranks and hero flags: rules in one place (SIM-87, part 3a)

## Follow-ups

- [ ] Armada II: an order to another alert level resets the ship's command in the original, and leaves its attack alone in STA64 (`a_lower_alert_ends_the_attack` in `crates/sta_sim/src/alert/rules.rs`). Not compared for the Fleet Operations games and Roots.
- [ ] Armada II family: whether an idle ship on green alert flees when it is hit, as in Armada I, was never looked at (`idle_green_craft_flee` in the same file).
- [ ] What a ship on yellow alert fires at (`Alerts::opportunity`) still gets the game passed in by the weapons. It becomes a rule together with them.
- [ ] That a player's guard order sets the guards to red alert in Armada I, and in no other game, has no evidence written down (`a_guard_order_sets_red` in the same file).
