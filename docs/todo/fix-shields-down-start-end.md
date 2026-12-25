# When the shields-down effect starts and ends

## Checks

- [?] Stock look, Armada II family: save while a ship's shields are down and load: the effect is there at once. Let its crew die: the effect ends.

## Follow-ups

- [ ] The warning about a shield model name without quotes (`sta_content/src/odf.rs`) names the unit's file, not the included file and line the value comes from, so a shared base file is reported once per unit. Use the value's own place, once.
- [ ] The warning about a missing closing quote prints an Armada I key in lower case. Print it as written.
