# Running lights go out on derelicts; crew damage appears step by step (PR #0000)

## Needs your check

- [?] [A1 A2 FO3 FO4 Roots] A ship that loses its whole crew loses its running lights, and has them back when it is crewed again. The glow of its windows, which is part of the hull texture, stays on.
- [?] [A1 A2 FO3] A ship or station that loses crew in a fight shows fire and vented plasma, one more with each step, and loses them as the crew is refilled.

## Follow-ups

- [ ] [A1 A2 FO3 FO4 Roots] Pictures of a craft (the loading screen, a hull in a yard, the deployment screen): the original starts such models with the `lights` node hidden; whether its menus switch it on is not read. STA64 shows it.
- [ ] [A2 FO3 FO4 Roots] A craft under a holographic disguise that turns derelict: STA64 leaves the `lights` node of the disguise's model shown. Check whether the disguise lasts in the original, and if so hide it.
- [ ] `model_scene::NativeNode` has no reader outside a test any more (the nodes a state switches are marked by `state_nodes::mark`, which skips glTF models). Remove it when `model_scene.rs` is next worked on.
