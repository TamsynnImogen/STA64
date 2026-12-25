# PR #2793: A formation follower at rest in its place ends its move

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A formation follower without a goal within `tooCloseToTurn` of its place, its leader arrived, while other members are still under way | all | it was sent to its place again and ended that move at once, over and over: it stood still, but its order never ended, and the stuck-order watch started over each time | it has arrived | as the original (Armada II family: read from the executable, static); Armada I: STA64's own choice, not measured |
