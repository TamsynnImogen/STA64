# Mining: beam pulses and the campaign difficulty (PR #2194)

## Needs your check

- [?] Bench (#1772), any Armada II family game: how long after a mining shot is fired it starts to mine (the hit), and whether the frame its life runs out on still mines. STA64 mines from the firing tick for `lifeSpan` worth of ticks (at least one).
- [?] Bench (#1772): overlapping mining shots in play, with a mining weapon whose shot delay is shorter than its ordnance's `lifeSpan`: the income should be that many times the node rate.

## Follow-ups

- [ ] A mining shot still alive when its freighter stops working the node (a stop, a full hold, the trip to the dock) mines nothing more in STA64; the originals' shot mines on for the rest of its life, even from afar (interim).
- [ ] The mining weapon's shot delay is the weapon's own: the crew and effect factors the engine's shot delay applies to combat weapons are not applied to mining weapons (the shipped mining weapons turn the crew factor off; effects not checked).
- [ ] Campaign difficulty control: STA64 reads the level from the settings file only. Where each original's menus set the single-player difficulty is not measured; add the control there (and a hardcore choice where the game has one).
- [ ] The campaign difficulty's other readers (damage, special-weapon fire, computer-player handicaps) are not applied; only mining reads it.
- [ ] A station's mining shots without a `lifeSpan` are counted from tick 0, not from when the station was finished (interim; capped at a thousand live shots; no shipped station lacks a `lifeSpan`).
- [ ] The client draws each mining pulse on its own clock (`render::mining`); it is not synchronised with the sim's shots.
