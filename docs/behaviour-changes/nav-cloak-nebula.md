# PR #0000: Pathfinding: cloaked ships keep out of nebulae that decloak them

Evidence grade: not measured (STA64's own planner rule).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Route cost of a nebula with `disableCloak` for a cloaked or engaging craft | all | Costed by time like for any craft (open space when it does not slow), so a cloaked craft flew through and lost its cloak | Costed as danger over its radius times `NEBULAE_PATHING_SAFETY_COEFFICIENT` for a craft that is cloaked or engaging, or in a group with such a member: gone round where a way round exists, else crossed by the shortest stretch; a goal inside it is still reached. Uncloaked craft and declared costs unchanged | Cedric's request (2026-12-21); STA64's own planner rule (ADR 0011 G15 amendment), not a measurement of the originals |
