# Roots mission scripts: entity fields, finders, timers and cinematic callbacks (#2034)

## Follow-ups

- [x] Roots mission objects (#2028 B2, needs M2): what the Lua loader does with the wormhole `link` and `expireOnClose` fields (partner and expiry edits; the Armada II partner setter unlinks the old partner first), the nebula `deltaRoll`/`deltaYaw`/`deltaPitch` fields and `Player.useWormholes`. Today each write is accepted and counted as unsupported. The fields are accepted on every entity, not only on wormholes and nebulae; whether the original raises on other classes is not established. (dup of mission-roots-entity-fields.md:5)
- [ ] Timer hook receiver (#2028 B2, needs M2): what the loader passes the callback when `Timer:hook` gets a receiver object (the receiver as first argument, or a method call). Today the callback gets (timer, hook object) as in the nil form; the stock uses ignore their arguments.
- [ ] Finder objects (#2028 B2, needs M2): the loader has an error path for a failing `evaluate`; STA64 would log "finder evaluate failed: <err>"; whether the candidate then counts as not matched and the search goes on is not established. Today the error propagates as a function predicate's does.
- [x] `Color` (#2028 B2, needs M2): the component range, how the loader packs the colour (it lists an unsigned-integer form), its other constructors, and consumers for `Player.color` and `UI:addMessage`. (dup of mission-roots-entity-fields.md:8)
- [ ] `Objectives.show =` still raises: `show` is not a name of the loader's objectives class, so the original may raise too; check before accepting it (#2028 B2, M2).
- [ ] `Entity.add` of a missing ODF returning nil is #2031 (B4). A write to a field of that nil (the wormhole set-up scripts do `.link` right after the add) still raises in both; check that the wormhole ODF those scripts add resolves in the Roots content.
- [ ] Timer ids: re-using an id that is still running still raises; the original rule is not measured (#2028 K2).
- [ ] Cinematic callbacks left for #2028 B3: `cineractiveUpdate` replacing `update` while active, the active gate on the camera methods and `lookFrom(Path, speed)` resetting offsets and speed (all read from the loader, static), and the callback order on the bench (K3).
