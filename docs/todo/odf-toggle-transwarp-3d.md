# Toggle repeats out of reach and the transwarp drive's 3-D front

## Follow-ups

- [ ] A transwarp gate weapon that leaves `needTarget` out: read the gate weapon class's own default (static) and let a targeted repeat close the open gate if that default is on; STA64 refuses the order (INTERIM in `a2_toggle_refire`).
- [ ] `toggle` targeted repeat on a fusion: the engine flips an active fusion off in reach whatever `toggle` says; STA64's fusion is an untargeted cast, so a targeted repeat does not reach it. Model it once a targeted fusing weapon exists in STA64.
- [x] `toggle` targeted repeat in reach (at the order and on arrival of a held one): STA64 spends the order as a switch-off without the trigger's own refusals (weapons off or held, a cloak that does not let it fire), where the engine's trigger refuses and keeps the order (executable, static). Ask `a2_trigger_allows` on that path in `order_a2_special` (review of #2528). (done: `odf/toggle-cooldown`, `order_a2_special`; test `a_toggle_repeat_in_reach_refused_by_the_trigger_is_kept`)
