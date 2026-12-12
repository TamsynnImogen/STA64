# PR #1811: Freighters mine at the node's rate, one pool per resource on a node, holds per resource

Evidence grade for every row: read from the executables, static (stock Armada II's freighter,
resource-node and mining-beam routines; the Dominion War and Evolution engines and the Roots engine
leave them unchanged and no hook names these keys; Armada I has none of the keys). Not measured in
game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| freighter mining rate | Sta2Classic, Fo3, FleetOps4, Fo4 | 15 a second, or the freighter ODF's own `miningRate` | the resource node's `miningRate` (10 when the node has none) times the freighter race's `miningRateModifier` (1 when the race has none) | the freighter class reads no rate; the mining beam mines at the node's rate times the race factor |
| freighter `miningRate` | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | read as the freighter's rate | ignored (Native still reads it) | no original reads the key on a freighter; Armada I has no such key |
| several `amt<resource>` on one node | every profile (only nodes with several amounts) | the node held one amount: the first resource with an amount | one pool per resource; a freighter keeps the resource it carries while the node has it, else takes the first in slot order the node still has and it can carry | the engine keeps one amount per resource on a node and picks the freighter's resource in this order; it tests the freighter's `resourcesCanHandle`, where STA64 tests a hold above zero (and `resourcesCanHandle` under Sta2Classic), the same choice on the shipped data |
| freighter hold of zero or absent (`max<resource>`) | Sta2Classic, Fo3, FleetOps4, Fo4 | dilithium: 150; other resources: the dilithium hold | the freighter cannot carry that resource: the node does not offer it, a Mine order on a node with nothing else for it is refused | the hold is read per resource with root 0; space left 0 means nothing can be loaded (that the node is not offered and the order is refused is STA64's: the engine's choice reads `resourcesCanHandle`, not the hold) |
| skirmish AI node choice | every profile | a freighter was sent only to nodes whose own resource it can carry | to any node that gives a resource it can carry (AI state version 3 saves the node definitions; older states fall back to the old choice) | follows the one-pool-per-resource rule |
| snapshot format | every profile | format 119 | format 120 appends the other pools of nodes; older snapshots load with those pools full | new saved state |
| replay format | every profile | format 29 recordings replayed | format 30; format 29 recordings are refused | the new rules change play where the content digest does not move |

What players see in stock games: stock Armada II freighters fill at the node's rate times their
race's factor instead of a flat 15 a second, so trips take longer or shorter per race and per node;
Fleet Operations supply freighters now mine supply from moons that also hold dilithium or
tritanium (before they mined that moon's dilithium into a hold they do not have);
freighters can no longer carry a resource they have no hold for. Computer players send their supply
freighters to shared moons too. A freighter whose resource runs out on its node waits there instead
of flying on.
