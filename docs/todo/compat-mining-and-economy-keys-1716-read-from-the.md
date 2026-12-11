# Backward compatibility gaps (Armada I, Armada II, Fleet Operations): Mining and economy keys (#1716, read from the executables and hooks, static)

- [ ] `[A2 FO]` Computer-player freighter cap: the engines cap only computer-player freighters per resource by the `RTS_CFG.h` value `cfgFREIGHTERS_PER_MOON`, counting every team's live freighters on that resource; the FO hooks weight each by `freighterSize` (0: not counted). STA64's AI uses a fixed cap of its own miners. Left to the AI package (#916); `AIFreightersPerMoon` has no effect anywhere.
- [ ] `[A2]` Trade button label: drawn; the size and place of the number inside the button are STA64's own (not measured), and the rate is STA64's one fixed exchange rate (no per-team rate exists yet).
- [ ] `[A2]` Dock node: unload queue at the station's `dockingHardpoint` (mining stations default to a fixed node name, starbases to their `buildHardpoint`), at the model root when the node is missing; replaces the fixed interim dock distance and the launch fallback.
- [ ] `[A1]` Dock point: `dockingBuffer` moves the mining dock point and the shipyard repair queue point out along the node's axis (each class has its own engine default); `dockingSpeedFactor` scales docking and spline moves.
- [ ] `[A2]` Latinum spray: with both `latinum_spray_emitter` and `latinum_spray_hardpoint` set and the node present, an emitter at the node whose strength is the latinum load over the capacity.
- [ ] `[FO]` Destroyed-unit cost scaling: the hooks scale the resource part by the unit cost modifier and, for a computer player, by its difficulty handicap and the cost slider; STA64 applies neither (nor to build costs). Interim (not measured): a scripted removal charges nothing. Bench: whether a capture, a decommission or a scripted removal pays the cost.
- [ ] `[A2]` Latinum freighter. Bench: speed at a full latinum hold, no warp while laden, and the explosion size against the load.
- [ ] `[FO]` Roots back-to-work marker. Bench: a human player's stopped marked freighter goes back to mining at once.
- [ ] `[A1]` A freighter whose `maxScrap` is zero takes STA64's fixed hold fallback, not an empty hold.
