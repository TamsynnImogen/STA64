# Computer-player scouting and recycling, AI keys (#2050)

## Needs your check

- [?] Armada II family skirmish: a computer player's scout-flagged craft leave on scouting right after they are built, about one in the race AIP's `patrol_one_in_n`; compare with stock Armada II, Fleet Operations 3.x and 4.0 and Roots (#2050).
- [?] Armada II family skirmish: a computer player whose metal piles up changes it into dilithium at a recycling yard (and the other way round); compare the pace with the originals (#2050).

## Follow-ups

- [x] Idle scouts: the engine also sets the special-forces flag on a scout, which stops its automatic special-weapon use and distress response; STA64's AI cannot send that edit and only keeps the scout out of its own planning (#2050). (accepted: special-forces flag edit on scouts cannot be sent; no visible effect)
- [ ] Idle scouts: a race AIP without `patrol_one_in_n` takes the value from the engine's base plan (`newdefault.aip`) in the original; STA64 falls back to the no-plan value of two (#2050).
- [x] Idle scouts: the original sends a non-scout scout-flagged idle craft no further idle jobs; STA64's AI has no idle jobs to withhold, so nothing changes yet (#2050). (accepted: no idle jobs to withhold in STA64 AI; no change)
- [ ] Armada I: every idle computer scout is sent scouting (no draw) outside what looks like a mission check; not modelled, the AIP exploration goals still choose scouts (#2050 follow-up issue).
- [ ] Recycling runs once per planning period, catching up the period's steps against the stock the controller sees; the original changes one lot per yard per simulation step, and the engine's step rate was not compared with STA64's (#2050).
- [ ] `AItargetLocation`: the Armada II family AI fires such a special weapon at its target's position; STA64's automatic specials give point-target weapons no utility, so it stays unused (#2050 follow-up issue).
- [ ] `aiName`: the consumer of the AI process name was not traced; trader and scavenger tagging stays as it was (#2050). (fix: `aiName` chooses the unit's behaviour controller: when an object is placed the engine looks the name up (case sensitive) in its fixed list of controller kinds and attaches that one; an empty or unknown name attaches none, so the object takes no orders. STA64 should pick the controller from this key rather than tagging roles only; read from the executable, static)
- [x] Recycling: a prompt replan on a tick between planning periods (`Think::FullNow`, a mission script's request) runs a whole period's catch-up again, so such a seat can change more lots than the original would (review of #2089). (accepted: recycling catch-up on prompt replan; edge case)
- [x] Idle scouts: the scout order is sent when the draw is won, whether or not the craft is idle (the original waits for it to stop); a scout-flagged craft that is in an attack wave when a state older than version 4 is loaded draws again and can leave the wave (review of #2089). (accepted: scout order timing edge; minor)
