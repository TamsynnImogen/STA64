# Roots leftovers: special buttons, hotkeys, avoidance and beneficial specials (PR #2303)

## Needs your check

- [?] `toggle`, Armada II family: the engine drops a switch-off while the weapon's shot timer still runs, so a repeat ordered soon after a toggled special that needs a target went on leaves it on in reach, and out of reach switches it off on arrival instead of on at the new target; STA64 switches off at once. Which STA64 timer matches the weapon's shot timer is not established. Bench (#1772): order a tractor beam at a target, then at once at another in reach: does the beam stay on the first?

## Follow-ups

- [ ] `beneficial`, commanded special: keep the last commanded special's `beneficial` per craft and apply the target test to a later attack order's target (see `docs/todo/odf-roots-target-score.md`); needs new saved per-craft state (#2049).
- [ ] `avoidanceClass`, guard order: the guard's station rule is now read (an offset taken where the guard stood when ordered, read in the ward's facing frame and anchored on the ward's goal while it moves, kept only while no enemy is chosen and the guard is near its far point; the Roots engine adds a visibility check on the ward). Replace STA64's own guard station with it and run the follow branch on that point (#2233).
