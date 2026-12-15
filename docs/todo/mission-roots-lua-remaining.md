# Roots mission calls: the remaining loader functions (#2046, #2028 C5)

## Follow-ups

- [ ] `craft.systems.*.active = b` uses the system switch the Armada II `Disable*` calls use. The loader writes the raw online flag, and whether the engine puts such a system back online by itself is not measured. `permanentDisable` also reads true while a timed disable holds the system, where the loader reads the held-off flag alone (#2028).
- [ ] `craft.systems.*.maxHitpoints = n` has no sim edit yet and is counted (#2028).
- [ ] `entity:replace(odf)`: whether the Fleet Operations hook's replacement registers a replacement child is not established. If it does, the loader's old reference follows the new object and fires `OnReplace` there, where STA64 fires `OnDestroy`. An unknown ODF leaves the original's handle naming nothing; STA64 keeps the handle and counts the call (#2028).
- [ ] Entity hooks: handles of a unit the engine replaced keep naming the old unit. The loader's reference follows the successor for every handle; STA64 moves only the hooks (#2028).
- [x] `Player.name = s` and `racePostLoad`: the debriefing's team name and race have no STA64 consumer. `racePostLoad` also writes the game setup's race of a human seat, which STA64 does not model (#2028). (accepted: No consumer for debrief team name and race)
- [ ] Condition monitors still differ from the loader in these cases (#2028):
  - a repeated monitor id, a non-nil condition table (the loader's receiver) and a repeated hook id raise; the loader allows the first two, and for a repeated hook id keeps the first hook silently;
  - `unhook` returns nothing, where the loader returns whether it removed one;
  - `hooks` is a count, where the loader gives a table by id.
- [x] `Path()` without a name stays a counted stub. (`path:remove(i)` is bound bug-compatible by #2063: `docs/todo/mission-roots-loader-extras-2.md`.) (#2028) (accepted: Nameless Path stub kept; remove bug-compat bound elsewhere)
- [ ] `Entity.Type.*` values are strings and there is no `entity.type`; the loader has numbers and a `type` property (#2028).
- [ ] `Game.gameSpeed` still reads 1 and cannot be set; the loader reads and sets the session's game speed setting (1 and up) (#2028).
