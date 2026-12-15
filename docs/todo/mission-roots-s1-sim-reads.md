# Roots mission API batch S1: follow-ups (part of #2028)

- [ ] Nebulae as read-only `EntityFinder` results and `isType(Entity.Type.Nebula)` handles over the map's nebula regions: needs a region-backed handle kind in `api/entity_ref.rs`, left until #2126's handle work is merged. (#2028, S1)
- [ ] A raw `craft.systems.engines.active = false` keeps the craft's order and speed (no engine-stop or shield-empty side effects of the Armada II `Disable*` routine); whether the engine's movement code stops a craft whose engine flag is cleared raw is not measured. (#2028, S1)
- [ ] A system held off by an Armada II `Disable*` call or a special weapon reads `permanentDisable = true` while that lasts; the original keeps a timed disable apart from the flag (interim). (#2028, S1)
- [ ] `craft.systems.*.maxHitpoints` changes `health` and the return to service only; passive and yard repair still repair up to the class maximum (#2122 adds Armada II family passive system repair). (#2028, S1)
- [?] `entity.omega` answers the turn rate the sim keeps (engines steering included); whether the original's getter reads the steering rate or only the scripted one is not measured. (#2028, S1)
