# Debug: pathfinding overlay in F11 debug mode (PR #2391)

## Follow-ups

- [ ] Path debug overlay: show which formation followers file behind their leader once the filing rule (#2373) is merged; a follower's planner and steering aims are also a tick stale (its slot point is set by the follower pass the overlay does not re-run).
- [ ] Path debug overlay: the picture leaves out the attack approach's speed caps and warp wish (with no approach plans, an Armada I no-warp approach is judged as if it could warp) and the passes that move a goal before routing (goal displacement, formation solo targets); include them if a judgement on screen ever disagrees with what the craft does.
- [ ] Path debug overlay: the moving-field judge is shown against the craft's raw target; steering first pushes a target out of solids and applies the confinement volume, and skips anything that is not a craft or mobile station. Judge the pushed target if the two ever differ on screen.
- [ ] Path debug overlay: hazard costs are listed in the panel by count; label each hazard in the world once the client has world-space debug text.
