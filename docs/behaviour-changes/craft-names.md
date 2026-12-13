# PR #1904: Ship names are drawn by the simulation as in the originals

Evidence grade for every row: read from the executable, static (the stock Armada II routine;
the Fleet Operations builds and Roots run it unchanged; Armada I has the same shape, not traced
in detail).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `possibleCraftNames` draw | all | a cosmetic client-side hash of the entity id picked the name; no random draw | the simulation draws the row from its random sequence when the craft is created, and saves it | the engine draws the index from the sim's random sequence |
| a drawn name in use | all | two craft of a class could share a name with no mark | a craft that is not a hero takes the first name no live craft of its class carries; only when every name is carried does the draw stand | the engine's first-unused search |
| `isHero` craft | all | named like any other craft | keeps the drawn name even when it is in use | the engine skips the search for heroes |
| repeated name | all | no suffix | a name carried by n live craft of the class gives the next one the suffix `-A`, `-B`, ... (n-th letter, wrapping after Z) | the engine's use counter and suffix |
| name counter | all | none | one counter per class and name across every seat; it falls when a craft is removed | the engine's per-class counter, decremented by the destructor |
| random sequence | all | not drawn for names | one draw per created craft of a class with names: every game's random sequence and digests move; replay format 39, snapshot format 121 | the draw is sim state |
| blank entry in `possibleCraftNames` | all | the hash could not pick it | drawn and searched like any other entry; a craft that takes it carries no name and shows its type caption | the engine's list reader keeps empty entries and the draw is over the whole list |
| craft with no `possibleCraftNames` | all | the type caption | the type caption, no draw | the engine draws only for a non-empty list |
