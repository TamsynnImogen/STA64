# PR #2843: A ship just inside the end of its formation move no longer stops at a point just outside

Evidence grade: STA64's own rule (what a follower does when its formation dissolves); not measured in the originals.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a follower within 700 units of the destination when its formation dissolves, bound for a point on the way that lies just farther than 700 from it | all | the point was taken for the ship's next, queued order: it flew there and stopped short of its place | a point within 700 units of the ship itself is still one on the way, and the ship flies on to its place | no ship stops short of its place |
