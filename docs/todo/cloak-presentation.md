# Cloak presentation (#1739)

## Needs your check

- [?] Cloak voice, sound and alert in a running game of each profile (the alert level that is STA64's green, the Armada I opacity counting only devices in transition); bench checklist #1772.

## Follow-ups

- [ ] Cloak look: the per-vertex shimmer while engaging and disengaging, the cloaked texture material (Armada I and II), the Fleet Operations persistent shimmer and the enhanced-cloak wave light are not drawn; only the opacity is.
- [ ] Cloak look: `UnitFade` alpha is blended per material, so the Armada I texture swap during transition is not shown.
- [ ] Roots `stepSize` zero: a scripted or map spawn with such a device is not covered, only a yard's product. The rule sits in the object constructor, which every spawn goes through (only objects carrying one engine flag of unknown meaning skip it; read from the executable, static), so map and scripted spawns most likely engage too. Also not applied: the engage's research gate (the engine needs the device researched, as for an order), and the Fleet Operations cloak, which the constructor's device lookup may match too (inferred; no shipped device sets the key).
- [ ] Cloak voices: only the local player's craft speak, as for the other voices; whether allied craft speak is not established.
- [ ] Cloak events: `Specials::started` is said "never carried over a tick boundary", but the Roots spawn engage (`cloak_built_units`, after the specials step) is flushed by the next tick's step; a snapshot in between drops that voice and sound (presentation only, not hashed). Fix the comment or flush at the end of production.
- [ ] Cloak look, Armada I: the shared opacity steps only in the device's engage and decloak steps (read from the executable, static), so "counting only devices mid-transition" can lose its "inferred" mark in `stock_cloak.rs`, the behaviour-change file and the check line above.
- [ ] `eventCloakDisengage` key note lists "a hit" among the causes "in every game": decloaking on a hit is the `decloakOnHit` key's rule, not one of the originals'; say so in the note.
- [ ] Cloak sound for an enemy craft: its decloak's `offSound` needs the craft in the client's seen set, which a fully cloaked enemy is not, so it is likely silent; whether the originals play it for an unseen craft is not established (bench #1772).
