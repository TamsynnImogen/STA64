# Every field of the match state is saved or named as not saved

## Follow-ups

Found by going through the fields that are not in the snapshot. Done with one appended record
(`snapshot::NextTickRec`), each with a test that saves on every tick.

- [x] Saves: a craft captured by boarding does not switch on its `activateOnTeamChange` weapons (a cloak, a point defence) when the match was saved on the tick of the capture and loaded. `Sim::team_changes` is filled by `step_transports` after the tick has drained it, so it is not empty between ticks as its comment says.
- [x] Saves (Roots): a craft that engages its cloak as a yard finishes it, or as a script places it, loses the start of the cloak when the match was saved on that tick and loaded: no cloak start sound or effect, its toggled weapons stay on (`Specials::started`, waiting for the next tick's `flush_started`).
- [x] Saves (Armada II family): after a beneficial special, a craft at yellow alert or cloaked can take another current target than its ordered one for the first tick after a load. `Sim::beneficial_picks` asks for the ordered target's own current target before the tick has set `Weapons::special_fire`, `guard_fire` and `beneficial_picks`, so it reads the last tick's rows, which are not saved. Setting them earlier in the tick would need no record but changes the order of the tick.
- [x] Saves under a script pause: a decloak ordered in the step in which a script pauses the match waits for the end of the pause (`Specials::recloak_due`, `started`). Saved and loaded during the pause, a Fleet Operations cloak has no recloak wait, and its draw from the match's random numbers is missing, so the rest of the match runs differently; the decloak sound and effect are missing in every game. The first wait of a special (`Weapons::first_waits`) is lost the same way when a special is ordered in that step on a craft whose weapons were not made yet: the craft's specials are ready at once.
- [x] Saves (Armada II family): after a load, the voice for flying into a nebula can be said once more for a craft that was already in it (`nav::Cache::nebula_latch`).
