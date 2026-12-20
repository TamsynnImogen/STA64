# The invalid-target mark (forceInvalidateTarget, lodShift) per game (PR #2247)

## Needs your check

- [?] Explicit attack on a target an own beam holds: one volley on the update of the order, then no regular fire while the hold lasts (stock Armada II, Fleet Operations, Roots; read from the executables, static). Bench checklist #1772.
- [?] An idle teammate next to a target its own side holds does not open fire, while another player's ship does. Bench checklist #1772.
- [?] Roots: after a hold ends, teammates go on ignoring the target until the Roots hook's window since the last enemy hit has passed. Bench checklist #1772.
- [?] Roots: a computer player's holding beam with `lodShift` set: its side keeps firing at a target whose crew is above the value, and stops once the crew falls to it. Bench checklist #1772.
- [?] Fleet Operations hooks: whether the hook's toggle-weapon class (the Roots holding and tractor weapons) fires through the engine's commanded-special path, so that the cast-time mark and the follow-up order apply. Bench checklist #1772.

## Follow-ups

- [ ] The engine marks the target of a commanded special before it tests whether the cast took; when it calls that path for a cast that fails is not traced. STA64 marks only a cast that took.
- [ ] Every new order that names a craft or station clears the ordering side's mark on it in the original; STA64 clears it for attack and special orders only (not transport, guard, repair or decommission orders).
- [ ] The same per-side mask also carries the transporter's boarding target and the Fleet Operations hooks' class key `invalidAsTarget` (a mark for every side on every update); neither uses the mask in STA64 yet.
- [ ] Automatic specials with an immediate effect read the computer's threat, shield and distance picks too; which of the filtered or unfiltered picks each reads is not traced, so they still see marked enemies.
- [ ] AI: the computer player's threat assessment leaves marked enemies out of its picks; STA64's computer player has no such assessment to filter (#2050).
- [ ] STA64 ends an attack without a target that finds nothing at all to pick; the engine keeps the attack command, and what it then does is not traced. (With only marked enemies in reach STA64 keeps the command too.)
- [ ] An attack an idle craft took up by its own pick is kept as an attack row; if its target is marked for its side afterwards, the craft holds fire at it, where the engine's idle craft picks again every update and fires at another enemy. (An idle craft answering an attacker, own or an ally's, gives itself an attack order on it as the engine does, so holding fire at it while it is marked matches.)
- [ ] An idle craft's answer to an attacker is an attack order in the engine, which clears its side's mark on the attacker for one volley; STA64's answer sets the attack without that clear, so the volley is missing while the attacker is marked.
- [ ] STA64's computer player gives explicit attack orders, so its ships hold fire at a target their own side holds, where the engine's computer player picks from its marked-free assessment and fires at other enemies (#2050).
- [ ] A hit marks the unit the hit landed on; the engine marks the ordnance's own target. They differ only for ordnance that lands on a unit other than its target.
- [ ] Roots `lodShift` damage multiplier: the engine compares the target's one craft shield field, STA64 the sum of its shield pools (one pool outside directional shields); what the engine reads on an object that is not a craft is not traced, STA64 applies the multiplier to craft and stations only. Without a `damageBase` row for the target the engine's base may be zero (no multiplier), where STA64 takes the plain damage; how the engine reads a plain `damageBase` is not traced.
- [ ] Sustained beams other than holding and tractor beams (the bore, the stock beams): whether each update also counts as an enemy hit on the target is not traced; STA64 counts only holding and tractor beams.
- [ ] A holding or tractor beam whose ordnance sets the Fleet Operations hooks' `registerTargetHit = 0` does not stamp its target's last enemy hit in STA64, as for any hit of such ordnance; whether the hook also leaves the engine's last-hit time alone on the beam's per-update hit (and so the Roots keep window) is not traced.
- [ ] Stock Armada II guard: the engine's guard answers when its ward has been hit within a short window, which a held beam keeps fresh; STA64 has no Armada II guard answer to a hit ward (its guard answer is Armada I only).
- [ ] The engine's per-update beam hit also notes the attacker as the target's last attacker and sends the distress call; STA64's beam stamp sets only the last enemy-hit time, not the attacker the assist answers.
