# PR #PRNUM: Roots keys: restricted fire arcs apply in the Armada II family, as in the original

Evidence grade for every row: read from the executables and hooks, static (stock Armada II,
both Fleet Operations hook builds, Roots).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `restrictFireArc` gate | Sta2Classic, Fo3, FleetOps4, Fo4 | the arc applied only with the arc switch on, which these profiles leave off, so restricted weapons fired all round | a restricted weapon fires only inside its arc, in target choice and in the shot; a weapon's own `Feature_fire_arcs` still decides | the engines test the arc for every weapon with the flag |
| arc test | Sta2Classic, Fo3, FleetOps4, Fo4 | flat angle on the map plane, a target on the edge inside | three-dimensional angle from the shooter's centre to the target's centre, strict: a target on the edge, or well above or below the bow, is outside | the engines' test |
| target at the shooter's centre | Sta2Classic, Fo3, FleetOps4, Fo4 | inside every arc | inside only an arc wider than pi | the engines' angle there is pi |
| `fireArc` above pi | Sta2Classic, Fo3, FleetOps4, Fo4 | clamped to pi | every target passes, one dead astern included; exactly pi still fails dead astern | strict comparison against the authored value |
| artillery at a ground point | Sta2Classic, Fo3, FleetOps4, Fo4 | the arc applied | no arc test | the engines test no arc at a point target |
| facing of a unit that never moves | Sta2Classic, Fo3, FleetOps4, Fo4 | the unit's heading | the map's forward axis, whatever the unit's heading | such a craft has no movement control, whose facing is that fixed axis |
| `fireEventID` | Fo4 | not read | with `restrictFireArc`, an event other than the events table's first turns the arc to the stern; the first entry or an unknown name keeps the bow | the Roots engine flips the arc test's sign on that slot |
