# Special weapon cooldown timed as a weapon reload; toggle repeats ask the trigger

## Follow-ups

- [ ] Stock Armada II: the special classes share one cooldown routine (crew, jitter and team factor), as STA64 applies it, except the cloaking device and the point-defence laser (read from the executable, static). Leave these two out.
- [ ] Special cooldown, hyper factor: the Evolution and Roots hooks zero the shot timer's hyper factor for a weapon with `ignoreShotDelayEffects`; whether the hyper factor (a fire-rate status effect) ever reaches a special's cooldown is not read, and STA64 applies no such factor to specials.
