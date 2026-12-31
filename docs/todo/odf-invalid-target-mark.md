# The invalid-target mark (forceInvalidateTarget, lodShift) per game (PR #2247)

## Needs your check

- [?] Fleet Operations hooks: whether the hook's toggle-weapon class (the Roots holding and tractor weapons) fires through the engine's commanded-special path, so that the cast-time mark and the follow-up order apply. Bench checklist #2946.

## Follow-ups

- [x] Stock Armada II: the target of a commanded special is marked as soon as the cast was tried, whether it took or not (read from the executable, static). STA64 marks only a cast that took. (done: branch `fix/weapon-targets`; an order spent on a weapon that is not ready and a switch-off mark too, in every Armada II profile, whose engines share the routine)
- [ ] Fleet Operations hooks: a held special in reach whose `validTargets` leaves its target out is tried again on every update in the original and so marks the target each time (derived from the same routine); STA64 keeps the order and marks nothing.
- [ ] Every new order that names a craft or station clears the ordering side's mark on it in the original; STA64 clears it for attack and special orders only (not transport, guard, repair or decommission orders).
- [ ] The same per-side mask also carries the transporter's boarding target and the Fleet Operations hooks' class key `invalidAsTarget` (a mark for every side on every update); neither uses the mask in STA64 yet.
- [x] An attack an idle craft took up by its own pick is kept as an attack row; if its target is marked for its side afterwards, the craft holds fire at it, where the engine's idle craft picks again every update and fires at another enemy. (An idle craft answering an attacker, own or an ally's, gives itself an attack order on it as the engine does, so holding fire at it while it is marked matches.) (done: branch `fix/weapon-targets`, `Sim::own_picks_leave_marked_enemies`; with no other enemy in its scan radius it stays on the marked one and holds its fire)
- [x] An idle craft's answer to an attacker is an attack order in the engine, which clears its side's mark on the attacker for one volley; STA64's answer sets the attack without that clear, so the volley is missing while the attacker is marked. (done: branch `fix/weapon-targets`, `Sim::answer_attacker`)
- [ ] Sustained beams other than holding and tractor beams (the bore, the stock beams): whether each update also counts as an enemy hit on the target is not traced; STA64 counts only holding and tractor beams.
- [x] A holding or tractor beam whose ordnance sets the Fleet Operations hooks' `registerTargetHit = 0` does not stamp its target's last enemy hit in STA64, as for any hit of such ordnance; whether the hook also leaves the engine's last-hit time alone on the beam's per-update hit (and so the Roots keep window) is not traced. (done: traced, the hooks replace that call too, so STA64 matches; read from the hooks, static)
- [x] The engine's per-update beam hit also notes the attacker as the target's last attacker and sends the distress call; STA64's beam stamp sets only the last enemy-hit time, not the attacker the assist answers. (done: branch `fix/weapon-targets`: the attacker is noted, so the held craft and its idle allies answer it)
- [ ] The distress call of a computer player's held craft: the computer player reads hits from events (`sta_ai`, `skirmish/distress.rs`), and a beam that is held raises none after its start; it needs the holder in the view.
