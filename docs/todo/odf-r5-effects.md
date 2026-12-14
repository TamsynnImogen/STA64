# Effect keys from sweep slice R5

Static verdicts of the R5 sweep slice written into the key files; the FO beam impact particle, ion storm growth and the computer override's visual follow them.

## Checks

- [?] Fo3, FleetOps4, Fo4: a beam with `explosionSprite` and no `explosionHit` that strikes a bare hull draws that sprite, at `explosionSizeFactor` times the usual size, for `explosionDuration` seconds; with an `explosionHit` only that explosion shows.
- [?] Every profile: an ion storm grows step by step to its full size, holds, then shrinks before it goes; it stops harming craft when it starts to shrink.
- [?] Every profile: a computer override shows its `particleArt` model on the firer, then nothing, then on the target, each for its own time.

## Follow-ups

- [ ] Ion storms placed on a map (not raised by a weapon) do not grow yet; the original's storm object grows whoever made it (inferred from its constructor and step).
- [ ] Ion storm growth steps at STA64's simulation rate; the original's step rate is a bench question (#1772). The first step's size and whether the storm harms while growing are INTERIM.
- [ ] Computer override visual: the hardpoint pick is STA64's hash, not the original's random stream; whether the model stays on the target after the ordnance expires is a bench question (#1772); the visual ends with the takeover.
- [ ] `explosionSprite`: the hooks' default sprite name is not resolved; STA64 keeps the engine's fixed impact sprite when the key is absent.
- [ ] `weldingAnimSpeed` (all profiles): the stock build sparks (`weldingSpriteName`, `weldingSpeed`, `weldingRadius`, `weldingAnimSpeed`) are not drawn; STA64's own sparks stand in. Deferred from this PR (#1953).
- [ ] `cycleColorRed`, `cycleColorGreen`, `cycleColorBlue` (Armada II family): the weapon enhancer's wave light is not drawn; the first colour seen in a session stays (bug-compatible). Roots' combined light for a craft with both the enhancer and the sensor scrambler light, under its config switch and colour entries, is not drawn either. Deferred from this PR (#1954).
- [ ] `battleOrdnance`, `frigateOrdnance`, `formationBehind`, `formationRadius` (Armada II family): the bio pulse formation (supporters on a circle behind the main unit, cached per weapon and group size) and its two ordnance shots are not implemented. Deferred from this PR (#1955).
- [ ] `ShieldSpecial1` to `ShieldSpecial4` (Fleet Operations hooks): the special shield types are not drawn, so their models are not read. Deferred from this PR (#1956).
- [ ] `detectRange`: no mine array class in STA64. Deferred from this PR (#1956).
- [ ] `AppearanceView` gains `overrides` ahead of `a1_attitudes`, which changes the postcard layout of view logs; `VIEW_LOG_REV` in `crates/sta_sim/src/fake.rs` is not bumped (review of #1952; take the next free number at the format rebase).
- [ ] Computer override visual: the hardpoint node is looked up once when the phase's model is spawned; a craft whose model nodes are not attached yet keeps the centre for that phase, with no retry (review of #1952).
- [ ] Ion storm: the damage radius does not follow the drawn growth; whether the original's radius scales with the count is not traced (review of #1952).
