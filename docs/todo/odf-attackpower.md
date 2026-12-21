# attackPower scores targets per game (#2404)

## Follow-ups

- [x] Target candidates, every Armada II profile: the engine takes candidates within its scan radius by the 3D centre distance; STA64 tests the distance on the map plane (`targeting::best`, `targeting::nearest`). Units off the plane can differ.
- [x] Idle fire, every Armada II profile: the engine keeps the best-scoring candidate in its scan radius even when it is out of weapon range, so a better target just out of reach can hold an idle craft's fire while a worse one sits in reach (read from the executable, not measured); STA64 picks only within weapon reach.
- [x] Fleet Operations 3.x, 4 and Roots: the hooks' AI threat-map weight of `attackPower` (maximum hull plus maximum shields, times the value) waits for the computer player's threat assessment (#2050). Done on the computer player's strategic map (`sta_ai` skirmish/strategic_map.rs, strategic planner part 2); the goals that read the threat follow in part 3.
