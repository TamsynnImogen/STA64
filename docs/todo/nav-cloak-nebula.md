# Cloaked routes round nebulae that decloak (nav/cloak-nebula)

## Follow-ups

- [ ] Cloaked routes: a `MoveMode::Group` follower's shifted waypoints are captured when the order is given; when a member's cloak is engaged or dropped on the way they are not captured again, so a waypoint that lies inside a nebula that decloaks is still flown into (each follower's own legs between waypoints do follow the cloaked rule).
- [ ] Cloaked routes: a Fleet Operations cloak request waiting for special energy (not yet engaging) does not count as cloaked for routing; decide whether it should.
