# The Fleet Operations cloak class: pending engage, recloak delay, control start (#1739)

## Follow-ups

- [ ] Recloak delay: the hook scales the delay by the crew factor of the weapon's shot timer; STA64 uses the plain `shotDelay` (read from the hook DLLs, static).
- [ ] Recloak delay for AI: the hook does not restart the timer for an AI-owned ship whose device has `disableWeapons` and `disableShield` both on; STA64 has no AI cloaking yet, so the exemption is for sta_ai (#916).
- [ ] Pending engage: the hook keeps a trigger made while the device engages or disengages and acts on it at the next off or fully cloaked state; STA64 still rejects the button then (#1739 item "toggle while engaging").
- [ ] AI special weapons with `disableWeapons = 0`: the hook does not patch the craft's ability-to-fire test, so AI-fired specials may still be held by a cloak (inferred, not established).
- [?] Bench (#1772): a ship of the Evolution or Roots hook that cannot pay its cloak: it engages when the energy arrives, and a decloak order in the meantime is not a cancel.
