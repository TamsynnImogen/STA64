# PR #1809: Keep absent ODF keys out of game filters

Evidence grade: measured in STA64's generator with authored rows and the committed scan.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| ODF table game filter | All legacy profiles | An ignored entry could show `x` and appear in the game filter when presence was absent or uncertain. | Only a confirmed present key can show `x`. The support record keeps its ignored profiles. | The game columns describe presence as well as effect. |
