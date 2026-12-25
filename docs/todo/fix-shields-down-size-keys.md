# Shields-down bands with a size animation

## Follow-ups

- [ ] Fleet Operations family: how the original plays a node's size and movement animation together on the shields-down model (flicker, start with the effect or on a running clock) is not measured. STA64 multiplies them on the game clock.
- [ ] Shields-down effect: a model with one band whose texture is missing is dropped whole and the craft draws the default model. No install or mod we have does this; draw the other bands if one turns up.
- [ ] Shields-down effect: the models are loaded once per mounted game or mod, so a failed load is not tried again. By reading this loses nothing (the files do not change while mounted), and no install or mod we have fails to load the default model.
