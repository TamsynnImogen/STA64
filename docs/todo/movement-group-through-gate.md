# PR #2741: Ships of a group sent onto a wormhole gate each fly to the gate

## Follow-ups

- [ ] A craft that flies against a standing craft without getting anywhere can keep its move order for good: the stuck-order watch (`crate::watchdog`) does not end it. Seen with a craft stopped short of a wormhole gate and another one behind it; the cause is not traced.
- [ ] A large craft ordered onto a wormhole gate can be sent to a point well short of the gate and stop there, from one side of the gate only: the planner takes the gate for out of its reach (`crate::nav`), although craft of the same class get in when they steer straight at it. The same with one craft ordered alone.
- [ ] A craft ordered onto a wormhole gate stops on the way, long before the watch would end its order, and holds up those behind it. Seen on a few maps; the cause is not traced.
- [ ] Wormholes: craft sent at warp to a gate that is lost on the way are not given places of their own (`Sim::spread_at_lost_gate` takes plain moves only), so several can end at one point.
- [ ] Wormholes: where a mission script lets a side's ships route through gates by themselves, nine large ships sent to one point beyond a gate lose many of their orders to the stuck-order watch (`crate::watchdog`) near that point. The same without the change of #2741; the cause is not traced.
