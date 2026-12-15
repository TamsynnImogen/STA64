# PR #2087: Resolve the default construction worker model from mounted content

Evidence grade: static Armada I and Armada II rig readers. The Fleet Operations inventory attributes this lookup to the host. No original-engine timings or visuals measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Missing workerBeeName with numberOfWorkerBees set on a construction rig | A1, A2, FO3, FO4, Roots | No model | Resolve the class default from the player's installation | Both hosts select a fixed entry for the rig |
| Explicit or inherited name, disabled model, other classes, Native | All | Existing model choice | Unchanged | Omission alone selects the default on legacy rigs |
