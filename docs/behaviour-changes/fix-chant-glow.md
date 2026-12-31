# PR #0000: Ships under a chant glow

Read from the executables, static, in all five games (the Fleet Operations 3 and 4 engines run the Armada II routines
unchanged, their hooks patch none of them); the node's colour is read from data. Stock look only.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| glow of a craft held by a `deathchant` | A1, A2, FO3, FO4, Roots | nothing drawn | the engine's fixed chant sprite node, in the node's colour, at the size and place of the transport glow, from the chant's start to its end; a black node (Fleet Operations 3 and 4) shows nothing | the chant's effect fills the object's one billboard slot, which the object's own drawing shows |
| `turnModifier` = 99 | Roots | ignored | that chant puts no glow on its craft | the Roots effect compares the stored factor before it fills the slot |
| overlapping chants | A1, A2, FO3, FO4, Roots | nothing drawn | the end of any one puts the glow out, also while another runs | each effect's end empties the slot, and only a start fills it |
| a second chant of the same weapon on one craft | all | lengthened the first | runs beside it with its own end; the factors last exactly as long as before | each hit makes an effect of its own |
