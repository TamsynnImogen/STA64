# TODO from movement/waypoint-radius

- [ ] Armada I: an attacker on a detour round a solid still takes the last leg queued behind its attack as the end of its course (`end` in `Sim::step_kinematics`), so a far leg can still allow warp there. Off a detour it no longer does. Give it the attack's approach point as the end.
