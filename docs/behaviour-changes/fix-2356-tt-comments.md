# PR #2359: Technology trees: exclude inline hash comments from TT build rules

Evidence grade: Technology Trees, Commenting, guide p. 85 and synthetic player and AI checks. Original-engine comparison pending.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| TT hash comments | all text tree readers | comment tokens could be additional prerequisites or part of an include name | end the row at a comment while retaining leading includes and delimited paths | keep documented annotations out of construction rules |
