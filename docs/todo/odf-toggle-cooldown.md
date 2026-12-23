# Special weapon cooldown timed as a weapon reload; toggle repeats ask the trigger

## Needs your check

- [?] `toggle` and special cooldown (#1772): on stock Armada II, with a craft's crew below its race's yellow threshold, switch a toggled beam on and try to switch it off again: the switch-off should stay ignored longer than with a full crew, by the race's yellow-crew weapon factor. STA64 now does this (read from the executable, static; not measured).

## Follow-ups

- [ ] Special cooldown, other special classes: the crew factor, the jitter and the `ignoreShotDelayEffects` rule are read for the toggled-beam class's switch-on; STA64 applies them to every Armada II family special's cooldown, inferring that each class resets the shot timer through the same routine. Read the other classes' fire paths (launchers, area effects, cloaks, transwarp) to confirm or list the exceptions.
- [ ] Special cooldown, rounding: the cooldown takes shot delay x team modifier x jitter x crew factor in one product rounded once to whole ticks; STA64's regular weapons round the jittered delay before the crew factor when no team upgrade applies. Whether the engine's timer keeps fractions of a tick is not read; align both paths once it is.
- [ ] Special cooldown, hyper factor: the Evolution and Roots hooks zero the shot timer's hyper factor for a weapon with `ignoreShotDelayEffects`; whether the hyper factor (a fire-rate status effect) ever reaches a special's cooldown is not read, and STA64 applies no such factor to specials.
- [ ] Special cooldown, crew sample: the crew factor of a special's cooldown is the one taken at the start of the tick (before the orders), while regular weapons sample it before their own fire; a crew loss earlier in the same tick is not seen by a special fired later in that tick.
