# PR #3039: camera-facing sprites face the camera that draws them

Evidence grade: not measured (what the original's second view does with its sprites was not read or measured; a
screen-aligned sprite that is aligned to another camera's screen is a drawing fault in any view).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| billboard sprite nodes (nebula puffs, lights, glows, halos, a planet's or moon's nimbus) in the action window and any other second 3D view | all | turned to the map camera in every view; turning the map camera turned them in the window | each view turns them to itself; a still map view's picture is unchanged | a board is screen-aligned to the view that draws it |
| fireball and shield-hit sprite boards in a second view | all | turned to the map camera | each view turns them to itself | same |
| stock shots (sprite shots, beam and pulse ribbons, flares, sparks) in a second view | all | squares aligned to the map camera's screen, ribbons laid across the map camera's line of sight | aligned to, and laid across the line of sight of, the view that draws them | same |
| particles (smoke, sparks and other emitters) in a second view | all | aligned to the map camera's screen | aligned to the screen of the view that draws them; a still map view's picture is unchanged | same |
| a billboard sprite node at the edge of a view | all | culled by its flat box, as the map camera turned it | culled by a box that holds it however it is turned | another view sees the board where its flat box is out of sight |
| billboard sprite nodes, particles and stock shots in the map view while the map camera turns | all | one frame behind the camera | turned to the camera of the frame once the two differ by more than a small threshold; cut-out and solid boards under a depth prepass stay one frame behind as before | the view lays a quad out itself when the CPU's layout does not agree with it |
