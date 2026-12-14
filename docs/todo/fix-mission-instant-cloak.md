# Mission scripts: instant cloak, explode and canCloak

## Follow-ups

- [ ] MMM `entity.cloaked` reads the engine's "is cloaked" test, which is true in every cloak state (engaging, cloaked, decloaking); STA64 reads the `CLOAKED` flag, which is set only while fully cloaked (read from the Roots MMM loader, static).
- [ ] Shields under an immediate cloak: the engine drops shields to zero from the first cloaked tick and restores them after the decloak, as for a normal cloak (Roots only when `unsafeCloakDistance` is not zero). STA64 keys the Fleet Operations device's shield drop on the cloak state, so it applies after an immediate cloak too; the stock devices' shield drop is not modelled for either path.
- [ ] Immediate cloak with a Fleet Operations device (`cloakingdeviceimp`): the routine writes the base device's state, so the hook's own fields (pending request, recloak timer) are not touched; STA64 clears a pending request. How the hook device behaves after the jump is not established.
- [ ] `canCloak` reads the tech tree through the view (`a1_weapon_researched`), while a normal cloak order checks research only for phase devices; whether the stock order path should check research for every device is open.
- [?] Bench (#1772): a script's immediate cloak on a craft that is not special forces does nothing through the DLL interface; the hidden state takes effect on the next frame or only after the next fog sweep.
- [ ] Headless end-to-end: `mission_timeline` on the Roots gameplay tutorial runs 9000 ticks without reaching the hook that cloaks the script's ship (it waits on the player's first objective); a `mission_playthrough` plan that completes that objective would show the ship cloaked.
