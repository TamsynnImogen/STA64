# PR #TBD: Freighter delivery, controlled departures and legacy shield materials

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Freight eligibility and omission of `dilithiumTransferRate` | Sta1Classic | Every transfer class gained a positive fallback | Only mining stations take dilithium and use the mining default | Only the mining class reads the key (executable, static) |
| `dockingHardpoint`, `dockingBuffer`, `dockingSpeedFactor`, `yawRotationRate` | Legacy | Freight snapped into place and released its berth inside the station | Resolved berths guide entry and release after exit. Armada I applies the offset and path limits to freight and repair | Authored axes and class keys (data and executable, static). Corridor and spline timing interim |
| Production departure | Legacy | A rally could turn a ship inside the builder | Follow the resolved launch axis before steering to the rally | Model node read from data, acceleration interim |
| Map salvage | Sta1Classic | Neutral map scavengers were ignored | Activate the placed salvage controller and its tractor when stealing is enabled. No ambient fleet | Map placements and controller permission (data and executable, static). Edge timing interim |
| Salvage target | Armada II family | Planar distance and no check for an ordinary tow | Include altitude and skip ships under tow | Derelict search (executable, static) |
| Shield hit | Legacy Stock | First frame faced the default pole and mesh groups shared an atlas | Face the impact immediately and draw each group with its own UVs and texture. Hook models also draw their hit sprites | Model data and hook trigger (static). Sprite timing needs comparison |
| Promotion cue | Fleet Operations | Simultaneous local promotions could sum identical audio | One local cue per audio update, spatial destruction sounds independent | STA64 mix policy, cue selection from the hook (static) |
| MCP seat handoff | Local instant action | A tick-zero claim could drop the match speed | Keep the setup setting in the replay and reserve its sequence before the first order | Reproduced during the retest |
| Freight and repair queues | Legacy | A derelict at the front could block the line forever | Keep its cargo and release the queue, including ships stranded on repair approach. Docked ships can still be recrewed | Reproduced with a disabled freighter |
| Standard starting units | Sta1Classic Instant Action | The seat got its map fleet as well as its chosen race | With a usable race start, omit that seat’s placed ships and stations. Preserve neutrals, other owners and map-only loads | Standard and Map are separate choices in the game manual. Special map exceptions unmeasured |
