# ODF key verdicts per game: HUD buttons, race and editor-menu keys (docs slice D6)

## Follow-ups

- [ ] buttonSlot: in the Armada II family a special weapon with slot zero or an absent slot gets no palette button; STA64 still shows one (#1782). Check each class's own menu first. Bench check: a special weapon with slot zero.
- [ ] buttonSlot (Roots): one special slot value removes a weapon from the engagement range; STA64 approach takes every weapon (#1782).
- [ ] colorNormal, colorMouseOver, colorPressed, colorActive, colorDisabled: one global set from the shared button definition tints every standard button in every game; re-check that every STA64 button path (specials, panel groups outside the stock Armada II look) uses that set (#1782).
- [ ] commandNames: load only the listed command ODFs in the Armada II family; keep the fixed extra set for Native (#1793).
- [ ] singlePlayerMusic: front-end music from a race key has no original counterpart found (inferred); find the shell music source or drop it outside Native (#1793, bench in #1772).
- [ ] forceToNeutral, menuTitle, item#, menuName#: Armada I builds its editor menus from a fixed table of menu files; the STA64 editor reads only the Armada II family menu file, so the Armada I palette is empty. Editor only (#1793).
- [ ] fireArc: absent key means an engine default half-angle with restrictFireArc, and the original tests a three-dimensional angle; STA64 uses no arc when absent and a flat angle (#1765, #883).
- [ ] repairRed, repairYellow, repairStrength: passive crew repair with the race factors is missing; STA64 applies them at yards and repair beams only (#883).
- [ ] crewRedStatus: the computer player's idle repair order at this threshold is missing (#916).
- [x] name: the race lookup is case-sensitive in the original and a nameless race is kept with placeholder values; STA64 lower-cases and skips it. Dormant (#1793). (accepted: race name case edge; dormant)
- [ ] mapIcon: `mapIcon` in Armada I: the minimap consumer was not traced (static trace, or a bench look at an object that sets the key). (settled: `mapIcon` is consumed by the minimap: an object class with a `mapSprite` is skipped by this routine; one with a resolved `mapIcon` is drawn as that sprite, centred on its map position, in the icon pass, at least its own size and grown to the class's map size when that applies; one without draws the team-coloured dot in the dot pass instead. STA64's minimap layers follow the same precedence and minimum-size rule; read from the executable, static)
- [x] Description: the mod list text is read only by the Fleet Operations hooks; Armada I and stock Armada II ignore it. Armada I cell not separately measured: measure it, then list A1 as ignored if it has no reader. (no effect in A1; ignored there: Armada I has no `Description` string in its executable (any case), so nothing reads it there; list Armada I as ignored; read from the executable, static)
