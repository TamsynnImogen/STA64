# PR #1972: Cloak orders and script cloak calls follow the engines

Evidence grade: read from the executables and the Roots MMM loader, static; not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| cloak order research gate | all | a cloak order (button, hotkey, `Order::Special` on the device, script `cloak()` / `A2.Cloak`) checked research only for `phasecloakdevice` | every cloaking device class (`cloakingdevice`, `phasecloakdevice`, `cloakingdeviceimp`) engages only once its weapon is researched by the unit's owner; a device the tech tree does not list never engages; a mission's immediate cloak still skips the check | the engines' cloak ability check behind every engage requires the device's research for every class |
| `A1.Cloak`, `A1.Decloak`, `A2.Cloak`, `A2.Decloak` on a handle that names no live craft or station | Sta1Classic, Sta2Classic, Fo3, FleetOps4 | raised a Lua error | do nothing, as `ImmediateCloak` already did; such a call on an object that is gone no longer holds back a mission's team-wide win or loss count | the engine's three cloak wrappers share one look-up and return when it finds no craft |
| `A2.Cloak` / `A2.Decloak` on a unit without a player seat | Sta2Classic, Fo3, FleetOps4 (and the A1 aliases) | raised a Lua error | recorded as unsupported (`order: no owner`), no error | the order bridge cannot order such a unit; the engine raises nothing |
| `entity.cloaked` | Fo4 (MMM entity API) | true only while fully cloaked | true in every cloak state: engaging, fully cloaked, decloaking | the binding reads the engine's "is cloaked" test (state not off) |
| immediate cloak look | all, built-in non-stock cloak look | an immediate cloak ramped the hull's opacity down over the look's fixed time and played the bands and front | the cloaked opacity at once, no bands or front (the decloak still ramps) | the engine sets the cloaked look in the same step; the stock look already followed the sim's cloak phase |
