# Borg resource costs per game; unread resource key spellings ignored

## Needs your check

- [?] Borg build costs per game: bench (#1772) a Borg build in Dominion War, Fleet Operations 4 and Roots (latinum slot charged) against stock Armada II (not charged).
- [?] Promotion payouts: bench (#1772) a Borg promotion with a latinum payout under Fleet Operations 4 (paid in full).

## Follow-ups

- [ ] `usesCrew` (FleetOps4, Fo4): with `usesCrew = 0` the hooks' crew cost getter returns zero, and every reader goes through it: the build start draws no crew, a cancel refunds none, the affordability tests (player, queue total, computer player requests) and the debrief build statistic see no crew. The built ship still gets its class crew. Read the key in FleetOps4 and Fo4 and treat the race's crew cost as zero. (build-ready: FleetOps4, Fo4: usesCrew = 0 -> crew cost zero everywhere the engine asks for it (draw, refund, affordability, AI requests); built ship crew unchanged. A2, Fo3: key not read. A1: paused)
- [x] Tooltips under FleetOps4 and Fo4: a race with `uses<resource> = 0` should not show that cost; the HUD still shows the authored cost. Done in the scaled-costs PR: the tooltip shows what the player pays.
- [x] A2FOExtensions extra resource pools (`tritaniumCost`, `supplyCost`, `creditsCost`, `collectiveconnectionsCost`, `normal`/`lots` starting amounts): no installed engine, hook or extension library reads them, so STA64 keeps ignoring them in every profile. (checked: No per-game rule: no profile reads these keys (static string scan of every executable and library in the installs))
- [x] Freighter mining rate: the node's `miningRate` times the freighter race's `miningRateModifier`, not the freighter ODF's rate or 15/s (follow-ups in `docs/todo/economy-mining-rate.md`).
- [x] One amount per resource on a node: keep every `amt<resource>` pool of a node, so supply freighters find dual moons.
- [x] Direct-credit mining beams (Fo4, #1786): done on main (#1921): under Fo4 a freighter whose mining-beam ordnance has `spriteDuration` exactly 0 banks what it mines instead of hauling it. (checked: Roots: as stated (executable, static). A2, FO 3.x, FO 4: no such branch (executable, static). A1: none. STA64 matches)
- [x] Self-destruct explosion look without the `selfDestruct` key (render, #1786): the root default, not the plain fireball.
- [x] Freighter hold zero or absent means it cannot carry the resource: with `maxTritan` no longer read, the affected freighters still use the dilithium hold for latinum until this lands.
- [x] Trickle and orbital defaults, cost and payout factors for the AI handicap (with sta_ai #2050): trickle on every node kind and the stock node and orbital defaults in every Armada II family profile, orbital income from the first handled pool banked as metal (as in `docs/todo/economy-mining-rate.md`); and the shared cost factor m(seat) = unit cost modifier times (computer seat outside a scripted mission: AI cost slider times the `RTS_CFG.h` difficulty handicap) on build costs (truncated) in every Armada II family profile and on recycle, rank-up, destroyed and hook weapon costs in Fo3, FleetOps4 and Fo4. (build-ready: A2: as stated (executable, static). FO 3.x, FO 4, Roots: same routines plus the hook payouts with the same factor (derived and hook, static). A1: paused) (trickle and orbital part done in #2136, see `economy-mining-rate.md`; the cost and payout factors remain) (the difficulty handicaps are applied in PR #2481; what remains, the match options and the other payouts, moved to `docs/todo/odf-ai-handicaps.md`)
