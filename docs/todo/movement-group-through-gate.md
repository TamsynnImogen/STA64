# PR #2741: Ships of a group sent onto a wormhole gate each fly to the gate

## Follow-ups

- [ ] Wormholes: a move onto a gate with another move queued after it does not enter the gate (`Sim::wormhole_goers`), the same as in Armada II, whose code asks only for the last point of the path; decide whether STA64 should take the ship through and go on with the queued move on the far side.
- [ ] A craft that flies against a standing craft without getting anywhere can keep its move order for good: the stuck-order watch (`crate::watchdog`) does not end it. Seen with a craft stopped short of a wormhole gate and another one behind it; the cause is not traced.
- [ ] A large craft ordered onto a wormhole gate can be sent to a point well short of the gate and stop there, from one side of the gate only: the planner takes the gate for out of its reach (`crate::nav`), although craft of the same class get in when they steer straight at it. The same with one craft ordered alone.
- [ ] A craft ordered onto a wormhole gate stops on the way, long before the watch would end its order, and holds up those behind it. Seen on a few maps; the cause is not traced.
- [ ] Wormholes: craft sent at warp to a gate that is lost on the way are not given places of their own (`Sim::spread_at_lost_gate` takes plain moves only), so several can end at one point.
- [ ] Group moves: when one order splits into clusters (ADR 0011 G1), the clusters' places at the goal can coincide for large craft, and two of them stop in one spot. The clusters are set apart by `FORMATION_SPACING`, while the places within a cluster grow with the craft's radius (G3). Seen in STA64 with a plain move of five large craft, no gate; whether the originals do the same is not measured.
- [ ] Wormholes: when a script links a gate anew (`Sim::relink_a2_wormholes`), ships still flying to the gate left without a partner get places of their own only if another ship is diving into it at that moment; otherwise they keep one common goal.
- [ ] Wormholes: a script that orders craft of two teams onto a gate closed to one of them makes a group of all (`Sim::plan_group_move`), so those the gate would let in do not go in either.
- [ ] Wormholes: where a mission script lets a side's ships route through gates by themselves, nine large ships sent to one point beyond a gate lose many of their orders to the stuck-order watch (`crate::watchdog`) near that point. The same without the change of #2741; the cause is not traced.
