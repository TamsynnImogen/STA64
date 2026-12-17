# PR #2173: Roots keys: restricted fire arcs apply in the Armada II family, as in the original

Evidence grade for every row: read from the executables and hooks, static (stock Armada II,
both Fleet Operations hook builds, Roots).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `restrictFireArc` gate | Sta2Classic, Fo3, FleetOps4, Fo4 | the arc applied only with the arc switch on, which these profiles leave off, so restricted weapons fired all round | a restricted weapon fires only inside its arc, in target choice and in the shot; a weapon's own `Feature_fire_arcs` still decides | the engines test the arc for every weapon with the flag |
| arc test | Sta2Classic, Fo3, FleetOps4, Fo4 | flat angle on the map plane, a target on the edge inside | angle from the shooter's centre to the target's centre, strict: a target on the edge is outside; for a unit with no movement control the angle is three-dimensional, so a target well above or below the bow is outside | the engines' test |
| arc axis of a unit that moves (INTERIM) | Sta2Classic, Fo3, FleetOps4, Fo4 | level heading, flat angle | the axis pitched toward the target's height, so only the bearing limits it and a target straight above or below is inside | the original pitches a craft's facing as it turns to its target; STA64 craft stay level, and a level 3-D cone would never reach a target close above or below the bow |
| target at the shooter's centre | Sta2Classic, Fo3, FleetOps4, Fo4 | inside every arc | inside only an arc wider than pi | the engines' angle there is pi |
| `fireArc` above pi | Sta2Classic, Fo3, FleetOps4, Fo4 | clamped to pi | every target passes, one dead astern included; exactly pi still fails dead astern | strict comparison against the authored value |
| artillery at a ground point | Sta2Classic, Fo3, FleetOps4, Fo4 | the arc applied | no hardpoint arc test; a turret's traverse limits still apply | the engines test no arc at a point target |
| facing of a unit with no movement control (no physics file, an unreadable one, or `combatSpeed` absent, zero or less; a positive value counts however small) | Sta2Classic, Fo3, FleetOps4, Fo4 | the unit's heading | the map's forward axis, whatever the unit's heading | the engine gives such a craft no movement control, whose facing is that fixed axis |
| `fireEventID` | Fo4 | not read | with `restrictFireArc`, an event other than the events table's first turns the arc to the stern; the first entry or an unknown name keeps the bow | the Roots engine flips the arc test's sign on that slot |
| `combatSpeed` with `impulseSpeed` zero or less | Sta2Classic, Fo3, FleetOps4, Fo4 | the craft was read as static: `combatSpeed` dropped, so its smooth-physics fields matched a static unit's and its content digest carried none of them | a positive `combatSpeed` is kept, so those units' smooth-physics fields and content digest record it; the craft still does not move | the engine reads `combatSpeed` into the class whenever it is positive |
| mission Lua `GetCombatSpeed` on such a craft | Sta2Classic, Fo3, FleetOps4, Fo4 | 0 | the physics file's `combatSpeed` | the class's combat speed, as the engine reads it |
