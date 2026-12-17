# PR #2171: Roots keys: the hit roll always hits targets with engines offline and derelicts, as in the original

Evidence grade for every row: read from the executable, static. Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| hit roll, target with its engines offline | Sta2Classic, Fo3, FleetOps4, Fo4 | a craft that can move was rolled whether or not its engines worked | a craft with no engine system, destroyed engines, engines switched off by a script or held by a timed disable is always hit, with no draw (Fo4: unless `hitChanceMod` is 1 or 2, which roll it with the normal target term) | the routine's sure-hit test reads the engines' online flag, not whether the craft can move |
| hit roll, derelict target | Sta2Classic, Fo3, FleetOps4, Fo4 | rolled | always hit, with no draw; in Roots checked first, in every mode | the routine tests the derelict latch before the roll |
| hit roll, target that is not a craft or station | Sta2Classic, Fo3, FleetOps4, Fo4 | always hit only through having no top speed | always hit by an explicit test (no visible change) | the routine casts the target to a craft first |
| Roots weapon enhancer in the hit roll | Fo4 | not applied | with `hitChanceMod` below 2, a negative `rangeFactor` of the shooter's weapon enhancer is taken off the chance, raising it | Roots' rewritten roll reads the enhancer effect's range factor |
| weapon aura `rangeFactor` below zero | all | clamped to zero at load | kept down to -10 (STA64's choice, mirrors the upper bound; the original's bound is not traced); the weapon's reach still clamps it at zero, so only Roots' hit roll sees the negative value; the content digest changes only for ODFs with a negative `rangeFactor` | the Roots roll reads it; how the original uses a negative factor for reach is not traced (STA64's choice) |
