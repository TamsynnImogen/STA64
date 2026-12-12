# PR #1857: Resolve the self-destruct effect with the blast

Evidence grade: static default in #1786 and existing simulation rule. No runtime comparison.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Absent `selfDestruct` on a unit with a self-destruct weapon | Armada I, Armada II and Fleet Operations | The client fell back to the ordinary death effect. | Stock art and associated explosion audio resolve the same default as the blast when available. | The default definition was used for simulation only. Native and explicit overrides are preserved. |
