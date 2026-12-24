# PR #2661: a plain cloak has no wait before decloaking

Evidence grade: the wait of both cloak classes and the press kept while a plain cloak engages measured in Roots; the other games and the other rows read from the executables and the hooks, static, but for the beam upgrade: read for projectiles, inferred for beams.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `shotDelay` on `cloakingdevice` and `phasecloakdevice` | Sta2Classic, FO3, FO4, Roots | after every press the button did nothing for `shotDelay`, and on a new ship for its first wait | never waits: decloaks on the tick after the cloak is full, cloaks again once visible | the device neither starts nor asks the shot timer |
| `shotDelay` on `cloakingdeviceimp` | FO3, FO4, Roots | also waited on a new ship and between cloaking and decloaking | waits only from the start of a decloak to the next engage | the hooks start the timer on a decloak only |
| cloak button pressed while a stock device engages | all | refused | kept: the ship decloaks as soon as the cloak is full | the device clears a request only when it is off or full |
| cloak button pressed while a stock device disengages | all | refused | kept: the ship cloaks again once visible | the same |
| a script's immediate cloak while a stock device holds a press | all | the press was dropped | the press then decloaks the ship | the jump does not clear the request |
| a decloak from elsewhere (order, nebula, hit) while a press is kept | FO3, FO4, Roots | a `cloakingdeviceimp` with `shotDelay = 0` cloaked again afterwards | the decloak uses the press up | there is one request, not two |
| button of a `cloakingdeviceimp` after a decloak | FO4, Roots | full | shows the wait as a clock sweep | measured in Roots |
| ordinary weapon without `cloakEnable`, fully cloaked inside an allied cloak enhancer | Sta2Classic | held | fires | the original does not ask the key for ordinary weapons |
| toggled point defence without `cloakEnable`, fully cloaked inside an allied cloak enhancer | Sta2Classic, FO3, FO4, Roots | could not be switched on | can be switched on | the enhancer opens the same gate |
| weapons that were off when the cloak engaged and come back on under it (repair, script) | Sta2Classic | held, unless the weapon has `cloakEnable` | held like every other weapon until the ship is visible | a full cloak holds all ordinary weapons |
| weapon damage upgrade and `damageVariance` of a beam that lands at the end of its life | Sta2Classic, FO3, FO4, Roots | the upgrade held when the beam was fired, and not for the random part | the upgrade held when the beam lands, for damage and random part | as for projectiles, which were right already |
