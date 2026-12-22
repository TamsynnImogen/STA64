# PR #2508: The hull lighting key (H) is removed

Evidence grade: not measured (a STA64 debugging key; no original has it).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| H, with or without a modifier | all | switched ships between the hull shader and Bevy's standard lighting, in matches, the map view and the model viewer | does nothing by default | a comparison aid that was easy to press by accident |
| Binding a command to H | all | refused as reserved | allowed | the key has no fixed use any more |
