# PR #2269: Render: attach Stock hull sparks and beam hits to interpolated ship poses

Evidence grade: Not measured on the original. Tester report and synthetic movement, rotation and target removal.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Hull impact frame | Stock | tick and visual positions mixed | interpolated local contact | avoid drift and double application of visual offsets |
