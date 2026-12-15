# Roots mission calls: the remaining loader functions (#2046, #2028 C5)

## Follow-ups

- [ ] `craft.systems.*`: let a system switched off by script come back online on the next step unless it is permanently disabled, timed out, or damaged, and make `permanentDisable` read the permanent flag alone. (fix: Every sim step the engine puts each offline system of a live craft back online when it is not permanently disabled, has no timed disable left, has its full hit points and has a nonzero maximum; so `active = false` on a healthy system is undone on the next step. `permanentDisable` reads the permanent flag alone; read from the executable, static)
- [ ] `craft.systems.*.maxHitpoints = n` has no sim edit yet and is counted (#2028).
- [ ] `entity:replace(odf)`: for a craft replaced by a craft, move the old object's other handles to the replacement and fire their replace callback; for an unknown ODF keep the old object but leave the calling handle naming nothing. (fix: Under the Fleet Operations hook, replacing a craft with a craft links the new one to the old as its replacement, so other script handles of the old object follow to the new one and get the replace callback, not the destroy one. With an unknown ODF the hook keeps the old object and the calling handle then names nothing; read from the executable, static)
- [ ] Entity hooks: handles of a unit the engine replaced keep naming the old unit. The loader's reference follows the successor for every handle; STA64 moves only the hooks (#2028).
- [x] `Player.name = s` and `racePostLoad`: the debriefing's team name and race have no STA64 consumer. `racePostLoad` also writes the game setup's race of a human seat, which STA64 does not model (#2028). (accepted: No consumer for debrief team name and race)
- [ ] Condition monitors still differ from the loader in these cases (#2028):
  - a repeated monitor id, a non-nil condition table (the loader's receiver) and a repeated hook id raise; the loader allows the first two, and for a repeated hook id keeps the first hook silently;
  - `unhook` returns nothing, where the loader returns whether it removed one;
  - `hooks` is a count, where the loader gives a table by id.
- [x] `Path()` without a name stays a counted stub. (`path:remove(i)` is bound bug-compatible by #2063: `docs/todo/mission-roots-loader-extras-2.md`.) (#2028) (accepted: Nameless Path stub kept; remove bug-compat bound elsewhere)
- [ ] `Entity.Type.*` values are strings and there is no `entity.type`; the loader has numbers and a `type` property (#2028).
- [ ] `Game.gameSpeed` still reads 1 and cannot be set; the loader reads and sets the session's game speed setting (1 and up) (#2028).
