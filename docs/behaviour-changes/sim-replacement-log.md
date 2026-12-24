# PR #2643: The Admiral's Log follows a ship that changes class

Evidence grade: read from the executables (stock Armada II, Fleet Operations 3.x and 4.0, Roots; the log's own routines are the same in all four) and the three Fleet Operations hooks, static, with synthetic regression tests. Nothing was measured in a running game. The class change on capture is STA64's own rule.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `replacementRegisterAsNew = 0` | FO3, FO4, Roots | the old ship was listed as recycled, the new one as a ship that entered the fleet | one entry goes on, with the class it was opened with; later kills and the loss count for that class | the hooks give the first result the old entry |
| `replacementRegisterAsNew` 1 or absent, and every further result | FO3, FO4, Roots | as above, and not counted as built | a new entry that counts as built (also in the military score); the old entry stays without an end | the hooks register the result and write nothing to the old entry; the engine counts entries |
| `replacementCreationType` | FO3, FO4, Roots | only 1 was told apart, in the vessel log palette, also where the old entry goes on | the new entry's line: built, evolved, joined, separated, or none for taken and assimilated; unused where the old entry goes on | the engine's own table of texts |
| rank promotion, `Entity:replace` of a ship or station by another | FO3, FO4, Roots | recycled, and a new ship | the entry goes on; the vessel log palette lists the change as well | the hooks' shared routine asks for it |
| evolving, joining, separating | A2, FO3, FO4, Roots | recycled, and a new ship; joined and separated ships were not counted as built | the old entries end and the new ones begin with the same word, and the new ships count as built | the engine writes both |
| change of class on capture (owner variants) | all with such a mod | recycled, and a new ship | the entry goes on | STA64's own rule: it is the same ship |
| a replacement that warps in and is not admitted | FO3, FO4, Roots | recycled | its entry has no end | the hooks only remove it |
| a result that is neither ship nor station | FO3, FO4, Roots | a row in the vessel log palette | none | only craft have entries |

A saved replacement row now holds the entry's class and the origin; the content hash of a weapon with `replacementCreationType` 2 to 5 changes.
