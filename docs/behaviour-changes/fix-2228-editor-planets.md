# PR #2263: Editor: draw newly placed planets with the map renderer

Evidence grade: Not measured on the original. Tester reproduction and synthetic placement with a pre-existing planet.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| New planet placement | Editable BZN | missing body | map renderer supplies ground and cloud layers | added objects bypass initial map loading |
