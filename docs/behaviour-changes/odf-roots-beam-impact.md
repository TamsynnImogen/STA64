# PR #2184: Roots keys: beneficial beams draw no hull impact, as in the original

Evidence grade: read from the executable, static (stock Armada II; the Fleet Operations builds and Roots run the
same beam routine unchanged). Armada I keeps its drawing (its own two readers of the key are not followed yet).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `beneficial` on a beam, target with no shield up | A2, FO, Roots, Native (Stock look) | the beam's impact particle was drawn on the target's hull like any beam's | no impact particle; the beam and its muzzle flare are drawn as before | the beam's update skips the hull impact path for a beneficial beam when the target has no shield up |
