# PR #2690: An object with `clearsFog = 0` is hidden from its owner in the fog

Evidence grade: read from the hooks and the executable, static; not measured. The three hooks carry the same rule.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `clearsFog = 0`: the owner's sight of the object | Fleet Operations 3.x and 4.0, Roots | the owner and its allies always saw it | they see it only while another of their units covers the place | the hooks do not add the owner to the teams that see the object |
| its picture, minimap mark, hover, selection and sounds | as above | always there for the owner | gone while the owner does not see it; selected alone, it is deselected; control groups keep it but do not select it | all of them ask the same mask |
| an effect object with the key off, set off in the fog | as above | drawn and heard | neither | as above |
