# warpIn: arrival speed and map-edge clamp (PR #2529)

## Follow-ups

- [ ] `warpIn` (Fo3, FleetOps4, Fo4), warp off by the match or a mission: the hooks set the craft's wish-to-warp flag directly, past the engine's own warp-allowed test, but the engine's new-command handler clears that flag for the warp-move command the hooks then give; whether the move that follows asks again (and so obeys the match setting) is not read. STA64 flies the result at impulse speed when warp is off.
- [ ] Open-spot search (Fo3, FleetOps4, Fo4): when the profile's `RTS_CFG.h` does not set `MAP_EDGE_BUFFER`, the engine's built-in margin applies to this search too (same fallback as `odf-station-buffers-1768`); STA64 uses no buffer then, so only the search's fixed extra margin keeps the point inside the edge.
- [ ] Open-spot search (Fo3, FleetOps4, Fo4), review low: on a map narrower than twice `MAP_EDGE_BUFFER` plus the search's margin, the engine keeps the lower limit for a point below it and the upper limit otherwise; `boundary::keep_on_map` always ends on the upper limit. No shipped map is that small; align if one ever is.
