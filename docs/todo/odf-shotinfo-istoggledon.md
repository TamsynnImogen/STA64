# Hit events and weapons' starting toggle state (shotInfo, isToggledOn)

## Needs your check

- [?] `shotInfo`: what the triggered event plays at the target (sound, effect, text), and which race's line plays when the engine passes no race; STA64 plays it in the local player's race and without a position (INTERIM); bench checklist #1772.
- [x] `isToggledOn`: whether a replacement weapon (or linked weapon) that starts toggled on acts from the first tick, or only shows its button lit: it only shows its button lit (read from the hooks, static; #2021).

## Follow-ups

- [x] `isToggledOn`: STA64 has no Fleet Operations linked-weapon class (`linkWeapon`); when it gets one, that class takes the key as the replacement weapon does (#2021): the utility-weapon class reads it now.
- [x] `isToggledOn`: STA64 keeps no toggle state for a replacement weapon, so the lit start state never goes off; what in the original changes the state later (a press, a replacement) is not traced (#2021): nothing does in the hooks (read from the hooks, static).
- [x] `shotInfo`: the engine keeps the name in a fixed-size field (longer names are cut); STA64 takes the whole name (#2020). (accepted: Name length cut is an edge case)
- [ ] `shotInfo`: Whether the sound layer drops a repeat of a sound that is still playing, and how often ordinary beam weapons register a hit (every tick or once per shot), are not read. (settled: At the event level the only gate on a `shotInfo` event is the event's own interval measured on the local clock (plus its own-team rule): with interval zero it fires on every hit registration. The resource extraction beam registers a hit every tick, so there its event would repeat every tick; read from the executable, static)
