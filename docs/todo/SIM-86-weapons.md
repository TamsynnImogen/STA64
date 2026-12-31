# Special weapons: rules in one place (SIM-86, second part)

## Follow-ups

- [ ] Armada I answers without evidence written down (`crates/sta_sim/src/specials/weapon_rules.rs`): what a drive launched at an object does (`DriveAtAnObject`), how a special that is on takes orders (`ToggleOrders`), whether a special reloads by the shot timer and delays point defence, whether a station may switch a speed boost on, how a micro drain flies, what a reflector with a ratio of zero does, that a tow keeps the drift beside the craft's own velocity, and whose kill the ring of a self-destruct is (`RingHits::kill_credit_by_the_explosion` in `rules.rs`).
- [ ] Fleet Operations 3, 4 and Roots: that a mine flies over the plane at one speed, and does not speed up by `shotAccel` in space as stock Armada II's does, has no evidence written down (`MineFlight::PlainToALocation`).
- [ ] Every original game but Roots: that a remodulation without a target does nothing (`a_targetless_remodulation_takes_its_carrier`), and in the Armada II family that a mission script may not open a gate beyond the map (`a_script_may_place_a_gate_off_the_map`), have no evidence written down.
