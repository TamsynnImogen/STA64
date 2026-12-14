# Backward compatibility gaps (Armada I, Armada II, Fleet Operations): Unit voices (#1711, read from the executable, static)

- [ ] `[A1 A2]` Cloak voice: say `eventCloakEngage`/`eventCloakDisengage` when a unit's cloak state changes (local units only), not on the order.
- [ ] `[A2]` Repair ships: say `eventRepairTargetShip`/`eventRepairTargetStation` (by the target's station flag) when a repair ship is ordered onto a target; needs that order in `OrderKind`.
- [ ] `[A2]` Special-weapon orders: read weapon `speakOnAttack` (default on; off for self-destruct) and `attackSpeech` (default: not beneficial) and say nothing / `eventAttack` / `eventAcknowledge` as the engine does; today they say `eventAcknowledge` (INTERIM).
- [ ] `[FO]` Combat situation per unit (enemy count, enemy and friendly attack power) so the select/repair/flee combat variants can be chosen; today only the after-combat line can be.
- [ ] `[A1 A2]` Construction voices: begin, complete and cancel advisor lines by producer class, 2D through the voice queue (today only complete, positional on the effects bus); `[FO]` `constructionVoice` 0-5 read from the item being built.
- [ ] `[FO]` Roots-only event rules: a `Global` event with a marked shrink value plays only for allies or only for enemies; a failed transport onto a crewed enemy becomes an attack order and says `eventAttack`; the biomatter shortage advisor line is remapped for races without biomatter.
- [ ] `[A1 A2]` Unknown event name in a voice slot plays the table's first event (empty in every install known); STA64 treats it as silence. Event race tags are matched with an STA64 spelling alias instead of the install's race list.
- [ ] `[A1 A2]` Events table: drop a line whose file does not exist at load (the engine does), so the random pick never lands on a missing file.
- [ ] `[A1 A2]` Voice queue ageing: the engine drops waiting lines after a limit that is not read yet; STA64 uses an interim limit. Bench: which unit of a group carries the speak flag; whether Fo3 says `eventSelect` (not silence) for a unit without combat variants; Fo3's missing alert fallback.
- [ ] `[A1 A2]` Advisor lines from other teams: the `Global` flag decides who hears an event; STA64's voice layer plays only the local player's own lines, so `Global` is parsed but has nothing to gate yet.
- [ ] `[A1 A2]` the install's 3D sound configuration: apply `distanceFactor`, `dopplerFactor`, `rolloffFactor` and `minimumDistance3D` to positional sounds (only the maximum distance is applied).
