# PR #1943: Mission scripts: instant cloak, explode and canCloak; unsupported entity methods are reported

Evidence grade: read from the executables and the Roots MMM loader, static; not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `A1.ImmediateCloak` | Sta1Classic | a normal engage (`Order::Cloak` from the owner: cost, `effectTimer`, sound, voice) | the device goes straight to fully cloaked (`Edit::ImmediateCloak`): no cost, no timer, no sound, voice or alert change, no research check | the exported call reaches the device's own "now cloaked" step, not the engage |
| `A1.ImmediateCloak` on a handle that names no object | Sta1Classic | raised an error | does nothing | the engine looks the handle up and returns when it finds no craft |
| `A2.ImmediateCloak` | Sta2Classic, Fo3, FleetOps4 | not bound: a silent stub | the same immediate cloak, behind the special-forces gate of the other script orders | the script interface calls the device's immediate cloak; the FO hooks leave that slot alone |
| `entity:immediateCloak()` | Fo4 (MMM entity API) | not bound: silently did nothing | the immediate cloak, with no special-forces, craft or alert check; nothing without a cloaking device | the MMM binding calls the engine routine directly |
| `entity:explode()` | Fo4 (MMM entity API) | not bound: silently did nothing | destroyed at once with its explosion (`Edit::Kill`, as `A2.ExplodeNow`) | the binding calls the craft's own explode routine |
| `entity.canCloak` | Fo4 (MMM entity API) | not bound: a stub value | true when the unit carries a cloaking device that is researched and its special energy covers the cost | the getter calls the engine's base ability check |
| an unbound member of an entity, race, player, objective, `Objectives`, resources table, `Game` or monitor | all | a silent stub, recorded nowhere | still a permissive stub, recorded as `stub field <owner>.<name>` in the unsupported counts (`mission_timeline`, readiness); a mission lost after such a use is now reported as blocked, with no campaign progress change (`blocked.rs` rule), where it was a plain loss | an unbound call must show up instead of failing silently, and a loss reached through one says nothing about the player |
