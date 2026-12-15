# PR #2069: Let ships leave large round stations after hull contact

Evidence grade: reproduced in STA64 with synthetic units and the Native Testbed. No original-engine behaviour is inferred.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Local steering at a round obstacle | All using shared avoidance | A detour could point through the obstacle at contact, clipping every step to zero | Within the steering margin, keep the sideways lead and move an inward aim point onto the outer tangent | A constructor can leave a completed yard for its next site without cancelling and reissuing the paid order |
