# PR #2625: The loading picture has the original's size and place

Evidence grade: read from the executable, static; size and place checked on one frame of the original at
4:3. Other window shapes follow from the same rule and are not measured yet.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| size and place of the loading picture (the logo model) | Fo3, FleetOps4, Fo4 | the model's whole extent squeezed into a 4:3 box centred in the window | undistorted, the model's origin in the middle of the window, scaled by the window's height; a narrow window cuts the sides | the engine looks at the model through a fixed camera; frames painted into the picture did not lie under the bar and the tip |
| textures of the loading picture | Fo3, FleetOps4, Fo4 | each kept its own shape inside its quad, leaving black bands between tiles | each fills its quad; neighbouring quads meet on the same pixel | the model's quads show their whole texture |
