# PR #0: Computer players cloak and keep formation

Armada II family. Evidence grade for every row unless it says otherwise: read from the executables, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `EASY_AI_CLOAK_PERCENT`, `MEDIUM_AI_CLOAK_PERCENT`, `HARD_AI_CLOAK_PERCENT`, `cfg_MIN_MOVE_DISTANCE_FOR_CLOAK` | A2, FO3, FO4, Roots | not read; a computer's craft never cloaked for a move | a craft sent farther than the distance cloaks by the chance of its player's level, unless an enemy hit it within a second (Roots: three) | the engines' own rule |
| Scout order | A2, FO3, FO4, Roots | every craft that can cloaks | a computer's craft by the same chance; a human player's stays as it is | only the computer's routine cloaks |
| Formation behind a cloaked leader | A2, FO3, FO4, Roots | followers stay visible | a computer's followers cloak too | as above |
| Cloaked computer craft on a move, itself or an ally in scanner range under attack | Roots | stays cloaked | decloaks | Roots' own change |
| Attack without a target, fully cloaked | Roots | stays cloaked and does not fire | decloaks | Roots does not ask for a target; the other games do and keep the old rule |
| Attack without a target, fully cloaked, of a computer player's craft that has picked an enemy | A2, FO3, FO4 | stays cloaked beside it and does not fire | decloaks and fires | ours: it stood beside its enemy for minutes |
| Recloak wait of a Fleet Operations cloak that takes weapons and shields | FO3, FO4, Roots | applies to everyone | not to a computer's craft | the hooks leave it out |
| Fleets of a computer player | A2, FO3, FO4, Roots | ships move one by one to the same point | they fly in formation, at warp too: sieges in formation file 1, the others in 2 (without a file, 2 is the built-in X) | the engines' formation numbers |
| Spotter of a siege | A2, FO3, FO4, Roots | flies visibly | cloaks if it can, and goes to green alert | as the engines do |
| Ship that repairs another, its fleet under attack | A2, FO3, FO4, Roots | sent to defend | stays at its repair | as the engines do |
| Escort goal | A2, FO3, FO4, Roots | the ships guard the escorted craft | they fly to where it is, each time the goal is carried out | the engines give a plain move |
| All-out attack | A2, FO3, FO4, Roots | takes enemies in sight | also the enemy stations seen at some time | as the engines do |
| Order of a formation's leader given up as stuck | all | the computer player forgets the leader's order only | that of every member, so all are sent again | STA64's own watch |
| `SetStayInFormationWhileMoving`, a fleet sent at warp | A2, FO3, FO4, Roots | ignored at warp | followed | as for a plain move |
