# Specials: automatic casts follow the Fleet Operations rules for idle stations, cease-fire and specials in use (PR #2470)

## Needs your check

- [?] Stock Armada II skirmish: a computer player's stations other than sensor arrays no longer fire their special weapons while they have no attack under way; compare with stock Armada II (#2050).
- [?] Roots and Fleet Operations skirmish with raised special-weapon autonomy: a human player's stations no longer fire their special weapons on their own while they have no attack under way, in every Armada II game; compare with Roots (#2050).

## Follow-ups

- [ ] Special in use: STA64 counts a special as in use while its button shows lit from the special state (self-destruct countdown, regeneration, speed boost, area effect, switched-on resource button, sustained beam, gate, projection, fusion). A toggled point defence switched on is not counted, and which of the engine's weapon states set the in-use flag for one-shot specials is not established (#2050).
- [ ] Idle stations: a computer player's stations take the class's special-weapon autonomy at creation (only craft are raised to high); whether the engine's idle-station routine reads that autonomy at all is not read. STA64 keeps the autonomy test for stations (#2050).
- [ ] Idle stations: STA64 counts a station as idle when it has no attack order and no attack-point job; how the engine's station leaves its idle routine for an attack it picked itself is not read (#2050).
- [ ] Clean-room wording: the handbook section "Special weapons a computer player chooses" (`combat.mdx`) names the sensor-array class label and four weapon class names. The handbook already names class labels elsewhere, but ADR 0003 keeps lookup names in code only; decide whether to describe them in words instead (review of #2470).
