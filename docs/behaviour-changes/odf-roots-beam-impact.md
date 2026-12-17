# PR #2184: Roots keys: beneficial beams draw no hull impact, as in the original

Evidence grade: read from the executable, static (stock Armada II). The Fleet Operations builds and Roots follow because no hook patch of the
beam routine was found (derived). Native is STA64's choice: it follows the Armada II family. Armada I keeps its drawing (its own two readers of the key are not followed yet).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `beneficial` on a beam, target with no shield up | A2; FO and Roots (no hook patch found, derived); Native (STA64's choice: follows A2); Stock look | the beam's impact particle was drawn on the target's hull like any beam's | no impact particle; the beam and its muzzle flare are drawn as before | the beam's update skips the hull impact path for a beneficial beam when the target has no shield up |
