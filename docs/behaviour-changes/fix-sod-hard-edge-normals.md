# PR #NNNN: SOD normals keep the exporter's hard edges

Evidence grade: measured (installed models' topology); the engine's own normal generation not read.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| SOD vertex normals (the files store none) | all | face normals summed over every corner with the same coordinates, which welded split positions together and rounded hard edges | summed per position index of the file: corners sharing an index are smoothed, a position split into two indices keeps a hard edge | exporters split positions at hard edges; welding by coordinate undid them (soft wing edges reported in alpha feedback) |
