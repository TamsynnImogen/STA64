# PR #2717: Effect objects fire their area launchers

Evidence grade: read from the executables, static; the hooks change nothing in the trigger. First shot measured in Roots.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `areacannon` and `areamissile` without `special` on a `u_ball_obj` | A2, FO3, FO4, Roots | never fire (probe launchers aside) | fire on every `shotDelay`, without target, order, alert, sight, technology or cease-fire, at the nearest units in `range` by `hitCondition`, `validTargets` and `maxTargets`, until the object's life ends | the object's update triggers its weapons |
| `specialEnergyCost` of their ordnance | A2, FO3, FO4, Roots | not charged | paid before the search, also with nobody there; short of it no shot; the object's energy does not come back | the launchers' own order |
| the area cannon with nobody in reach | A2, FO3, FO4, Roots | nothing | one shot at a point its `range` away, unless `waveEffect` is set | the launcher's own rule |
| `damageValue` and `effectRadius` of an ultritium burst's ball | A2, FO3, FO4, Roots | damage to every other side in the radius, every tick | no effect | no game uses them; the ball's weapon does the damage |
| a unit destroyed by an ultritium burst | A2, FO3, FO4, Roots | the caster's kill, and its class's in the battle report | the kill of the object's team, also when the object is gone by then; no ship class gets it | the object fires the shot, and it is no ship (credit measured in Roots) |
| `hitCondition` 3 and up on an `areamissile` with an ordnance of its own | FO3, FO4, Roots | the `areacannon`'s table | the `areamissile`'s: its own table in Roots, no filter in FO3 and FO4 | the rule asks for the launcher's class; STA64 asked the ordnance's |
| planets and an `areamissile` with an ordnance of its own | A2, FO3, FO4, Roots | as an `areacannon`: only with both planet keys | an enemy planet with one of the keys | the same |
| switching off a running `toggleweapon`, `areacannon` or `areamissile` special with an ordnance, before its `shotDelay` is over | A2, FO3, FO4, Roots | switched off at once | the order is spent and the special runs on | the same |
| a switched-on `replaceweapon`, `utilityweapon`, `resourceweapon` or `cloakingdevicecontrol` with an ordnance on a computer's craft | FO3, FO4, Roots | stops the choice of another special | does not | the same |
| button of a point defence laser, ordnance defence or ram weapon with an ordnance | FO4, Roots | shows the reload | always full once the energy is there | the same |
