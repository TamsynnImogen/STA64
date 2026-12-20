# PR #2370: Pathfinding: pass behind moving asteroid fields

Evidence grade: the original's push out of a moving field and the configuration value that keeps its look-ahead off are measured; that Armada I leaves moving fields out of its planner, and that the Armada II family never moves a field, are read from the executable, static. STA64's new rule: not measured (its own improvement, Cedric's decision 2026-12-20).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Craft meeting a moving asteroid field | All (Armada I moves fields a map binds to a belt; the Armada II family reads the binding but never moves them; Native moves them) | Steering left moving fields out; the craft flew into the field, was pushed out every tick and carried along the belt, as in stock Armada I | The craft passes behind the field (its trailing side, chosen from the field's velocity); fields close together, and fields met on the way behind, are gone round as one; it waits and brakes only when passing would arrive no sooner than waiting for the fields to clear its line, or when it cannot outrun the field; a formation's followers wait with its leader where that is safe for them, and otherwise pass on its side | Ships got stuck on moving belts in play; the rule is how a player orders them by hand |
