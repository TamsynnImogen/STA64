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
- [x] `explosionSprite`: the hooks' default sprite name is not resolved; STA64 keeps the engine's fixed impact sprite when the key is absent. (matches: When `explosionSprite` is absent, every Fleet Operations hook (3.x, 4.0, Roots) falls back to the engine's own fixed beam impact sprite (it reads the engine's built-in name at load time), so STA64 keeping the engine's fixed impact sprite is the original rule, not a stand-in; read from the executable, static)
- [x] `weldingAnimSpeed` (all profiles): the stock build sparks (`weldingSpriteName`, `weldingSpeed`, `weldingRadius`, `weldingAnimSpeed`) are not drawn; STA64's own sparks stand in. Deferred from this PR (#1953).
- [x] `cycleColorRed`, `cycleColorGreen`, `cycleColorBlue` (Armada II family): the weapon enhancer's wave light, the first colour seen staying, and Roots' combined light under its config switch. Done in odf/render-lights (#1954).
- [ ] `battleOrdnance`, `frigateOrdnance`, `formationBehind`, `formationRadius` (Sta2Classic, Fo3, FleetOps4, Fo4; Armada I has no such class): read the two ordnance names and the two distances as floats with the class's built-in defaults when absent; build the bio pulse formation (supporters on a circle of radius `formationRadius` around the main unit's forward axis, `formationBehind` behind it, cached per weapon and group size) and its two ordnance shots as in the bio pulse items of compat-weapon-for-ships-and-bio-pulse-1723. Deferred from #1955. (build-ready: A2, FO 3.x, FO 4, Roots: as the bio pulse formation and beam items (executable, static). A1: no class, keys not read (executable, static))
- [ ] `ShieldSpecial1` to `ShieldSpecial4` (Fleet Operations hooks): read where an ordnance's `shieldGeometryName` raises a type; the remodulation and clairvoyant-link effects and the reflector and gemini bubbles do not take them yet (#1956; docs/todo/odf-roots-shield-fx.md).
- [x] `detectRange`: no mine array class in STA64. Deferred from this PR (#1956). (dup of odf-m2-flight-mines.md:19 deferred mine array keys)
- [x] `AppearanceView` gains `overrides` ahead of `a1_attitudes`, which changes the postcard layout of view logs; `VIEW_LOG_REV` in `crates/sta_sim/src/fake.rs` is bumped to `SEAM_REV + 19` (review of #1952).
- [x] Computer override visual: the hardpoint node is looked up once when the phase's model is spawned; a craft whose model nodes are not attached yet keeps the centre for that phase, with no retry (review of #1952). (accepted: Edge case when nodes not attached yet)
- [x] Ion storm: the damage radius does not follow the drawn growth; whether the original's radius scales with the count is not traced (review of #1952). (matches: An ion storm hurts every craft within its class's `effectRadius` of its centre each tick; that radius is a fixed class value and is not scaled by the storm's drawn growth or its count. STA64 also takes the damage radius from `effectRadius` and leaves it unscaled, which is the original rule; read from the executable, static)
