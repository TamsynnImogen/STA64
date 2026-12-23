# Capture: FO boarding invulnerability and starbase capture vision (PR #2505)

## Needs your check

- [?] Capture invulnerability: the remodulation bubble on a craft a Fleet Operations boarding effect's party takes, against the original (the rule is read statically and complete; low value); bench checklist #1772.

## Follow-ups

- [x] Roots: the capture bubble, like every remodulation bubble, should be drawn at `shieldScale` times the drawn scale (rescale on); the bubble draw does not scale yet (left to the separate `shieldScale` render work). (done in #2506: `render/fx/stock_bubbles.rs` scales every special bubble by the shield shell scale, `shieldScale` times the drawn scale)
- [ ] A remodulation special cast while a remodulation-type invulnerability already runs gets no time in the original (the timed invulnerability constructor zeroes it); STA64 still runs both, so the later end wins. Pre-existing for stacked remodulations; it now also applies to a remodulation cast on a craft freshly captured by a Fleet Operations boarding party.
- [ ] Starbase capture view: the original's view mask recompute is read for the capturing player; whether that player's allies also see through it is not read. STA64 gives it to the capturing player only.
- [ ] Armada I: what a starbase capture by boarders gives is not compared; STA64 leaves Armada I unchanged.
- [ ] Starbase capture view: the Fleet Operations repair effect (`fleet_repair_effects`) drops every other timed effect on its target, the shared view included; whether the hooks' repair also ends the original's timed view is not read.
- [x] Starbase capture view: a replace-vessel special (`transferStats`) does not carry a running capture view to the new station; the hooks recreate only a fixed list of effect kinds and the view is not among them (read from the hooks, static). STA64 does not carry it; tested in `transfer_stats_does_not_carry_a_speed_boost_boarding_party_repair_or_capture_view`.
- [ ] Snapshot check: a remodulation naming a uni-ordnance weapon is accepted for any such weapon, not only one with a boarding rate; tighten to `boarding_rate > 0` when the file is next touched.
- [?] When a remodulation ends, the invincible override is written false, so a class whose policy makes it invincible loses that 5 s after an FO capture (older than this PR). Probably matches the original clearing the flag when the effect ends; confirm (review of #2505).
