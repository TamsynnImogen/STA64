# Weapon and unit defaults when keys are absent; classic value parsing (MS-1)

## Needs your check

- [?] Shockwave ring gain (#1728): the ring's `color` is the unlit diffuse slot of an additive material; the shield-hit cap with the same construction was measured at twice the texel times the tint, so the ring is likely the same. Bench (#1772): one frame of a ring of known colour. STA64 keeps its interim gain until then.

## Follow-ups

- [ ] `fireArc`: the original tests the three-dimensional angle with a strict comparison; STA64 tests a flat angle with `>=` (a target at the same spot also passes a closed arc). Roots' rear-arc flag stays open (#1770).
- [ ] `drainRate` (shield inversion): the original drains only while the target's shields cover the whole tick's amount and ends the beam otherwise; STA64 drains what is left.
- [x] `impulseSpeed` of zero or less with a positive `combatSpeed`: the original gives the craft a control capped at no speed (its turning in that state is not traced); STA64 keeps it static. (accepted: Edge case with nonpositive impulseSpeed)
- [ ] Classic value rules cover the keys read through the content reader's number, flag and text accessors. Keys read straight from the parsed file (class labels, several list and table keys, some FO hook keys) keep the lenient reading; move them over key by key. Under the classic rules a string value also carries trailing blanks and comments in the original (no comment stripping); STA64 strips `//` comments first.
- [x] Races (#1793): the engines build a placeholder race with root values for a missing `race#` entry or a race file without `name`, resolve a unit without `race` to it, and look races up by exact case with the first match winning. STA64 skips such entries and folds case. Dormant in every shipped install; the change touches every race-name lookup. (accepted: Dormant in every shipped install)
- [ ] Roots selection (#1787): the Fleet Operations hooks let an idle producer station join a non-empty selection by Shift-click (a busy one is refused); STA64 refuses every station in all three profiles. Whether a busy hardpoint yard drops out of a Roots selection is a bench item (#1772). An authored empty `buildHardpoint` is probably non-null in the engine (inferred); STA64 needs a non-empty value. (bench: Roots: busy hardpoint yard and Shift-click: bench #1772)
- [ ] Roots `repairSide` (side finding of #1787): Roots also writes that default into another shipyard field (its meaning not established); what that changes is open. (fix: Confirmed: Roots' shipyard prototype writes the stock default side into a different field, so the prototype's `repairSide` stays zero, and a yard (or starbase, which shares that prototype) whose ODF chain never sets `repairSide` gets side 0 rather than the stock default. A class still inherits a value its parent ODF sets. STA64 should use side 0 as the Roots default; read from the executable, static)
- [ ] `crewCost` is a whole number in every engine (fraction dropped), and the absent `maximumCrew` takes it; STA64 keeps a fractional `crewCost`.
