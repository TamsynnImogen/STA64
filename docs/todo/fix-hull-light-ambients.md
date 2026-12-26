# Hulls add the ambient light of the map and of their material (PR #NNNN)

## Needs your check

- [?] A skirmish in Armada II, Fleet Operations or Roots: the sides of ships and stations away from the light are brighter than before where the material has an ambient colour of its own, and team-coloured faces no longer look tinted in the shade. Compare with the original on the same map.
- [?] Armada I: parts with a lighting material of model 0 (many lamps, windows and glowing parts) keep the same brightness from every side.
- [?] Main menu scene and model viewer: hulls look as before; team-coloured faces turned away from both lights are black there, because these scenes have no ambient light. Tell us if a small one would look better.
- [?] `team_Bglow*` materials (#2218): the original makes no exception for them (read from the executables, static), STA64 still keeps their own colours under the team colour. Compare one such ship under a player's colour with the original before the exception goes.

## Follow-ups

- [ ] A bump-mapped team group drawn with relief is still tinted by the team colour, and one of model 0 is still flat; the original lights both from the material's own colours. Goes with the relief on every hull that has a bump map.
- [ ] A last-seen copy: whether the original colours a team group's light by the ghost material's diffuse colour as well as by the team colour and its factor is not read; STA64 multiplies the two.
- [ ] The wave light of an aura on a team face is added in its own colour (follows from the light sum; not compared with a frame).
- [ ] M3D models take the ambient light of the map now like every hull; how the extension that loads them lights them is not read.
- [ ] Vertices of a mesh whose summed face normals cancel out (two faces back to back on the same vertices) get an upward normal; what the original does with them is not read.
