# PR #2688: A ship stuck beside its place in a formation is noticed

Evidence grade: not measured (STA64's own rule; the originals' end of a stuck follower was not measured).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Stuck-order watch: formation followers | all with formation moves | A follower was never watched. One that could not reach its place after the leader had arrived kept its order for good, without a message, when the formation was too wide to dissolve | Once the leader has arrived the follower is watched like any ship: after 20 s with no headway it leaves the formation and flies on by itself; after a further 40 s its order ends as blocked | No ship may stay stuck unnoticed |
| Stuck-order watch: a follower on its own way back to its place (ADR 0011 G6) | all with formation moves | When the watch ended its order after the leader had arrived, it got the same order again on the next tick, and so on for ever | It leaves the formation and its order ends once | As above |
