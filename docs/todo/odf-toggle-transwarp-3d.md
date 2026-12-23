# Toggle repeats out of reach and the transwarp drive's 3-D front

## Needs your check

- [?] Transwarp drive (#1772): in stock Armada II, fire a transwarp drive from a craft climbing or diving toward a point at another height: during the charge the craft should head up or down along its nose toward the point `initialDistance` ahead, not level. STA64 now does this (read from the executable, static).
- [?] `toggle` (#1772): in stock Armada II, switch a toggled beam on and, within its reload, order it at a target out of its reach: the craft should close in and, on arrival, switch the beam off (or leave it on if the reload still runs), not fire at the new target.

## Follow-ups

- [ ] `toggle` targeted repeat on an open gate: the gate closes when the generator's `needTarget` is set; stock gate files leave it unset and the gate class's default for it is not read, so whether a stock gate closes on a targeted repeat is open. STA64 keeps refusing the order.
- [ ] `toggle` targeted repeat on a fusion: the engine flips an active fusion off in reach whatever `toggle` says; STA64's fusion is an untargeted cast, so a targeted repeat does not reach it. Model it once a targeted fusing weapon exists in STA64.
- [ ] Held special orders out of reach in general (not a toggle repeat): STA64 holds one only while the special is ready now, where the order path asks no readiness and keeps it (executable, static). Hold it whatever the readiness, as the toggle repeat now does, after checking the AI and follow-up paths that rely on the current test.
- [x] `toggle` targeted repeat in reach (at the order and on arrival of a held one): STA64 spends the order as a switch-off without the trigger's own refusals (weapons off or held, a cloak that does not let it fire), where the engine's trigger refuses and keeps the order (executable, static). Ask `a2_trigger_allows` on that path in `order_a2_special` (review of #2528). (done: `odf/toggle-cooldown`, `order_a2_special`; test `a_toggle_repeat_in_reach_refused_by_the_trigger_is_kept`)
