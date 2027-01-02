# Move orders take a goal height (PR #2014)

## Follow-ups

- [ ] Order point, where mode 1 (the shipped Fleet Operations 3.x and 4.0 value): the original's tactical camera point of interest is stood in for by the orbit camera's look-at height; what height it gives in ordinary play is a bench question (#2948).
- [x] Order point, where mode 3: the craft's path end is stood in for by the destination the client last ordered; the sim's view carries no path. (accepted: Path end stood in by last ordered destination; interim with no visible effect)
- [ ] Order point: the posts with the grid off (grid mode "none") and the posts of every visible unit in grid mode 1 are not drawn; only the hovered unit's post is (bench #2946). (bench: A2: posts with the grid off and posts of every visible unit in grid mode 1 are drawn by the original (bench #2946 pending). Bench question: in grid modes none and 1, which units show a height post?)
- [ ] Tab waypoints: a path laid under an armed command other than Patrol (the originals send the path with the current cursor action when the key is let go: attack at a point, guard and the like; read from the Armada II executable, static) is not modelled: the command button still cancels the armed command there, and the sim queues moves only. An armed Patrol takes the path in every game profile but STA64's own.

## Review follow-ups

- [x] Order point: with a combat floor or ceiling entry absent from the header, use the Armada II executable's own default in the Armada II family (named constants, read from the executable, static). (fix: The Armada II family has its own executable defaults for all six combat floor and ceiling entries (plain, shallow and deep pairs); with an entry absent from the header, use the Armada II default, not Armada I's; read from the executable, static) (build-ready: A2, FO 3.x, FO 4, Roots: built-in defaults for all six combat floor/ceiling entries (plain, shallow, deep pairs) apply when the header lacks an entry; take them as named constants (executable, static). A1: its own built-in plain pair (executable, static), as STA64 already has)
