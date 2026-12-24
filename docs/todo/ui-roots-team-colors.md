# Roots: Team Colors option, off by default (PR #2621)

## Needs your check

- [?] Roots, Options → Graphics → Team Colors: off (the default), ships and stations in a skirmish and in a mission show no team or race colour, while the minimap and selection marks keep theirs; ticking the box colours them at once, unticking takes the colour away again. Bench: one skirmish frame of the original with untouched settings, to confirm hulls are uncoloured there too (read from the executable, static; not seen on a frame).

## Follow-ups

- [ ] Evolution (FO 4.0): the original has the same setting with the same default off, but hides its check box, so by the reading it draws no team colours either (read from the executable, static). STA64 still draws them there. Decide whether Evolution follows, and whether the box is then shown.
- [ ] In the original a switch changes the colours at once but `_ntc` textures only when a model is next read; STA64 switches both at once. Decide whether this is an accepted difference (docs/DIFFERENCES.md) or whether textures should wait too.
- [ ] `model_scene::spawn` looks for `_ntc` textures in every game and loads the ones it finds, though only Roots shows them (a little memory in content that ships such files). The model spawner does not know the profile; look only where the option is offered once it does.
