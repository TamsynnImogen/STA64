# Mission action calls for mods follow each game (PR #2043)

## Follow-ups

- [ ] `SetVelocity(object, v)` (A2) is counted and does nothing: the sim has no script-set linear velocity, and whether a driven craft keeps it is not established.
- [ ] `SetCombatSpeed(craft, v)` (A2) is counted and does nothing: needs a combat-speed override the attack approach reads, reset at the end of a cineractive; changes sim rules beyond the call.
- [x] `MonitorInputControls(fn)` (A2) is counted and does nothing: needs a per-frame callback on the local client outside the deterministic sim (with `GetInputControlPointer`, B7a) (#2028). Done in #2028 C7/C8 (`mission/query-fidelity-host-feeds`). Accepted and never called by rule (deterministic mission Lua).
- [ ] `A2.ReplaceObject` under the FO hook (FO 3.2.7, Evolution, Roots) must carry over label, cloak state, motion, cargo, experience and incoming shots; the script-replace edit of #2129/#2148 probably serves.
- [ ] Special flags in Armada II profiles: the player's own flag transport is still gated to Armada I in `sta_sim::a1_hero_flags`; opening it changes sim rules beyond the script calls. A flag also needs a craft or station carrier here, where the original takes any object.
- [ ] Path types: a unit already flying a path does not stop looping when a later `SetPathType` makes the path one-way (the engines read the type every tick); `Goto` with warp along a looping path patrols without the warp leg.
- [ ] Client consumers for the retained requests `AddBillboardEffect`, `TriggerGameEvent`, `StartCredits` / `EndCredits` (both tables) (#2942). `AddToAdLog` and `RemoveFromAdLog` are consumed by the Admiral's Log.
- [ ] `EnableLight` (A2) switches only a labelled map light, as the Armada I binding does; the light of a unit's own class is not drawn by STA64.
- [x] `CommandAllShips` in Armada I: commands other than STOP, ATTACK and AI_ATTACK raise and are counted, as in the Armada II binding (#2028). (accepted: A1 CommandAllShips raises and counts as in A2 binding)
