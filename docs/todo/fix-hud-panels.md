# Panels of the stock HUD (fix/hud-panels, PR #0000)

## Needs your check

- [?] Armada II, Fleet Operations and Roots, stock HUD: select a planet that can hold a colony. Its population stands where a ship's captain or a yard's job stands, in that row's colour and size, and the line under the owner row is gone.
- [?] Same games: select a metal planet. Its bar has the same picture as a dilithium moon's bar, in the planet metal colour.
- [?] Open the second button row with the more button, leave the match and start another: the row is still open. After a restart of the program it is closed.
- [?] Armada II family: under a nanite hit the communication, objectives, message and pause windows stay in place while the other panels drift.
- [?] Every game with the stock HUD: button borders (command buttons in Armada I; the button panel, pause box and objectives buttons in the Armada II family) are a little darker or lighter than before, in all three states (normal, under the pointer, greyed); compare one frame of each with the original.

## Follow-ups

- [ ] `infoSingleCaptainTextArea`: for a planet that cannot hold a colony the original writes that it is uninhabitable (read from the executable, static); STA64 writes nothing there. Which text of the install it takes is not read. Continues `odf-hud-batch-b4.md`.
- [ ] Planet metal bar: when the cfg does not name `infoSingleDilithiumBar`, the original takes a fixed metal bar picture (read from the executable, static; the name is not in our notes); STA64 draws a plain fill then. Every installed cfg names the key. Continues `compat-cfg-keys.md`.
- [ ] Nanite drift: whether the info bar and the build and avatar boxes the Fleet Operations hooks add count as movable is not read; they stay in place now.
