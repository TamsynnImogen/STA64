# Computer players: build plans

## Needs your check

- [?] A skirmish of several computer players in Armada II, Fleet Operations and Roots: each still builds without a long pause for half an hour, has the freighters its plan lists, and goes on after its freighters were shot down. Compare the opening with the original: freighters come later than before where the list puts other things first.

## Follow-ups

- [ ] Armada I: how its computer player decides on freighters is not read. It keeps three of them in a skirmish and `min_resource_force` of them in a mission, where that key means the ships assigned to a resource goal.
- [ ] Armada II family: the original skips the economy rows of a build list (mining stations, freighters, trade ships, trading stations, colonies, recycling) in a match with unlimited resources (read from the executable, static). STA64 has no such match option; the rule belongs to it.
- [ ] Armada II family: the cap of twelve freighters is STA64's own. It can go once `m_techLevel` and the number of orders per row (`m_buildMAX`) are honoured, which bound long lists in the original.
- [ ] Fleet Operations hooks: the use of a hook weapon takes every resource of its cost, also one the race does not use, and a replacement weapon of Fleet Operations 4 and Roots takes it down to zero without asking for it (read from the hooks, static). STA64 charges nothing for a resource the race does not use (`Economy::weapon_cost`).
- [ ] Fleet Operations 4 and Roots: the button of a replacement weapon shows its cost truncated to whole numbers (`replacement_cost` in `sta64_ui`), while the use now takes the exact amount. What the original shows is not read.
