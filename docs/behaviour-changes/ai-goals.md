# PR #NNNN: computer player goals, priorities and ship pairing (Armada II family)

Evidence grade for every row: read from the executable, static (stock Armada II; the Fleet
Operations hooks and Roots change no goal or scheduler routine).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| plan keys of goal priorities, needed forces and pairing (`attack_troops_priority`, `attack_enemy_base_priority`, `defend_priority`, `resource_priority`, `intrinsic_value_bonus`, `exploration_priority`, `explorationFailurePenalty`, `escort_priority`, `perimeter_priority`, the distance and danger modifiers, `threatModifier`, `max_matching_force_ratio`, the `min_*_force` keys, `MAX_EVAL_*`, `MAX_EXEC_*`) | Sta2Classic, Fo3, FleetOps4, Fo4 | stored, unused | goal priorities, needed forces, evaluation and execution limits and ship pairing on the strategic map (no order follows until the fleets part; waves and home defence still give every order) | the engines' goal and scheduler routines |
| `intrinsicValue` | Sta2Classic, Fo3, FleetOps4, Fo4 | summed per strategic-map cell, unused | that sum times `intrinsic_value_bonus` in attack and attack-base goal priorities; a ship's own value counts toward a goal's force | as above |
| `attackPower` (computer player) | Sta2Classic, Fo3, FleetOps4, Fo4 | strategic-map threat only | also a ship's strength toward a goal: the value times its class's maximum hull | as above |
