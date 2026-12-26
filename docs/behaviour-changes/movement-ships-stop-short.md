# PR #2842: Ships no longer stop short in a harmful nebula or while filing in

Evidence grade: both are STA64's own rules (the stuck-order watch, and what a follower does when its formation dissolves); not measured in the originals.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| stuck-order watch, on a way through several cells of a harmful nebula | all with path planning | the way left was past the end of the number type and read the same every tick: after 20 s the ship was sent another way round, after 60 s its order ended, though it flew normally | the way left is counted in whole units in a wide enough integer; a ship that really does not get on is still sent another way after 20 s and its order still ends after 60 s | no ship loses an order it is carrying out |
| a follower within 700 units of the destination and still under way when its formation dissolves | all | it kept the target it had at that moment, often a point on the leader's track, and stopped there, up to 700 units short; several could stop on the same point | it flies on to its own place beside the leader, on the map; one at rest there stays, and one already on its next, queued order keeps it | no ship stops short of its place |
| a follower that already flies its next, queued order when its formation dissolves, more than 700 units from the first destination | all | it was sent back to its place at the first destination and lost the queued order | it keeps the queued order when its leader is on it too | no order is lost |
