# Units a mission script hides are not drawn

## Follow-ups

- [ ] Script-hidden units: the client now drops the unit's root as for a class with `hidden` (no model, health bar, hover frame, click or box pick). Not read in the original and left as they were: whether a script-hidden unit still shows on the minimap or as a radar blip, whether a unit already selected when it is hidden leaves the selection and the HUD's selection panel, whether selection by type or hotkey group still takes it, and whether weapon effects, shield hits, target lines and other effects not parented to the unit still draw on it while it is hidden.
