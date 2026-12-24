# Later: Follow-ups from the mission endings check (#1445, 2026-12-03)

- [ ] Tech assimilation cursor (#1445): the sim refuses a target that may not be decommissioned, but the client cursor does not show the refusal. (build-ready: Armada II, Fleet Operations 3.x, 4.0 and Roots: the decommission row has no refused name, so a refused target falls back to the first row's cursor (executable, static))
- [x] Presentation-only calls taint nothing (#1445, `PRESENTATION_ONLY` in `api/taint.rs`) INTERIM: STA64's own reasoning (a camera shot or a title changes no object); not measured on the original. (accepted: Interim reasoning for presentation-only calls)
- [x] Ending check limits (#1445): an entry sets one flag, so a terminal rule that needs several flags and a unit at a place (a returned ship) is not reached by any single entry; tutorial sequences wait on player actions the headless check does not make. Both are limits of the check, not mission defects. (accepted: Limits of the check tool)
- [x] `A2.RemoveAllObjects` (#1445) is unbound. (done: a2/dll_objects.rs:RemoveAllObjects)
- [x] `A2.RemoveAllCraft` (#1445) is unbound; the original takes a team (-1: any) and a flag that decides whether craft of one class kind go too (read from the executable, static); which kind is not established. A win after it is held back. (done: a2/dll_objects.rs:RemoveAllCraft)
- [x] `A2.DisableSave` / `A2.EnableSave` / `A2.CraftCanRepair` (#1445) are unsupported in tutorial sequences. (done: a2/shared_calls.rs:DisableSave)
