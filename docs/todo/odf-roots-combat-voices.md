# Fleet Operations combat voice variants (PR #2367)

## Needs your check

- [?] #1772 Fleet Operations, Roots: a long move ordered next to an enemy that is decloaking says the flee line only for a craft carrying a detection-class-3 cloak detector, and a derelict enemy's death leaves the flee line until the next assessment; compare with the original.

## Follow-ups

- [x] Combat situation (Fo3, FleetOps4, Fo4): a replacement result still flying in is skipped, friend or enemy, as the original does (no team and the phase flag until its arrival check; read from the hooks, static). Done by #2329: in flight it belongs to the neutral owner, which the combat situation counts neither as friend nor as enemy.
