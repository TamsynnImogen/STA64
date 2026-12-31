# Special weapon cooldown timed as a weapon reload; toggle repeats ask the trigger

## Follow-ups

- [ ] Special cooldown, other special classes: the crew factor, the jitter and the `ignoreShotDelayEffects` rule are read for the toggled-beam class's switch-on; STA64 applies them to every Armada II family special's cooldown, inferring that each class resets the shot timer through the same routine. Read the other classes' fire paths (launchers, area effects, cloaks, transwarp) to confirm or list the exceptions.
- [ ] Special cooldown, hyper factor: the Evolution and Roots hooks zero the shot timer's hyper factor for a weapon with `ignoreShotDelayEffects`; whether the hyper factor (a fire-rate status effect) ever reaches a special's cooldown is not read, and STA64 applies no such factor to specials.
