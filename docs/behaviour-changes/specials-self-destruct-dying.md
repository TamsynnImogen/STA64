# PR #2652: a self-destruct ends in the dying phase in Fleet Operations and Roots

Evidence grade: read from the executables and the hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| end of a self-destruct countdown on a craft or station | FO3, FO4, Roots | removed at once, blast on the same tick | enters the dying phase as after a lethal hit; removed, with its blast, when the phase ends | the countdown calls the same destroy step as a lethal hit, and the hooks leave it alone; Armada I and II already did this |
| `destroyed*Cost` of a craft that destroys itself | FO3, FO4, Roots | charged at its removal | charged when the dying phase starts, once | the charge belongs to the destroy step |
| self-destruct of a freighter with latinum aboard | FO3, FO4, Roots | two blasts, the self-destruct's and the load's | the load's alone | the load's explosion replaces the craft's, as in stock Armada II |
