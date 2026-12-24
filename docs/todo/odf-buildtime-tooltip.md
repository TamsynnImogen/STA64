# buildTime: Roots tooltip modes, exact start-location kinds and the scaled reveal (PR #2522)

## Needs your check

- [?] Roots with its shipped header: a build button's officer entry at a 50 percent build-time slider shows half the officer cost, truncated, in both the short and the verbose tooltip; at 100 percent the officer cost as written.
- [?] A station welded by a computer player, or a yard ship at a non-default build-time slider, grows face by face over its own build time and completes as the last faces appear (no jump when the hull finishes).

## Follow-ups

- [ ] Where the Roots build-time entry (tooltip mode 1) sits in the cost line and in what form (STA64: after the officers, amount then name, the name's first letter in the short form) was not measured; check on a Roots tooltip with the entry set to 1.
- [ ] Roots tooltips at the slider's ends (5 and 200 percent): the precision of the mode 1 product (STA64 multiplies in single precision as the build does) and the mode 2 product, against the original (bench; continues the open slider-precision point).
- [ ] The verbose Roots tooltip's "listed when not zero" cost rule comes from the diff of the verbose routine and was not re-read on its own (the short routine was); re-read it statically.
- [ ] Roots lists the five costs before the officers when they are not zero (the tooltip follows), but STA64's ODF loader reads every cost at zero or above, so a negative cost never shows. FO 4 and Roots read the cost as an unsigned number, so a negative cost scaled for a computer seat becomes a meaningless amount; what the engines do when they charge one was not read. Load it, or document the floor.
- [ ] Roots also switches the biomatter label of the build tooltip by a flag of the user's race; not implemented (STA64 always shows the plain label).
- [ ] Armada I and Native keep STA64's own start-location kind reading (any case, trimmed); whether Armada I reads the kinds at all was not read.
- [ ] Whether the Fleet Operations 3.x hook reads the build-tooltip config slot was not checked (stock and the Evolution and Roots hooks have no reader); the entry stays ignored there.
- [ ] Review (#2522), low: the doc comment on `BUILDTIME_TOOLTIP_KEY` (`crates/sta_content/src/rules.rs`) says no other engine or hook reads the slot; the FO 3.x hook was not checked. Reword it with the next code change there.
- [ ] Review (#2522), low: the face-limit reveal now follows the producer's own duration in Armada I too; the grade comes from the Armada II family executables, and Armada I's reveal driver was not read.
- [ ] Review (#2522), low (since before this PR): `cfgFREIGHTERS_PER_NEBULA` is read into `CfgRules` and digested, though no engine or hook checked so far reads it; whether STA64 should drop it from the digest was not decided.
