# PR #2952: A ship on its way to a repair yard no longer stands still for good

Evidence grade: STA64's own rule. In the originals a ship on such a trip flies on until it is there or gets another order (stock Armada II, read from the executable, static).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Stuck-order watch: a ship in a repair yard's line | all | Never watched, also far from the yard: one that got no nearer stood there for good, still in line | Watched like any move while it is the first in line or on its way to its place: after 10 seconds without headway it may leave a pocket between stations over them, after 20 it plans another way, 40 seconds later the trip ends, but only that of the first in line: one behind it keeps its place until its turn comes. A ship behind the first that is about as near to its place as the line lets it be, the first while a repaired ship is still leaving or the yard itself is held by a special, and one on the dock motion wait and are not watched | A ship that cannot get to its yard should try something else, and then be free |
| A repair trip that ends this way | all | - | The ship leaves the yard's line, and its player is told as when an order falls short; a computer player's ship tells nobody | The line would set its goal again |
| Computer player's ships that go to repair of their own accord | the Armada II family; Armada I while attacking | - | A yard the ship did not get to is left out until the ship is 400 units from where it stood, or for two minutes; it takes another yard, or in Fleet Operations and Roots the spot at its base | As damaged as before, it would join the same line again at once |
