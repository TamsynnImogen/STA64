# ODF key files: corrections from the per-game sweep

## Follow-ups

- [x] Fleet Operations 4.0 `drainHullRate` and `drainShieldRate` (live in its weapons) and `drainCrewRate`: the original takes the rate as the total over the effect; STA64 applies it per second for the whole duration. Must-stop for the combat build PR.
- [x] Ion storm `Rotation`: the engine never applies it; STA64 still spins an ion storm in every profile (`render/spin.rs`). Stop the spin; handbook note to follow. Done in odf/i3-flight-model.
- [ ] `collisionRadius`: the AI exclusion of such warships applies in every profile; only the Roots engine has that gate (a low-byte test of the float). Must-stop: gate it to Roots.
- [x] `showChoiceDialog`: acted on in the Armada I and II profiles, which do not read it. Must-stop: gate on the Fleet Operations hooks (gated, `docs/todo/odf-r3-tech-level.md`).
- [x] `buildItem#Provided` and `buildItem#Availability`: STA64 uses them as an availability hint in the Armada I and II profiles, which do not read them (dormant). Must-stop: gate on the Fleet Operations hooks; then implement the original grant on research-station completion (done; follow-ups in `docs/todo/odf-r3-tech-level.md`).
- [x] `#TypeAllowed`: zero or absent must mean no limit, a negative value blocks the type (dormant).
- [ ] `requiredDilithium`, `requiredLatinum`, `requiredMetal`, `requiredBiomatter`: Fleet Operations 3.x checks them after the cost check and spends nothing (missing, dormant); the later hooks never gate on them.
- [x] `toggle`: STA64 does not read it and always treats point defence as a toggle; read the key (some weapon classes force it) and check the Roots base point defence on the bench (read and applied to point defence; the bench check and the other specials are in `docs/todo/odf-r6-toggle-turntofire.md`).
- [x] `techFile#`: the original uses the tech-level tree in skirmish and network games and ignores the map's tree there; STA64 has no tech-level choice (the rule is in; the set-up control is a follow-up in `docs/todo/odf-r3-tech-level.md`).
- [x] `label`: script-created objects of a class with a label must get that label (built objects: `docs/todo/odf-r3-tech-level.md`).
- [ ] `superUnits#`: the Armada I super start mode is missing.
- [ ] `module#ButtonTooltip`: string-table references are shown as raw text.
- [x] `directorRadiusScale`, `nebulaID`: Armada I has no reader for these; STA64 has no profile gate for it yet, so the key files do not list Armada I as ignored. (`forwardControlDistance` and `backwardAccel` list it since odf/i3-flight-model: Armada I flies a model that reads neither.) (accepted: key files lack A1 ignored grade only; no profile gate yet; no visible effect)
- [ ] `eventSelectAfterCombat`: the after-combat timer starts on firing too, is not reset by cloaking, and enemies around the unit are not tracked.
- [ ] `systemicon_default` and `curSpecialEnergy` need a bench check: the first as a fallback name in the hooks' interface config, the second for a consumer.
- [ ] Fleet Operations 3.x hook: confirm nothing reads `replacementUseLabelAsClass` (it stores it at the same field; one other compare on that field in the hook was not identified). (settled: `renderIgnoreCameraDistance` has a consumer: in the main object draw pass, an object whose class sets it is drawn even when the engine's camera-distance cut-off would skip it (only hidden objects stay undrawn); STA64 should honour it in the Fleet Operations 4.0 and Roots profiles. `replacementUseLabelAsClass`: the hook stores it on the replacement weapon class and nothing reads that field, so it has no effect; mark those profiles ignored; read from the executable, static)
- [ ] `ignoreSameClass` and the replace weapon class: STA64 runs replace weapons in the Armada I and II profiles, whose engines have no such class. Must-stop: gate the class on the Fleet Operations hooks.
- [ ] `requiredCrew`: the Fleet Operations 3.x crew check is missing (dormant); the Roots flag rule needs a bench run before it is implemented.
- [ ] The Fleet Operations 3.x hook's use of these keys (gate or tooltip) was not re-checked here. (settled: In the Fleet Operations 4.0 and Roots hooks the four `required…` keys are read only into the replacement weapon class, and the only reader is the special-weapon tooltip, which lists them for a replacement weapon (the replacement code itself never checks them). So the tooltip finding is right and "no access" is wrong for 4.0 and Roots: STA64 should show them in that tooltip and must not gate on them in those profiles; read from the executable, static)
- [ ] `lodShift`: the two Roots engine rules (a damage multiplier against low shields and a team-mark gate) are not implemented.
