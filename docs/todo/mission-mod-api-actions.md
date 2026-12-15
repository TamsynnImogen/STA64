# Mission action calls for mods follow each game (PR #2043)

## Follow-ups

- [ ] `SetVelocity(object, v)` (A2) is counted and does nothing: the sim has no script-set linear velocity, and whether a driven craft keeps it is not established (#2028).
- [ ] `SetCombatSpeed(craft, v)` (A2) is counted and does nothing: needs a combat-speed override the attack approach reads, reset at the end of a cineractive; changes sim rules beyond the call (#2028).
- [ ] `MonitorInputControls(fn)` (A2) is counted and does nothing: needs a per-frame callback on the local client outside the deterministic sim (with `GetInputControlPointer`, B7a) (#2028).
- [ ] `ReplaceObject` (A2) under the Fleet Operations hook (FO 3.2.7, Evolution, Roots): the carry-over of label, cloak state, motion, freighter cargo, ordnance retargeting and experience, and `GetReplacementChild`, need a sim replacement edit; today every profile gets the stock replacement, with an unknown ODF returning 0 and keeping the object (#2028).
- [ ] Special flags in Armada II profiles: the player's own flag transport is still gated to Armada I in `sta_sim::a1_hero_flags`; opening it changes sim rules beyond the script calls. A flag also needs a craft or station carrier here, where the original takes any object (#2028).
- [ ] Path types: a unit already flying a path does not stop looping when a later `SetPathType` makes the path one-way (the engines read the type every tick); `Goto` with warp along a looping path patrols without the warp leg (#2028).
- [ ] `CreateNewDefendFleet` (A2): the fleet only rallies at its destination; the defence stage (guarding allied stations around the point, sending defenders) belongs to the fleet stage machines of B1 (#2028).
- [ ] Client consumers for the retained requests `AddBillboardEffect`, `TriggerGameEvent`, `AddToAdLog`, `StartCredits` / `EndCredits` (both tables) (#2028).
- [ ] `EnableLight` (A2) switches only a labelled map light, as the Armada I binding does; the light of a unit's own class is not drawn by STA64 (#2028).
- [ ] `DisableLifeSupport` / `DisableSensors(h, false)`: the originals clear only the script switch and bring the system back on a later craft tick (when its timer has run out and it is at full health); STA64 switches it back on at once (#2028).
- [ ] `CommandAllShips` in Armada I: commands other than STOP, ATTACK and AI_ATTACK raise and are counted, as in the Armada II binding (#2028).
