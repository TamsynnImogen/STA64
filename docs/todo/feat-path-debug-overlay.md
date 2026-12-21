# Debug: pathfinding overlay in F11 debug mode (PR #2391)

## Needs your check

- [?] Path debug overlay: in a skirmish on a map with nebulae, stations and (Armada I or Native) a moving asteroid belt, press F11, select a few craft and order them across: the route (cyan) bends round what the planner avoids, the yellow steering line and the ring colour change as the craft passes behind or waits for a moving field, and the panel on the right reads sensibly; Ctrl+F11 adds the planner map (outlines, hazards by cost, moving fields with arrows), Shift+F11 hides the craft layer. Is it readable at the usual camera heights, and are the colours distinct enough?

## Follow-ups

- [ ] Path debug overlay: show which formation followers file behind their leader once the filing rule (#2373) is merged.
- [ ] Path debug overlay: the picture leaves out the attack approach's speed caps and warp wish and the passes that move a goal before routing (goal displacement, formation solo targets); include them if a judgement on screen ever disagrees with what the craft does.
- [ ] Path debug overlay: hazard costs are listed in the panel by count; label each hazard in the world once the client has world-space debug text.
