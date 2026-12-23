# PR #2540: warpIn results fly to the weapon's last point under a friendly target

Evidence grade: read from the executable and the Roots hook, static (the 3.x and
Evolution hooks: same rule, inferred from the earlier reading of all three hooks).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `warpIn` destination, order at an object that is no enemy (or an instant activation with no target) | FO3, FO4, Roots | the owner | the weapon's point from its last order at a point, else the owner | an order at an object leaves the weapon's point in place, and the hook reads that point before the owner |
| `warpIn` destination, order at the zero vector | FO3, FO4, Roots | the owner | the owner, and the weapon forgets any earlier point | an order at a point replaces the weapon's point; the hook reads it only when not zero |
