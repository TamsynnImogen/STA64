# Escape always opens the in-game menu (`fix/escape-opens-menu`)

## Needs your check

- [?] In a match, arm Attack (key or button), press Escape once: the menu opens. Return to the game: the attack cursor is still there, a left click attacks, a right click cancels. The same with a station being placed: its ghost is still there.
- [?] Open a map with two sides in the map editor, play it, let one side lose everything, press Escape: the menu opens.

## Follow-ups

- [ ] Bench, stock Armada II or Roots: arm a command, open the menu with Escape and return. Is the command still armed? STA64 keeps it; for the original that is inferred from a static reading. The same for a placement and for an open build page.
- [ ] Armada I: its own menu key (Ctrl-X) is still not wired; Escape and the MENU button open the menu. Continues the cinematic window line in `docs/todo/check-2026-11-14-15-merges.md`.
- [ ] Armada I: Escape does nothing in a match of the original; STA64 opens the menu. Once accepted, it needs a row in `docs/DIFFERENCES.md`.
- [ ] A move path laid with the waypoint key held has the same flaw at a cutscene: let go while it runs, the path goes out afterwards (read in the code, not run). The menu drops the points.
