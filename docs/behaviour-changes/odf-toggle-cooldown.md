# PR #2538: Special weapon cooldown timed as a weapon reload; toggle repeats ask the trigger

Evidence grade: read from the executable, static (Armada II family; `ignoreShotDelayEffects` read from the Evolution and Roots hooks, static; for special classes other than the toggled beam the shared reload routine is inferred).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Special cooldown, crew factor | Sta2Classic, Fo3, FleetOps4, Fo4 | A special's cooldown ignored the caster's crew. | A weakened crew stretches it as it stretches regular reloads (`crewAffectsWeaponDelay = 0` exempts the weapon). | A special's cast and a toggled beam's switch-on reset the weapon's shot timer through the same routine as regular weapons. |
| Special cooldown, jitter | Sta2Classic, Fo3, FleetOps4, Fo4 | The 0 to 5 % jitter applied only while a team reload upgrade was in effect. | It applies to every cooldown unless the weapon sets `ignoreShotDelayEffects`. | The shot delay is jittered whenever the key is absent. |
| `ignoreShotDelayEffects` on specials | FleetOps4, Fo4 | The team reload upgrade still shortened the cooldown of a special with the key. | The key drops the team upgrade and the jitter; the crew factor stays. | The hooks' shot-delay rule tests the key for every weapon class. |
| `toggle`, targeted repeat in reach | Sta2Classic, Fo3, FleetOps4, Fo4 | The repeat switched the running special off even while the craft's weapons were switched off or held, or a cloak did not let the weapon fire, and the order ended. | Those refusals come first: nothing is switched off and the order is kept, retried until the trigger lets it (at the order and on arrival). | The weapon's trigger refuses the request and the order stays stored. |
