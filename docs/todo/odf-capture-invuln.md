# Capture: FO boarding invulnerability and starbase capture vision (PR #2505)

## Needs your check

- [?] Capture invulnerability: the remodulation bubble on a craft a Fleet Operations boarding effect's party takes, against the original (the rule is read statically and complete; low value); bench checklist #1772.

## Follow-ups

- [ ] Roots: the capture bubble, like every remodulation bubble, should be drawn at `shieldScale` times the drawn scale (rescale on); the bubble draw does not scale yet (left to the separate `shieldScale` render work).
- [ ] A remodulation special cast while a remodulation-type invulnerability already runs gets no time in the original (the timed invulnerability constructor zeroes it); STA64 still runs both, so the later end wins. Pre-existing for stacked remodulations; it now also applies to a remodulation cast on a craft freshly captured by a Fleet Operations boarding party.
- [ ] Starbase capture view: the original's view mask recompute is read for the capturing player; whether that player's allies also see through it is not read. STA64 gives it to the capturing player only.
- [ ] Armada I: what a starbase capture by boarders gives is not compared; STA64 leaves Armada I unchanged.
