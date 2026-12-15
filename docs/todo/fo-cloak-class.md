# The Fleet Operations cloak class: pending engage, recloak delay, control start (#1739)

## Follow-ups

- [x] Recloak delay: the hook scales the delay by the crew factor of the weapon's shot timer; STA64 now does too, under the same switch and key as a shot's reload (read from the hook DLLs and the executable, static).
- [ ] Recloak delay and team reload modifiers: the engine's reset takes the team's shot delay; STA64 scales the recloak wait by the crew factor only, not by a reload upgrade (not established whether an upgrade reaches a cloak device).
- [x] Specials digest: the two new tables are hashed (as empty counts) in every game with a specials state, so every digest of such a game moved once with this PR; only `golden-cloak` pins one. (accepted: Digest moved once by new tables; recorded note)
- [x] Recloak delay for AI: the hook does not restart the timer for an AI-owned ship whose device has `disableWeapons` and `disableShield` both on; STA64 has no AI cloaking yet, so the exemption is for sta_ai (#916). (accepted: AI exemption deferred to sta_ai; no AI cloaking yet)
- [ ] Pending engage: the hook keeps a trigger made while the device engages or disengages and acts on it at the next off or fully cloaked state; STA64 still rejects the button then (#1739 item "toggle while engaging").
- [ ] AI special weapons with `disableWeapons = 0`: the hook does not patch the craft's ability-to-fire test, so AI-fired specials may still be held by a cloak (inferred, not established).
- [?] Bench (#1772): a ship of the Evolution or Roots hook that cannot pay its cloak: it engages when the energy arrives, and a decloak order in the meantime is not a cancel.
